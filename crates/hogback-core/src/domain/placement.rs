//! Placements: the append-only record of which affairs a period holds.
//!
//! If a period held a list of its affairs, adding to it would rewrite the
//! period, and two writers adding at once would clash. Instead, each
//! placement is a record that says one affair is in one period, and when that
//! was said.
//!
//! ```text
//!  Placement(id, period, affair, at) ──> Period    (by id)
//!                               └──────> Affair    (by id)
//! ```
//!
//! # Invariants
//!
//! - A placement is a record: it is only added, never changed or removed.
//! - An affair enters only the periods named for it; it may be in several or
//!   in none.
//! - The state of the period is not consulted.
//! - Placing the same affair in the same period twice is harmless: the
//!   derivations treat it as once.
//! - A mistaken placement is not taken back.
//! - Its period and its affair are in the ledger: [`check_placement_refs`]
//!   checks it before a write, and [`find`](super::find) reports what a merge
//!   left missing.
//!
//! # Errors
//!
//! - [`PlacementError::UnknownPeriod`]: the period named is not in the
//!   ledger. Make it first, or correct the id.
//! - [`PlacementError::UnknownAffair`]: the affair named is not in the
//!   ledger. Write it first, or correct the id.

use std::collections::BTreeSet;

use thiserror::Error;

use super::id::{AffairId, PeriodId, PlacementId};
use super::time::Timestamp;

/// Why a placement was refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PlacementError {
    /// The period named is not in the ledger.
    #[error(
        "period {missing} is not in the ledger: make it before placing an affair in it, or \
         correct the id"
    )]
    UnknownPeriod {
        /// The period named.
        missing: PeriodId,
    },
    /// The affair named is not in the ledger.
    #[error("affair {missing} is not in the ledger: write it before placing it, or correct the id")]
    UnknownAffair {
        /// The affair named.
        missing: AffairId,
    },
}

/// Checks that the period and the affair of a placement are in the ledger,
/// given the ids the ledger holds.
///
/// # Errors
///
/// [`PlacementError::UnknownPeriod`] when the period is not held, else
/// [`PlacementError::UnknownAffair`] when the affair is not held.
pub fn check_placement_refs(
    period: PeriodId,
    affair: AffairId,
    known_periods: &BTreeSet<PeriodId>,
    known_affairs: &BTreeSet<AffairId>,
) -> Result<(), PlacementError> {
    if !known_periods.contains(&period) {
        return Err(PlacementError::UnknownPeriod { missing: period });
    }
    if !known_affairs.contains(&affair) {
        return Err(PlacementError::UnknownAffair { missing: affair });
    }
    Ok(())
}

/// A record saying one affair is in one period.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Placement {
    id: PlacementId,
    period: PeriodId,
    affair: AffairId,
    at: Timestamp,
}

impl Placement {
    /// Makes a placement.
    #[must_use]
    pub const fn new(
        id: PlacementId,
        period: PeriodId,
        affair: AffairId,
        at: Timestamp,
    ) -> Placement {
        Placement {
            id,
            period,
            affair,
            at,
        }
    }

    /// The identity.
    #[must_use]
    pub const fn id(&self) -> PlacementId {
        self.id
    }

    /// The period the affair is placed in.
    #[must_use]
    pub const fn period(&self) -> PeriodId {
        self.period
    }

    /// The affair placed.
    #[must_use]
    pub const fn affair(&self) -> AffairId {
        self.affair
    }

    /// When it was placed.
    #[must_use]
    pub const fn at(&self) -> Timestamp {
        self.at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carries_its_parts() {
        let at = Timestamp::from_millis(5).unwrap();
        let p = Placement::new(
            PlacementId::from_u128(1),
            PeriodId::from_u128(2),
            AffairId::from_u128(3),
            at,
        );
        assert_eq!(p.id(), PlacementId::from_u128(1));
        assert_eq!(p.period(), PeriodId::from_u128(2));
        assert_eq!(p.affair(), AffairId::from_u128(3));
        assert_eq!(p.at(), at);
    }

    #[test]
    fn placement_refs_must_be_in_the_ledger() {
        let (period, affair) = (PeriodId::from_u128(2), AffairId::from_u128(3));
        let periods = BTreeSet::from([period]);
        let affairs = BTreeSet::from([affair]);
        assert!(check_placement_refs(period, affair, &periods, &affairs).is_ok());
        let other_period = PeriodId::from_u128(9);
        assert_eq!(
            check_placement_refs(other_period, AffairId::from_u128(8), &periods, &affairs),
            Err(PlacementError::UnknownPeriod {
                missing: other_period
            })
        );
        let other_affair = AffairId::from_u128(8);
        assert_eq!(
            check_placement_refs(period, other_affair, &periods, &affairs),
            Err(PlacementError::UnknownAffair {
                missing: other_affair
            })
        );
        let message = PlacementError::UnknownPeriod {
            missing: other_period,
        }
        .to_string();
        assert!(message.contains("is not in the ledger"), "{message}");
    }
}
