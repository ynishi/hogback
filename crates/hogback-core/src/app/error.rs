//! The one error of the use cases: why a call was refused, or what was left
//! when the store failed part of the way.
//!
//! Every use case of [`crate::app`] returns [`UseCaseError`]; the reading ones
//! ([`read_book`](crate::app::read_book), [`check_ledger`](crate::app::check_ledger))
//! can only fail in the store and return [`StoreError`], which converts into
//! it.
//!
//! ```text
//!  domain refuses ──AffairError / ClaimError / PeriodError / PlacementError
//!                   / SubjectError─────────────────────────────────────────┐
//!  this layer refuses ──NoSuch* (the item the call applies to) / Stale─────┤  nothing
//!  store refuses or fails ──StoreError─────────────────────────────────────┤  written
//!                                                                          ├─> UseCaseError
//!  store fails after this call wrote something ──PartlyPlaced──────────────┤  a first part
//!                                               / PartlyReplaced───────────┘  written
//! ```
//!
//! # Invariants
//!
//! - Every variant except [`UseCaseError::PartlyPlaced`] and
//!   [`UseCaseError::PartlyReplaced`] means nothing was written by the call.
//! - Those two mean that the call wrote something and then the store failed:
//!   what was written refers to nothing missing, the variant names what was
//!   written and what was not, and what to do to finish. When the store fails
//!   before the call wrote anything, the error is [`UseCaseError::Store`].
//!
//! # Errors
//!
//! - [`UseCaseError::Store`]: the store refused or failed, and nothing was
//!   written by the call; see [`StoreError`]. A [`StoreError::VersionClash`]
//!   here means another writer added a version between this call's read and
//!   its write: read again and decide again.
//! - [`UseCaseError::Affair`], [`UseCaseError::Claim`],
//!   [`UseCaseError::Period`], [`UseCaseError::Placement`],
//!   [`UseCaseError::Subject`]: a rule of the domain refused the value, among
//!   them that every id a value names is in the ledger; the wrapped error says
//!   which and how to fix it.
//! - [`UseCaseError::NoSuchAffair`], [`UseCaseError::NoSuchClaim`],
//!   [`UseCaseError::NoSuchPeriod`], [`UseCaseError::NoSuchSubject`]: the item
//!   the call applies to (the affair placed, the claim, period or subject
//!   changed) is not in the ledger. Write it first, or correct the id.
//! - [`UseCaseError::Stale`]: the caller read an older version than the
//!   latest. Read again and decide again.
//! - [`UseCaseError::PartlyPlaced`]: the call wrote the affair, or some of
//!   its placements, and then the store failed; the affair is in the ledger
//!   but not in the periods the error lists. Place it in those periods with
//!   [`place_affair`](crate::app::place_affair).
//! - [`UseCaseError::PartlyReplaced`]: the call wrote the new claim and then
//!   the store failed; the old claim is still current. Retire the old one into
//!   the new one with [`change_claim`](crate::app::change_claim).

use std::collections::BTreeSet;
use std::fmt::Display;

use thiserror::Error;

use crate::domain::{
    AffairError, AffairId, AggregateRef, ClaimError, ClaimId, PeriodError, PeriodId, Placement,
    PlacementError, SubjectError, SubjectId, Version,
};

use super::ports::StoreError;

/// The items of `set`, separated by commas.
fn listed<T: Display>(set: &BTreeSet<T>) -> String {
    set.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Why a use case refused a call, or what it left when the store failed
/// between two writes.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum UseCaseError {
    /// The store refused or failed. Nothing was written by this call.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// The domain refused the affair.
    #[error(transparent)]
    Affair(#[from] AffairError),
    /// The domain refused the claim or the change to it.
    #[error(transparent)]
    Claim(#[from] ClaimError),
    /// The domain refused the period or the change to it.
    #[error(transparent)]
    Period(#[from] PeriodError),
    /// The domain refused the subject or the change to it.
    #[error(transparent)]
    Subject(#[from] SubjectError),
    /// The domain refused a placement.
    #[error(transparent)]
    Placement(#[from] PlacementError),
    /// The ledger holds no affair with this id.
    #[error("affair {affair} is not in the ledger: write it first, or correct the id")]
    NoSuchAffair {
        /// The affair named.
        affair: AffairId,
    },
    /// The ledger holds no claim with this id.
    #[error("claim {claim} is not in the ledger: write it first, or correct the id")]
    NoSuchClaim {
        /// The claim named.
        claim: ClaimId,
    },
    /// The ledger holds no period with this id.
    #[error("period {period} is not in the ledger: make it first, or correct the id")]
    NoSuchPeriod {
        /// The period named.
        period: PeriodId,
    },
    /// The ledger holds no subject with this id.
    #[error("subject {subject} is not in the ledger: add it first, or correct the id")]
    NoSuchSubject {
        /// The subject named.
        subject: SubjectId,
    },
    /// The version the caller read is not the latest.
    #[error(
        "{aggregate} is at version {latest}, not at version {expected} as read: \
         read it again and repeat the change"
    )]
    Stale {
        /// The aggregate.
        aggregate: AggregateRef,
        /// The version the caller read.
        expected: Version,
        /// The latest version in the ledger.
        latest: Version,
    },
    /// The call wrote something (the affair, or some of its placements), and
    /// then the store failed: the affair is in the ledger, in the periods of
    /// `placed` and of any placement made before the call, and not in the
    /// periods of `unplaced`.
    #[error(
        "affair {affair} is in the ledger but was not placed in periods {} ({cause}): place \
         it in those periods",
        listed(.unplaced)
    )]
    PartlyPlaced {
        /// The affair.
        affair: AffairId,
        /// The placements the call wrote, in the order written.
        placed: Vec<Placement>,
        /// The periods it was not placed in.
        unplaced: BTreeSet<PeriodId>,
        /// Why the store failed.
        #[source]
        cause: StoreError,
    },
    /// The call wrote the new claim (version 1), and then the store failed
    /// before the old claim was retired into it: both are current.
    #[error(
        "claim {new} is in the ledger but claim {old} was not retired into it ({cause}): \
         retire {old} into {new} to finish"
    )]
    PartlyReplaced {
        /// The claim that was to be retired; still current.
        old: ClaimId,
        /// The claim written to replace it.
        new: ClaimId,
        /// Why the store failed.
        #[source]
        cause: StoreError,
    },
}
