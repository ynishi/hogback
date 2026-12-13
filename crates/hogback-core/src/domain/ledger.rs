//! A ledger as values: every record and every version read from one ledger.
//!
//! One ledger belongs to one writer. Records (affairs, placements) are only
//! added; aggregates (claims, periods, subjects) change by adding a new
//! version; what holds now is derived on read, by the `derive_*` modules and
//! by [`find`](super::find).
//!
//! ```text
//!  read path:
//!   stored records and versions ──Ledger::assemble──> Ledger
//!                                    │ groups versions by id into History
//!                                    │ never fails
//!                                    ▼
//!   Ledger ──> derive_period / derive_affair / derive_claim   what holds now
//!          └─> find                                           what is inconsistent
//!
//!  History<T>:  [v1, v2, ..., vn]   sorted by version, never empty; latest() = vn
//! ```
//!
//! # Invariants
//!
//! - A [`History`] is never empty, and its versions are in version order.
//! - [`Ledger::assemble`] never fails: an inconsistent ledger is still a
//!   ledger, and [`find`](super::find) says what is wrong with it.
//! - [`Ledger::assemble`] keeps every version it is given. When two versions
//!   of one aggregate carry the same number, both are kept, in the order
//!   given, and the one given last of the highest number is the latest;
//!   [`find`](super::find) reports the repeated number. When two affairs carry
//!   the same id, the one given last is kept, and `find` reports the id.
//!
//! This module refuses nothing, so it has no error.

use std::collections::{BTreeMap, BTreeSet};

use super::affair::Affair;
use super::claim::Claim;
use super::id::{AffairId, ClaimId, PeriodId, SubjectId};
use super::period::Period;
use super::placement::Placement;
use super::subject::Subject;
use super::version::Version;

/// An aggregate that changes by adding numbered versions.
pub trait Versioned {
    /// The number of this version.
    fn version(&self) -> Version;
}

impl Versioned for Claim {
    fn version(&self) -> Version {
        Claim::version(self)
    }
}

impl Versioned for Period {
    fn version(&self) -> Version {
        Period::version(self)
    }
}

impl Versioned for Subject {
    fn version(&self) -> Version {
        Subject::version(self)
    }
}

/// All versions of one aggregate, in version order. Never empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct History<T> {
    earlier: Vec<T>,
    latest: T,
}

impl<T: Versioned> History<T> {
    /// Sorts the versions by number (keeping the given order among equal
    /// numbers); `None` when there are none.
    #[must_use]
    pub fn new(mut versions: Vec<T>) -> Option<History<T>> {
        versions.sort_by_key(T::version);
        let latest = versions.pop()?;
        Some(History {
            earlier: versions,
            latest,
        })
    }

    /// The version with this number; the one given last when the number is
    /// repeated.
    #[must_use]
    pub fn version(&self, version: Version) -> Option<&T> {
        self.versions().rev().find(|v| v.version() == version)
    }
}

impl<T> History<T> {
    /// The latest version: what holds now.
    #[must_use]
    pub const fn latest(&self) -> &T {
        &self.latest
    }

    /// The first version.
    #[must_use]
    pub fn first(&self) -> &T {
        self.earlier.first().unwrap_or(&self.latest)
    }

    /// Every version before the latest, in version order.
    #[must_use]
    pub fn earlier(&self) -> &[T] {
        &self.earlier
    }

    /// Every version, in version order, the latest last.
    pub fn versions(&self) -> impl DoubleEndedIterator<Item = &T> {
        self.earlier.iter().chain(std::iter::once(&self.latest))
    }
}

/// Everything read from one ledger, as values.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ledger {
    affairs: BTreeMap<AffairId, Affair>,
    duplicate_affairs: BTreeSet<AffairId>,
    placements: Vec<Placement>,
    claims: BTreeMap<ClaimId, History<Claim>>,
    periods: BTreeMap<PeriodId, History<Period>>,
    subjects: BTreeMap<SubjectId, History<Subject>>,
}

fn histories<K: Ord, T: Versioned>(
    versions: Vec<T>,
    key: impl Fn(&T) -> K,
) -> BTreeMap<K, History<T>> {
    let mut groups: BTreeMap<K, Vec<T>> = BTreeMap::new();
    for version in versions {
        groups.entry(key(&version)).or_default().push(version);
    }
    groups
        .into_iter()
        .filter_map(|(id, group)| History::new(group).map(|history| (id, history)))
        .collect()
}

