//! `hogback affair ...`: write, place, list and show affairs.

use std::path::Path;

use hogback_core::app::{Placing, place_affair, write_affair_in_schema as write_affair};
use hogback_core::infra::{SystemClock, UuidIds};

use crate::cli::{AffairCommand, FilterArgs};
use crate::error::CliError;
use crate::input::{self, AffairForm};
use crate::resolve;
use crate::view::{AffairList, AffairRow, AffairShow, View, Written, WrittenItem};

use super::{Session, filter};

/// Which affairs a listing shows.
#[derive(Debug, Clone, Copy)]
enum Listing {
    /// Every affair that passes the filter.
    All,
    /// Only those no claim has ever stood on.
    Loose,
}

/// Runs one affair command.
pub(super) fn run(at: &Session, command: &AffairCommand) -> Result<View, CliError> {
    match command {
        AffairCommand::Write { file, periods } => write(at, file, periods),
        AffairCommand::Place { affair, periods } => place(at, affair, periods),
        AffairCommand::List { filter } => list(at, filter, Listing::All),
        AffairCommand::Show { affair } => show(at, affair),
        AffairCommand::Loose { filter } => list(at, filter, Listing::Loose),
    }
}

fn write(at: &Session, file: &Path, periods: &[String]) -> Result<View, CliError> {
    let form: AffairForm = input::read_form(file, "an affair")?;
    let new = form.into_new(&at.book, periods)?;
    let done = write_affair(&at.ledger, &SystemClock, &UuidIds, new)?;
    let mut written = vec![WrittenItem::affair(&done.affair)];
    written.extend(done.placements.iter().map(WrittenItem::placement));
    Ok(View::Written(Written::new(written)))
}

fn place(at: &Session, affair: &str, periods: &[String]) -> Result<View, CliError> {
    let placing = Placing {
        affair: resolve::affair(&at.book, affair)?,
        periods: resolve::all(&at.book, periods, resolve::period)?,
    };
    let placements = place_affair(&at.ledger, &SystemClock, &UuidIds, placing)?;
    let written = placements.iter().map(WrittenItem::placement).collect();
    Ok(View::Written(Written::new(written)))
}

fn list(at: &Session, args: &FilterArgs, listing: Listing) -> Result<View, CliError> {
    let filter = filter(&at.book, args)?;
    let affairs = match listing {
        Listing::All => at.book.affairs(&filter),
        Listing::Loose => at.book.never_stood_on(&filter),
    };
    let ledger = at.book.ledger();
    let rows = affairs
        .into_iter()
        .map(|affair| AffairRow::new(ledger, affair))
        .collect();
    Ok(View::Affairs(AffairList::new(rows)))
}

fn show(at: &Session, text: &str) -> Result<View, CliError> {
    let id = resolve::affair(&at.book, text)?;
    let view = at.book.affair(id).ok_or_else(|| CliError::NotFound {
        kind: "affair",
        id: id.to_string(),
    })?;
    Ok(View::Affair(Box::new(AffairShow::new(
        at.book.ledger(),
        &view,
    ))))
}
