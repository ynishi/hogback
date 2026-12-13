//! Claims: what the writer says, standing on affairs and pointers, with every
//! version kept.
//!
//! A claim keeps three things apart: what it holds ([`Held`]: its
//! classifications, subjects, title, body and grounds), its tags, and its
//! state ([`ClaimState`]: current, or retired with a reason). A change to any
//! of them is a new version; the earlier versions remain. What a version
//! changed is derived by comparing it with the one before
//! ([`Claim::changes_from`]).
//!
//! ```text
//!  Claim::write ──> v1 (current)
//!                    │ reworded(at, held)       new Held        (current only)
//!                    │ retagged(at, tags)       new tags        (any state)
//!                    │ retired(at, reason, into) Current -> Retired
//!                    │ reinstated(at)            Retired -> Current, link dropped
//!                    ▼
//!                   v2 ──> ...        each returns the next version; self is untouched
//!
//!  replacement:  retired claim A ──into──> claim B     (only A holds the link;
//!                                                       what B replaced is derived)
//! ```
//!
//! # Invariants
//!
//! - A claim is always about at least one subject.
//! - A claim stands on zero or more grounds; a ground is an affair or a
//!   pointer. A claim with no ground is allowed.
//! - A retirement cannot exist without a [`Reason`]. Its replacement (`into`)
//!   is optional, is never the claim itself, and may name a claim that is
//!   itself retired: the chain is followed on read
//!   ([`chain_from`](super::chain_from)).
//! - Over the set of claims, the replacement named is in the ledger
//!   ([`check_replacement_known`]) and a chain of replacements never comes
//!   back to its start ([`check_replacement_acyclic`]). These are rules over
//!   the set, checked before a write against the latest versions passed in,
//!   and reported after the fact by [`find`](super::find).
//! - Reinstating a retired claim drops the replacement link.
//! - A change that changes nothing is refused. A change of tags alone makes a
//!   version.
//! - A retired claim cannot be reworded; reinstate it first.
//!
//! # Errors
//!
//! - [`ClaimError::NoSubject`]: the claim is about no subject. Name at least
//!   one.
//! - [`ClaimError::Retired`]: rewording a retired claim. Reinstate it first,
//!   or write a new claim.
//! - [`ClaimError::NothingChanged`]: the new version would equal the present
//!   one. Do not write it.
//! - [`ClaimError::AlreadyRetired`]: retiring a claim that is retired.
//! - [`ClaimError::NotRetired`]: reinstating a claim that is current.
//! - [`ClaimError::RetiredIntoItself`]: the replacement is the claim itself.
//!   Name another claim, or none.
//! - [`ClaimError::UnknownAffair`], [`ClaimError::UnknownSubject`]: from
//!   [`check_grounds`], a ground or subject that does not exist. Write it
//!   first, or correct the id.
//! - [`ClaimError::UnknownClaim`]: from [`check_replacement_known`], the
//!   replacement named is not in the ledger. Write it first, or name none.
//! - [`ClaimError::ReplacementCycle`]: from [`check_replacement_acyclic`], the
//!   chain of replacements from the claim named already leads back to the
//!   claim being retired. Name a claim outside that chain, or none.
//! - [`ClaimError::Version`]: the claim has no next version number.

use std::collections::{BTreeMap, BTreeSet};

use thiserror::Error;

use super::id::{AffairId, ClaimId, SubjectId};
use super::pointer::Pointer;
use super::tagging::Classification;
use super::text::{Body, Label, Reason, Title};
use super::time::Timestamp;
use super::version::{Version, VersionError};

