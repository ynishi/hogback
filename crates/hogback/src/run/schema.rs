//! `hogback brief` and `hogback schema ...`: the schema of the ledger and the
//! brief it lays out.
//!
//! The command decides nothing here either: the schema file is parsed and
//! checked by the store, and the brief is derived by the domain.

use std::fs;
use std::path::Path;

use hogback_core::app::{SchemaBook, brief_of, check_schema};
use hogback_core::domain::Schema;
use hogback_core::infra::{FileLedger, PROJECT_SCHEMA};

use crate::cli::SchemaCommand;
use crate::error::CliError;
use crate::view::{BriefView, SchemaCheckView, SchemaView, View};

use super::{Outcome, Session};

/// The schema of the ledger; an error that says how to give it one when it
/// has none.
fn schema_of(ledger: &FileLedger) -> Result<Schema, CliError> {
    ledger.schema()?.ok_or(CliError::NoSchema)
}

/// `hogback brief`.
pub(super) fn brief(at: &Session) -> Result<View, CliError> {
    let schema = schema_of(&at.ledger)?;
    let brief = brief_of(&at.book, &schema);
    Ok(View::Brief(BriefView::new(at.book.ledger(), &brief)))
}

/// `hogback schema show|set|project`.
pub(super) fn run(at: &Session, command: &SchemaCommand) -> Result<View, CliError> {
    match command {
        SchemaCommand::Show => Ok(View::Schema(SchemaView::new(&schema_of(&at.ledger)?))),
        SchemaCommand::Set { file } => set(at, &read(file)?),
        SchemaCommand::Project => set(at, PROJECT_SCHEMA),
        // `check` has its own exit code and is dispatched before a session is
        // opened; this arm keeps the match whole.
        SchemaCommand::Check => Ok(View::SchemaCheck(SchemaCheckView::new(&check_schema(
            &at.ledger,
        )?))),
    }
}

fn read(file: &Path) -> Result<String, CliError> {
    fs::read_to_string(file).map_err(|source| CliError::ReadFile {
        path: file.to_path_buf(),
        source,
    })
}

fn set(at: &Session, text: &str) -> Result<View, CliError> {
    let schema = at.ledger.write_schema(text)?;
    Ok(View::Schema(SchemaView::new(&schema)))
}

/// `hogback schema check`: what the ledger holds that its schema does not
/// allow. Not within the schema is exit 3, as an unsound ledger is.
pub(super) fn check(dir: &Path) -> Result<Outcome, CliError> {
    let ledger = FileLedger::open(dir)?;
    let view = SchemaCheckView::new(&check_schema(&ledger)?);
    let sound = view.is_within();
    Ok(Outcome {
        view: View::SchemaCheck(view),
        sound,
    })
}
