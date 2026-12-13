//! Periods: stretches the writer marks off and names.
//!
//! A period has a name, a state, the subjects attached to it, words, and
//! optionally a wider period it lies within. A change to a period is a new
//! version; the earlier versions remain. Which affairs a period holds is not
//! part of it: that is the append-only record [`Placement`](super::Placement).
//!
//! ```text
//!  states:   Unopened ──opened──> Open ──closed──> Closed
//!                                  ▲                 │
//!                                  └─────opened──────┘   a closed period can be opened again
//!
//!  nesting:  Period ──within──> wider Period ──within──> ...   never back to itself
//! ```
//!
//! # Invariants
//!
//! - No rule of a period compares times: the clock decides neither its state
//!   nor what it holds. Any number of periods may be open at once.
//! - The subjects and words of a period are its own, not inherited from the
//!   wider period.
//! - A period never lies within itself. Over the set of periods, lying within
//!   never forms a cycle; [`check_within_acyclic`] checks it before a write,
//!   and [`find`](super::find) reports a cycle a merge made.
//! - A period name is unique within a ledger, compared by
//!   [`NameKey`](super::NameKey); [`check_period_name_free`] checks it before
//!   a write.
//! - The subjects attached to a period and the wider period it lies within
//!   are in the ledger; [`check_period_refs`] checks it before a write, and
//!   [`find`](super::find) reports what a merge left missing.
//! - A change that changes nothing is refused.
//!
//! # Errors
//!
//! - [`PeriodError::WithinItself`]: the period is placed within itself. Name
//!   another period, or none.
//! - [`PeriodError::WithinCycle`]: lying within the named period would lead
//!   back to this one. Choose a period outside its own nesting.
//! - [`PeriodError::NothingChanged`]: the new version would equal the present
//!   one. Do not write it.
//! - [`PeriodError::AlreadyOpen`]: opening an open period.
//! - [`PeriodError::NotOpen`]: closing a period that is not open. Open it
//!   first.
//! - [`PeriodError::NameTaken`]: another period has the name. Choose another
//!   name.
//! - [`PeriodError::UnknownState`]: the name of a state is not `unopened`,
//!   `open` or `closed`.
//! - [`PeriodError::UnknownSubject`], [`PeriodError::UnknownPeriod`]: from
//!   [`check_period_refs`], a subject to attach or a wider period that is not
//!   in the ledger. Add or make it first, or correct the id.
//! - [`PeriodError::Version`]: the period has no next version number.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use thiserror::Error;

use super::id::{PeriodId, SubjectId};
use super::tagging::Word;
use super::text::Name;
use super::version::{Version, VersionError};

/// Why a period or a change to it was refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PeriodError {
    /// The period is placed within itself.
    #[error("period {period} cannot lie within itself: name another period, or none")]
    WithinItself {
        /// The period.
        period: PeriodId,
    },
    /// Lying within the named period would form a cycle.
    #[error(
        "period {period} cannot lie within period {within}: that period already lies within \
         {period}, directly or through others; choose a period outside its nesting"
    )]
    WithinCycle {
        /// The period being placed.
        period: PeriodId,
        /// The wider period named.
        within: PeriodId,
    },
    /// The new version would equal the present one.
    #[error("the change to period {period} changes nothing: there is nothing to write")]
    NothingChanged {
        /// The period.
        period: PeriodId,
    },
    /// Opening an open period.
    #[error("period {period} is already open")]
    AlreadyOpen {
        /// The period.
        period: PeriodId,
    },
    /// Closing a period that is not open.
    #[error("period {period} is {state}, not open: open it before closing it")]
    NotOpen {
        /// The period.
        period: PeriodId,
        /// Its state.
        state: PeriodState,
    },
    /// Another period has the name.
    #[error(
        "`{name}` already names period {owner} (names are compared without case): \
         choose another name"
    )]
    NameTaken {
        /// The name given.
        name: Name,
        /// The period that has it.
        owner: PeriodId,
    },
    /// The name of a state is unknown.
    #[error("`{text}` is not a state of a period: use `unopened`, `open` or `closed`")]
    UnknownState {
        /// The text given.
        text: String,
    },
    /// A subject to attach is not in the ledger.
    #[error(
        "subject {missing} is not in the ledger: add it before attaching it to a period, \
         or correct the id"
    )]
    UnknownSubject {
        /// The subject named.
        missing: SubjectId,
    },
    /// The wider period named is not in the ledger.
    #[error(
        "period {missing} is not in the ledger: make it before placing a period within it, \
         or correct the id"
    )]
    UnknownPeriod {
        /// The wider period named.
        missing: PeriodId,
    },
    /// The period has no next version number.
    #[error(transparent)]
    Version(#[from] VersionError),
}

