//! What a merge or a hand edit broke, named and not guessed.
//!
//! A ledger is kept as files that are merged one by one and that a person can
//! edit. Rules that span records (one name for one subject, references that
//! exist, versions without a gap) are not kept by a merge. [`find`] derives,
//! from a ledger as it was read, every place where such a rule is broken.
//!
//! ```text
//!  Ledger ──find──> [Inconsistency, ...]   sorted, none repeated
//!                    │
//!                    ├─ DuplicateSubjectName / DuplicatePeriodName   one key, several owners
//!                    ├─ DuplicateAffair                              one id, several affairs
//!                    ├─ Missing{Affair,Subject,Period,Claim}         a reference to nothing,
//!                    │                                               with the Referrer that holds it
//!                    ├─ VersionGap / DuplicateVersion                versions not 1..=n
//!                    └─ WithinCycle / ReplacementCycle               a chain back to its start
//! ```
//!
//! # Rules
//!
//! - It reports and never repairs. Every inconsistency is listed, not only
//!   the first.
//! - Names: among the latest versions, a name key (names and other names of
//!   subjects together) answering to more than one subject, or a period name
//!   key held by more than one period.
//! - References: every version of a claim is checked for its grounds and
//!   subjects; the latest version is checked for its replacement. The latest
//!   version of a period is checked for its wider period and its subjects.
//!   Every affair and every placement is checked.
//! - Versions: the versions of a claim, a period or a subject must be 1 to n
//!   without a gap. A gap is reported once per run of missing numbers, from
//!   the first missing to the last. A number given to more than one version
//!   is reported too ([`Ledger::assemble`] keeps them all).
//! - Cycles: a period whose chain of wider periods (latest versions) comes
//!   back to it, and a claim whose chain of replacements (latest versions)
//!   comes back to it. Each member of the cycle is reported.
//! - An affair whose stored form was changed after it was written is not
//!   found by this: there is no hash chain.
//!
//! The other derivations do not invent answers on an inconsistent ledger:
//! they skip what is missing, and [`chain_from`](super::chain_from) says
//! [`Missing`](super::ChainEnd::Missing) or [`Cycle`](super::ChainEnd::Cycle).
//! What they cannot answer about one item is said by [`concerning`]: the
//! inconsistencies that concern that item, by [`ItemRef`].
//!
//! ```text
//!  find(ledger) ──concerning(found, ItemRef::Claim(id))──> what is wrong at that claim
//!
//!  an inconsistency concerns:  the item of its Referrer (Missing*),
//!                              the aggregate it names (VersionGap, DuplicateVersion,
//!                              WithinCycle, ReplacementCycle),
//!                              every owner it lists (Duplicate*Name), the affair
//!                              of DuplicateAffair
//! ```
//!
//! This module refuses nothing, so it has no error; each [`Inconsistency`]
//! says in one sentence what is wrong and where.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::id::{AffairId, ClaimId, PeriodId, PlacementId, SubjectId};
use super::ledger::{History, Ledger, Versioned};
use super::text::NameKey;
use super::version::Version;

/// Which record or aggregate holds a reference, and through which link.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Referrer {
    /// The references of an affair to earlier affairs.
    AffairRefs(AffairId),
    /// The subjects an affair is about.
    AffairAbout(AffairId),
    /// The grounds of a version of a claim.
    ClaimGround(ClaimId, Version),
    /// The subjects a version of a claim is about.
    ClaimAbout(ClaimId, Version),
    /// The replacement named by the retirement of a claim (latest version).
    ClaimInto(ClaimId),
    /// The affair of a placement.
    PlacementAffair(PlacementId),
    /// The period of a placement.
    PlacementPeriod(PlacementId),
    /// The wider period of a period (latest version).
    PeriodWithin(PeriodId),
    /// The subjects attached to a period (latest version).
    PeriodSubject(PeriodId),
}

