//! The input files, and the text of the command line, turned into the
//! domain's values.
//!
//! Structured input (an affair, what a claim holds) is a TOML file named by
//! `--file`. Each form is a struct of this module that refuses keys it does
//! not know; it is mapped to the input struct of a use case through the
//! domain's checking constructors, and names and id prefixes in it are
//! resolved against the ledger read ([`crate::resolve`]).
//!
//! ```text
//!  --file PATH ──read──> TOML ──serde──> AffairForm / ClaimForm
//!                                          │ Body::new, Label::new, OccurredOn::parse,
//!                                          │ Pointer::new, Held::new, ... ; resolve names
//!                                          ▼
//!                                   NewAffair / NewClaim / Held
//! ```

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use hogback_core::app::{Book, NewAffair, NewClaim};
use hogback_core::domain::{
    Body, Classification, Ground, Held, Label, OccurredOn, Pointer, PointerKind, Position,
    Reason, Source, Title, Word, WordText,
};

use crate::cli::Pair;
use crate::error::CliError;
use crate::resolve;

/// The file of an affair.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AffairForm {
    /// What happened.
    body: String,
    /// The subjects it is about, by name or id.
    #[serde(default)]
    about: Vec<String>,
    /// The words attached to it.
    #[serde(default)]
    words: Vec<WordForm>,
    /// The earlier affairs it refers back to, by id or id prefix.
    #[serde(default)]
    refs: Vec<String>,
    /// The day it happened, in the domain's notation.
    on: Option<String>,
    /// Where it comes from.
    #[serde(default)]
    sources: Vec<SourceForm>,
    /// The periods to place it in, by name or id.
    #[serde(default)]
    periods: Vec<String>,
}

/// The file of a claim: what it holds, and its tags.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClaimForm {
    /// The subjects it is about, by name or id.
    #[serde(default)]
    about: Vec<String>,
    /// Its title.
    title: Option<String>,
    /// Its classifications, each `name=value`.
    #[serde(default)]
    classifications: Vec<String>,
    /// Its tags.
    #[serde(default)]
    tags: Vec<String>,
    /// The affairs it stands on, by id or id prefix.
    #[serde(default)]
    grounds: Vec<String>,
    /// The things kept outside it stands on.
    #[serde(default)]
    pointers: Vec<PointerForm>,
    /// What it says.
    body: String,
}

/// A word: a kind and a text.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct WordForm {
    kind: String,
    text: String,
}

/// A source of an affair: a pointer and, optionally, a position in it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceForm {
    kind: String,
    target: String,
    position: Option<String>,
}

/// A pointer to something kept outside.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PointerForm {
    kind: String,
    target: String,
}

/// Reads and parses the file at `path` as the form `T`; `form` names it in
/// messages, with its article.
pub fn read_form<T: DeserializeOwned>(path: &Path, form: &'static str) -> Result<T, CliError> {
    let text = fs::read_to_string(path).map_err(|source| CliError::ReadFile {
        path: path.to_path_buf(),
        source,
    })?;
    toml::from_str(&text).map_err(|error| CliError::FileForm {
        path: path.to_path_buf(),
        form,
        detail: error.to_string().trim_end().to_owned(),
    })
}

impl AffairForm {
    /// The affair to write, placed in the periods of the file and in `more`.
    pub fn into_new(self, book: &Book, more: &[String]) -> Result<NewAffair, CliError> {
        Ok(NewAffair {
            body: Body::new(&self.body)?,
            about: resolve::all(book, &self.about, resolve::subject)?,
            words: self
                .words
                .iter()
                .map(|form| word(&form.kind, &form.text))
                .collect::<Result<_, _>>()?,
            refs: resolve::all(book, &self.refs, resolve::affair)?,
            on: self.on.as_deref().map(OccurredOn::parse).transpose()?,
            sources: self
                .sources
                .iter()
                .map(SourceForm::to_source)
                .collect::<Result<_, _>>()?,
            periods: resolve::all(book, self.periods.iter().chain(more), resolve::period)?,
        })
    }
}

impl ClaimForm {
    /// Whether the file names tags.
    pub fn has_tags(&self) -> bool {
        !self.tags.is_empty()
    }

    /// What the claim holds.
    pub fn held(&self, book: &Book) -> Result<Held, CliError> {
        let pointers = self
            .pointers
            .iter()
            .map(|form| pointer(&form.kind, &form.target).map(Ground::Pointer));
        let affairs = self
            .grounds
            .iter()
            .map(|text| resolve::affair(book, text).map(Ground::Affair));
        let held = Held::new(
            self.classifications
                .iter()
                .map(String::as_str)
                .map(classification_text)
                .collect::<Result<_, _>>()?,
            resolve::all(book, &self.about, resolve::subject)?,
            self.title.as_deref().map(Title::new).transpose()?,
            Body::new(&self.body)?,
            affairs.chain(pointers).collect::<Result<_, _>>()?,
        )?;
        Ok(held)
    }

    /// The claim to write: what it holds and its tags.
    pub fn new_claim(&self, book: &Book) -> Result<NewClaim, CliError> {
        Ok(NewClaim {
            held: self.held(book)?,
            tags: labels(&self.tags)?,
        })
    }
}

impl SourceForm {
    fn to_source(&self) -> Result<Source, CliError> {
        let position = self.position.as_deref().map(Position::new).transpose()?;
        Ok(Source::new(pointer(&self.kind, &self.target)?, position))
    }
}

/// A pointer from the name of its kind and its target.
fn pointer(kind: &str, target: &str) -> Result<Pointer, CliError> {
    Ok(Pointer::new(PointerKind::parse(kind)?, target)?)
}

/// A word from its kind and its text.
pub fn word(kind: &str, text: &str) -> Result<Word, CliError> {
    Ok(Word::new(Label::new(kind)?, WordText::new(text)?))
}

/// The words of `kind=text` pairs given on the command line.
pub fn words(pairs: &[Pair]) -> Result<BTreeSet<Word>, CliError> {
    pairs
        .iter()
        .map(|pair| word(&pair.key, &pair.value))
        .collect()
}

/// A classification from a `name=value` pair given on the command line.
pub fn classification(pair: &Pair) -> Result<Classification, CliError> {
    Ok(Classification::new(
        Label::new(&pair.key)?,
        Label::new(&pair.value)?,
    ))
}

/// A classification written `name=value` in a file.
fn classification_text(text: &str) -> Result<Classification, CliError> {
    let (name, value) = text.split_once('=').ok_or_else(|| CliError::NotAPair {
        text: text.to_owned(),
    })?;
    Ok(Classification::new(Label::new(name)?, Label::new(value)?))
}

/// One label.
pub fn label(text: &str) -> Result<Label, CliError> {
    Ok(Label::new(text)?)
}

/// A set of labels: marks or tags.
pub fn labels(texts: &[String]) -> Result<BTreeSet<Label>, CliError> {
    texts.iter().map(String::as_str).map(label).collect()
}

/// A reason.
pub fn reason(text: &str) -> Result<Reason, CliError> {
    Ok(Reason::new(text)?)
}
