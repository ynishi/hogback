//! Writing a claim, changing it, and replacing it by another.
//!
//! The writer can change their mind about a claim in two ways: a new version
//! of the same claim ([`change_claim`] with [`ClaimChange::Reword`]), or a new
//! claim with the old one retired into it ([`replace_claim`]). Both are here.
//!
//! ```text
//!  write_claim(store, clock, ids, NewClaim)
//!    store.read(); check_grounds(held, known affairs, known subjects)
//!    Claim::write(ids.claim(), clock.now(), held, tags) ──> Shelf::add_version (v1)
//!
//!  change_claim(store, clock, ChangeClaim { claim, expected, change })
//!    store.read(); latest version of claim ......... none: NoSuchClaim
//!    latest == expected ............................ else Stale
//!    Reword    ── check_grounds, Claim::reworded
//!    Retag     ── Claim::retagged
//!    Retire    ── check_replacement_known, Claim::retired, check_replacement_acyclic
//!    Reinstate ── Claim::reinstated (the replacement link is dropped)
//!    ── nothing written up to here ──
//!    Shelf::add_version (v n+1) .................... clash: StoreError::VersionClash
//!
//!  replace_claim(store, clock, ids, Replace { old, expected, reason, new })
//!    store.read(); old at expected; check_grounds(new)
//!    new claim (v1) and old.retired(into: new) both built;
//!    check_replacement_acyclic over the latest claims and the new one
//!    Shelf::add_version(new) ....................... fails: Store, nothing written
//!    Shelf::add_version(old retired) ............... fails: PartlyReplaced
//! ```
//!
//! # Invariants
//!
//! - Every check is made before anything is written; a refused call writes
//!   nothing.
//! - A change names the version it was decided on (`expected`). It is refused
//!   with [`UseCaseError::Stale`] when the ledger read holds a later one, and
//!   the [`Shelf`] refuses it again at write time when
//!   another writer added a version in between: the shelf is the real guard,
//!   the first check gives the clearer message.
//! - A replacement named for a retirement is in the ledger
//!   ([`check_replacement_known`]), is not the claim itself
//!   ([`Claim::retired`]), and does not lead back to it through a chain of
//!   replacements ([`check_replacement_acyclic`]): the rules are the
//!   domain's, checked before the write.
//! - [`replace_claim`] writes the new claim before retiring the old one. If
//!   the store fails between them, the ledger holds two current claims and
//!   no retirement pointing at a claim it lacks: nothing dangles, and
//!   [`UseCaseError::PartlyReplaced`] names both so the caller can retire the
//!   old one with [`change_claim`].
//! - One call asks the [`Clock`] once; a replacement and its retirement carry
//!   the same time.
//! - Inconsistencies elsewhere in the ledger do not stop a write; see the
//!   [rule](crate::app#a-write-on-an-inconsistent-ledger).
//!
//! # Errors
//!
//! - [`UseCaseError::NoSuchClaim`]: the claim changed is not in the ledger.
//! - [`UseCaseError::Stale`]: `expected` is not the latest version. Read the
//!   claim again and decide again.
//! - [`UseCaseError::Claim`]: the domain refused (a ground, subject or
//!   replacement that is not in the ledger, rewording a retired claim,
//!   retiring a retired one, reinstating a current one, retiring into itself
//!   or into a chain that leads back to it, a change that changes nothing).
//!   A replacement not in the ledger is written first, or
//!   [`replace_claim`] writes it and retires into it in one call.
//! - [`UseCaseError::Store`]: the store refused or failed before anything was
//!   written; a version clash means another writer came first.
//! - [`UseCaseError::PartlyReplaced`]: see the invariants above.

use std::collections::BTreeSet;

use crate::domain::{
    AggregateRef, Claim, ClaimId, Held, Label, Ledger, Reason, Timestamp, Version, check_grounds,
    check_replacement_acyclic, check_replacement_known,
};

use super::error::UseCaseError;
use super::guard::at_version;
use super::ports::{Clock, Ids, Shelf, Store};

/// A claim to write. The caller builds [`Held`] with [`Held::new`], which
/// refuses a claim about no subject.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewClaim {
    /// What the claim holds.
    pub held: Held,
    /// Its tags.
    pub tags: BTreeSet<Label>,
}

/// One change to a claim; each makes the next version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaimChange {
    /// Hold `Held` instead of what it holds now. Only a current claim.
    Reword(Held),
    /// Carry these tags in place of the present ones. Any state.
    Retag(BTreeSet<Label>),
    /// Retire it for a reason, replaced by `into` if named.
    Retire {
        /// Why it is retired.
        reason: Reason,
        /// The claim that replaces it, already in the ledger.
        into: Option<ClaimId>,
    },
    /// Make a retired claim current again; its replacement link is dropped.
    Reinstate,
}