impl fmt::Display for Referrer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AffairRefs(id) => write!(f, "the references of affair {id}"),
            Self::AffairAbout(id) => write!(f, "the subjects of affair {id}"),
            Self::ClaimGround(id, v) => write!(f, "the grounds of claim {id} at version {v}"),
            Self::ClaimAbout(id, v) => write!(f, "the subjects of claim {id} at version {v}"),
            Self::ClaimInto(id) => write!(f, "the retirement of claim {id}"),
            Self::PlacementAffair(id) => write!(f, "placement {id}"),
            Self::PlacementPeriod(id) => write!(f, "placement {id}"),
            Self::PeriodWithin(id) => write!(f, "period {id} as the period it lies within"),
            Self::PeriodSubject(id) => write!(f, "the subjects of period {id}"),
        }
    }
}

/// An aggregate, by kind and id.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AggregateRef {
    /// A claim.
    Claim(ClaimId),
    /// A period.
    Period(PeriodId),
    /// A subject.
    Subject(SubjectId),
}

impl fmt::Display for AggregateRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Claim(id) => write!(f, "claim {id}"),
            Self::Period(id) => write!(f, "period {id}"),
            Self::Subject(id) => write!(f, "subject {id}"),
        }
    }
}

/// One item of a ledger, record or aggregate, by kind and id: what an
/// [`Inconsistency`] can concern.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ItemRef {
    /// An affair.
    Affair(AffairId),
    /// A claim.
    Claim(ClaimId),
    /// A period.
    Period(PeriodId),
    /// A subject.
    Subject(SubjectId),
    /// A placement.
    Placement(PlacementId),
}

impl From<AggregateRef> for ItemRef {
    fn from(aggregate: AggregateRef) -> ItemRef {
        match aggregate {
            AggregateRef::Claim(id) => ItemRef::Claim(id),
            AggregateRef::Period(id) => ItemRef::Period(id),
            AggregateRef::Subject(id) => ItemRef::Subject(id),
        }
    }
}

impl Referrer {
    /// The record or aggregate that holds the reference.
    #[must_use]
    pub const fn item(self) -> ItemRef {
        match self {
            Self::AffairRefs(id) | Self::AffairAbout(id) => ItemRef::Affair(id),
            Self::ClaimGround(id, _) | Self::ClaimAbout(id, _) | Self::ClaimInto(id) => {
                ItemRef::Claim(id)
            }
            Self::PlacementAffair(id) | Self::PlacementPeriod(id) => ItemRef::Placement(id),
            Self::PeriodWithin(id) | Self::PeriodSubject(id) => ItemRef::Period(id),
        }
    }
}

/// One place where a rule over the records of a ledger is broken.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Inconsistency {
    /// More than one subject answers to one name key.
    DuplicateSubjectName {
        /// The key they share.
        name: NameKey,
        /// The subjects, by id.
        subjects: Vec<SubjectId>,
    },
    /// More than one period has one name key.
    DuplicatePeriodName {
        /// The key they share.
        name: NameKey,
        /// The periods, by id.
        periods: Vec<PeriodId>,
    },
    /// More than one affair carries one id.
    DuplicateAffair {
        /// The id.
        affair: AffairId,
    },
    /// A reference to an affair that is not in the ledger.
    MissingAffair {
        /// What holds the reference.
        referrer: Referrer,
        /// The affair named.
        affair: AffairId,
    },
    /// A reference to a subject that is not in the ledger.
    MissingSubject {
        /// What holds the reference.
        referrer: Referrer,
        /// The subject named.
        subject: SubjectId,
    },
    /// A reference to a period that is not in the ledger.
    MissingPeriod {
        /// What holds the reference.
        referrer: Referrer,
        /// The period named.
        period: PeriodId,
    },
    /// A reference to a claim that is not in the ledger.
    MissingClaim {
        /// What holds the reference.
        referrer: Referrer,
        /// The claim named.
        claim: ClaimId,
    },
    /// The versions of an aggregate skip the numbers `missing..=through`.
    VersionGap {
        /// The aggregate.
        aggregate: AggregateRef,
        /// The first missing number.
        missing: Version,
        /// The last missing number of the same run.
        through: Version,
    },
    /// More than one version of an aggregate carries one number.
    DuplicateVersion {
        /// The aggregate.
        aggregate: AggregateRef,
        /// The number.
        version: Version,
    },
    /// The chain of wider periods comes back to this period.
    WithinCycle {
        /// The period.
        period: PeriodId,
    },
    /// The chain of replacements comes back to this claim.
    ReplacementCycle {
        /// The claim.
        claim: ClaimId,
    },
}

