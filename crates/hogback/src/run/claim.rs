//! `hogback claim ...`: write, reword, tag, retire, reinstate, replace, list
//! and show claims.

use std::path::Path;

use hogback_core::app::{
    ChangeClaim, ClaimChange, Replace, change_claim_in_schema as change_claim,
    replace_claim_in_schema as replace_claim, write_claim_in_schema as write_claim,
};
use hogback_core::domain::{Claim, ClaimId, Version};
use hogback_core::infra::{SystemClock, UuidIds};

use crate::cli::{ClaimCommand, Expect, FilterArgs, StateFilter};
use crate::error::CliError;
use crate::input::{self, ClaimForm};
use crate::resolve;
use crate::view::{ClaimList, ClaimRow, ClaimShow, View, Written, WrittenItem};

use super::{Session, expected, filter};

/// Runs one claim command.
pub(super) fn run(at: &Session, command: &ClaimCommand) -> Result<View, CliError> {
    match command {
        ClaimCommand::Write { file } => write(at, file),
        ClaimCommand::Reword {
            claim,
            file,
            expect,
        } => reword(at, claim, file, expect),
        ClaimCommand::Tag {
            claim,
            tags,
            expect,
        } => change(at, claim, expect, ClaimChange::Retag(input::labels(tags)?)),
        ClaimCommand::Retire {
            claim,
            reason,
            into,
            expect,
        } => {
            let into = into
                .as_deref()
                .map(|text| resolve::claim(&at.book, text))
                .transpose()?;
            let reason = input::reason(reason)?;
            change(at, claim, expect, ClaimChange::Retire { reason, into })
        }
        ClaimCommand::Reinstate { claim, expect } => {
            change(at, claim, expect, ClaimChange::Reinstate)
        }
        ClaimCommand::Replace {
            claim,
            reason,
            file,
            expect,
        } => replace(at, claim, reason, file, expect),
        ClaimCommand::List { state, filter } => list(at, *state, filter),
        ClaimCommand::Show { claim } => show(at, claim),
    }
}

/// The latest version of `claim` read, if the ledger holds it.
fn latest(at: &Session, claim: ClaimId) -> Option<Version> {
    at.book.ledger().latest_claim(claim).map(Claim::version)
}

fn one(claim: &Claim) -> View {
    View::Written(Written::new(vec![WrittenItem::claim(claim)]))
}

fn write(at: &Session, file: &Path) -> Result<View, CliError> {
    let form: ClaimForm = input::read_form(file, "a claim")?;
    let claim = write_claim(
        &at.ledger,
        &SystemClock,
        &UuidIds,
        form.new_claim(&at.book)?,
    )?;
    Ok(one(&claim))
}

fn reword(at: &Session, claim: &str, file: &Path, expect: &Expect) -> Result<View, CliError> {
    let form: ClaimForm = input::read_form(file, "a claim")?;
    if form.has_tags() {
        return Err(CliError::TagsInReword {
            path: file.to_path_buf(),
        });
    }
    let held = form.held(&at.book)?;
    change(at, claim, expect, ClaimChange::Reword(held))
}

fn change(
    at: &Session,
    claim: &str,
    expect: &Expect,
    change: ClaimChange,
) -> Result<View, CliError> {
    let claim = resolve::claim(&at.book, claim)?;
    let request = ChangeClaim {
        claim,
        expected: expected(expect, latest(at, claim))?,
        change,
    };
    let next = change_claim(&at.ledger, &SystemClock, request)?;
    Ok(one(&next))
}

fn replace(
    at: &Session,
    claim: &str,
    reason: &str,
    file: &Path,
    expect: &Expect,
) -> Result<View, CliError> {
    let old = resolve::claim(&at.book, claim)?;
    let form: ClaimForm = input::read_form(file, "a claim")?;
    let replacing = Replace {
        old,
        expected: expected(expect, latest(at, old))?,
        reason: input::reason(reason)?,
        new: form.new_claim(&at.book)?,
    };
    let done = replace_claim(&at.ledger, &SystemClock, &UuidIds, replacing)?;
    let written = vec![WrittenItem::claim(&done.new), WrittenItem::claim(&done.old)];
    Ok(View::Written(Written::new(written)))
}

fn list(at: &Session, state: StateFilter, args: &FilterArgs) -> Result<View, CliError> {
    let filter = filter(&at.book, args)?;
    let claims = match state {
        StateFilter::Current => at.book.claims_now(&filter),
        StateFilter::Retired => at.book.retired_claims(&filter),
        StateFilter::All => at.book.claims(&filter),
    };
    let ledger = at.book.ledger();
    let rows = claims
        .into_iter()
        .map(|claim| ClaimRow::new(ledger, claim))
        .collect();
    Ok(View::Claims(ClaimList::new(rows)))
}

fn show(at: &Session, text: &str) -> Result<View, CliError> {
    let id = resolve::claim(&at.book, text)?;
    let view = at.book.claim(id).ok_or_else(|| CliError::NotFound {
        kind: "claim",
        id: id.to_string(),
    })?;
    Ok(View::Claim(Box::new(ClaimShow::new(
        at.book.ledger(),
        &view,
    ))))
}
