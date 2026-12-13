//! The schema of a ledger as a file: `schema.toml` in the ledger directory.
//!
//! ```text
//! <ledger>/schema.toml
//!
//!   name = "project"
//!   brief_limit = 40                  # left out: no limit
//!   marks = ["person", "repo"]        # left out: any mark
//!   affair_words = ["place"]          # left out: any kind of word
//!   period_words = ["goal"]           # left out: any kind of word
//!
//!   [[classification]]
//!   name = "kind"
//!   arity = "one"                     # or "many"
//!   values = ["aim", "state"]         # left out: any value
//!   required = true                   # left out: false
//!
//!   [[brief]]
//!   title = "Where it is heading"
//!   classification = "kind"
//!   value = "aim"                     # left out: any value
//!   limit = 10                        # left out: all
//!   order = "oldest"                  # or "newest"; left out: newest
//!
//!  read:   schema.toml ──toml──> SchemaDto ──mapper──> Schema   (missing: None)
//!  write:  text ──parsed and checked first──> schema.toml       (replaces the file)
//! ```
//!
//! # Invariants
//!
//! - A ledger without `schema.toml` has no schema and allows anything.
//! - A `schema.toml` that cannot be read is an error and never read as "no
//!   schema": a write must not go through as if nothing were declared.
//! - The file is not a record. It is replaced as a whole when the schema
//!   changes, and version control keeps what it was. What the ledger already
//!   holds is not rewritten; `check` lists what the new schema does not allow.
//! - A text is written only once it parsed and built a schema.
//!
//! # Errors
//!
//! [`SchemaFileError`] says which key or which rule of the file is wrong; fix
//! the file and run the command again.

use std::fs;
use std::io;
use std::path::PathBuf;

use serde::Deserialize;
use thiserror::Error;

use crate::app::ports::{SchemaBook, StoreError};
use crate::domain::{
    Allowed, Arity, BriefSection, ClassificationRule, Label, Order, Schema, SchemaError,
    SchemaParts, TextError, Title,
};

use super::bootstrap::FileLedger;
use super::layout;

/// A schema for a project's ledger: what it aims at, what it is now, and
/// what was decided, each a section of the brief.
pub const PROJECT_SCHEMA: &str = r#"name = "project"

[[classification]]
name = "kind"
arity = "one"
values = ["aim", "state", "decision"]
required = true

[[classification]]
name = "area"
arity = "many"

[[brief]]
title = "Where it is heading"
classification = "kind"
value = "aim"
order = "oldest"

[[brief]]
title = "What it is now"
classification = "kind"
value = "state"
order = "newest"

[[brief]]
title = "What was decided"
classification = "kind"
value = "decision"
order = "newest"
"#;