impl Inconsistency {
    /// Whether it concerns `item`: `item` holds the missing reference, is the
    /// aggregate it names, or is one of the owners it lists (see the
    /// [module doc](crate::domain::inconsistency)).
    #[must_use]
    pub fn concerns(&self, item: ItemRef) -> bool {
        match self {
            Self::DuplicateSubjectName { subjects, .. } => {
                subjects.iter().any(|&id| item == ItemRef::Subject(id))
            }
            Self::DuplicatePeriodName { periods, .. } => {
                periods.iter().any(|&id| item == ItemRef::Period(id))
            }
            Self::DuplicateAffair { affair } => item == ItemRef::Affair(*affair),
            Self::MissingAffair { referrer, .. }
            | Self::MissingSubject { referrer, .. }
            | Self::MissingPeriod { referrer, .. }
            | Self::MissingClaim { referrer, .. } => item == referrer.item(),
            Self::VersionGap { aggregate, .. } | Self::DuplicateVersion { aggregate, .. } => {
                item == ItemRef::from(*aggregate)
            }
            Self::WithinCycle { period } => item == ItemRef::Period(*period),
            Self::ReplacementCycle { claim } => item == ItemRef::Claim(*claim),
        }
    }
}

/// The inconsistencies among `found` that concern `item`, in the order
/// given: what a derivation about that item cannot answer fully.
#[must_use]
pub fn concerning(found: &[Inconsistency], item: ItemRef) -> Vec<Inconsistency> {
    found
        .iter()
        .filter(|inconsistency| inconsistency.concerns(item))
        .cloned()
        .collect()
}

fn join<T: fmt::Display>(items: &[T]) -> String {
    items
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

impl fmt::Display for Inconsistency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateSubjectName { name, subjects } => write!(
                f,
                "subjects {} all answer to the name `{name}` (compared without case), \
                 but a name must refer to one subject",
                join(subjects)
            ),
            Self::DuplicatePeriodName { name, periods } => write!(
                f,
                "periods {} all have the name `{name}` (compared without case), \
                 but a period name must be unique",
                join(periods)
            ),
            Self::DuplicateAffair { affair } => write!(
                f,
                "more than one affair carries the id {affair}; only the one read last is used"
            ),
            Self::MissingAffair { referrer, affair } => write!(
                f,
                "affair {affair}, named by {referrer}, is not in the ledger"
            ),
            Self::MissingSubject { referrer, subject } => write!(
                f,
                "subject {subject}, named by {referrer}, is not in the ledger"
            ),
            Self::MissingPeriod { referrer, period } => write!(
                f,
                "period {period}, named by {referrer}, is not in the ledger"
            ),
            Self::MissingClaim { referrer, claim } => write!(
                f,
                "claim {claim}, named by {referrer}, is not in the ledger"
            ),
            Self::VersionGap {
                aggregate,
                missing,
                through,
            } if missing == through => write!(
                f,
                "{aggregate} has no version {missing}; its versions must run from 1 without a gap"
            ),
            Self::VersionGap {
                aggregate,
                missing,
                through,
            } => write!(
                f,
                "{aggregate} has no versions {missing} to {through}; its versions must run \
                 from 1 without a gap"
            ),
            Self::DuplicateVersion { aggregate, version } => {
                write!(f, "{aggregate} has more than one version {version}")
            }
            Self::WithinCycle { period } => write!(
                f,
                "period {period} lies within itself through its chain of wider periods"
            ),
            Self::ReplacementCycle { claim } => write!(
                f,
                "the chain of replacements from claim {claim} comes back to it"
            ),
        }
    }
}

/// Every inconsistency of the ledger, sorted, none repeated. It reports and
/// never repairs.
#[must_use]
pub fn find(ledger: &Ledger) -> Vec<Inconsistency> {
    let mut found = Vec::new();
    duplicate_names(ledger, &mut found);
    found.extend(
        ledger
            .duplicate_affairs()
            .iter()
            .map(|&affair| Inconsistency::DuplicateAffair { affair }),
    );
    affair_references(ledger, &mut found);
    claim_references(ledger, &mut found);
    placement_references(ledger, &mut found);
    period_references(ledger, &mut found);
    version_problems(ledger, &mut found);
    cycles(ledger, &mut found);
    found.sort();
    found.dedup();
    found
}