/// Why a claim or a change to it was refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ClaimError {
    /// The claim is about no subject.
    #[error("a claim must be about at least one subject: name the subject it is about")]
    NoSubject,
    /// Rewording a retired claim.
    #[error("claim {claim} is retired: reinstate it before rewording it, or write a new claim")]
    Retired {
        /// The claim.
        claim: ClaimId,
    },
    /// The new version would equal the present one.
    #[error("the change to claim {claim} changes nothing: there is nothing to write")]
    NothingChanged {
        /// The claim.
        claim: ClaimId,
    },
    /// Retiring a claim that is retired.
    #[error("claim {claim} is already retired: reinstate it first to retire it again")]
    AlreadyRetired {
        /// The claim.
        claim: ClaimId,
    },
    /// Reinstating a claim that is current.
    #[error("claim {claim} is current: only a retired claim can be reinstated")]
    NotRetired {
        /// The claim.
        claim: ClaimId,
    },
    /// The replacement is the claim itself.
    #[error("claim {claim} cannot be retired into itself: name another claim, or none")]
    RetiredIntoItself {
        /// The claim.
        claim: ClaimId,
    },
    /// A ground names an affair that does not exist.
    #[error(
        "the claim stands on affair {missing}, which does not exist: write it first, \
         or correct the id"
    )]
    UnknownAffair {
        /// The affair named.
        missing: AffairId,
    },
    /// The claim is about a subject that does not exist.
    #[error(
        "the claim is about subject {missing}, which does not exist: add it first, \
         or correct the id"
    )]
    UnknownSubject {
        /// The subject named.
        missing: SubjectId,
    },
    /// The replacement named for a retirement is not in the ledger.
    #[error(
        "claim {missing} is not in the ledger: write the replacement before retiring a claim \
         into it, or name no replacement"
    )]
    UnknownClaim {
        /// The replacement named.
        missing: ClaimId,
    },
    /// Retiring the claim into the one named would make a chain of
    /// replacements come back to it.
    #[error(
        "claim {claim} cannot be retired into claim {into}: the chain of replacements from \
         {into} already leads back to {claim}; name a claim outside that chain, or none"
    )]
    ReplacementCycle {
        /// The claim being retired.
        claim: ClaimId,
        /// The replacement named.
        into: ClaimId,
    },
    /// The claim has no next version number.
    #[error(transparent)]
    Version(#[from] VersionError),
}

/// Something a claim stands on.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Ground {
    /// An affair of the ledger.
    Affair(AffairId),
    /// Something kept outside the ledger.
    Pointer(Pointer),
}

/// What a claim holds: its classifications, the subjects it is about, its
/// title, body and grounds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    classifications: BTreeSet<Classification>,
    about: BTreeSet<SubjectId>,
    title: Option<Title>,
    body: Body,
    grounds: BTreeSet<Ground>,
}

impl Held {
    /// Checks and makes what a claim holds.
    ///
    /// # Errors
    ///
    /// [`ClaimError::NoSubject`] when `about` is empty.
    pub fn new(
        classifications: BTreeSet<Classification>,
        about: BTreeSet<SubjectId>,
        title: Option<Title>,
        body: Body,
        grounds: BTreeSet<Ground>,
    ) -> Result<Held, ClaimError> {
        if about.is_empty() {
            return Err(ClaimError::NoSubject);
        }
        Ok(Held {
            classifications,
            about,
            title,
            body,
            grounds,
        })
    }

    /// Its classifications.
    #[must_use]
    pub const fn classifications(&self) -> &BTreeSet<Classification> {
        &self.classifications
    }

    /// The subjects it is about; never empty.
    #[must_use]
    pub const fn about(&self) -> &BTreeSet<SubjectId> {
        &self.about
    }

    /// Its title, if any.
    #[must_use]
    pub const fn title(&self) -> Option<&Title> {
        self.title.as_ref()
    }

    /// What it says.
    #[must_use]
    pub const fn body(&self) -> &Body {
        &self.body
    }

    /// What it stands on; may be empty.
    #[must_use]
    pub const fn grounds(&self) -> &BTreeSet<Ground> {
        &self.grounds
    }

    /// The affairs among its grounds.
    pub fn ground_affairs(&self) -> impl Iterator<Item = AffairId> {
        self.grounds.iter().filter_map(|ground| match ground {
            Ground::Affair(affair) => Some(*affair),
            Ground::Pointer(_) => None,
        })
    }
}

/// Checks that the affairs among the grounds and the subjects of `held`
/// exist.
///
/// # Errors
///
/// The first of [`ClaimError::UnknownAffair`] and
/// [`ClaimError::UnknownSubject`] found.
pub fn check_grounds(
    held: &Held,
    known_affairs: &BTreeSet<AffairId>,
    known_subjects: &BTreeSet<SubjectId>,
) -> Result<(), ClaimError> {
    if let Some(missing) = held
        .ground_affairs()
        .find(|affair| !known_affairs.contains(affair))
    {
        return Err(ClaimError::UnknownAffair { missing });
    }
    if let Some(&missing) = held.about.difference(known_subjects).next() {
        return Err(ClaimError::UnknownSubject { missing });
    }
    Ok(())
}

