//! The in-memory adapter: a ledger, a clock and ids held in memory, for tests
//! of the layers above and for library users who want no files.
//!
//! [`MemoryLedger`] implements every port of a store
//! ([`Store`](crate::app::ports::Store)) and keeps every record and every
//! version it is given, so a test reads back exactly what a use case wrote.
//! [`FixedClock`] and [`SequenceIds`] make the time of writing and new ids
//! predictable.
//!
//! ```text
//!  write path:  Journal::append_*  ──> refused? (Unavailable, AlreadyThere) ──> push record
//!               Shelf::add_version ──> refused? (Unavailable, VersionClash) ──> push version
//!                                       every successful write counts once (write_count)
//!
//!  read path:   ReadBook::read ──> Ledger::assemble(every record, every version)
//!                                  unreadable is always empty
//! ```
//!
//! # Invariants
//!
//! - The refusals are those of the file store
//!   ([`FileLedger`](super::FileLedger)), checked by the same contract tests:
//!   a record id that is taken is refused with
//!   [`StoreError::AlreadyThere`]; a version that is not the one after the
//!   latest is refused with [`StoreError::VersionClash`], whose `latest` is 0
//!   when the aggregate is not there. A refused write changes nothing.
//! - After [`MemoryLedger::fail_after`]`(n)`, `n` more writes succeed and
//!   every later write returns [`StoreError::Unavailable`] and changes
//!   nothing: that is how a test makes the store fail in the middle of a use
//!   case. Reading never fails.
//! - [`SequenceIds`] counts 1, 2, 3, … across all kinds of id, so the ids of
//!   one test are distinct and in the order they were asked for.
//! - The types here use interior mutability and are not shared across
//!   threads.
//!
//! # Errors
//!
//! - [`StoreError::AlreadyThere`], [`StoreError::VersionClash`]: as in the
//!   [ports](crate::app::ports#errors): the caller acted on a stale view.
//! - [`StoreError::Unavailable`]: only after [`MemoryLedger::fail_after`];
//!   the test asked for it.
//! - [`FixedClock::at_millis`] and [`FixedClock::advance`] panic on a time a
//!   [`Timestamp`] refuses: they are test helpers, and a wrong time in a test
//!   is a mistake in the test.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use crate::app::ports::{
    Clock, Ids, Journal, ReadBook, Reading, RecordKind, SchemaBook, Shelf, Shelved, StoreError,
};
use crate::domain::{
    Affair, AffairId, Claim, ClaimId, Ledger, Period, PeriodId, Placement, PlacementId, Schema,
    Subject, SubjectId, Timestamp, Version,
};

/// Everything a [`MemoryLedger`] holds.
#[derive(Debug, Default)]
struct State {
    affairs: Vec<Affair>,
    placements: Vec<Placement>,
    claims: BTreeMap<ClaimId, Vec<Claim>>,
    periods: BTreeMap<PeriodId, Vec<Period>>,
    subjects: BTreeMap<SubjectId, Vec<Subject>>,
    writes: usize,
    limit: Option<usize>,
}

impl State {
    /// Refuses every write once the limit set by `fail_after` is reached.
    fn check_available(&self) -> Result<(), StoreError> {
        match self.limit {
            Some(limit) if self.writes >= limit => Err(StoreError::Unavailable {
                detail: format!(
                    "the in-memory ledger was told to fail after write {limit}, and it has made \
                     {writes}",
                    writes = self.writes
                ),
            }),
            _ => Ok(()),
        }
    }
}

/// The highest version among `versions`; `None` when there are none.
fn latest_of<T: Shelved>(versions: &[T]) -> Option<Version> {
    versions.iter().map(|version| version.version()).max()
}

/// A ledger held in memory. Implements [`Journal`], [`Shelf`] for
/// [`Claim`], [`Period`] and [`Subject`], and [`ReadBook`].
#[derive(Debug, Default)]
pub struct MemoryLedger {
    state: RefCell<State>,
    schema: RefCell<Option<Schema>>,
}

impl MemoryLedger {
    /// An empty ledger that never fails.
    #[must_use]
    pub fn new() -> MemoryLedger {
        MemoryLedger::default()
    }

    /// Gives the ledger a schema, or takes it away with `None`.
    pub fn set_schema(&self, schema: Option<Schema>) {
        *self.schema.borrow_mut() = schema;
    }

