//! What became of an affair, derived from the records.
//!
//! A reader of one affair needs to know who was there, what was learnt about
//! it later, and whether anything was ever concluded from it. Nothing here is
//! stored; each function maps a [`Ledger`] to a value.
//!
//! ```text
//!  affair ──periods_of──> periods ──ever attached───> Direct  ┐
//!     └──about──────────────────────────────────────> Hearsay ┴─> present_at
//!  affair <──refs── later affairs                              referred_back_by
//!  affair <──grounds of any version of any claim──             never_stood_on (if none)
//!  affair <──grounds of the latest version──                   claims_standing_on
//!  affairs ──(words)──> affairs_with_word, count_affairs_by_word
//! ```
//!
//! # Rules
//!
//! - Presence: a subject is present at an affair **directly** when it is
//!   attached, in any version, to a period that holds the affair. A subject
//!   the affair is about that was never so attached is present **by
//!   hearsay**. Direct wins: a subject both attached and named is direct. The
//!   placement records tell direct from hearsay; the affair alone cannot.
//!   Every version of the period counts, as every version of a claim counts
//!   for [`never_stood_on`]: an affair does not change, so who was there
//!   must not change when the period's subjects are changed later.
//! - An affair is referred back to by the affairs whose references name it.
//! - An affair has never been stood on when no version of any claim, current
//!   or retired, has ever had it as a ground: the grounds of earlier versions
//!   count.
//! - The claims standing on an affair now are the latest versions whose
//!   latest grounds include it, in any state.
//!
//! On an inconsistent ledger these functions skip what is missing instead of
//! inventing an answer: an affair not in the ledger has no one present, and
//! subjects and periods not in the ledger are left out.
//! [`find`](super::find) names what is missing.
//!
//! This module refuses nothing, so it has no error.

use std::collections::{BTreeMap, BTreeSet};

use super::affair::Affair;
use super::claim::Claim;
use super::derive_period::{ever_attached, periods_of};
use super::id::{AffairId, SubjectId};
use super::ledger::{Ledger, sorted_for_reading};
use super::tagging::Word;

/// How a subject is present at an affair.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Presence {
    /// Attached to a period that holds the affair.
    Direct,
    /// Named by the affair, but not attached to a period that holds it.
    Hearsay,
}

/// The subjects present at this affair, each direct or by hearsay (see the
/// [rule](crate::domain::derive_affair#rules)). Empty when the affair is not
/// in the ledger.
#[must_use]
pub fn present_at(ledger: &Ledger, affair: AffairId) -> BTreeMap<SubjectId, Presence> {
    let mut presence = BTreeMap::new();
    let Some(found) = ledger.affair(affair) else {
        return presence;
    };
    let attached = periods_of(ledger, affair)
        .into_iter()
        .flat_map(|period| ever_attached(ledger, period));
    for subject in attached {
        presence.insert(subject, Presence::Direct);
    }
    for &subject in found.about() {
        presence.entry(subject).or_insert(Presence::Hearsay);
    }
    presence.retain(|subject, _| ledger.subject(*subject).is_some());
    presence
}

/// The affairs whose references name this one, in reading order.
#[must_use]
pub fn referred_back_by(ledger: &Ledger, affair: AffairId) -> Vec<&Affair> {
    sorted_for_reading(
        ledger
            .affairs()
            .values()
            .filter(|other| other.refs().contains(&affair)),
    )
}

/// The affairs that no version of any claim, current or retired, has ever had
/// as a ground, in reading order.
#[must_use]
pub fn never_stood_on(ledger: &Ledger) -> Vec<&Affair> {
    let stood: BTreeSet<AffairId> = ledger
        .claims()
        .values()
        .flat_map(|history| history.versions())
        .flat_map(|claim| claim.held().ground_affairs())
        .collect();
    sorted_for_reading(
        ledger
            .affairs()
            .values()
            .filter(|affair| !stood.contains(&affair.id())),
    )
}

/// The affairs that carry `word`, in reading order.
#[must_use]
pub fn affairs_with_word<'a>(ledger: &'a Ledger, word: &Word) -> Vec<&'a Affair> {
    sorted_for_reading(
        ledger
            .affairs()
            .values()
            .filter(|affair| affair.words().contains(word)),
    )
}

/// How many affairs carry each word.
#[must_use]
pub fn count_affairs_by_word(ledger: &Ledger) -> BTreeMap<Word, usize> {
    let mut counts = BTreeMap::new();
    for affair in ledger.affairs().values() {
        for word in affair.words() {
            *counts.entry(word.clone()).or_insert(0) += 1;
        }
    }
    counts
}