/// Why a claim was retired, and what replaced it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Retirement {
    reason: Reason,
    into: Option<ClaimId>,
}

impl Retirement {
    /// Makes a retirement. Whether `into` is the retired claim itself is
    /// checked where the claim is known ([`Claim::retired`],
    /// [`Claim::restore`]).
    #[must_use]
    pub const fn new(reason: Reason, into: Option<ClaimId>) -> Retirement {
        Retirement { reason, into }
    }

    /// Why the claim was retired.
    #[must_use]
    pub const fn reason(&self) -> &Reason {
        &self.reason
    }

    /// The claim that replaced it, if named.
    #[must_use]
    pub const fn into(&self) -> Option<ClaimId> {
        self.into
    }
}

/// Whether a claim holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClaimState {
    /// The claim holds.
    Current,
    /// The claim was retired.
    Retired(Retirement),
}

impl ClaimState {
    /// Whether the claim holds.
    #[must_use]
    pub const fn is_current(&self) -> bool {
        matches!(self, Self::Current)
    }

    /// The retirement, when retired.
    #[must_use]
    pub const fn retirement(&self) -> Option<&Retirement> {
        match self {
            Self::Current => None,
            Self::Retired(retirement) => Some(retirement),
        }
    }
}

/// What part of a claim a version changed.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ChangeKind {
    /// What it holds.
    Held,
    /// Its tags.
    Tags,
    /// Its state.
    State,
}

/// One version of a claim.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Claim {
    id: ClaimId,
    version: Version,
    at: Timestamp,
    held: Held,
    tags: BTreeSet<Label>,
    state: ClaimState,
}

impl Claim {
    /// The first version of a new claim, current.
    #[must_use]
    pub const fn write(id: ClaimId, at: Timestamp, held: Held, tags: BTreeSet<Label>) -> Claim {
        Claim {
            id,
            version: Version::FIRST,
            at,
            held,
            tags,
            state: ClaimState::Current,
        }
    }

    /// Rebuilds one stored version.
    ///
    /// # Errors
    ///
    /// [`ClaimError::RetiredIntoItself`] when the retirement names the claim
    /// itself.
    pub fn restore(
        id: ClaimId,
        version: Version,
        at: Timestamp,
        held: Held,
        tags: BTreeSet<Label>,
        state: ClaimState,
    ) -> Result<Claim, ClaimError> {
        check_not_into_itself(id, &state)?;
        Ok(Claim {
            id,
            version,
            at,
            held,
            tags,
            state,
        })
    }

    /// The next version, holding `held`.
    ///
    /// # Errors
    ///
    /// [`ClaimError::Retired`] when retired, [`ClaimError::NothingChanged`]
    /// when `held` is the present one, or [`ClaimError::Version`].
    pub fn reworded(&self, at: Timestamp, held: Held) -> Result<Claim, ClaimError> {
        if !self.state.is_current() {
            return Err(ClaimError::Retired { claim: self.id });
        }
        if held == self.held {
            return Err(self.nothing_changed());
        }
        self.next(at, held, self.tags.clone(), self.state.clone())
    }

    /// The next version, with `tags` in place of the present tags.
    ///
    /// # Errors
    ///
    /// [`ClaimError::NothingChanged`] when the tags are the same, or
    /// [`ClaimError::Version`].
    pub fn retagged(&self, at: Timestamp, tags: BTreeSet<Label>) -> Result<Claim, ClaimError> {
        if tags == self.tags {
            return Err(self.nothing_changed());
        }
        self.next(at, self.held.clone(), tags, self.state.clone())
    }

    /// The next version, retired for `reason`, replaced by `into` if named.
    ///
    /// # Errors
    ///
    /// [`ClaimError::AlreadyRetired`], [`ClaimError::RetiredIntoItself`], or
    /// [`ClaimError::Version`].
    pub fn retired(
        &self,
        at: Timestamp,
        reason: Reason,
        into: Option<ClaimId>,
    ) -> Result<Claim, ClaimError> {
        if !self.state.is_current() {
            return Err(ClaimError::AlreadyRetired { claim: self.id });
        }
        let state = ClaimState::Retired(Retirement::new(reason, into));
        check_not_into_itself(self.id, &state)?;
        self.next(at, self.held.clone(), self.tags.clone(), state)
    }

