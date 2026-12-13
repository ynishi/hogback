//! Dispatch: one function per command, each parsing its arguments into the
//! domain's values, calling one use case (or reading the book) and returning
//! a view.
//!
//! ```text
//!  Cli ──run──> init  ──FileLedger::create──────────────────────────> Made
//!          ├──> check ──FileLedger::open──check_ledger───────────────> CheckView (sound?)
//!          └──> any other ──FileLedger::open──read_book──> Session
//!                             │ names, prefixes and `--expect` resolved against the book
//!                             ▼
//!                           use case (writes) ──> Written
//!                           Book (reads) ─────────> listings, show, Overview
//! ```
//!
//! A change of an existing subject, period or claim passes the latest
//! version read as `expected`, unless `--expect` pins the version the caller
//! saw; the use case refuses a version that is not the latest. The command
//! holds no rule of its own: every refusal comes from a checking constructor
//! of the domain or from a use case.

mod affair;
mod claim;
mod period;
mod schema;
mod subject;

use std::path::Path;

use hogback_core::app::{Book, Filter, check_ledger, read_book};
use hogback_core::domain::Version;
use hogback_core::infra::FileLedger;

use crate::cli::{AffairFilterArgs, Cli, Command, Expect, FilterArgs, SchemaCommand};
use crate::error::CliError;
use crate::input;
use crate::resolve;
use crate::view::{CheckView, Made, Overview, View};

/// What a command produced.
#[derive(Debug)]
pub struct Outcome {
    /// The result, to print.
    pub view: View,
    /// Whether the ledger is sound; `false` only from `check`.
    pub sound: bool,
}

/// An open ledger and the book read from it before the command ran.
#[derive(Debug)]
struct Session {
    ledger: FileLedger,
    book: Book,
}

/// Runs the command `cli` names.
pub fn run(cli: &Cli) -> Result<Outcome, CliError> {
    let dir = cli.ledger.as_path();
    match &cli.command {
        Command::Init => init(dir),
        Command::Check => check(dir),
        Command::Read => with_ledger(dir, |at| Ok(View::Overview(Overview::new(&at.book)))),
        Command::Subject(command) => with_ledger(dir, |at| subject::run(at, command)),
        Command::Period(command) => with_ledger(dir, |at| period::run(at, command)),
        Command::Affair(command) => with_ledger(dir, |at| affair::run(at, command)),
        Command::Claim(command) => with_ledger(dir, |at| claim::run(at, command)),
        Command::Brief => with_ledger(dir, schema::brief),
        Command::Schema(SchemaCommand::Check) => schema::check(dir),
        Command::Schema(command) => with_ledger(dir, |at| schema::run(at, command)),
    }
}

/// Opens the ledger in `dir`, reads it, and runs `command` on it.
fn with_ledger(
    dir: &Path,
    command: impl FnOnce(&Session) -> Result<View, CliError>,
) -> Result<Outcome, CliError> {
    let ledger = FileLedger::open(dir)?;
    let book = read_book(&ledger)?;
    let view = command(&Session { ledger, book })?;
    Ok(Outcome { view, sound: true })
}

fn init(dir: &Path) -> Result<Outcome, CliError> {
    FileLedger::create(dir)?;
    Ok(Outcome {
        view: View::Made(Made::new(dir.display().to_string())),
        sound: true,
    })
}

fn check(dir: &Path) -> Result<Outcome, CliError> {
    let ledger = FileLedger::open(dir)?;
    let report = check_ledger(&ledger)?;
    let view = CheckView::new(&report);
    let sound = view.is_sound();
    Ok(Outcome {
        view: View::Check(view),
        sound,
    })
}

/// The version a change is decided on: `--expect` when given, else the
/// latest read. With neither (an id the ledger does not hold), version 1, so
/// that the use case refuses the id with its own message.
fn expected(expect: &Expect, latest: Option<Version>) -> Result<Version, CliError> {
    match expect.expect {
        Some(number) => Ok(Version::new(number)?),
        None => Ok(latest.unwrap_or(Version::FIRST)),
    }
}

/// The filter of a listing of affairs, its names resolved against `book`.
fn affair_filter(book: &Book, args: &AffairFilterArgs) -> Result<Filter, CliError> {
    Ok(Filter {
        subject: args
            .subject
            .as_deref()
            .map(|text| resolve::subject(book, text))
            .transpose()?,
        period: args
            .period
            .as_deref()
            .map(|text| resolve::period(book, text))
            .transpose()?,
        word: args
            .word
            .as_ref()
            .map(|pair| input::word(&pair.key, &pair.value))
            .transpose()?,
        ..Filter::default()
    })
}

/// The filter of a listing of claims, its names resolved against `book`.
fn filter(book: &Book, args: &FilterArgs) -> Result<Filter, CliError> {
    Ok(Filter {
        subject: args
            .subject
            .as_deref()
            .map(|text| resolve::subject(book, text))
            .transpose()?,
        period: args
            .period
            .as_deref()
            .map(|text| resolve::period(book, text))
            .transpose()?,
        classification: args
            .classification
            .as_ref()
            .map(input::classification)
            .transpose()?,
        tag: args.tag.as_deref().map(input::label).transpose()?,
        word: None,
    })
}