/// The latest versions of the claims whose latest grounds include this
/// affair, by claim id.
#[must_use]
pub fn claims_standing_on(ledger: &Ledger, affair: AffairId) -> Vec<&Claim> {
    ledger
        .latest_claims()
        .filter(|claim| claim.held().ground_affairs().any(|ground| ground == affair))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Reason;
    use crate::domain::ledger::tests::{
        affair, aid, cid, claim, held, ledger_of, period, placement, sid, subject, ts,
    };

    fn ids(affairs: &[&Affair]) -> Vec<AffairId> {
        affairs.iter().map(|affair| affair.id()).collect()
    }

    #[test]
    fn presence_direct_and_hearsay() {
        // Affair 1 is about 1 and 2 and held by period 1, which has 2 and 3
        // attached. Subject 4 is named but not in the ledger.
        let ledger = ledger_of(
            vec![affair(1, &[1, 2, 4], &[])],
            vec![placement(1, 1, 1)],
            vec![],
            vec![period(1, "P", &[2, 3], None)],
            vec![subject(1, "A"), subject(2, "B"), subject(3, "C")],
        );
        let presence = present_at(&ledger, aid(1));
        assert_eq!(
            presence,
            BTreeMap::from([
                (sid(1), Presence::Hearsay),
                (sid(2), Presence::Direct),
                (sid(3), Presence::Direct),
            ])
        );
        assert!(present_at(&ledger, aid(9)).is_empty());
    }

    #[test]
    fn presence_counts_every_version_of_the_period() {
        // Subject 2 was attached when the period was made and taken off
        // later: who was there does not change with the later version.
        let first = period(1, "P", &[2], None);
        let later = first.with_subjects(BTreeSet::from([sid(3)])).unwrap();
        let ledger = ledger_of(
            vec![affair(1, &[2], &[])],
            vec![placement(1, 1, 1)],
            vec![],
            vec![first, later],
            vec![subject(2, "B"), subject(3, "C")],
        );
        assert_eq!(
            present_at(&ledger, aid(1)),
            BTreeMap::from([(sid(2), Presence::Direct), (sid(3), Presence::Direct)])
        );
    }

    #[test]
    fn referred_back_by_in_reading_order() {
        let ledger = ledger_of(
            vec![
                affair(1, &[], &[]),
                affair(3, &[], &[1]),
                affair(2, &[], &[1]),
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        );
        assert_eq!(ids(&referred_back_by(&ledger, aid(1))), [aid(2), aid(3)]);
        assert!(referred_back_by(&ledger, aid(2)).is_empty());
    }

    #[test]
    fn never_stood_on_counts_every_version_and_state() {
        // Claim 1 stood on affair 1 in version 1, then on affair 2; claim 2
        // stands on affair 3 and is retired.
        let c1 = claim(1, &[1], &[1]);
        let c1b = c1.reworded(ts(2), held(&[1], &[2])).unwrap();
        let c2 = claim(2, &[1], &[3]);
        let c2b = c2
            .retired(ts(2), Reason::new("wrong").unwrap(), None)
            .unwrap();
        let ledger = ledger_of(
            vec![
                affair(1, &[], &[]),
                affair(2, &[], &[]),
                affair(3, &[], &[]),
                affair(4, &[], &[]),
            ],
            vec![],
            vec![c1, c1b.clone(), c2, c2b.clone()],
            vec![],
            vec![],
        );
        assert_eq!(ids(&never_stood_on(&ledger)), [aid(4)]);
        let on_two: Vec<_> = claims_standing_on(&ledger, aid(2))
            .into_iter()
            .map(Claim::id)
            .collect();
        assert_eq!(on_two, [cid(1)]);
        assert!(claims_standing_on(&ledger, aid(1)).is_empty());
        assert_eq!(claims_standing_on(&ledger, aid(3)), [&c2b]);
        assert_eq!(claims_standing_on(&ledger, aid(2)), [&c1b]);
    }

    #[test]
    fn affairs_by_word_in_reading_order_and_counted() {
        let word = |kind: &str, text: &str| {
            Word::new(
                crate::domain::Label::new(kind).unwrap(),
                crate::domain::WordText::new(text).unwrap(),
            )
        };
        let north = word("place", "north");
        let south = word("place", "south");
        let with_words = |n: u128, words: &[&Word]| {
            let plain = affair(n, &[], &[]);
            Affair::restore(crate::domain::AffairDraft {
                id: plain.id(),
                body: plain.body().clone(),
                about: BTreeSet::new(),
                words: words.iter().map(|&w| w.clone()).collect(),
                refs: BTreeSet::new(),
                at: plain.at(),
                on: None,
                sources: BTreeSet::new(),
            })
            .unwrap()
        };
        let ledger = ledger_of(
            vec![
                with_words(3, &[&north]),
                with_words(1, &[&north, &south]),
                with_words(2, &[]),
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        );
        assert_eq!(ids(&affairs_with_word(&ledger, &north)), [aid(1), aid(3)]);
        assert_eq!(ids(&affairs_with_word(&ledger, &south)), [aid(1)]);
        assert_eq!(
            count_affairs_by_word(&ledger),
            BTreeMap::from([(north, 2), (south, 1)])
        );
    }
}
