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
    Body, Classification, Ground, Held, Label, OccurredOn, Pointer, PointerKind, Position, Reason,
    Source, Title, Word, WordText,
};

use crate::cli::Pair;
use crate::error::CliError;
use crate::resolve;

/// An affair file that uses every key, shown by the help of the commands that
/// take one. A test parses it as an [`AffairForm`], so it cannot drift from
/// the form.
macro_rules! affair_example {
    () => {
        r#"  body = "The importer was measured on the full data set: 41 seconds."
  about = ["the importer"]
  on = "2026-12-12"
  periods = ["Release 1.4"]
  refs = ["0190f2a4-7b1c-7d3e-8f00-000000000001"]

  [[words]]
  kind = "place"
  text = "the north office"

  [[sources]]
  kind = "file"
  target = "bench/importer.txt"
  position = "12-40"
"#
    };
}

/// A claim file that uses every key, shown by the help of the commands that
/// take one. A test parses it as a [`ClaimForm`].
macro_rules! claim_example {
    () => {
        r#"  title = "The importer is fast enough for 1.4"
  about = ["the importer"]
  classifications = ["kind=state", "area=importer"]
  tags = ["performance"]
  grounds = ["0190f2a4-7b1c-7d3e-8f00-000000000002"]
  body = "The importer handles the full data set in under a minute."

  [[pointers]]
  kind = "url"
  target = "https://example.org/benchmarks"
"#
    };
}

/// The example affair file, as TOML.
#[cfg(test)]
const AFFAIR_EXAMPLE: &str = affair_example!();

/// The example claim file, as TOML.
#[cfg(test)]
const CLAIM_EXAMPLE: &str = claim_example!();

/// What an affair file holds: shown after the help of `affair write`.
pub const AFFAIR_FILE_HELP: &str = concat!(
    "The affair file (TOML). Only `body` is required; a key the form does not know is refused.\n",
    "\n",
    "  body      what happened (text; line breaks are kept)\n",
    "  about     the subjects it is about, each by name, id or id prefix\n",
    "  on        the day it happened: 2026, 2026-12, 2026-12-13, a trailing ~ for\n",
    "            approximate (2026-12~), A/B for a span (2026-11/2026-12-03)\n",
    "  periods   the periods to place it in, each by name, id or id prefix (with --in)\n",
    "  refs      earlier affairs it refers back to, each by id or id prefix\n",
    "  words     [[words]] tables, each with kind (a label) and text\n",
    "  sources   [[sources]] tables, each with kind (file, commit, url, document),\n",
    "            target and an optional position\n",
    "\n",
    "Example:\n",
    "\n",
    affair_example!(),
);

/// What a claim file holds: shown after the help of `claim write`,
/// `claim reword` and `claim replace`.
pub const CLAIM_FILE_HELP: &str = concat!(
    "The claim file (TOML). `body` and at least one subject in `about` are required; a key the\n",
    "form does not know is refused. `claim reword` takes the same file without `tags`.\n",
    "\n",
    "  body             what the claim says (text)\n",
    "  about            the subjects it is about, each by name, id or id prefix\n",
    "  title            one line\n",
    "  classifications  each written name=value, such as \"kind=state\"; `hogback schema\n",
    "                   show` lists what the ledger's schema takes\n",
    "  tags             labels\n",
    "  grounds          the affairs it stands on, each by id or id prefix\n",
    "  pointers         [[pointers]] tables for what it stands on outside the ledger, each\n",
    "                   with kind (file, commit, url, document) and target\n",
    "\n",
    "Example:\n",
    "\n",
    claim_example!(),
);

/// What a schema file holds: shown after the help of `schema set`. The
/// example is the built-in schema for a project.
pub fn schema_file_help() -> String {
    let example: String = hogback_core::infra::PROJECT_SCHEMA
        .lines()
        .map(|line| format!("  {line}\n"))
        .collect();
    format!(
        "The schema file (TOML). `name` is required; a key the form does not know is refused.\n\
         \n\
         \x20 name             the name of the schema (a label)\n\
         \x20 brief_limit      how many claims the whole brief shows at most (left out: no\n\
         \x20                  limit)\n\
         \x20 marks            the marks a subject may carry (left out: any)\n\
         \x20 affair_words     the kinds of word an affair may carry (left out: any)\n\
         \x20 period_words     the kinds of word a period may carry (left out: any)\n\
         \x20 classification   [[classification]] tables: name, arity (one or many), values\n\
         \x20                  (left out: any) and required (left out: false)\n\
         \x20 brief            [[brief]] tables, the sections of the brief in order: title,\n\
         \x20                  classification, value (left out: any), limit (left out: all)\n\
         \x20                  and order (newest or oldest; left out: newest)\n\
         \n\
         Example (the schema `hogback schema project` sets):\n\
         \n\
         {example}"
    )
}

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

#[cfg(test)]
mod tests {
    use super::*;

    /// The examples the help shows are files the commands take: every key
    /// of the forms is in them, and they parse.
    #[test]
    fn the_examples_in_the_help_are_files_the_forms_take() {
        let affair: AffairForm = toml::from_str(AFFAIR_EXAMPLE).unwrap();
        assert_eq!(affair.about, ["the importer"]);
        assert_eq!(affair.on.as_deref(), Some("2026-12-12"));
        assert_eq!(affair.periods, ["Release 1.4"]);
        assert_eq!(affair.refs.len(), 1);
        assert_eq!(affair.words.len(), 1);
        assert_eq!(affair.sources.len(), 1);
        assert!(affair.body.starts_with("The importer was measured"));

        let claim: ClaimForm = toml::from_str(CLAIM_EXAMPLE).unwrap();
        assert_eq!(claim.classifications, ["kind=state", "area=importer"]);
        assert_eq!(claim.tags, ["performance"]);
        assert_eq!(claim.grounds.len(), 1);
        assert_eq!(claim.pointers.len(), 1);
        assert!(claim.title.is_some());
    }

    #[test]
    fn the_help_names_every_key_of_the_forms() {
        for key in ["body", "about", "on", "periods", "refs", "words", "sources"] {
            assert!(AFFAIR_FILE_HELP.contains(key), "{key}");
        }
        for key in [
            "body",
            "about",
            "title",
            "classifications",
            "tags",
            "grounds",
            "pointers",
        ] {
            assert!(CLAIM_FILE_HELP.contains(key), "{key}");
        }
        assert!(CLAIM_FILE_HELP.contains("\"kind=state\""));
        let schema = schema_file_help();
        for key in [
            "name",
            "brief_limit",
            "marks",
            "affair_words",
            "period_words",
            "classification",
            "brief",
        ] {
            assert!(schema.contains(key), "{key}");
        }
    }
}
