//! What a claim replaced, and what holds now, derived from the records.
//!
//! Only a retired claim holds the link to what replaced it (`into`); what a
//! claim replaced, and the claim that holds at the end of a chain of
//! replacements, are derived here. Nothing is stored; each function maps a
//! [`Ledger`] to a value. The filters the read side narrows by are here too.
//!
//! ```text
//!  chain_from(A):
//!   A (retired) ──into──> B (retired) ──into──> C (current)   end: Holds(C)
//!   A (retired, no into)                                       end: EndsRetired(A): its reason is the answer
//!   A (retired) ──into──> X (not in the ledger)                end: Missing(X)
//!   A ──into──> B ──into──> A                                  end: Cycle(A)
//!
//!  replaced_by_this(C):  every claim whose latest state is retired into C
//! ```
//!
//! # Rules
//!
//! - Every function reads the latest version of each claim.
//! - Several claims may be retired into one; [`replaced_by_this`] lists them
//!   all, by id.
//! - A chain is followed through claims that are themselves retired, until a
//!   current claim, a retirement with no replacement, a replacement not in the
//!   ledger, or a claim already passed. It always ends.
//! - The scene of a claim's grounds is the union of
//!   [`present_at`] over the affairs its latest version
//!   stands on; a subject present directly at any of them is direct.
//!
//! On an inconsistent ledger these functions do not invent answers: a chain
//! says [`ChainEnd::Missing`] or [`ChainEnd::Cycle`], and an affair or claim
//! that is not there is skipped. [`find`](super::find) names what is missing.
//!
//! This module refuses nothing, so it has no error.

use std::collections::{BTreeMap, BTreeSet};

use super::claim::{Claim, ClaimState};
use super::derive_affair::{Presence, present_at};
use super::id::{ClaimId, SubjectId};
use super::ledger::Ledger;
use super::tagging::Classification;
use super::text::Label;

/// Why a [`Chain`] stopped.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ChainEnd<'a> {
    /// The chain reached a claim that holds now.
    Holds(&'a Claim),
    /// The chain reached a claim retired with no replacement: its reason is
    /// the answer.
    EndsRetired(&'a Claim),
    /// The replacement named by the last step is not in the ledger.
    Missing(ClaimId),
    /// The replacement named by the last step was already passed.
    Cycle(ClaimId),
}

/// The replacements followed from one claim.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chain<'a> {
    steps: Vec<&'a Claim>,
    end: ChainEnd<'a>,
}

impl<'a> Chain<'a> {
    /// The latest version of every claim reached, the starting claim first.
    /// For [`ChainEnd::Holds`] and [`ChainEnd::EndsRetired`] the last step is
    /// the claim the end names.
    #[must_use]
    pub fn steps(&self) -> &[&'a Claim] {
        &self.steps
    }

    /// Why the chain stopped.
    #[must_use]
    pub const fn end(&self) -> ChainEnd<'a> {
        self.end
    }
}

/// The claims whose latest state is retired into this one, by id.
#[must_use]
pub fn replaced_by_this(ledger: &Ledger, claim: ClaimId) -> Vec<&Claim> {
    ledger
        .latest_claims()
        .filter(|other| {
            other
                .state()
                .retirement()
                .is_some_and(|retirement| retirement.into() == Some(claim))
        })
        .collect()
}

/// Follows `into` from this claim to the claim that holds now; `None` only
/// when the starting claim is not in the ledger. It ends on a cycle.
#[must_use]
pub fn chain_from(ledger: &Ledger, claim: ClaimId) -> Option<Chain<'_>> {
    let mut current = ledger.latest_claim(claim)?;
    let mut steps = vec![current];
    let mut seen = BTreeSet::from([claim]);
    let end = loop {
        let into = match current.state() {
            ClaimState::Current => break ChainEnd::Holds(current),
            ClaimState::Retired(retirement) => match retirement.into() {
                None => break ChainEnd::EndsRetired(current),
                Some(into) => into,
            },
        };
        if !seen.insert(into) {
            break ChainEnd::Cycle(into);
        }
        let Some(next) = ledger.latest_claim(into) else {
            break ChainEnd::Missing(into);
        };
        steps.push(next);
        current = next;
    };
    Some(Chain { steps, end })
}