/// The keys held by more than one owner, with the owners.
fn shared_keys<I: Ord + Copy>(
    entries: impl Iterator<Item = (NameKey, I)>,
) -> Vec<(NameKey, Vec<I>)> {
    let mut owners: BTreeMap<NameKey, BTreeSet<I>> = BTreeMap::new();
    for (key, owner) in entries {
        owners.entry(key).or_default().insert(owner);
    }
    owners
        .into_iter()
        .filter(|(_, ids)| ids.len() > 1)
        .map(|(key, ids)| (key, ids.into_iter().collect()))
        .collect()
}

fn duplicate_names(ledger: &Ledger, found: &mut Vec<Inconsistency>) {
    let subject_names = ledger
        .latest_subjects()
        .flat_map(|subject| subject.names().map(move |name| (name.key(), subject.id())));
    for (name, subjects) in shared_keys(subject_names) {
        found.push(Inconsistency::DuplicateSubjectName { name, subjects });
    }
    let period_names = ledger
        .latest_periods()
        .map(|period| (period.name().key(), period.id()));
    for (name, periods) in shared_keys(period_names) {
        found.push(Inconsistency::DuplicatePeriodName { name, periods });
    }
}

fn missing_affair(ledger: &Ledger, referrer: Referrer, affair: AffairId) -> Option<Inconsistency> {
    ledger
        .affair(affair)
        .is_none()
        .then_some(Inconsistency::MissingAffair { referrer, affair })
}

fn missing_subject(
    ledger: &Ledger,
    referrer: Referrer,
    subject: SubjectId,
) -> Option<Inconsistency> {
    ledger
        .subject(subject)
        .is_none()
        .then_some(Inconsistency::MissingSubject { referrer, subject })
}

fn missing_period(ledger: &Ledger, referrer: Referrer, period: PeriodId) -> Option<Inconsistency> {
    ledger
        .period(period)
        .is_none()
        .then_some(Inconsistency::MissingPeriod { referrer, period })
}

fn affair_references(ledger: &Ledger, found: &mut Vec<Inconsistency>) {
    for affair in ledger.affairs().values() {
        let id = affair.id();
        for &earlier in affair.refs() {
            found.extend(missing_affair(ledger, Referrer::AffairRefs(id), earlier));
        }
        for &subject in affair.about() {
            found.extend(missing_subject(ledger, Referrer::AffairAbout(id), subject));
        }
    }
}

fn claim_references(ledger: &Ledger, found: &mut Vec<Inconsistency>) {
    for history in ledger.claims().values() {
        for claim in history.versions() {
            let (id, version) = (claim.id(), claim.version());
            for affair in claim.held().ground_affairs() {
                found.extend(missing_affair(
                    ledger,
                    Referrer::ClaimGround(id, version),
                    affair,
                ));
            }
            for &subject in claim.held().about() {
                found.extend(missing_subject(
                    ledger,
                    Referrer::ClaimAbout(id, version),
                    subject,
                ));
            }
        }
        let latest = history.latest();
        let into = latest.state().retirement().and_then(|r| r.into());
        if let Some(into) = into.filter(|into| ledger.claim(*into).is_none()) {
            found.push(Inconsistency::MissingClaim {
                referrer: Referrer::ClaimInto(latest.id()),
                claim: into,
            });
        }
    }
}

fn placement_references(ledger: &Ledger, found: &mut Vec<Inconsistency>) {
    for placement in ledger.placements() {
        let id = placement.id();
        found.extend(missing_affair(
            ledger,
            Referrer::PlacementAffair(id),
            placement.affair(),
        ));
        found.extend(missing_period(
            ledger,
            Referrer::PlacementPeriod(id),
            placement.period(),
        ));
    }
}

fn period_references(ledger: &Ledger, found: &mut Vec<Inconsistency>) {
    for period in ledger.latest_periods() {
        let id = period.id();
        if let Some(within) = period.within() {
            found.extend(missing_period(ledger, Referrer::PeriodWithin(id), within));
        }
        for &subject in period.subjects() {
            found.extend(missing_subject(
                ledger,
                Referrer::PeriodSubject(id),
                subject,
            ));
        }
    }
}