/// The state of a period.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PeriodState {
    /// Made, not yet opened.
    Unopened,
    /// Open.
    Open,
    /// Closed; it can be opened again.
    Closed,
}

impl PeriodState {
    /// Every state, in order.
    pub const ALL: [PeriodState; 3] = [Self::Unopened, Self::Open, Self::Closed];

    /// The lowercase name of the state.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unopened => "unopened",
            Self::Open => "open",
            Self::Closed => "closed",
        }
    }

    /// Reads a state from its lowercase name.
    ///
    /// # Errors
    ///
    /// [`PeriodError::UnknownState`] for any other text.
    pub fn parse(text: &str) -> Result<PeriodState, PeriodError> {
        Self::ALL
            .into_iter()
            .find(|state| state.as_str() == text)
            .ok_or_else(|| PeriodError::UnknownState {
                text: text.to_owned(),
            })
    }
}

impl fmt::Display for PeriodState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One version of a period.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Period {
    id: PeriodId,
    version: Version,
    name: Name,
    state: PeriodState,
    subjects: BTreeSet<SubjectId>,
    words: BTreeSet<Word>,
    within: Option<PeriodId>,
}

impl Period {
    /// The first version of a new period, unopened.
    ///
    /// # Errors
    ///
    /// [`PeriodError::WithinItself`] when `within` is `id`.
    pub fn new(
        id: PeriodId,
        name: Name,
        subjects: BTreeSet<SubjectId>,
        words: BTreeSet<Word>,
        within: Option<PeriodId>,
    ) -> Result<Period, PeriodError> {
        Self::restore(
            id,
            Version::FIRST,
            name,
            PeriodState::Unopened,
            subjects,
            words,
            within,
        )
    }

    /// Rebuilds one stored version.
    ///
    /// # Errors
    ///
    /// [`PeriodError::WithinItself`] when `within` is `id`.
    pub fn restore(
        id: PeriodId,
        version: Version,
        name: Name,
        state: PeriodState,
        subjects: BTreeSet<SubjectId>,
        words: BTreeSet<Word>,
        within: Option<PeriodId>,
    ) -> Result<Period, PeriodError> {
        check_not_within_itself(id, within)?;
        Ok(Period {
            id,
            version,
            name,
            state,
            subjects,
            words,
            within,
        })
    }

    /// The next version, open. A closed period can be opened again.
    ///
    /// # Errors
    ///
    /// [`PeriodError::AlreadyOpen`], or [`PeriodError::Version`].
    pub fn opened(&self) -> Result<Period, PeriodError> {
        if self.state == PeriodState::Open {
            return Err(PeriodError::AlreadyOpen { period: self.id });
        }
        self.next(|next| next.state = PeriodState::Open)
    }

    /// The next version, closed.
    ///
    /// # Errors
    ///
    /// [`PeriodError::NotOpen`] unless it is open, or [`PeriodError::Version`].
    pub fn closed(&self) -> Result<Period, PeriodError> {
        if self.state != PeriodState::Open {
            return Err(PeriodError::NotOpen {
                period: self.id,
                state: self.state,
            });
        }
        self.next(|next| next.state = PeriodState::Closed)
    }

    /// The next version, named `name`.
    ///
    /// # Errors
    ///
    /// [`PeriodError::NothingChanged`] when it is the present name, or
    /// [`PeriodError::Version`].
    pub fn renamed(&self, name: Name) -> Result<Period, PeriodError> {
        if name == self.name {
            return Err(self.nothing_changed());
        }
        self.next(|next| next.name = name)
    }

    /// The next version, with `subjects` attached in place of the present ones.
    ///
    /// # Errors
    ///
    /// [`PeriodError::NothingChanged`] when they are the same, or
    /// [`PeriodError::Version`].
    pub fn with_subjects(&self, subjects: BTreeSet<SubjectId>) -> Result<Period, PeriodError> {
        if subjects == self.subjects {
            return Err(self.nothing_changed());
        }
        self.next(|next| next.subjects = subjects)
    }

