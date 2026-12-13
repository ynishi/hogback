//! Steps shared by the writing use cases: that the item a call applies to is
//! in the ledger at the version read, and appending placements so that a
//! failure names what was left out.
//!
//! None of these decides a rule of the domain: whether the ids a value names
//! are in the ledger is checked by the domain's `check_*` functions, called by
//! each use case. These only find the item the caller meant and compare
//! version numbers.

use crate::domain::{AffairId, AggregateRef, Ledger, Placement, Version, Versioned};

use super::error::UseCaseError;
use super::ports::Journal;

/// The error for an aggregate the ledger does not hold.
fn missing(aggregate: AggregateRef) -> UseCaseError {
    match aggregate {
        AggregateRef::Claim(claim) => UseCaseError::NoSuchClaim { claim },
        AggregateRef::Period(period) => UseCaseError::NoSuchPeriod { period },
        AggregateRef::Subject(subject) => UseCaseError::NoSuchSubject { subject },
    }
}

/// The latest version found, when it is the version the caller read.
pub(crate) fn at_version<'a, T: Versioned>(
    found: Option<&'a T>,
    aggregate: AggregateRef,
    expected: Version,
) -> Result<&'a T, UseCaseError> {
    let present = found.ok_or_else(|| missing(aggregate))?;
    let latest = present.version();
    if latest != expected {
        return Err(UseCaseError::Stale {
            aggregate,
            expected,
            latest,
        });
    }
    Ok(present)
}

/// Refuses an affair to place that the ledger does not hold.
pub(crate) fn check_affair_known(ledger: &Ledger, affair: AffairId) -> Result<(), UseCaseError> {
    match ledger.affair(affair) {
        Some(_) => Ok(()),
        None => Err(UseCaseError::NoSuchAffair { affair }),
    }
}

/// What the call wrote before it appends the placements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Before {
    /// Nothing: a failure of the first placement leaves nothing written.
    Nothing,
    /// The affair itself.
    TheAffair,
}

/// Appends the placements of one affair in order. When the store fails, the
/// placements before the failure stay. The error is
/// [`UseCaseError::PartlyPlaced`], naming what was placed and the periods
/// left out, when the call wrote something (`before`, or an earlier
/// placement); it is [`UseCaseError::Store`] when nothing was written.
pub(crate) fn append_placements<J: Journal>(
    journal: &J,
    affair: AffairId,
    placements: &[Placement],
    before: Before,
) -> Result<(), UseCaseError> {
    for (done, placement) in placements.iter().enumerate() {
        if let Err(cause) = journal.append_placement(placement) {
            if done == 0 && before == Before::Nothing {
                return Err(UseCaseError::Store(cause));
            }
            return Err(UseCaseError::PartlyPlaced {
                affair,
                placed: placements[..done].to_vec(),
                unplaced: placements[done..].iter().map(Placement::period).collect(),
                cause,
            });
        }
    }
    Ok(())
}