fn version_problems(ledger: &Ledger, found: &mut Vec<Inconsistency>) {
    for (id, history) in ledger.claims() {
        check_versions(AggregateRef::Claim(*id), history, found);
    }
    for (id, history) in ledger.periods() {
        check_versions(AggregateRef::Period(*id), history, found);
    }
    for (id, history) in ledger.subjects() {
        check_versions(AggregateRef::Subject(*id), history, found);
    }
}

fn check_versions<T: Versioned>(
    aggregate: AggregateRef,
    history: &History<T>,
    found: &mut Vec<Inconsistency>,
) {
    let mut previous: Option<Version> = None;
    for version in history.versions().map(|v| v.version()) {
        if previous == Some(version) {
            found.push(Inconsistency::DuplicateVersion { aggregate, version });
            continue;
        }
        if let Some((missing, through)) = Version::missing_between(previous, version) {
            found.push(Inconsistency::VersionGap {
                aggregate,
                missing,
                through,
            });
        }
        previous = Some(version);
    }
}

/// Whether following `next` from `start` comes back to `start`. Stops at a
/// dead end and at a cycle that does not pass through `start`.
fn returns_to<I: Ord + Copy>(start: I, next: impl Fn(I) -> Option<I>) -> bool {
    let mut seen = BTreeSet::new();
    let mut current = next(start);
    while let Some(step) = current {
        if step == start {
            return true;
        }
        if !seen.insert(step) {
            return false;
        }
        current = next(step);
    }
    false
}