    /// The next version, with `words` in place of the present ones.
    ///
    /// # Errors
    ///
    /// [`PeriodError::NothingChanged`] when they are the same, or
    /// [`PeriodError::Version`].
    pub fn with_words(&self, words: BTreeSet<Word>) -> Result<Period, PeriodError> {
        if words == self.words {
            return Err(self.nothing_changed());
        }
        self.next(|next| next.words = words)
    }

    /// The next version, lying within `within` (or within nothing). Whether
    /// this forms a cycle over the set of periods is checked by
    /// [`check_within_acyclic`].
    ///
    /// # Errors
    ///
    /// [`PeriodError::WithinItself`], [`PeriodError::NothingChanged`], or
    /// [`PeriodError::Version`].
    pub fn placed_within(&self, within: Option<PeriodId>) -> Result<Period, PeriodError> {
        check_not_within_itself(self.id, within)?;
        if within == self.within {
            return Err(self.nothing_changed());
        }
        self.next(|next| next.within = within)
    }

    fn next(&self, change: impl FnOnce(&mut Period)) -> Result<Period, PeriodError> {
        let mut next = self.clone();
        next.version = self.version.next()?;
        change(&mut next);
        Ok(next)
    }

    const fn nothing_changed(&self) -> PeriodError {
        PeriodError::NothingChanged { period: self.id }
    }

    /// The identity, shared by all versions.
    #[must_use]
    pub const fn id(&self) -> PeriodId {
        self.id
    }

    /// The number of this version.
    #[must_use]
    pub const fn version(&self) -> Version {
        self.version
    }

    /// The name.
    #[must_use]
    pub const fn name(&self) -> &Name {
        &self.name
    }

    /// The state.
    #[must_use]
    pub const fn state(&self) -> PeriodState {
        self.state
    }

    /// The subjects attached to it.
    #[must_use]
    pub const fn subjects(&self) -> &BTreeSet<SubjectId> {
        &self.subjects
    }

    /// Its words.
    #[must_use]
    pub const fn words(&self) -> &BTreeSet<Word> {
        &self.words
    }

    /// The wider period it lies within, if any.
    #[must_use]
    pub const fn within(&self) -> Option<PeriodId> {
        self.within
    }
}

fn check_not_within_itself(id: PeriodId, within: Option<PeriodId>) -> Result<(), PeriodError> {
    if within == Some(id) {
        return Err(PeriodError::WithinItself { period: id });
    }
    Ok(())
}

/// Checks that `id` may lie within `within`: following `within` links from
/// `within` through the given latest versions must not reach `id`. It stops
/// on a period not given and on a cycle already present that does not pass
/// through `id`, so it terminates on any input.
///
/// # Errors
///
/// [`PeriodError::WithinCycle`] when the walk reaches `id` (also when
/// `within` is `id`).
pub fn check_within_acyclic<'a>(
    periods: impl IntoIterator<Item = &'a Period>,
    id: PeriodId,
    within: PeriodId,
) -> Result<(), PeriodError> {
    let links: BTreeMap<PeriodId, Option<PeriodId>> = periods
        .into_iter()
        .map(|period| (period.id(), period.within()))
        .collect();
    let mut seen = BTreeSet::new();
    let mut current = Some(within);
    while let Some(step) = current {
        if step == id {
            return Err(PeriodError::WithinCycle { period: id, within });
        }
        if !seen.insert(step) {
            break;
        }
        current = links.get(&step).copied().flatten();
    }
    Ok(())
}

/// Every period whose name equals `name` by key, among the given latest
/// versions, ordered by id, each once. More than one only on an inconsistent
/// ledger.
pub fn period_name_owners<'a>(
    periods: impl IntoIterator<Item = &'a Period>,
    name: &Name,
) -> Vec<PeriodId> {
    let key = name.key();
    let owners: BTreeSet<PeriodId> = periods
        .into_iter()
        .filter(|period| period.name().key() == key)
        .map(Period::id)
        .collect();
    owners.into_iter().collect()
}

/// The period whose name equals `name` by key, among the given latest
/// versions; the one with the lowest id when several do (an inconsistent
/// ledger, where [`period_name_owners`] lists them all).
pub fn period_name_owner<'a>(
    periods: impl IntoIterator<Item = &'a Period>,
    name: &Name,
) -> Option<PeriodId> {
    period_name_owners(periods, name).first().copied()
}