impl Ledger {
    /// Puts together what was read: groups the versions of each aggregate by
    /// id. It never fails; see the [module doc](crate::domain::ledger) for
    /// what it does with
    /// repeated ids and version numbers.
    #[must_use]
    pub fn assemble(
        affairs: Vec<Affair>,
        placements: Vec<Placement>,
        claims: Vec<Claim>,
        periods: Vec<Period>,
        subjects: Vec<Subject>,
    ) -> Ledger {
        let mut by_id = BTreeMap::new();
        let mut duplicate_affairs = BTreeSet::new();
        for affair in affairs {
            let id = affair.id();
            if by_id.insert(id, affair).is_some() {
                duplicate_affairs.insert(id);
            }
        }
        Ledger {
            affairs: by_id,
            duplicate_affairs,
            placements,
            claims: histories(claims, Claim::id),
            periods: histories(periods, Period::id),
            subjects: histories(subjects, Subject::id),
        }
    }

    /// The affair with this id.
    #[must_use]
    pub fn affair(&self, id: AffairId) -> Option<&Affair> {
        self.affairs.get(&id)
    }

    /// Every affair, by id.
    #[must_use]
    pub const fn affairs(&self) -> &BTreeMap<AffairId, Affair> {
        &self.affairs
    }

    /// Every affair, in [reading order](super::time#reading-order).
    #[must_use]
    pub fn affairs_in_reading_order(&self) -> Vec<&Affair> {
        sorted_for_reading(self.affairs.values())
    }

    /// The ids given to more than one affair.
    pub(crate) const fn duplicate_affairs(&self) -> &BTreeSet<AffairId> {
        &self.duplicate_affairs
    }

    /// The versions of the claim with this id.
    #[must_use]
    pub fn claim(&self, id: ClaimId) -> Option<&History<Claim>> {
        self.claims.get(&id)
    }

    /// The latest version of the claim with this id.
    #[must_use]
    pub fn latest_claim(&self, id: ClaimId) -> Option<&Claim> {
        self.claims.get(&id).map(History::latest)
    }

    /// Every claim, by id.
    #[must_use]
    pub const fn claims(&self) -> &BTreeMap<ClaimId, History<Claim>> {
        &self.claims
    }

    /// The versions of the period with this id.
    #[must_use]
    pub fn period(&self, id: PeriodId) -> Option<&History<Period>> {
        self.periods.get(&id)
    }

    /// The latest version of the period with this id.
    #[must_use]
    pub fn latest_period(&self, id: PeriodId) -> Option<&Period> {
        self.periods.get(&id).map(History::latest)
    }

    /// Every period, by id.
    #[must_use]
    pub const fn periods(&self) -> &BTreeMap<PeriodId, History<Period>> {
        &self.periods
    }

    /// The versions of the subject with this id.
    #[must_use]
    pub fn subject(&self, id: SubjectId) -> Option<&History<Subject>> {
        self.subjects.get(&id)
    }

    /// The latest version of the subject with this id.
    #[must_use]
    pub fn latest_subject(&self, id: SubjectId) -> Option<&Subject> {
        self.subjects.get(&id).map(History::latest)
    }

    /// Every subject, by id.
    #[must_use]
    pub const fn subjects(&self) -> &BTreeMap<SubjectId, History<Subject>> {
        &self.subjects
    }

    /// Every placement, in the order given.
    #[must_use]
    pub fn placements(&self) -> &[Placement] {
        &self.placements
    }

    /// The latest version of every subject, by id.
    pub fn latest_subjects(&self) -> impl Iterator<Item = &Subject> {
        self.subjects.values().map(History::latest)
    }

    /// The latest version of every period, by id.
    pub fn latest_periods(&self) -> impl Iterator<Item = &Period> {
        self.periods.values().map(History::latest)
    }

    /// The latest version of every claim, by id.
    pub fn latest_claims(&self) -> impl Iterator<Item = &Claim> {
        self.claims.values().map(History::latest)
    }

    /// The ids of every affair.
    #[must_use]
    pub fn known_affairs(&self) -> BTreeSet<AffairId> {
        self.affairs.keys().copied().collect()
    }

    /// The ids of every subject.
    #[must_use]
    pub fn known_subjects(&self) -> BTreeSet<SubjectId> {
        self.subjects.keys().copied().collect()
    }

