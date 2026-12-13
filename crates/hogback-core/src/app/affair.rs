//! Writing an affair, and placing an affair in periods.
//!
//! An affair is written once, together with the periods it is placed in. The
//! periods are named in the call and may be none: there is no default, and
//! nothing here or in the domain keeps a "current period".
//!
//! ```text
//!  write_affair(store, clock, ids, NewAffair)
//!    store.read() ──> Ledger
//!    clock.now() once; ids.affair(); ids.placement() per period
//!    Affair::write(draft, known affairs, known subjects)  else AffairError
//!    check_placement_refs per placement ............. else PlacementError
//!    ── nothing written up to here ──
//!    Journal::append_affair ......................... fails: Store, nothing written
//!    Journal::append_placement, one per period ....... fails: PartlyPlaced
//!    ──> Written { affair, placements }
//!
//!  place_affair(store, clock, ids, Placing)
//!    store.read(); the affair is in the ledger ...... else NoSuchAffair
//!    clock.now() once; ids.placement() per period
//!    check_placement_refs per placement ............. else PlacementError
//!    Journal::append_placement, one per period ....... first fails: Store;
//!                                                       a later one: PartlyPlaced
//! ```
//!
//! # Invariants
//!
//! - Every reference, subject and period is checked before anything is
//!   written; a refused call writes nothing.
//! - The affair is appended before its placements, so a placement never
//!   refers to an affair the store does not hold. If the store fails between
//!   them, the affair is in the ledger and in the periods placed before the
//!   failure; [`UseCaseError::PartlyPlaced`] names the placements written and
//!   the periods left out, and [`place_affair`] finishes the job. A failure
//!   before the call wrote anything is [`UseCaseError::Store`].
//! - The affair and its placements carry one time of writing, asked of the
//!   [`Clock`] once.
//! - Placing an affair in a period it is already in writes another placement;
//!   the derivations count it once (see [`crate::domain::placement`]).
//! - Inconsistencies elsewhere in the ledger do not stop a write; see the
//!   [rule](crate::app#a-write-on-an-inconsistent-ledger).
//!
//! # Errors
//!
//! - [`UseCaseError::Placement`]: a period named is not in the ledger
//!   ([`PlacementError::UnknownPeriod`](crate::domain::PlacementError::UnknownPeriod)).
//!   Make it first, or correct the id.
//! - [`UseCaseError::NoSuchAffair`]: placing an affair the ledger does not
//!   hold. Write it first, or correct the id.
//! - [`UseCaseError::Affair`]: the domain refused the affair (a reference to
//!   itself, to an affair or a subject that does not exist).
//! - [`UseCaseError::Store`]: the store refused or failed before anything was
//!   written.
//! - [`UseCaseError::PartlyPlaced`]: see the invariants above.

use std::collections::BTreeSet;

use crate::domain::{
    Affair, AffairDraft, AffairId, Body, OccurredOn, PeriodId, Placement, Source, SubjectId,
    Timestamp, Word, check_placement_refs,
};

use super::error::UseCaseError;
use super::guard::{Before, append_placements, check_affair_known};
use super::ports::{Clock, Ids, Store};

/// An affair to write, and the periods to place it in. The time of writing
/// and the ids come from the ports, not from here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewAffair {
    /// What happened, in the writer's words.
    pub body: Body,
    /// The subjects it is about; may be empty.
    pub about: BTreeSet<SubjectId>,
    /// Words attached to it.
    pub words: BTreeSet<Word>,
    /// Earlier affairs it refers back to.
    pub refs: BTreeSet<AffairId>,
    /// The day it happened, if said.
    pub on: Option<OccurredOn>,
    /// Where it comes from.
    pub sources: BTreeSet<Source>,
    /// The periods to place it in; may be empty.
    pub periods: BTreeSet<PeriodId>,
}

/// An affair as written, with its placements in period order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    /// The affair.
    pub affair: Affair,
    /// One placement per period named, in period id order.
    pub placements: Vec<Placement>,
}

/// An affair already in the ledger, and further periods to place it in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placing {
    /// The affair.
    pub affair: AffairId,
    /// The periods to place it in; an empty set writes nothing.
    pub periods: BTreeSet<PeriodId>,
}

/// Writes an affair and places it in the periods named.
///
/// # Errors
///
/// See the [module doc](crate::app::affair#errors).
pub fn write_affair<S: Store, C: Clock, I: Ids>(
    store: &S,
    clock: &C,
    ids: &I,
    input: NewAffair,
) -> Result<Written, UseCaseError> {
    let ledger = store.read()?.ledger;
    let at = clock.now();
    let draft = AffairDraft {
        id: ids.affair(),
        body: input.body,
        about: input.about,
        words: input.words,
        refs: input.refs,
        at,
        on: input.on,
        sources: input.sources,
    };
    let mut known_affairs = ledger.known_affairs();
    let affair = Affair::write(draft, &known_affairs, &ledger.known_subjects())?;
    let placements = placements_of(ids, affair.id(), &input.periods, at);
    // The affair written by this call is there when its placements are.
    known_affairs.insert(affair.id());
    check_placements(&placements, &ledger.known_periods(), &known_affairs)?;
    store.append_affair(&affair)?;
    append_placements(store, affair.id(), &placements, Before::TheAffair)?;
    Ok(Written { affair, placements })
}

/// Places an affair already in the ledger in further periods, and returns the
/// placements written, in period id order.
///
/// # Errors
///
/// See the [module doc](crate::app::affair#errors).
pub fn place_affair<S: Store, C: Clock, I: Ids>(
    store: &S,
    clock: &C,
    ids: &I,
    input: Placing,
) -> Result<Vec<Placement>, UseCaseError> {
    let ledger = store.read()?.ledger;
    check_affair_known(&ledger, input.affair)?;
    let placements = placements_of(ids, input.affair, &input.periods, clock.now());
    check_placements(
        &placements,
        &ledger.known_periods(),
        &ledger.known_affairs(),
    )?;
    append_placements(store, input.affair, &placements, Before::Nothing)?;
    Ok(placements)
}

/// Checks the period and the affair of every placement against the ids the
/// ledger holds, through the domain's rule.
fn check_placements(
    placements: &[Placement],
    known_periods: &BTreeSet<PeriodId>,
    known_affairs: &BTreeSet<AffairId>,
) -> Result<(), UseCaseError> {
    for placement in placements {
        check_placement_refs(
            placement.period(),
            placement.affair(),
            known_periods,
            known_affairs,
        )?;
    }
    Ok(())
}

/// One new placement of `affair` per period, all at `at`.
fn placements_of<I: Ids>(
    ids: &I,
    affair: AffairId,
    periods: &BTreeSet<PeriodId>,
    at: Timestamp,
) -> Vec<Placement> {
    periods
        .iter()
        .map(|&period| Placement::new(ids.placement(), period, affair, at))
        .collect()
}