/// Checks that the subjects attached to a period and the wider period it
/// lies within are in the ledger, given the ids the ledger holds.
///
/// # Errors
///
/// [`PeriodError::UnknownSubject`] for the first subject not held, else
/// [`PeriodError::UnknownPeriod`] when `within` is not held.
pub fn check_period_refs(
    subjects: &BTreeSet<SubjectId>,
    within: Option<PeriodId>,
    known_subjects: &BTreeSet<SubjectId>,
    known_periods: &BTreeSet<PeriodId>,
) -> Result<(), PeriodError> {
    if let Some(&missing) = subjects.difference(known_subjects).next() {
        return Err(PeriodError::UnknownSubject { missing });
    }
    match within {
        Some(missing) if !known_periods.contains(&missing) => {
            Err(PeriodError::UnknownPeriod { missing })
        }
        _ => Ok(()),
    }
}

/// Checks that no period other than `except` has `name`, by key, among the
/// given latest versions.
///
/// # Errors
///
/// [`PeriodError::NameTaken`] naming the period that has it.
pub fn check_period_name_free<'a>(
    periods: impl IntoIterator<Item = &'a Period>,
    name: &Name,
    except: Option<PeriodId>,
) -> Result<(), PeriodError> {
    let others = periods
        .into_iter()
        .filter(|period| Some(period.id()) != except);
    match period_name_owner(others, name) {
        Some(owner) => Err(PeriodError::NameTaken {
            name: name.clone(),
            owner,
        }),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Label, WordText};

    fn pid(n: u128) -> PeriodId {
        PeriodId::from_u128(n)
    }

    fn name(text: &str) -> Name {
        Name::new(text).unwrap()
    }

    fn period(n: u128, text: &str, within: Option<u128>) -> Period {
        Period::new(
            pid(n),
            name(text),
            BTreeSet::new(),
            BTreeSet::new(),
            within.map(pid),
        )
        .unwrap()
    }

    #[test]
    fn state_names_round_trip() {
        for state in PeriodState::ALL {
            assert_eq!(PeriodState::parse(state.as_str()).unwrap(), state);
            assert_eq!(state.to_string(), state.as_str());
        }
        assert_eq!(
            PeriodState::parse("Open"),
            Err(PeriodError::UnknownState {
                text: "Open".to_owned()
            })
        );
    }

    #[test]
    fn new_is_unopened_version_one() {
        let p = period(1, "Design", Some(2));
        assert_eq!(p.version(), Version::FIRST);
        assert_eq!(p.state(), PeriodState::Unopened);
        assert_eq!(p.within(), Some(pid(2)));
        assert_eq!(p.name(), &name("Design"));
        assert!(p.subjects().is_empty());
        assert!(p.words().is_empty());
    }

    #[test]
    fn within_itself_is_refused() {
        assert_eq!(
            Period::new(
                pid(1),
                name("A"),
                BTreeSet::new(),
                BTreeSet::new(),
                Some(pid(1))
            ),
            Err(PeriodError::WithinItself { period: pid(1) })
        );
        assert!(
            Period::restore(
                pid(1),
                Version::FIRST,
                name("A"),
                PeriodState::Open,
                BTreeSet::new(),
                BTreeSet::new(),
                Some(pid(1))
            )
            .is_err()
        );
        let p = period(1, "A", None);
        assert_eq!(
            p.placed_within(Some(pid(1))),
            Err(PeriodError::WithinItself { period: pid(1) })
        );
    }

    #[test]
    fn open_close_and_open_again() {
        let p = period(1, "A", None);
        let open = p.opened().unwrap();
        assert_eq!(open.state(), PeriodState::Open);
        assert_eq!(open.version().get(), 2);
        assert_eq!(p.state(), PeriodState::Unopened);
        assert_eq!(
            open.opened(),
            Err(PeriodError::AlreadyOpen { period: pid(1) })
        );
        let closed = open.closed().unwrap();
        assert_eq!(closed.state(), PeriodState::Closed);
        assert_eq!(
            closed.closed(),
            Err(PeriodError::NotOpen {
                period: pid(1),
                state: PeriodState::Closed
            })
        );
        assert!(matches!(p.closed(), Err(PeriodError::NotOpen { .. })));
        let again = closed.opened().unwrap();
        assert_eq!(again.state(), PeriodState::Open);
        assert_eq!(again.version().get(), 4);
    }

    #[test]
    fn changes_that_change_nothing_are_refused() {
        let p = period(1, "A", Some(2));
        let nothing = Err(PeriodError::NothingChanged { period: pid(1) });
        assert_eq!(p.renamed(name("A")), nothing);
        assert_eq!(p.with_subjects(BTreeSet::new()), nothing);
        assert_eq!(p.with_words(BTreeSet::new()), nothing);
        assert_eq!(p.placed_within(Some(pid(2))), nothing);
    }

    #[test]
    fn changes_make_the_next_version() {
        let p = period(1, "A", None);
        assert_eq!(p.renamed(name("B")).unwrap().name(), &name("B"));
        let subjects = BTreeSet::from([SubjectId::from_u128(5)]);
        assert_eq!(
            p.with_subjects(subjects.clone()).unwrap().subjects(),
            &subjects
        );
        let words = BTreeSet::from([Word::new(
            Label::new("place").unwrap(),
            WordText::new("office").unwrap(),
        )]);
        assert_eq!(p.with_words(words.clone()).unwrap().words(), &words);
        let placed = p.placed_within(Some(pid(3))).unwrap();
        assert_eq!(placed.within(), Some(pid(3)));
        assert_eq!(placed.version().get(), 2);
        assert_eq!(placed.placed_within(None).unwrap().within(), None);
    }

    #[test]
    fn within_cycle_is_found() {
        // 2 lies within 3, 3 within 4.
        let all = [
            period(2, "B", Some(3)),
            period(3, "C", Some(4)),
            period(4, "D", None),
        ];
        assert!(check_within_acyclic(&all, pid(1), pid(2)).is_ok());
        assert_eq!(
            check_within_acyclic(&all, pid(4), pid(2)),
            Err(PeriodError::WithinCycle {
                period: pid(4),
                within: pid(2)
            })
        );
        assert!(check_within_acyclic(&all, pid(2), pid(2)).is_err());
        // A period not given ends the walk.
        assert!(check_within_acyclic(&all, pid(1), pid(9)).is_ok());
    }

    #[test]
    fn within_check_terminates_on_existing_cycle() {
        let all = [period(2, "B", Some(3)), period(3, "C", Some(2))];
        assert!(check_within_acyclic(&all, pid(1), pid(2)).is_ok());
        assert!(check_within_acyclic(&all, pid(3), pid(2)).is_err());
    }

    #[test]
    fn period_names_are_unique_by_key() {
        let all = [period(1, "Design", None), period(2, "Build", None)];
        assert_eq!(period_name_owner(&all, &name("design")), Some(pid(1)));
        assert_eq!(period_name_owner(&all, &name("Ship")), None);
        assert_eq!(
            check_period_name_free(&all, &name("BUILD"), None),
            Err(PeriodError::NameTaken {
                name: name("BUILD"),
                owner: pid(2)
            })
        );
        assert!(check_period_name_free(&all, &name("BUILD"), Some(pid(2))).is_ok());
        assert!(check_period_name_free(&all, &name("Ship"), None).is_ok());
    }

    #[test]
    fn period_name_owners_lists_every_owner_by_id() {
        let all = [
            period(3, "design", None),
            period(1, "Design", None),
            period(2, "Build", None),
        ];
        assert_eq!(period_name_owners(&all, &name("DESIGN")), [pid(1), pid(3)]);
        assert_eq!(period_name_owner(&all, &name("DESIGN")), Some(pid(1)));
        assert!(period_name_owners(&all, &name("Ship")).is_empty());
    }

    #[test]
    fn period_refs_must_be_in_the_ledger() {
        let s = SubjectId::from_u128;
        let subjects = BTreeSet::from([s(1)]);
        let periods = BTreeSet::from([pid(2)]);
        assert!(
            check_period_refs(&BTreeSet::from([s(1)]), Some(pid(2)), &subjects, &periods).is_ok()
        );
        assert!(
            check_period_refs(&BTreeSet::new(), None, &BTreeSet::new(), &BTreeSet::new()).is_ok()
        );
        assert_eq!(
            check_period_refs(
                &BTreeSet::from([s(1), s(9)]),
                Some(pid(8)),
                &subjects,
                &periods
            ),
            Err(PeriodError::UnknownSubject { missing: s(9) })
        );
        assert_eq!(
            check_period_refs(&BTreeSet::new(), Some(pid(8)), &subjects, &periods),
            Err(PeriodError::UnknownPeriod { missing: pid(8) })
        );
        let message = PeriodError::UnknownPeriod { missing: pid(8) }.to_string();
        assert!(message.contains("is not in the ledger"), "{message}");
    }
}