    /// The ids of every period.
    #[must_use]
    pub fn known_periods(&self) -> BTreeSet<PeriodId> {
        self.periods.keys().copied().collect()
    }

    /// The ids of every claim.
    #[must_use]
    pub fn known_claims(&self) -> BTreeSet<ClaimId> {
        self.claims.keys().copied().collect()
    }
}

/// Collects affairs and sorts them into reading order.
pub(crate) fn sorted_for_reading<'a>(
    affairs: impl IntoIterator<Item = &'a Affair>,
) -> Vec<&'a Affair> {
    let mut sorted: Vec<&Affair> = affairs.into_iter().collect();
    sorted.sort_by_key(|affair| affair.reading_key());
    sorted
}

#[cfg(test)]
pub(crate) mod tests {
    //! Fixtures shared by the tests of the domain, and the tests of this
    //! module.

    use super::*;
    use crate::domain::{
        AffairDraft, Body, Ground, Held, Label, Name, OccurredOn, PlacementId, Timestamp,
    };

    pub(crate) fn ts(ms: i64) -> Timestamp {
        Timestamp::from_millis(ms).unwrap()
    }

    pub(crate) fn aid(n: u128) -> AffairId {
        AffairId::from_u128(n)
    }

    pub(crate) fn cid(n: u128) -> ClaimId {
        ClaimId::from_u128(n)
    }

    pub(crate) fn pid(n: u128) -> PeriodId {
        PeriodId::from_u128(n)
    }

    pub(crate) fn sid(n: u128) -> SubjectId {
        SubjectId::from_u128(n)
    }

    /// An affair written at `n` milliseconds, saying no day.
    pub(crate) fn affair(n: u128, about: &[u128], refs: &[u128]) -> Affair {
        affair_on(n, about, refs, None)
    }

    /// An affair written at `n` milliseconds, saying the day `on` if given.
    pub(crate) fn affair_on(n: u128, about: &[u128], refs: &[u128], on: Option<&str>) -> Affair {
        Affair::restore(AffairDraft {
            id: aid(n),
            body: Body::new("something happened").unwrap(),
            about: about.iter().copied().map(sid).collect(),
            words: BTreeSet::new(),
            refs: refs.iter().copied().map(aid).collect(),
            at: ts(i64::try_from(n).unwrap()),
            on: on.map(|text| OccurredOn::parse(text).unwrap()),
            sources: BTreeSet::new(),
        })
        .unwrap()
    }

    pub(crate) fn subject(n: u128, name: &str) -> Subject {
        Subject::new(sid(n), Name::new(name).unwrap(), BTreeSet::new())
    }

    pub(crate) fn period(n: u128, name: &str, subjects: &[u128], within: Option<u128>) -> Period {
        Period::new(
            pid(n),
            Name::new(name).unwrap(),
            subjects.iter().copied().map(sid).collect(),
            BTreeSet::new(),
            within.map(pid),
        )
        .unwrap()
    }

    pub(crate) fn placement(n: u128, period: u128, affair: u128) -> Placement {
        Placement::new(PlacementId::from_u128(n), pid(period), aid(affair), ts(1))
    }

    pub(crate) fn held(about: &[u128], grounds: &[u128]) -> Held {
        Held::new(
            BTreeSet::new(),
            about.iter().copied().map(sid).collect(),
            None,
            Body::new("a claim").unwrap(),
            grounds
                .iter()
                .copied()
                .map(|n| Ground::Affair(aid(n)))
                .collect(),
        )
        .unwrap()
    }

    pub(crate) fn claim(n: u128, about: &[u128], grounds: &[u128]) -> Claim {
        Claim::write(cid(n), ts(1), held(about, grounds), BTreeSet::new())
    }

    pub(crate) fn ledger_of(
        affairs: Vec<Affair>,
        placements: Vec<Placement>,
        claims: Vec<Claim>,
        periods: Vec<Period>,
        subjects: Vec<Subject>,
    ) -> Ledger {
        Ledger::assemble(affairs, placements, claims, periods, subjects)
    }