/// The subjects present at the affairs the latest version of this claim
/// stands on; direct at any of them wins over hearsay. Empty when the claim is
/// not in the ledger.
#[must_use]
pub fn scene_of_grounds(ledger: &Ledger, claim: ClaimId) -> BTreeMap<SubjectId, Presence> {
    let mut scene = BTreeMap::new();
    let Some(latest) = ledger.latest_claim(claim) else {
        return scene;
    };
    for affair in latest.held().ground_affairs() {
        for (subject, presence) in present_at(ledger, affair) {
            scene
                .entry(subject)
                .and_modify(|known: &mut Presence| {
                    if presence == Presence::Direct {
                        *known = Presence::Direct;
                    }
                })
                .or_insert(presence);
        }
    }
    scene
}

/// The latest versions of the claims that hold now, by id.
#[must_use]
pub fn current_claims(ledger: &Ledger) -> Vec<&Claim> {
    ledger
        .latest_claims()
        .filter(|claim| claim.state().is_current())
        .collect()
}

/// The latest versions of the retired claims, by id.
#[must_use]
pub fn retired_claims(ledger: &Ledger) -> Vec<&Claim> {
    ledger
        .latest_claims()
        .filter(|claim| !claim.state().is_current())
        .collect()
}

/// The latest versions, in any state, of the claims about this subject, by id.
#[must_use]
pub fn claims_about(ledger: &Ledger, subject: SubjectId) -> Vec<&Claim> {
    ledger
        .latest_claims()
        .filter(|claim| claim.held().about().contains(&subject))
        .collect()
}

/// The latest versions, in any state, of the claims with this
/// classification, by id.
#[must_use]
pub fn claims_classified<'a>(
    ledger: &'a Ledger,
    classification: &Classification,
) -> Vec<&'a Claim> {
    ledger
        .latest_claims()
        .filter(|claim| claim.held().classifications().contains(classification))
        .collect()
}

/// The latest versions, in any state, of the claims with this tag, by id.
#[must_use]
pub fn claims_tagged<'a>(ledger: &'a Ledger, tag: &Label) -> Vec<&'a Claim> {
    ledger
        .latest_claims()
        .filter(|claim| claim.tags().contains(tag))
        .collect()
}