    /// After `writes` more successful writes, every write returns
    /// [`StoreError::Unavailable`]. `fail_after(0)` makes the next write fail.
    pub fn fail_after(&self, writes: usize) {
        let mut state = self.state.borrow_mut();
        state.limit = Some(state.writes.saturating_add(writes));
    }

    /// How many writes have succeeded so far.
    #[must_use]
    pub fn write_count(&self) -> usize {
        self.state.borrow().writes
    }

    fn append<R>(
        &self,
        record: R,
        kind: RecordKind,
        id: String,
        records: fn(&mut State) -> &mut Vec<R>,
        same_id: impl Fn(&R) -> bool,
    ) -> Result<(), StoreError> {
        let mut state = self.state.borrow_mut();
        state.check_available()?;
        let list = records(&mut state);
        if list.iter().any(same_id) {
            return Err(StoreError::AlreadyThere { kind, id });
        }
        list.push(record);
        state.writes += 1;
        Ok(())
    }

    fn add<T: Shelved>(
        &self,
        next: &T,
        shelf: fn(&mut State) -> &mut BTreeMap<T::Id, Vec<T>>,
    ) -> Result<(), StoreError> {
        let mut state = self.state.borrow_mut();
        state.check_available()?;
        let id = next.shelf_id();
        let versions = shelf(&mut state);
        let latest = versions
            .get(&id)
            .and_then(|found| latest_of(found.as_slice()));
        let offered = next.version();
        let follows = match latest {
            Some(latest) => latest.next() == Ok(offered),
            None => offered == Version::FIRST,
        };
        if !follows {
            return Err(StoreError::VersionClash {
                kind: T::KIND,
                id: id.to_string(),
                offered,
                latest,
            });
        }
        versions.entry(id).or_default().push(next.clone());
        state.writes += 1;
        Ok(())
    }

    fn latest<T: Shelved>(
        &self,
        id: T::Id,
        shelf: fn(&State) -> &BTreeMap<T::Id, Vec<T>>,
    ) -> Option<Version> {
        let state = self.state.borrow();
        shelf(&state)
            .get(&id)
            .and_then(|found| latest_of(found.as_slice()))
    }
}

impl Journal for MemoryLedger {
    fn append_affair(&self, affair: &Affair) -> Result<(), StoreError> {
        let id = affair.id();
        self.append(
            affair.clone(),
            RecordKind::Affair,
            id.to_string(),
            |state| &mut state.affairs,
            |stored| stored.id() == id,
        )
    }

    fn append_placement(&self, placement: &Placement) -> Result<(), StoreError> {
        let id = placement.id();
        self.append(
            *placement,
            RecordKind::Placement,
            id.to_string(),
            |state| &mut state.placements,
            |stored| stored.id() == id,
        )
    }
}

impl Shelf<Claim> for MemoryLedger {
    fn add_version(&self, next: &Claim) -> Result<(), StoreError> {
        self.add(next, |state| &mut state.claims)
    }

    fn latest_version(&self, id: ClaimId) -> Result<Option<Version>, StoreError> {
        Ok(self.latest(id, |state| &state.claims))
    }
}

impl Shelf<Period> for MemoryLedger {
    fn add_version(&self, next: &Period) -> Result<(), StoreError> {
        self.add(next, |state| &mut state.periods)
    }

    fn latest_version(&self, id: PeriodId) -> Result<Option<Version>, StoreError> {
        Ok(self.latest(id, |state| &state.periods))
    }
}

impl Shelf<Subject> for MemoryLedger {
    fn add_version(&self, next: &Subject) -> Result<(), StoreError> {
        self.add(next, |state| &mut state.subjects)
    }

    fn latest_version(&self, id: SubjectId) -> Result<Option<Version>, StoreError> {
        Ok(self.latest(id, |state| &state.subjects))
    }
}

/// Every version on a shelf, in id order, each id's versions in the order
/// they were added.
fn every_version<K, T: Clone>(shelf: &BTreeMap<K, Vec<T>>) -> Vec<T> {
    shelf.values().flatten().cloned().collect()
}

impl ReadBook for MemoryLedger {
    fn read(&self) -> Result<Reading, StoreError> {
        let state = self.state.borrow();
        let ledger = Ledger::assemble(
            state.affairs.clone(),
            state.placements.clone(),
            every_version(&state.claims),
            every_version(&state.periods),
            every_version(&state.subjects),
        );
        Ok(Reading {
            ledger,
            unreadable: Vec::new(),
        })
    }
}

