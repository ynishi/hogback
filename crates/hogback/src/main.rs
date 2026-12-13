//! The `hogback` command: parses arguments, calls the library,
//! prints the result. It is built only with the `cli` feature (on by default).
//!
//! The argument parser's definition is the only description of the commands:
//! help, the command list and validation come from it, not from a second
//! hand-kept table. Structured input is read from a file argument, not pasted
//! into the command line.
//!
//! A long-running process of the same user (a daemon, a watcher) is a
//! subcommand of this command. A server that someone hosts for others is a
//! package of its own, `hogback-server`, with its own binary.
//!
//! The use of the command, its output and its exit codes are in the "Command
//! line" section of the library's crate doc.
//!
//! ```text
//!  argv ──clap──> cli::Cli ──run::run──> view::View ──text() / json()──> stdout
//!   │ malformed: exit 2              │ refused or failed: CliError ──> stderr, exit 1
//!   │                                │   part written: that part ──> stdout first
//!   │                                └ check, not sound: exit 3
//!   └ input files ──input──> domain values; names and id prefixes ──resolve──> ids
//! ```

mod cli;
mod error;
mod input;
mod resolve;
mod run;
mod view;

use std::io::{self, Write};
use std::process::ExitCode;

use clap::Parser;

use crate::cli::Cli;
use crate::error::CliError;
use crate::run::Outcome;
use crate::view::View;

/// The exit code of a command that was refused or failed.
const REFUSED: u8 = 1;

/// The exit code of `check` on a ledger that is not sound.
const NOT_SOUND: u8 = 3;

fn main() -> ExitCode {
    let cli = Cli::parse();
    let done = run::run(&cli).and_then(|outcome| print(&outcome, cli.json).map(|()| outcome.sound));
    match done {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(NOT_SOUND),
        Err(CliError::Partial { written, source }) => {
            // What was written goes to stdout in the usual form, so that a
            // script gets the ids; then the error says what is missing.
            let partial = Outcome {
                view: View::Written(written),
                sound: true,
            };
            if let Err(unprinted) = print(&partial, cli.json) {
                report(unprinted);
            }
            report(*source);
            ExitCode::from(REFUSED)
        }
        Err(error) => {
            report(error);
            ExitCode::from(REFUSED)
        }
    }
}

/// Writes the result to stdout, as text or as one JSON document.
fn print(outcome: &Outcome, json: bool) -> Result<(), CliError> {
    let text = if json {
        outcome.view.json()?
    } else {
        outcome.view.text()
    };
    let mut stdout = io::stdout().lock();
    stdout
        .write_all(text.as_bytes())
        .and_then(|()| stdout.flush())
        .map_err(|error| {
            if outcome.view.is_written() {
                CliError::OutputAfterWrite(error)
            } else {
                CliError::Output(error)
            }
        })
}

/// Writes the error and the causes its message does not already hold to
/// stderr.
fn report(error: CliError) {
    let error = anyhow::Error::new(error);
    let mut message = format!("error: {error}");
    for cause in error.chain().skip(1) {
        let cause = cause.to_string();
        if !message.contains(&cause) {
            message.push_str("\n  caused by: ");
            message.push_str(&cause);
        }
    }
    // Nothing is left to tell the user when stderr itself cannot be written.
    let _ = writeln!(io::stderr(), "{message}");
}