/// A change to a claim, and the version it was decided on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeClaim {
    /// The claim.
    pub claim: ClaimId,
    /// The version the caller read; the change is refused when the latest
    /// differs.
    pub expected: Version,
    /// The change.
    pub change: ClaimChange,
}

/// A new claim to write, and the claim it replaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replace {
    /// The claim to retire.
    pub old: ClaimId,
    /// The version of `old` the caller read.
    pub expected: Version,
    /// Why `old` is retired.
    pub reason: Reason,
    /// The claim that replaces it.
    pub new: NewClaim,
}

/// What [`replace_claim`] wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replaced {
    /// The new claim, version 1, current.
    pub new: Claim,
    /// The next version of the old claim, retired into the new one.
    pub old: Claim,
}

/// Writes a new claim, current, at version 1.
///
/// # Errors
///
/// See the [module doc](crate::app::claim#errors).
pub fn write_claim<S: Store, C: Clock, I: Ids>(
    store: &S,
    clock: &C,
    ids: &I,
    input: NewClaim,
) -> Result<Claim, UseCaseError> {
    let ledger = store.read()?.ledger;
    let claim = new_claim(&ledger, ids.claim(), clock.now(), input)?;
    <S as Shelf<Claim>>::add_version(store, &claim)?;
    Ok(claim)
}

/// Adds the next version of a claim, made by one change.
///
/// # Errors
///
/// See the [module doc](crate::app::claim#errors).
pub fn change_claim<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    input: ChangeClaim,
) -> Result<Claim, UseCaseError> {
    let ledger = store.read()?.ledger;
    let present = at_version(
        ledger.latest_claim(input.claim),
        AggregateRef::Claim(input.claim),
        input.expected,
    )?;
    let next = next_claim(&ledger, present, clock.now(), input.change)?;
    <S as Shelf<Claim>>::add_version(store, &next)?;
    Ok(next)
}

/// Writes a new claim and retires the old one into it: the new claim first,
/// then the retirement.
///
/// # Errors
///
/// See the [module doc](crate::app::claim#errors).
pub fn replace_claim<S: Store, C: Clock, I: Ids>(
    store: &S,
    clock: &C,
    ids: &I,
    input: Replace,
) -> Result<Replaced, UseCaseError> {
    let ledger = store.read()?.ledger;
    let present = at_version(
        ledger.latest_claim(input.old),
        AggregateRef::Claim(input.old),
        input.expected,
    )?;
    let at = clock.now();
    let new = new_claim(&ledger, ids.claim(), at, input.new)?;
    let old = present.retired(at, input.reason, Some(new.id()))?;
    // A fresh claim leads nowhere, so this holds; the rule is checked all
    // the same, in the one place it is kept.
    check_replacement_acyclic(
        ledger.latest_claims().chain(std::iter::once(&new)),
        old.id(),
        new.id(),
    )?;
    <S as Shelf<Claim>>::add_version(store, &new)?;
    <S as Shelf<Claim>>::add_version(store, &old).map_err(|cause| {
        UseCaseError::PartlyReplaced {
            old: old.id(),
            new: new.id(),
            cause,
        }
    })?;
    Ok(Replaced { new, old })
}

/// Version 1 of a new claim, once its grounds and subjects are known.
fn new_claim(
    ledger: &Ledger,
    id: ClaimId,
    at: Timestamp,
    input: NewClaim,
) -> Result<Claim, UseCaseError> {
    check_grounds(
        &input.held,
        &ledger.known_affairs(),
        &ledger.known_subjects(),
    )?;
    Ok(Claim::write(id, at, input.held, input.tags))
}

/// The next version of `present`, made by `change`.
fn next_claim(
    ledger: &Ledger,
    present: &Claim,
    at: Timestamp,
    change: ClaimChange,
) -> Result<Claim, UseCaseError> {
    let next = match change {
        ClaimChange::Reword(held) => {
            check_grounds(&held, &ledger.known_affairs(), &ledger.known_subjects())?;
            present.reworded(at, held)?
        }
        ClaimChange::Retag(tags) => present.retagged(at, tags)?,
        ClaimChange::Retire { reason, into } => {
            if let Some(into) = into {
                check_replacement_known(into, &ledger.known_claims())?;
            }
            let next = present.retired(at, reason, into)?;
            if let Some(into) = into {
                check_replacement_acyclic(ledger.latest_claims(), present.id(), into)?;
            }
            next
        }
        ClaimChange::Reinstate => present.reinstated(at)?,
    };
    Ok(next)
}