impl SchemaBook for MemoryLedger {
    fn schema(&self) -> Result<Option<Schema>, StoreError> {
        Ok(self.schema.borrow().clone())
    }
}

/// A clock that reads what it is set to. A test helper.
#[derive(Debug, Clone)]
pub struct FixedClock {
    now: Cell<Timestamp>,
}

/// The timestamp of `millis`; panics when there is none (a test helper).
fn test_time(millis: Option<i64>) -> Timestamp {
    match millis.map(Timestamp::from_millis) {
        Some(Ok(ts)) => ts,
        Some(Err(refused)) => panic!("FixedClock: {refused}"),
        None => panic!("FixedClock: the time overflows an i64 of milliseconds"),
    }
}

impl FixedClock {
    /// A clock that reads `ms` milliseconds after the Unix epoch.
    ///
    /// # Panics
    ///
    /// When [`Timestamp::from_millis`] refuses `ms`. This is a test helper.
    #[must_use]
    pub fn at_millis(ms: i64) -> FixedClock {
        FixedClock {
            now: Cell::new(test_time(Some(ms))),
        }
    }

    /// Moves the clock by `ms` milliseconds (backwards when negative).
    ///
    /// # Panics
    ///
    /// When the time it would read is one [`Timestamp::from_millis`] refuses.
    /// This is a test helper.
    pub fn advance(&self, ms: i64) {
        let moved = self.now.get().as_millis().checked_add(ms);
        self.now.set(test_time(moved));
    }
}

impl Clock for FixedClock {
    fn now(&self) -> Timestamp {
        self.now.get()
    }
}

/// Ids whose 128-bit values count 1, 2, 3, … across all kinds. A test helper.
#[derive(Debug, Default)]
pub struct SequenceIds {
    last: Cell<u128>,
}

impl SequenceIds {
    /// A sequence whose first id has the value 1.
    #[must_use]
    pub fn new() -> SequenceIds {
        SequenceIds::default()
    }

    fn next_value(&self) -> u128 {
        let next = self.last.get().wrapping_add(1);
        self.last.set(next);
        next
    }
}

impl Ids for SequenceIds {
    fn affair(&self) -> AffairId {
        AffairId::from_u128(self.next_value())
    }

    fn claim(&self) -> ClaimId {
        ClaimId::from_u128(self.next_value())
    }

    fn period(&self) -> PeriodId {
        PeriodId::from_u128(self.next_value())
    }

    fn subject(&self) -> SubjectId {
        SubjectId::from_u128(self.next_value())
    }

    fn placement(&self) -> PlacementId {
        PlacementId::from_u128(self.next_value())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_clock_reads_and_advances() {
        let clock = FixedClock::at_millis(1_000);
        assert_eq!(clock.now().as_millis(), 1_000);
        clock.advance(500);
        assert_eq!(clock.now().as_millis(), 1_500);
    }

    #[test]
    #[should_panic(expected = "FixedClock")]
    fn fixed_clock_panics_on_a_refused_time() {
        let _clock = FixedClock::at_millis(-1);
    }

    #[test]
    fn sequence_ids_count_across_kinds() {
        let ids = SequenceIds::new();
        assert_eq!(ids.affair().as_u128(), 1);
        assert_eq!(ids.claim().as_u128(), 2);
        assert_eq!(ids.period().as_u128(), 3);
        assert_eq!(ids.subject().as_u128(), 4);
        assert_eq!(ids.placement().as_u128(), 5);
    }

    #[test]
    fn fail_after_counts_successful_writes() {
        let ledger = MemoryLedger::new();
        let at = Timestamp::from_millis(0).unwrap();
        let placement = |n| {
            Placement::new(
                PlacementId::from_u128(n),
                PeriodId::from_u128(1),
                AffairId::from_u128(1),
                at,
            )
        };
        ledger.fail_after(1);
        ledger.append_placement(&placement(1)).unwrap();
        assert_eq!(ledger.write_count(), 1);
        assert!(matches!(
            ledger.append_placement(&placement(2)),
            Err(StoreError::Unavailable { .. })
        ));
        assert_eq!(ledger.write_count(), 1);
        assert_eq!(ledger.read().unwrap().ledger.placements().len(), 1);
    }
}