fn cycles(ledger: &Ledger, found: &mut Vec<Inconsistency>) {
    for period in ledger.latest_periods() {
        let within = |id| ledger.latest_period(id).and_then(|p| p.within());
        if returns_to(period.id(), within) {
            found.push(Inconsistency::WithinCycle {
                period: period.id(),
            });
        }
    }
    for claim in ledger.latest_claims() {
        let into = |id| {
            ledger
                .latest_claim(id)
                .and_then(|c| c.state().retirement())
                .and_then(|r| r.into())
        };
        if returns_to(claim.id(), into) {
            found.push(Inconsistency::ReplacementCycle { claim: claim.id() });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ledger::tests::{
        affair, aid, cid, claim, ledger_of, period, pid, placement, sid, subject, ts,
    };
    use crate::domain::{Name, Period, PeriodState, Reason, Subject};

    fn key(text: &str) -> NameKey {
        Name::new(text).unwrap().key()
    }

    /// Both versions of a claim written and then retired into `into`.
    fn retired(n: u128, into: u128) -> Vec<crate::domain::Claim> {
        let first = claim(n, &[1], &[]);
        let second = first
            .retired(ts(2), Reason::new("r").unwrap(), Some(cid(into)))
            .unwrap();
        vec![first, second]
    }

    #[test]
    fn a_consistent_ledger_has_none() {
        let ledger = ledger_of(
            vec![affair(1, &[1], &[]), affair(2, &[], &[1])],
            vec![placement(1, 1, 1)],
            [vec![claim(1, &[1], &[1])], retired(2, 1)].concat(),
            vec![period(1, "P", &[1], None), period(2, "Q", &[], Some(1))],
            vec![subject(1, "Ada")],
        );
        assert!(find(&ledger).is_empty());
    }

    #[test]
    fn duplicate_names() {
        // Subject 2 takes "ADA" as an other name in its second version.
        let bea = subject(2, "Bea");
        let ada = bea.with_other_name(Name::new("ADA").unwrap()).unwrap();
        let ledger = ledger_of(
            vec![],
            vec![],
            vec![],
            vec![period(1, "Phase", &[], None), period(2, "phase", &[], None)],
            vec![subject(1, "Ada"), bea, ada, subject(3, "Cy")],
        );
        assert_eq!(
            find(&ledger),
            [
                Inconsistency::DuplicateSubjectName {
                    name: key("ada"),
                    subjects: vec![sid(1), sid(2)],
                },
                Inconsistency::DuplicatePeriodName {
                    name: key("phase"),
                    periods: vec![pid(1), pid(2)],
                },
            ]
        );
    }

    #[test]
    fn duplicate_affair() {
        let ledger = ledger_of(
            vec![affair(1, &[], &[]), affair(1, &[], &[])],
            vec![],
            vec![],
            vec![],
            vec![],
        );
        assert_eq!(
            find(&ledger),
            [Inconsistency::DuplicateAffair { affair: aid(1) }]
        );
    }

    #[test]
    fn missing_references() {
        let v1 = claim(1, &[9], &[9]);
        let v2 = v1
            .retired(ts(2), Reason::new("r").unwrap(), Some(cid(9)))
            .unwrap();
        let ledger = ledger_of(
            vec![affair(1, &[9], &[9])],
            vec![placement(1, 9, 8)],
            vec![v1, v2],
            vec![period(1, "P", &[9], Some(9))],
            vec![],
        );
        let v = |n| Version::new(n).unwrap();
        let expected = vec![
            Inconsistency::MissingAffair {
                referrer: Referrer::AffairRefs(aid(1)),
                affair: aid(9),
            },
            Inconsistency::MissingAffair {
                referrer: Referrer::ClaimGround(cid(1), v(1)),
                affair: aid(9),
            },
            Inconsistency::MissingAffair {
                referrer: Referrer::ClaimGround(cid(1), v(2)),
                affair: aid(9),
            },
            Inconsistency::MissingAffair {
                referrer: Referrer::PlacementAffair(crate::domain::PlacementId::from_u128(1)),
                affair: aid(8),
            },
            Inconsistency::MissingSubject {
                referrer: Referrer::AffairAbout(aid(1)),
                subject: sid(9),
            },
            Inconsistency::MissingSubject {
                referrer: Referrer::ClaimAbout(cid(1), v(1)),
                subject: sid(9),
            },
            Inconsistency::MissingSubject {
                referrer: Referrer::ClaimAbout(cid(1), v(2)),
                subject: sid(9),
            },
            Inconsistency::MissingSubject {
                referrer: Referrer::PeriodSubject(pid(1)),
                subject: sid(9),
            },
            Inconsistency::MissingPeriod {
                referrer: Referrer::PlacementPeriod(crate::domain::PlacementId::from_u128(1)),
                period: pid(9),
            },
            Inconsistency::MissingPeriod {
                referrer: Referrer::PeriodWithin(pid(1)),
                period: pid(9),
            },
            Inconsistency::MissingClaim {
                referrer: Referrer::ClaimInto(cid(1)),
                claim: cid(9),
            },
        ];
        assert_eq!(find(&ledger), expected);
    }

    #[test]
    fn version_gaps_and_duplicates() {
        let v = |n| Version::new(n).unwrap();
        let s = |n| {
            Subject::restore(
                sid(1),
                v(n),
                Name::new("Ada").unwrap(),
                BTreeSet::new(),
                BTreeSet::new(),
            )
            .unwrap()
        };
        let p = |n| {
            Period::restore(
                pid(1),
                v(n),
                Name::new("P").unwrap(),
                PeriodState::Unopened,
                BTreeSet::new(),
                BTreeSet::new(),
                None,
            )
            .unwrap()
        };
        let c1 = claim(1, &[1], &[]);
        let tags = BTreeSet::from([crate::domain::Label::new("x").unwrap()]);
        let c2 = c1.retagged(ts(2), tags).unwrap();
        let c3 = c2.retagged(ts(3), BTreeSet::new()).unwrap();
        let ledger = ledger_of(
            vec![],
            vec![],
            vec![c1, c3],
            vec![p(1), p(1), p(2)],
            vec![s(3), s(6)],
        );
        assert_eq!(
            find(&ledger),
            [
                Inconsistency::VersionGap {
                    aggregate: AggregateRef::Claim(cid(1)),
                    missing: v(2),
                    through: v(2),
                },
                Inconsistency::VersionGap {
                    aggregate: AggregateRef::Subject(sid(1)),
                    missing: v(1),
                    through: v(2),
                },
                Inconsistency::VersionGap {
                    aggregate: AggregateRef::Subject(sid(1)),
                    missing: v(4),
                    through: v(5),
                },
                Inconsistency::DuplicateVersion {
                    aggregate: AggregateRef::Period(pid(1)),
                    version: v(1),
                },
            ]
        );
    }

    #[test]
    fn cycles_name_every_member() {
        let a = |n: u128, within: u128| {
            Period::restore(
                pid(n),
                Version::FIRST,
                Name::new(&format!("P{n}")).unwrap(),
                PeriodState::Unopened,
                BTreeSet::new(),
                BTreeSet::new(),
                Some(pid(within)),
            )
            .unwrap()
        };
        let ledger = ledger_of(
            vec![],
            vec![],
            [retired(1, 2), retired(2, 1), retired(3, 1)].concat(),
            vec![a(1, 2), a(2, 1), a(3, 1)],
            vec![subject(1, "Ada")],
        );
        assert_eq!(
            find(&ledger),
            [
                Inconsistency::WithinCycle { period: pid(1) },
                Inconsistency::WithinCycle { period: pid(2) },
                Inconsistency::ReplacementCycle { claim: cid(1) },
                Inconsistency::ReplacementCycle { claim: cid(2) },
            ]
        );
    }

    #[test]
    fn concerning_selects_by_item() {
        let v1 = claim(1, &[9], &[]);
        let ledger = ledger_of(
            vec![affair(1, &[], &[8])],
            vec![placement(1, 7, 1)],
            vec![v1],
            vec![period(1, "P", &[], None), period(2, "p", &[], None)],
            vec![],
        );
        let found = find(&ledger);
        assert_eq!(
            concerning(&found, ItemRef::Claim(cid(1))),
            [Inconsistency::MissingSubject {
                referrer: Referrer::ClaimAbout(cid(1), Version::FIRST),
                subject: sid(9),
            }]
        );
        assert_eq!(
            concerning(&found, ItemRef::Affair(aid(1))),
            [Inconsistency::MissingAffair {
                referrer: Referrer::AffairRefs(aid(1)),
                affair: aid(8),
            }]
        );
        let placement_id = crate::domain::PlacementId::from_u128(1);
        assert_eq!(
            concerning(&found, ItemRef::Placement(placement_id)),
            [Inconsistency::MissingPeriod {
                referrer: Referrer::PlacementPeriod(placement_id),
                period: pid(7),
            }]
        );
        let shared_name = Inconsistency::DuplicatePeriodName {
            name: key("p"),
            periods: vec![pid(1), pid(2)],
        };
        assert_eq!(
            concerning(&found, ItemRef::Period(pid(1))),
            std::slice::from_ref(&shared_name)
        );
        assert_eq!(concerning(&found, ItemRef::Period(pid(2))), [shared_name]);
        assert!(concerning(&found, ItemRef::Subject(sid(9))).is_empty());
        let gap = Inconsistency::VersionGap {
            aggregate: AggregateRef::Subject(sid(3)),
            missing: Version::FIRST,
            through: Version::FIRST,
        };
        assert!(gap.concerns(ItemRef::Subject(sid(3))));
        assert!(!gap.concerns(ItemRef::Claim(cid(3))));
        assert!(Inconsistency::ReplacementCycle { claim: cid(2) }.concerns(ItemRef::Claim(cid(2))));
        assert!(Inconsistency::WithinCycle { period: pid(2) }.concerns(ItemRef::Period(pid(2))));
        assert!(
            Inconsistency::DuplicateAffair { affair: aid(4) }.concerns(ItemRef::Affair(aid(4)))
        );
    }

    #[test]
    fn display_is_one_sentence_each() {
        let gap = Inconsistency::VersionGap {
            aggregate: AggregateRef::Claim(cid(1)),
            missing: Version::new(2).unwrap(),
            through: Version::new(2).unwrap(),
        };
        assert_eq!(
            gap.to_string(),
            "claim 00000000-0000-0000-0000-000000000001 has no version 2; its versions must \
             run from 1 without a gap"
        );
        let missing = Inconsistency::MissingAffair {
            referrer: Referrer::AffairRefs(aid(1)),
            affair: aid(2),
        };
        assert_eq!(
            missing.to_string(),
            "affair 00000000-0000-0000-0000-000000000002, named by the references of affair \
             00000000-0000-0000-0000-000000000001, is not in the ledger"
        );
        let names = Inconsistency::DuplicateSubjectName {
            name: key("ada"),
            subjects: vec![sid(1), sid(2)],
        };
        assert!(names.to_string().contains("answer to the name `ada`"));
    }
}