    #[test]
    fn history_sorts_and_is_never_empty() {
        let v1 = subject(1, "Ada");
        let v2 = v1.renamed(Name::new("Countess").unwrap()).unwrap();
        let v3 = v2.with_other_name(Name::new("Lovelace").unwrap()).unwrap();
        let history = History::new(vec![v3.clone(), v1.clone(), v2.clone()]).unwrap();
        assert_eq!(history.latest(), &v3);
        assert_eq!(history.first(), &v1);
        assert_eq!(history.earlier(), [v1.clone(), v2.clone()]);
        let all: Vec<&Subject> = history.versions().collect();
        assert_eq!(all, [&v1, &v2, &v3]);
        assert_eq!(history.version(Version::FIRST), Some(&v1));
        assert_eq!(history.version(Version::new(9).unwrap()), None);
        assert!(History::<Subject>::new(Vec::new()).is_none());
        let single = History::new(vec![v1.clone()]).unwrap();
        assert_eq!(single.first(), &v1);
        assert_eq!(single.latest(), &v1);
    }

    #[test]
    fn history_keeps_repeated_numbers_in_given_order() {
        let a = subject(1, "Ada");
        let b = subject(1, "Bea");
        let history = History::new(vec![a.clone(), b.clone()]).unwrap();
        assert_eq!(history.latest(), &b);
        assert_eq!(history.earlier(), [a]);
        assert_eq!(history.version(Version::FIRST), Some(&b));
    }

    #[test]
    fn assemble_groups_by_id() {
        let c1 = claim(1, &[1], &[]);
        let tags = BTreeSet::from([Label::new("t").unwrap()]);
        let c1b = c1.retagged(ts(2), tags).unwrap();
        let ledger = ledger_of(
            vec![affair(1, &[], &[]), affair(2, &[], &[1])],
            vec![placement(1, 1, 1)],
            vec![c1b.clone(), c1.clone(), claim(2, &[1], &[])],
            vec![period(1, "P", &[], None)],
            vec![subject(1, "Ada")],
        );
        assert_eq!(ledger.claim(cid(1)).unwrap().latest(), &c1b);
        assert_eq!(ledger.latest_claim(cid(1)), Some(&c1b));
        assert_eq!(ledger.claims().len(), 2);
        assert_eq!(ledger.latest_claims().count(), 2);
        assert_eq!(ledger.known_affairs(), BTreeSet::from([aid(1), aid(2)]));
        assert_eq!(ledger.known_claims(), BTreeSet::from([cid(1), cid(2)]));
        assert_eq!(ledger.known_periods(), BTreeSet::from([pid(1)]));
        assert_eq!(ledger.known_subjects(), BTreeSet::from([sid(1)]));
        assert_eq!(ledger.placements().len(), 1);
        assert!(ledger.affair(aid(2)).is_some());
        assert!(ledger.affair(aid(3)).is_none());
        assert_eq!(ledger.affairs().len(), 2);
        assert!(ledger.period(pid(1)).is_some());
        assert!(ledger.latest_period(pid(1)).is_some());
        assert_eq!(ledger.periods().len(), 1);
        assert_eq!(ledger.latest_periods().count(), 1);
        assert!(ledger.subject(sid(1)).is_some());
        assert!(ledger.latest_subject(sid(1)).is_some());
        assert_eq!(ledger.subjects().len(), 1);
        assert_eq!(ledger.latest_subjects().count(), 1);
        assert!(ledger.duplicate_affairs().is_empty());
    }

    #[test]
    fn assemble_keeps_last_of_repeated_affair_ids() {
        let first = affair(1, &[], &[]);
        let second = affair_on(1, &[], &[], Some("2020"));
        let ledger = ledger_of(vec![first, second.clone()], vec![], vec![], vec![], vec![]);
        assert_eq!(ledger.affair(aid(1)), Some(&second));
        assert_eq!(ledger.duplicate_affairs(), &BTreeSet::from([aid(1)]));
    }

    #[test]
    fn empty_ledger() {
        let ledger = Ledger::default();
        assert!(ledger.affairs_in_reading_order().is_empty());
        assert_eq!(ledger, ledger_of(vec![], vec![], vec![], vec![], vec![]));
    }

    #[test]
    fn affairs_in_reading_order() {
        // 3 says an early day; 1 and 2 say none and are ordered by writing.
        let ledger = ledger_of(
            vec![
                affair(2, &[], &[]),
                affair_on(3, &[], &[], Some("1969")),
                affair(1, &[], &[]),
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        );
        let order: Vec<AffairId> = ledger
            .affairs_in_reading_order()
            .into_iter()
            .map(Affair::id)
            .collect();
        assert_eq!(order, [aid(3), aid(1), aid(2)]);
    }
}