    /// The next version, current again; the replacement link is dropped.
    ///
    /// # Errors
    ///
    /// [`ClaimError::NotRetired`] when current, or [`ClaimError::Version`].
    pub fn reinstated(&self, at: Timestamp) -> Result<Claim, ClaimError> {
        if self.state.is_current() {
            return Err(ClaimError::NotRetired { claim: self.id });
        }
        self.next(
            at,
            self.held.clone(),
            self.tags.clone(),
            ClaimState::Current,
        )
    }

    fn next(
        &self,
        at: Timestamp,
        held: Held,
        tags: BTreeSet<Label>,
        state: ClaimState,
    ) -> Result<Claim, ClaimError> {
        Ok(Claim {
            id: self.id,
            version: self.version.next()?,
            at,
            held,
            tags,
            state,
        })
    }

    const fn nothing_changed(&self) -> ClaimError {
        ClaimError::NothingChanged { claim: self.id }
    }

    /// What this version changed compared with `earlier`, derived by
    /// comparison; empty when they hold, tag and stand the same.
    #[must_use]
    pub fn changes_from(&self, earlier: &Claim) -> BTreeSet<ChangeKind> {
        let mut changes = BTreeSet::new();
        if self.held != earlier.held {
            changes.insert(ChangeKind::Held);
        }
        if self.tags != earlier.tags {
            changes.insert(ChangeKind::Tags);
        }
        if self.state != earlier.state {
            changes.insert(ChangeKind::State);
        }
        changes
    }

    /// The identity, shared by all versions.
    #[must_use]
    pub const fn id(&self) -> ClaimId {
        self.id
    }

    /// The number of this version.
    #[must_use]
    pub const fn version(&self) -> Version {
        self.version
    }

    /// When this version was written.
    #[must_use]
    pub const fn at(&self) -> Timestamp {
        self.at
    }

    /// What this version holds.
    #[must_use]
    pub const fn held(&self) -> &Held {
        &self.held
    }

    /// The tags of this version.
    #[must_use]
    pub const fn tags(&self) -> &BTreeSet<Label> {
        &self.tags
    }

    /// The state of this version.
    #[must_use]
    pub const fn state(&self) -> &ClaimState {
        &self.state
    }
}

fn check_not_into_itself(id: ClaimId, state: &ClaimState) -> Result<(), ClaimError> {
    match state.retirement().and_then(Retirement::into) {
        Some(into) if into == id => Err(ClaimError::RetiredIntoItself { claim: id }),
        _ => Ok(()),
    }
}

/// Checks that the replacement named for a retirement is in the ledger,
/// given the ids of the claims it holds.
///
/// # Errors
///
/// [`ClaimError::UnknownClaim`] when `into` is not among `known_claims`.
pub fn check_replacement_known(
    into: ClaimId,
    known_claims: &BTreeSet<ClaimId>,
) -> Result<(), ClaimError> {
    if known_claims.contains(&into) {
        Ok(())
    } else {
        Err(ClaimError::UnknownClaim { missing: into })
    }
}