/// The stored form of a schema.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SchemaDto {
    name: String,
    brief_limit: Option<usize>,
    marks: Option<Vec<String>>,
    affair_words: Option<Vec<String>>,
    period_words: Option<Vec<String>>,
    #[serde(default, rename = "classification")]
    classifications: Vec<RuleDto>,
    #[serde(default, rename = "brief")]
    sections: Vec<SectionDto>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleDto {
    name: String,
    arity: String,
    values: Option<Vec<String>>,
    #[serde(default)]
    required: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SectionDto {
    title: String,
    classification: String,
    value: Option<String>,
    limit: Option<usize>,
    order: Option<String>,
}

/// Why a schema file could not be read or written.
#[derive(Debug, Error)]
pub enum SchemaFileError {
    /// The text is not TOML of the form a schema file takes.
    #[error("the schema is not of the form a schema file takes: {detail}")]
    Form {
        /// What the TOML reader said.
        detail: String,
    },
    /// A name, a value or a title in the file was refused.
    #[error("the schema holds a text that is not allowed: {0}")]
    Text(#[from] TextError),
    /// The parts of the file do not make a schema.
    #[error("the schema does not hold together: {0}")]
    Schema(#[from] SchemaError),
    /// The file could not be read or written.
    #[error("could not {action} {}: {source}", .path.display())]
    Io {
        /// What was being done.
        action: &'static str,
        /// The file.
        path: PathBuf,
        /// What the file system said.
        #[source]
        source: io::Error,
    },
}

/// The schema a text of a schema file holds.
///
/// # Errors
///
/// [`SchemaFileError`] when the text is not a schema file or does not make a
/// schema.
pub fn parse_schema(text: &str) -> Result<Schema, SchemaFileError> {
    let dto: SchemaDto = toml::from_str(text).map_err(|error| SchemaFileError::Form {
        detail: error.to_string(),
    })?;
    schema_from(dto)
}

fn schema_from(dto: SchemaDto) -> Result<Schema, SchemaFileError> {
    let rules = dto
        .classifications
        .into_iter()
        .map(rule_from)
        .collect::<Result<Vec<_>, _>>()?;
    let sections = dto
        .sections
        .into_iter()
        .map(section_from)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Schema::new(SchemaParts {
        name: Label::new(&dto.name)?,
        rules,
        marks: allowed_from(dto.marks)?,
        affair_words: allowed_from(dto.affair_words)?,
        period_words: allowed_from(dto.period_words)?,
        sections,
        brief_limit: dto.brief_limit,
    })?)
}

fn allowed_from(values: Option<Vec<String>>) -> Result<Allowed, SchemaFileError> {
    let Some(values) = values else {
        return Ok(Allowed::Any);
    };
    let labels = values
        .iter()
        .map(|value| Label::new(value))
        .collect::<Result<_, _>>()?;
    Ok(Allowed::Of(labels))
}

fn rule_from(dto: RuleDto) -> Result<ClassificationRule, SchemaFileError> {
    Ok(ClassificationRule::new(
        Label::new(&dto.name)?,
        Arity::parse(&dto.arity)?,
        allowed_from(dto.values)?,
        dto.required,
    )?)
}

fn section_from(dto: SectionDto) -> Result<BriefSection, SchemaFileError> {
    let value = dto.value.as_deref().map(Label::new).transpose()?;
    let order = match dto.order.as_deref() {
        Some(text) => Order::parse(text)?,
        None => Order::Newest,
    };
    Ok(BriefSection::new(
        Title::new(&dto.title)?,
        Label::new(&dto.classification)?,
        value,
        dto.limit,
        order,
    )?)
}

impl FileLedger {
    /// The path of the schema file of this ledger.
    fn schema_path(&self) -> PathBuf {
        self.root().join(layout::SCHEMA)
    }

    /// The schema of this ledger, or `None` when it has no schema file.
    ///
    /// # Errors
    ///
    /// [`SchemaFileError`] when the file is there and cannot be read or does
    /// not make a schema.
    pub fn read_schema(&self) -> Result<Option<Schema>, SchemaFileError> {
        let path = self.schema_path();
        match fs::read_to_string(&path) {
            Ok(text) => parse_schema(&text).map(Some),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(SchemaFileError::Io {
                action: "read",
                path,
                source,
            }),
        }
    }

    /// Makes `text` the schema of this ledger, replacing the one it had, and
    /// returns the schema it holds. The text is written as given, once it
    /// parsed and built a schema; a refused text writes nothing.
    ///
    /// # Errors
    ///
    /// [`SchemaFileError`] when the text does not make a schema or the file
    /// cannot be written.
    pub fn write_schema(&self, text: &str) -> Result<Schema, SchemaFileError> {
        let schema = parse_schema(text)?;
        let path = self.schema_path();
        fs::write(&path, text).map_err(|source| SchemaFileError::Io {
            action: "write",
            path,
            source,
        })?;
        Ok(schema)
    }
}

impl SchemaBook for FileLedger {
    fn schema(&self) -> Result<Option<Schema>, StoreError> {
        self.read_schema().map_err(|error| StoreError::Unavailable {
            detail: format!("{}: {error}", layout::SCHEMA),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_project_schema_holds() {
        let schema = parse_schema(PROJECT_SCHEMA).unwrap();
        assert_eq!(schema.name().as_str(), "project");
        assert_eq!(schema.sections().len(), 3);
        assert_eq!(schema.brief_limit(), None);
        assert!(
            schema
                .sections()
                .iter()
                .all(|section| section.limit().is_none())
        );
        assert_eq!(schema.rules().count(), 2);
    }

    #[test]
    fn what_is_left_out_allows_anything() {
        let schema = parse_schema("name = \"open\"\n").unwrap();
        assert_eq!(schema.brief_limit(), None);
        let schema = parse_schema("name = \"open\"\nbrief_limit = 5\n").unwrap();
        assert_eq!(schema.brief_limit(), Some(5));
        assert_eq!(schema.marks(), &Allowed::Any);
        assert_eq!(schema.affair_words(), &Allowed::Any);
        assert!(schema.sections().is_empty());
    }

    #[test]
    fn a_wrong_file_says_what_is_wrong() {
        assert!(matches!(
            parse_schema("name = \"x\"\nbrief_limit = 5\ncolour = \"red\"\n"),
            Err(SchemaFileError::Form { .. })
        ));
        assert!(matches!(
            parse_schema("name = \"Not A Label\"\nbrief_limit = 5\n"),
            Err(SchemaFileError::Text(_))
        ));
        assert!(matches!(
            parse_schema("name = \"x\"\nbrief_limit = 0\n"),
            Err(SchemaFileError::Schema(SchemaError::ZeroBriefLimit))
        ));
        let two = "name = \"x\"\nbrief_limit = 5\n\n[[classification]]\nname = \"kind\"\n\
                   arity = \"two\"\n";
        assert!(matches!(
            parse_schema(two),
            Err(SchemaFileError::Schema(SchemaError::UnknownWord { .. }))
        ));
    }

    #[test]
    fn a_ledger_reads_and_replaces_its_schema() {
        let dir = tempfile::tempdir().unwrap();
        let ledger = FileLedger::create(dir.path()).unwrap();
        assert!(ledger.read_schema().unwrap().is_none());
        assert!(SchemaBook::schema(&ledger).unwrap().is_none());

        let written = ledger.write_schema(PROJECT_SCHEMA).unwrap();
        assert_eq!(ledger.read_schema().unwrap(), Some(written));

        assert!(
            ledger
                .write_schema("name = \"x\"\nbrief_limit = 0\n")
                .is_err()
        );
        assert_eq!(
            ledger.read_schema().unwrap().unwrap().name().as_str(),
            "project"
        );

        std::fs::write(dir.path().join("schema.toml"), "<<<<<<< ours\n").unwrap();
        assert!(matches!(
            SchemaBook::schema(&ledger),
            Err(StoreError::Unavailable { .. })
        ));
    }
}