/// How many current claims carry each classification.
#[must_use]
pub fn count_by_classification(ledger: &Ledger) -> BTreeMap<Classification, usize> {
    let mut counts = BTreeMap::new();
    for claim in current_claims(ledger) {
        for classification in claim.held().classifications() {
            *counts.entry(classification.clone()).or_insert(0) += 1;
        }
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ledger::tests::{
        affair, cid, claim, ledger_of, period, placement, sid, subject, ts,
    };
    use crate::domain::{Body, Held, Reason, Version};

    fn reason() -> Reason {
        Reason::new("superseded").unwrap()
    }

    fn retired(n: u128, into: Option<u128>) -> Claim {
        claim(n, &[1], &[])
            .retired(ts(2), reason(), into.map(cid))
            .unwrap()
    }

    fn ledger_with(claims: Vec<Claim>) -> Ledger {
        ledger_of(vec![], vec![], claims, vec![], vec![])
    }

    fn step_ids(chain: &Chain<'_>) -> Vec<ClaimId> {
        chain.steps().iter().map(|c| c.id()).collect()
    }

    #[test]
    fn replaced_by_this_lists_all_by_id() {
        let ledger = ledger_with(vec![
            retired(3, Some(1)),
            retired(2, Some(1)),
            retired(4, None),
            claim(1, &[1], &[]),
        ]);
        let ids: Vec<ClaimId> = replaced_by_this(&ledger, cid(1))
            .into_iter()
            .map(Claim::id)
            .collect();
        assert_eq!(ids, [cid(2), cid(3)]);
        assert!(replaced_by_this(&ledger, cid(4)).is_empty());
    }

    #[test]
    fn replaced_by_this_reads_latest_state() {
        let r = retired(2, Some(1));
        let back = r.reinstated(ts(3)).unwrap();
        let ledger = ledger_with(vec![claim(1, &[1], &[]), r, back]);
        assert!(replaced_by_this(&ledger, cid(1)).is_empty());
    }

    #[test]
    fn chain_reaches_the_claim_that_holds() {
        let c = claim(3, &[1], &[]);
        let ledger = ledger_with(vec![retired(1, Some(2)), retired(2, Some(3)), c.clone()]);
        let chain = chain_from(&ledger, cid(1)).unwrap();
        assert_eq!(step_ids(&chain), [cid(1), cid(2), cid(3)]);
        assert_eq!(chain.end(), ChainEnd::Holds(&c));
        let own = chain_from(&ledger, cid(3)).unwrap();
        assert_eq!(step_ids(&own), [cid(3)]);
        assert!(chain_from(&ledger, cid(9)).is_none());
    }

    #[test]
    fn chain_ends_retired_with_its_reason() {
        let last = retired(2, None);
        let ledger = ledger_with(vec![retired(1, Some(2)), last.clone()]);
        let chain = chain_from(&ledger, cid(1)).unwrap();
        assert_eq!(chain.end(), ChainEnd::EndsRetired(&last));
        let ChainEnd::EndsRetired(end) = chain.end() else {
            panic!("expected a retired end");
        };
        assert_eq!(end.state().retirement().unwrap().reason(), &reason());
    }

    #[test]
    fn chain_says_missing() {
        let ledger = ledger_with(vec![retired(1, Some(7))]);
        let chain = chain_from(&ledger, cid(1)).unwrap();
        assert_eq!(chain.end(), ChainEnd::Missing(cid(7)));
        assert_eq!(step_ids(&chain), [cid(1)]);
    }

    #[test]
    fn chain_ends_on_cycle() {
        let ledger = ledger_with(vec![retired(1, Some(2)), retired(2, Some(1))]);
        let chain = chain_from(&ledger, cid(1)).unwrap();
        assert_eq!(chain.end(), ChainEnd::Cycle(cid(1)));
        assert_eq!(step_ids(&chain), [cid(1), cid(2)]);
    }

    #[test]
    fn scene_of_grounds_direct_wins() {
        // Affair 1 is held by period 1 (subject 1 attached) and is about 2;
        // affair 2 is held by nothing and is about 1 and 3.
        let ledger = ledger_of(
            vec![affair(1, &[2], &[]), affair(2, &[1, 3], &[])],
            vec![placement(1, 1, 1)],
            vec![claim(1, &[1], &[1, 2])],
            vec![period(1, "P", &[1], None)],
            vec![subject(1, "A"), subject(2, "B"), subject(3, "C")],
        );
        assert_eq!(
            scene_of_grounds(&ledger, cid(1)),
            BTreeMap::from([
                (sid(1), Presence::Direct),
                (sid(2), Presence::Hearsay),
                (sid(3), Presence::Hearsay),
            ])
        );
        assert!(scene_of_grounds(&ledger, cid(9)).is_empty());
    }

    #[test]
    fn filters_and_counts() {
        let kind = Classification::new(Label::new("kind").unwrap(), Label::new("rule").unwrap());
        let tag = Label::new("open").unwrap();
        let classified = Claim::restore(
            cid(1),
            Version::FIRST,
            ts(1),
            Held::new(
                BTreeSet::from([kind.clone()]),
                BTreeSet::from([sid(1)]),
                None,
                Body::new("b").unwrap(),
                BTreeSet::new(),
            )
            .unwrap(),
            BTreeSet::from([tag.clone()]),
            ClaimState::Current,
        )
        .unwrap();
        let retired_classified = classified.retired(ts(2), reason(), None).unwrap();
        let retired_one = Claim::restore(
            cid(2),
            Version::FIRST,
            ts(1),
            retired_classified.held().clone(),
            BTreeSet::new(),
            retired_classified.state().clone(),
        )
        .unwrap();
        let ledger = ledger_with(vec![classified, retired_one, claim(3, &[2], &[])]);
        let ids = |claims: Vec<&Claim>| claims.into_iter().map(Claim::id).collect::<Vec<_>>();
        assert_eq!(ids(current_claims(&ledger)), [cid(1), cid(3)]);
        assert_eq!(ids(retired_claims(&ledger)), [cid(2)]);
        assert_eq!(ids(claims_about(&ledger, sid(1))), [cid(1), cid(2)]);
        assert_eq!(ids(claims_about(&ledger, sid(2))), [cid(3)]);
        assert_eq!(ids(claims_classified(&ledger, &kind)), [cid(1), cid(2)]);
        assert_eq!(ids(claims_tagged(&ledger, &tag)), [cid(1)]);
        assert_eq!(
            count_by_classification(&ledger),
            BTreeMap::from([(kind, 1)])
        );
    }
}