/// Checks that `id` may be retired into `into`: following the replacements
/// from `into` through the given latest versions must not reach `id`. It
/// stops on a claim not given, on a claim that is current or retired with no
/// replacement, and on a cycle already present that does not pass through
/// `id`, so it terminates on any input.
///
/// # Errors
///
/// [`ClaimError::ReplacementCycle`] when the walk reaches `id` (also when
/// `into` is `id`).
pub fn check_replacement_acyclic<'a>(
    claims: impl IntoIterator<Item = &'a Claim>,
    id: ClaimId,
    into: ClaimId,
) -> Result<(), ClaimError> {
    let links: BTreeMap<ClaimId, Option<ClaimId>> = claims
        .into_iter()
        .map(|claim| {
            (
                claim.id(),
                claim.state().retirement().and_then(Retirement::into),
            )
        })
        .collect();
    let mut seen = BTreeSet::new();
    let mut current = Some(into);
    while let Some(step) = current {
        if step == id {
            return Err(ClaimError::ReplacementCycle { claim: id, into });
        }
        if !seen.insert(step) {
            break;
        }
        current = links.get(&step).copied().flatten();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ms: i64) -> Timestamp {
        Timestamp::from_millis(ms).unwrap()
    }

    fn held(body: &str) -> Held {
        Held::new(
            BTreeSet::new(),
            BTreeSet::from([SubjectId::from_u128(1)]),
            None,
            Body::new(body).unwrap(),
            BTreeSet::new(),
        )
        .unwrap()
    }

    fn claim() -> Claim {
        Claim::write(
            ClaimId::from_u128(10),
            at(1),
            held("first"),
            BTreeSet::new(),
        )
    }

    fn reason() -> Reason {
        Reason::new("it no longer holds").unwrap()
    }

    #[test]
    fn held_needs_a_subject() {
        assert_eq!(
            Held::new(
                BTreeSet::new(),
                BTreeSet::new(),
                None,
                Body::new("b").unwrap(),
                BTreeSet::new()
            ),
            Err(ClaimError::NoSubject)
        );
    }

    #[test]
    fn held_accessors_and_ground_affairs() {
        let pointer = Pointer::new(crate::domain::PointerKind::Url, "https://example.org").unwrap();
        let h = Held::new(
            BTreeSet::from([Classification::new(
                Label::new("kind").unwrap(),
                Label::new("decision").unwrap(),
            )]),
            BTreeSet::from([SubjectId::from_u128(1)]),
            Some(Title::new("t").unwrap()),
            Body::new("b").unwrap(),
            BTreeSet::from([
                Ground::Affair(AffairId::from_u128(5)),
                Ground::Pointer(pointer),
            ]),
        )
        .unwrap();
        assert_eq!(h.classifications().len(), 1);
        assert_eq!(h.title().map(Title::as_str), Some("t"));
        assert_eq!(h.body().as_str(), "b");
        assert_eq!(h.grounds().len(), 2);
        assert_eq!(
            h.ground_affairs().collect::<Vec<_>>(),
            [AffairId::from_u128(5)]
        );
    }

    #[test]
    fn write_is_current_version_one() {
        let c = claim();
        assert_eq!(c.version(), Version::FIRST);
        assert!(c.state().is_current());
        assert_eq!(c.at(), at(1));
        assert_eq!(c.id(), ClaimId::from_u128(10));
        assert!(c.tags().is_empty());
        assert_eq!(c.held(), &held("first"));
    }

    #[test]
    fn reworded() {
        let c = claim();
        let r = c.reworded(at(2), held("second")).unwrap();
        assert_eq!(r.version().get(), 2);
        assert_eq!(r.at(), at(2));
        assert_eq!(r.held().body().as_str(), "second");
        assert_eq!(c.held().body().as_str(), "first");
        assert_eq!(r.changes_from(&c), BTreeSet::from([ChangeKind::Held]));
        assert_eq!(
            r.reworded(at(3), held("second")),
            Err(ClaimError::NothingChanged {
                claim: ClaimId::from_u128(10)
            })
        );
    }

    #[test]
    fn reworded_refused_when_retired() {
        let retired = claim().retired(at(2), reason(), None).unwrap();
        assert_eq!(
            retired.reworded(at(3), held("other")),
            Err(ClaimError::Retired {
                claim: ClaimId::from_u128(10)
            })
        );
    }

    #[test]
    fn retagged_alone_makes_a_version() {
        let c = claim();
        let tags = BTreeSet::from([Label::new("open").unwrap()]);
        let t = c.retagged(at(2), tags.clone()).unwrap();
        assert_eq!(t.version().get(), 2);
        assert_eq!(t.tags(), &tags);
        assert_eq!(t.changes_from(&c), BTreeSet::from([ChangeKind::Tags]));
        assert!(matches!(
            t.retagged(at(3), tags),
            Err(ClaimError::NothingChanged { .. })
        ));
    }

    #[test]
    fn retired_and_reinstated() {
        let c = claim();
        let into = ClaimId::from_u128(11);
        let r = c.retired(at(2), reason(), Some(into)).unwrap();
        let retirement = r.state().retirement().unwrap();
        assert_eq!(retirement.reason(), &reason());
        assert_eq!(retirement.into(), Some(into));
        assert_eq!(r.changes_from(&c), BTreeSet::from([ChangeKind::State]));
        assert_eq!(
            r.retired(at(3), reason(), None),
            Err(ClaimError::AlreadyRetired {
                claim: ClaimId::from_u128(10)
            })
        );
        let back = r.reinstated(at(3)).unwrap();
        assert_eq!(back.state(), &ClaimState::Current);
        assert_eq!(back.version().get(), 3);
        assert_eq!(
            back.reinstated(at(4)),
            Err(ClaimError::NotRetired {
                claim: ClaimId::from_u128(10)
            })
        );
    }

    #[test]
    fn retired_into_itself_is_refused() {
        let c = claim();
        assert_eq!(
            c.retired(at(2), reason(), Some(c.id())),
            Err(ClaimError::RetiredIntoItself { claim: c.id() })
        );
        let state = ClaimState::Retired(Retirement::new(reason(), Some(c.id())));
        assert!(matches!(
            Claim::restore(
                c.id(),
                Version::FIRST,
                at(1),
                held("x"),
                BTreeSet::new(),
                state
            ),
            Err(ClaimError::RetiredIntoItself { .. })
        ));
    }

    #[test]
    fn restore_accepts_a_retired_version() {
        let state = ClaimState::Retired(Retirement::new(reason(), None));
        let c = Claim::restore(
            ClaimId::from_u128(1),
            Version::new(4).unwrap(),
            at(9),
            held("x"),
            BTreeSet::new(),
            state.clone(),
        )
        .unwrap();
        assert_eq!(c.state(), &state);
        assert_eq!(c.version().get(), 4);
    }

    #[test]
    fn changes_from_same_is_empty() {
        let c = claim();
        assert!(c.changes_from(&c).is_empty());
    }

    #[test]
    fn check_grounds_finds_missing() {
        let h = Held::new(
            BTreeSet::new(),
            BTreeSet::from([SubjectId::from_u128(1)]),
            None,
            Body::new("b").unwrap(),
            BTreeSet::from([Ground::Affair(AffairId::from_u128(5))]),
        )
        .unwrap();
        let affairs = BTreeSet::from([AffairId::from_u128(5)]);
        let subjects = BTreeSet::from([SubjectId::from_u128(1)]);
        assert!(check_grounds(&h, &affairs, &subjects).is_ok());
        assert_eq!(
            check_grounds(&h, &BTreeSet::new(), &subjects),
            Err(ClaimError::UnknownAffair {
                missing: AffairId::from_u128(5)
            })
        );
        assert_eq!(
            check_grounds(&h, &affairs, &BTreeSet::new()),
            Err(ClaimError::UnknownSubject {
                missing: SubjectId::from_u128(1)
            })
        );
    }

    /// Claim `n`, retired into `into` when given, else current.
    fn linked(n: u128, into: Option<u128>) -> Claim {
        let current = Claim::write(ClaimId::from_u128(n), at(1), held("x"), BTreeSet::new());
        match into {
            Some(into) => current
                .retired(at(2), reason(), Some(ClaimId::from_u128(into)))
                .unwrap(),
            None => current,
        }
    }

    #[test]
    fn check_replacement_known_finds_missing() {
        let known = BTreeSet::from([ClaimId::from_u128(1)]);
        assert!(check_replacement_known(ClaimId::from_u128(1), &known).is_ok());
        let missing = ClaimId::from_u128(9);
        assert_eq!(
            check_replacement_known(missing, &known),
            Err(ClaimError::UnknownClaim { missing })
        );
        let message = ClaimError::UnknownClaim { missing }.to_string();
        assert!(message.contains("is not in the ledger"), "{message}");
    }

    #[test]
    fn replacement_cycle_is_found() {
        let c = ClaimId::from_u128;
        // 2 is retired into 3, 3 into 4; 4 is current.
        let all = [linked(2, Some(3)), linked(3, Some(4)), linked(4, None)];
        assert!(check_replacement_acyclic(&all, c(1), c(2)).is_ok());
        assert_eq!(
            check_replacement_acyclic(&all, c(4), c(2)),
            Err(ClaimError::ReplacementCycle {
                claim: c(4),
                into: c(2)
            })
        );
        assert!(check_replacement_acyclic(&all, c(2), c(2)).is_err());
        // A claim not given ends the walk.
        assert!(check_replacement_acyclic(&all, c(1), c(9)).is_ok());
    }

    #[test]
    fn replacement_check_terminates_on_existing_cycle() {
        let c = ClaimId::from_u128;
        let all = [linked(2, Some(3)), linked(3, Some(2))];
        assert!(check_replacement_acyclic(&all, c(1), c(2)).is_ok());
        assert!(check_replacement_acyclic(&all, c(3), c(2)).is_err());
    }
}
