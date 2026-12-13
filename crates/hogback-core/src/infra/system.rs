//! The clock and the ids of a running program: the system time and UUID v7.
//!
//! ```text
//!  use case ──Clock::now──> SystemClock ──> std::time::SystemTime ──> Timestamp
//!  use case ──Ids::*──────> UuidIds     ──> uuid::Uuid::now_v7    ──> AffairId, ClaimId, ...
//! ```
//!
//! # Invariants
//!
//! - [`SystemClock`] never fails and never panics. A system time before the
//!   Unix epoch reads as the epoch, and one after the year 9999 reads as
//!   [`Timestamp::MAX_MILLIS`]; neither happens on a clock that is set right.
//! - [`UuidIds`] hands out UUID v7 values: they start with the time they were
//!   made and end in random bits, so ids made independently in two copies of a
//!   ledger do not collide, and ids sort by the time they were made.
//!
//! Nothing here can be refused, so this module has no error.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::app::ports::{Clock, Ids};
use crate::domain::{AffairId, ClaimId, PeriodId, PlacementId, SubjectId, Timestamp};

/// The system clock, read in UTC to the millisecond.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Timestamp {
        let latest = u128::from(Timestamp::MAX_MILLIS.unsigned_abs());
        let millis = match SystemTime::now().duration_since(UNIX_EPOCH) {
            // At most `MAX_MILLIS` after `min`, so the cast keeps the value.
            Ok(since) => since.as_millis().min(latest) as i64,
            Err(_before_epoch) => 0,
        };
        clamped(millis)
    }
}

/// The timestamp of `millis`, brought into the range a [`Timestamp`] takes.
fn clamped(millis: i64) -> Timestamp {
    match Timestamp::from_millis(millis.clamp(0, Timestamp::MAX_MILLIS)) {
        Ok(ts) => ts,
        // The value was clamped into exactly the range `from_millis` accepts.
        Err(refused) => unreachable!("a clamped time was refused: {refused}"),
    }
}

/// New ids as UUID v7 values.
#[derive(Debug, Clone, Copy, Default)]
pub struct UuidIds;

fn next_value() -> u128 {
    uuid::Uuid::now_v7().as_u128()
}

impl Ids for UuidIds {
    fn affair(&self) -> AffairId {
        AffairId::from_u128(next_value())
    }

    fn claim(&self) -> ClaimId {
        ClaimId::from_u128(next_value())
    }

    fn period(&self) -> PeriodId {
        PeriodId::from_u128(next_value())
    }

    fn subject(&self) -> SubjectId {
        SubjectId::from_u128(next_value())
    }

    fn placement(&self) -> PlacementId {
        PlacementId::from_u128(next_value())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_reads_a_time_after_the_epoch() {
        assert!(SystemClock.now().as_millis() > 0);
    }

    #[test]
    fn out_of_range_times_are_clamped() {
        assert_eq!(clamped(-5).as_millis(), 0);
        assert_eq!(clamped(i64::MAX).as_millis(), Timestamp::MAX_MILLIS);
        assert_eq!(clamped(42).as_millis(), 42);
    }

    #[test]
    fn uuid_ids_are_version_7_and_distinct() {
        let ids = UuidIds;
        let first = ids.affair().as_u128();
        let second = ids.claim().as_u128();
        assert_ne!(first, second);
        assert_eq!((first >> 76) & 0xf, 7);
        assert_eq!((second >> 76) & 0xf, 7);
    }
}
