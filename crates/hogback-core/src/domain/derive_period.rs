//! What a period holds, spans and shows, derived from the records.
//!
//! A stored answer that can be computed from the records is a second copy,
//! and the two come to disagree; so nothing here is stored. Each function maps
//! a [`Ledger`] to a value.
//!
//! ```text
//!  placements ──(period)──> held_affairs ──> span      earliest..latest day
//!                                │      └──> scene     + subjects of the period
//!                                └─refs of others──> looked_back_by
//!  latest periods ──(state Open)──> open_periods (+ the chain of wider periods)
//!                 ──(within)──────> wider_chain (outward), inner_periods (one step in)
//!                 ──(name key)────> periods_by_name; periods_with_word
//!  placements ──(affair)──> periods_of
//! ```
//!
//! # Rules
//!
//! - A period holds the affairs placed in it, each once however often it was
//!   placed, in [reading order](super::time#reading-order).
//! - A wider period does not hold what the periods within it hold:
//!   [`held_affairs`] counts only the period's own placements.
//!   [`held_affairs_with_inner`] is the separate question that includes them.
//! - The span of a period runs from the earliest day any held affair can mean
//!   to the latest; an affair that says no day counts by the UTC day it was
//!   written. A period that holds nothing has no span.
//! - The scene of a period is the subjects attached to it in any of its
//!   versions together with the subjects its held affairs are about. Every
//!   version counts, so that changing a period's subjects later does not
//!   change who was there.
//! - An affair looks back at a period when the period does not hold it and it
//!   refers to an affair the period holds.
//! - A period is open now when its latest version is open. Any number may be.
//! - A period stores no date. When it happened is the span of its affairs,
//!   those of the periods within it included ([`span_with_inner`]).
//! - Listings of periods are ordered by name key, then id; the periods
//!   directly within one are ordered by id. [`periods_in_time`] is the other
//!   order: every period once, by when its affairs happened, each followed by
//!   the periods within it. It is how the course of a ledger is read.
//!
//! On an inconsistent ledger these functions skip what is missing instead of
//! inventing an answer: a placement whose affair or period is not in the
//! ledger is ignored, so a period that is not in the ledger holds nothing, and
//! a chain of wider periods stops at a period that is not there.
//! [`find`](super::find) names what is missing.
//!
//! This module refuses nothing, so it has no error.

use std::collections::BTreeSet;

use super::affair::Affair;
use super::id::{AffairId, PeriodId, SubjectId};
use super::ledger::{Ledger, sorted_for_reading};
use super::period::{Period, PeriodState};
use super::tagging::Word;
use super::time::Day;

/// The days a period's affairs cover, from the first to the last. `from` is
/// never after `to`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    from: Day,
    to: Day,
}

impl Span {
    /// The first day.
    #[must_use]
    pub const fn from(self) -> Day {
        self.from
    }

    /// The last day.
    #[must_use]
    pub const fn to(self) -> Day {
        self.to
    }
}

/// A period open now, with the wider periods it lies within.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenPeriod<'a> {
    period: &'a Period,
    within: Vec<&'a Period>,
}

impl<'a> OpenPeriod<'a> {
    /// The latest version of the open period.
    #[must_use]
    pub const fn period(&self) -> &'a Period {
        self.period
    }

    /// The latest versions of the wider periods it lies within, nearest
    /// first. The chain stops at a period not in the ledger and before a
    /// period already in the chain.
    #[must_use]
    pub fn within(&self) -> &[&'a Period] {
        &self.within
    }
}

fn held_ids(ledger: &Ledger, periods: &BTreeSet<PeriodId>) -> BTreeSet<AffairId> {
    ledger
        .placements()
        .iter()
        .filter(|placement| periods.contains(&placement.period()))
        .filter(|placement| ledger.period(placement.period()).is_some())
        .map(|placement| placement.affair())
        .collect()
}

fn affairs_of<'a>(ledger: &'a Ledger, ids: &BTreeSet<AffairId>) -> Vec<&'a Affair> {
    sorted_for_reading(ids.iter().filter_map(|&id| ledger.affair(id)))
}

/// The affairs placed in this period, each once, in reading order. A wider
/// period does not hold what the periods within it hold.
#[must_use]
pub fn held_affairs(ledger: &Ledger, period: PeriodId) -> Vec<&Affair> {
    affairs_of(ledger, &held_ids(ledger, &BTreeSet::from([period])))
}

/// The affairs placed in this period or in any period that lies within it,
/// directly or through others, each once, in reading order.
#[must_use]
pub fn held_affairs_with_inner(ledger: &Ledger, period: PeriodId) -> Vec<&Affair> {
    let mut periods = BTreeSet::from([period]);
    for candidate in ledger.latest_periods() {
        if wider_chain(ledger, candidate.id())
            .iter()
            .any(|wider| wider.id() == period)
        {
            periods.insert(candidate.id());
        }
    }
    affairs_of(ledger, &held_ids(ledger, &periods))
}

/// The span of the affairs this period holds; `None` when it holds none.
#[must_use]
pub fn span(ledger: &Ledger, period: PeriodId) -> Option<Span> {
    let held = held_affairs(ledger, period);
    let from = held.iter().map(|affair| affair.earliest()).min()?;
    let to = held.iter().map(|affair| affair.latest()).max()?;
    Some(Span { from, to })
}

/// The span of the affairs this period holds together with those of every
/// period within it; `None` when none of them holds an affair. This is when
/// the period happened: a period stores no date of its own.
#[must_use]
pub fn span_with_inner(ledger: &Ledger, period: PeriodId) -> Option<Span> {
    let held = held_affairs_with_inner(ledger, period);
    let from = held.iter().map(|affair| affair.earliest()).min()?;
    let to = held.iter().map(|affair| affair.latest()).max()?;
    Some(Span { from, to })
}

/// A period in the course of the ledger: where it lies among the others and
/// when its affairs happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeriodInTime<'a> {
    period: &'a Period,
    depth: usize,
    span: Option<Span>,
}

impl<'a> PeriodInTime<'a> {
    /// The latest version of the period.
    #[must_use]
    pub const fn period(&self) -> &'a Period {
        self.period
    }

    /// How many periods it lies within, one inside the other: 0 for a period
    /// that lies within none.
    #[must_use]
    pub const fn depth(&self) -> usize {
        self.depth
    }

    /// The span of its affairs, those of its inner periods included.
    #[must_use]
    pub const fn span(&self) -> Option<Span> {
        self.span
    }
}

/// Every period, laid out as the course of the ledger: the periods that lie
/// within none in the order their affairs happened, and after each the
/// periods directly within it, in the same order, and so on inward.
///
/// The order is by the first day of the span with inner periods, then its
/// last day, then name key and id; a period with no dated affair comes after
/// those that have one. A period whose wider period is not in the ledger is
/// laid out as lying within none, and so is one period of a cycle, so that
/// every period appears exactly once.
#[must_use]
pub fn periods_in_time(ledger: &Ledger) -> Vec<PeriodInTime<'_>> {
    let mut all: Vec<(&Period, Option<Span>)> = ledger
        .latest_periods()
        .map(|period| (period, span_with_inner(ledger, period.id())))
        .collect();
    all.sort_by_cached_key(|(period, span)| {
        (
            span.is_none(),
            span.map(|span| (span.from, span.to)),
            period.name().key(),
            period.id(),
        )
    });
    let known: BTreeSet<PeriodId> = all.iter().map(|(period, _)| period.id()).collect();
    let mut placed = BTreeSet::new();
    let mut course = Vec::new();
    for (period, _) in &all {
        if period.within().is_none_or(|wider| !known.contains(&wider)) {
            lay_out(period.id(), 0, &all, &mut placed, &mut course);
        }
    }
    for (period, _) in &all {
        lay_out(period.id(), 0, &all, &mut placed, &mut course);
    }
    course
}

/// Appends `period` and then the periods within it, unless already placed.
fn lay_out<'a>(
    period: PeriodId,
    depth: usize,
    all: &[(&'a Period, Option<Span>)],
    placed: &mut BTreeSet<PeriodId>,
    course: &mut Vec<PeriodInTime<'a>>,
) {
    if !placed.insert(period) {
        return;
    }
    let Some(&(latest, span)) = all.iter().find(|(known, _)| known.id() == period) else {
        return;
    };
    course.push(PeriodInTime {
        period: latest,
        depth,
        span,
    });
    for (inner, _) in all {
        if inner.within() == Some(period) {
            lay_out(inner.id(), depth + 1, all, placed, course);
        }
    }
}

/// The subjects attached to the period in any of its versions. Empty when the
/// period is not in the ledger.
///
/// Every version counts: what a period held and who was there do not change
/// when its subjects are changed later.
#[must_use]
pub fn ever_attached(ledger: &Ledger, period: PeriodId) -> BTreeSet<SubjectId> {
    ledger
        .period(period)
        .into_iter()
        .flat_map(|history| history.versions())
        .flat_map(|version| version.subjects().iter().copied())
        .collect()
}

/// The subjects attached to the period in any of its versions, together with
/// the subjects its held affairs are about.
#[must_use]
pub fn scene(ledger: &Ledger, period: PeriodId) -> BTreeSet<SubjectId> {
    let mut subjects = ever_attached(ledger, period);
    for affair in held_affairs(ledger, period) {
        subjects.extend(affair.about().iter().copied());
    }
    subjects
}

/// The affairs the period does not hold that refer to an affair it holds, in
/// reading order.
#[must_use]
pub fn looked_back_by(ledger: &Ledger, period: PeriodId) -> Vec<&Affair> {
    let held = held_ids(ledger, &BTreeSet::from([period]));
    sorted_for_reading(ledger.affairs().values().filter(|affair| {
        !held.contains(&affair.id()) && affair.refs().iter().any(|r| held.contains(r))
    }))
}

/// The latest versions of the wider periods `period` lies within, nearest
/// first, following the latest version of each. The chain stops at a period
/// not in the ledger and before a period already in it (or `period` itself),
/// so it ends on a cycle. Empty when `period` is not in the ledger or lies
/// within none.
#[must_use]
pub fn wider_chain(ledger: &Ledger, period: PeriodId) -> Vec<&Period> {
    let mut seen = BTreeSet::from([period]);
    let mut chain = Vec::new();
    let mut next = ledger.latest_period(period).and_then(Period::within);
    while let Some(id) = next {
        if !seen.insert(id) {
            break;
        }
        let Some(wider) = ledger.latest_period(id) else {
            break;
        };
        chain.push(wider);
        next = wider.within();
    }
    chain
}

/// Every period whose latest version is open, with the chain of wider
/// periods it lies within, ordered by name key (then id).
#[must_use]
pub fn open_periods(ledger: &Ledger) -> Vec<OpenPeriod<'_>> {
    let mut open: Vec<OpenPeriod<'_>> = ledger
        .latest_periods()
        .filter(|period| period.state() == PeriodState::Open)
        .map(|period| OpenPeriod {
            period,
            within: wider_chain(ledger, period.id()),
        })
        .collect();
    open.sort_by_cached_key(|entry| (entry.period.name().key(), entry.period.id()));
    open
}

/// The latest version of every period, ordered by name key (then id).
#[must_use]
pub fn periods_by_name(ledger: &Ledger) -> Vec<&Period> {
    let mut periods: Vec<&Period> = ledger.latest_periods().collect();
    periods.sort_by_cached_key(|period| (period.name().key(), period.id()));
    periods
}

/// The latest versions of the periods whose latest version lies directly
/// within `period`, by id.
#[must_use]
pub fn inner_periods(ledger: &Ledger, period: PeriodId) -> Vec<&Period> {
    ledger
        .latest_periods()
        .filter(|inner| inner.within() == Some(period))
        .collect()
}

/// The latest versions of the periods that carry `word`, ordered by name key
/// (then id).
#[must_use]
pub fn periods_with_word<'a>(ledger: &'a Ledger, word: &Word) -> Vec<&'a Period> {
    periods_by_name(ledger)
        .into_iter()
        .filter(|period| period.words().contains(word))
        .collect()
}

/// The periods in the ledger this affair is placed in.
#[must_use]
pub fn periods_of(ledger: &Ledger, affair: AffairId) -> BTreeSet<PeriodId> {
    ledger
        .placements()
        .iter()
        .filter(|placement| placement.affair() == affair)
        .map(|placement| placement.period())
        .filter(|period| ledger.period(*period).is_some())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ledger::tests::{
        affair, affair_on, aid, ledger_of, period, pid, placement, sid,
    };

    fn ids(affairs: &[&Affair]) -> Vec<AffairId> {
        affairs.iter().map(|affair| affair.id()).collect()
    }

    /// Period 1 "Outer" holds affairs 1 and 2 (2 placed twice); period 2
    /// "Inner" lies within 1 and holds 3; affair 4 is held by none and refers
    /// to 2; affair 5 refers to 3.
    fn sample() -> Ledger {
        ledger_of(
            vec![
                affair_on(1, &[1], &[], Some("2026-11")),
                affair(2, &[2], &[1]),
                affair_on(3, &[3], &[], Some("2026-12-03")),
                affair(4, &[], &[2]),
                affair(5, &[], &[3]),
            ],
            vec![
                placement(1, 1, 1),
                placement(2, 1, 2),
                placement(3, 1, 2),
                placement(4, 2, 3),
            ],
            vec![],
            vec![
                period(1, "Outer", &[9], None),
                period(2, "Inner", &[], Some(1)),
            ],
            vec![],
        )
    }

    #[test]
    fn the_course_orders_periods_by_when_their_affairs_happened() {
        // "Zeta" happened first (2026-01). "Alpha" holds an affair of 2026-03
        // and the period "Inner", whose affair is of 2026-02. "Empty" holds
        // nothing. "Stray" (2026-04) lies within a period that is not there.
        let ledger = ledger_of(
            vec![
                affair_on(1, &[], &[], Some("2026-01-10")),
                affair_on(2, &[], &[], Some("2026-03-05")),
                affair_on(3, &[], &[], Some("2026-02-01")),
                affair_on(4, &[], &[], Some("2026-04-01")),
            ],
            vec![
                placement(1, 1, 1),
                placement(2, 2, 2),
                placement(3, 3, 3),
                placement(4, 5, 4),
            ],
            vec![],
            vec![
                period(1, "Zeta", &[], None),
                period(2, "Alpha", &[], None),
                period(3, "Inner", &[], Some(2)),
                period(4, "Empty", &[], None),
                period(5, "Stray", &[], Some(77)),
            ],
            vec![],
        );
        let course = periods_in_time(&ledger);
        let laid: Vec<(PeriodId, usize)> = course
            .iter()
            .map(|line| (line.period().id(), line.depth()))
            .collect();
        assert_eq!(
            laid,
            [
                (pid(1), 0),
                (pid(2), 0),
                (pid(3), 1),
                (pid(5), 0),
                (pid(4), 0)
            ]
        );
        let alpha = course[1].span().unwrap();
        assert_eq!(alpha.from(), Day::new(2026, 2, 1).unwrap());
        assert_eq!(alpha.to(), Day::new(2026, 3, 5).unwrap());
        assert_eq!(span(&ledger, pid(2)).unwrap().from(), alpha.to());
        assert_eq!(course[4].span(), None);
    }

    #[test]
    fn the_course_holds_every_period_of_a_cycle_once() {
        let ledger = ledger_of(
            vec![],
            vec![],
            vec![],
            vec![period(1, "A", &[], Some(2)), period(2, "B", &[], Some(1))],
            vec![],
        );
        let course = periods_in_time(&ledger);
        assert_eq!(course.len(), 2);
        assert_eq!(course[0].depth(), 0);
        assert_eq!(course[1].depth(), 1);
    }

    #[test]
    fn held_affairs_once_in_reading_order_without_inner() {
        let ledger = sample();
        assert_eq!(ids(&held_affairs(&ledger, pid(1))), [aid(2), aid(1)]);
        assert_eq!(ids(&held_affairs(&ledger, pid(2))), [aid(3)]);
        assert!(held_affairs(&ledger, pid(7)).is_empty());
    }

    #[test]
    fn held_affairs_with_inner_includes_nested() {
        let ledger = sample();
        assert_eq!(
            ids(&held_affairs_with_inner(&ledger, pid(1))),
            [aid(2), aid(1), aid(3)]
        );
        assert_eq!(ids(&held_affairs_with_inner(&ledger, pid(2))), [aid(3)]);
    }

    #[test]
    fn span_runs_over_held_days() {
        let ledger = sample();
        // Affair 2 says no day: it counts by 1970-01-01, the day it was written.
        let outer = span(&ledger, pid(1)).unwrap();
        assert_eq!(outer.from(), Day::new(1970, 1, 1).unwrap());
        assert_eq!(outer.to(), Day::new(2026, 11, 30).unwrap());
        let inner = span(&ledger, pid(2)).unwrap();
        assert_eq!(inner.from(), Day::new(2026, 12, 3).unwrap());
        assert_eq!(inner.to(), Day::new(2026, 12, 3).unwrap());
        assert_eq!(span(&ledger, pid(7)), None);
    }

    #[test]
    fn scene_joins_period_and_affair_subjects() {
        let ledger = sample();
        assert_eq!(
            scene(&ledger, pid(1)),
            BTreeSet::from([sid(1), sid(2), sid(9)])
        );
        assert_eq!(scene(&ledger, pid(2)), BTreeSet::from([sid(3)]));
    }

    #[test]
    fn looked_back_by_finds_outside_referrers() {
        let ledger = sample();
        // Affair 2 refers to 1 but is held by the same period, so it is not counted.
        assert_eq!(ids(&looked_back_by(&ledger, pid(1))), [aid(4)]);
        assert_eq!(ids(&looked_back_by(&ledger, pid(2))), [aid(5)]);
    }

    #[test]
    fn open_periods_with_chain_by_name() {
        let outer = period(1, "Outer", &[], None).opened().unwrap();
        let inner = period(2, "inner", &[], Some(1)).opened().unwrap();
        let lost = period(3, "Lost", &[], Some(8)).opened().unwrap();
        let closed = period(4, "Closed", &[], None);
        let ledger = ledger_of(
            vec![],
            vec![],
            vec![],
            vec![outer.clone(), inner.clone(), lost.clone(), closed],
            vec![],
        );
        let open = open_periods(&ledger);
        let names: Vec<&str> = open.iter().map(|o| o.period().name().as_str()).collect();
        assert_eq!(names, ["inner", "Lost", "Outer"]);
        assert_eq!(open[0].within(), [&outer]);
        assert!(open[1].within().is_empty());
        assert!(open[2].within().is_empty());
    }

    #[test]
    fn open_periods_terminate_on_cycle() {
        let a = Period::restore(
            pid(1),
            crate::domain::Version::FIRST,
            crate::domain::Name::new("A").unwrap(),
            PeriodState::Open,
            BTreeSet::new(),
            BTreeSet::new(),
            Some(pid(2)),
        )
        .unwrap();
        let b = period(2, "B", &[], Some(1));
        let ledger = ledger_of(vec![], vec![], vec![], vec![a, b.clone()], vec![]);
        let open = open_periods(&ledger);
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].within(), [&b]);
    }

    #[test]
    fn periods_of_skips_missing_periods() {
        let mut ledger_parts = sample();
        assert_eq!(periods_of(&ledger_parts, aid(2)), BTreeSet::from([pid(1)]));
        assert!(periods_of(&ledger_parts, aid(4)).is_empty());
        ledger_parts = ledger_of(
            vec![affair(1, &[], &[])],
            vec![placement(1, 5, 1)],
            vec![],
            vec![],
            vec![],
        );
        assert!(periods_of(&ledger_parts, aid(1)).is_empty());
        assert!(held_affairs(&ledger_parts, pid(5)).is_empty());
    }

    fn period_ids(periods: &[&Period]) -> Vec<PeriodId> {
        periods.iter().map(|period| period.id()).collect()
    }

    #[test]
    fn wider_chain_runs_outward_and_stops() {
        // 3 lies within 2, 2 within 1; 4 within 8, which is not there.
        let ledger = ledger_of(
            vec![],
            vec![],
            vec![],
            vec![
                period(1, "One", &[], None),
                period(2, "Two", &[], Some(1)),
                period(3, "Three", &[], Some(2)),
                period(4, "Four", &[], Some(8)),
            ],
            vec![],
        );
        assert_eq!(period_ids(&wider_chain(&ledger, pid(3))), [pid(2), pid(1)]);
        assert!(wider_chain(&ledger, pid(1)).is_empty());
        assert!(wider_chain(&ledger, pid(4)).is_empty());
        assert!(wider_chain(&ledger, pid(9)).is_empty());
        assert_eq!(period_ids(&inner_periods(&ledger, pid(1))), [pid(2)]);
        assert_eq!(period_ids(&inner_periods(&ledger, pid(2))), [pid(3)]);
        assert!(inner_periods(&ledger, pid(3)).is_empty());
    }

    #[test]
    fn wider_chain_ends_on_a_cycle() {
        let a = Period::restore(
            pid(1),
            crate::domain::Version::FIRST,
            crate::domain::Name::new("A").unwrap(),
            PeriodState::Unopened,
            BTreeSet::new(),
            BTreeSet::new(),
            Some(pid(2)),
        )
        .unwrap();
        let b = period(2, "B", &[], Some(1));
        let ledger = ledger_of(vec![], vec![], vec![], vec![a, b], vec![]);
        assert_eq!(period_ids(&wider_chain(&ledger, pid(1))), [pid(2)]);
        assert_eq!(period_ids(&wider_chain(&ledger, pid(2))), [pid(1)]);
    }

    #[test]
    fn periods_by_name_and_with_a_word() {
        let word = Word::new(
            crate::domain::Label::new("goal").unwrap(),
            crate::domain::WordText::new("ship").unwrap(),
        );
        let with_word = period(3, "beta", &[], None)
            .with_words(BTreeSet::from([word.clone()]))
            .unwrap();
        let also = period(1, "Gamma", &[], None)
            .with_words(BTreeSet::from([word.clone()]))
            .unwrap();
        let ledger = ledger_of(
            vec![],
            vec![],
            vec![],
            vec![period(2, "Alpha", &[], None), with_word, also],
            vec![],
        );
        assert_eq!(
            period_ids(&periods_by_name(&ledger)),
            [pid(2), pid(3), pid(1)]
        );
        assert_eq!(
            period_ids(&periods_with_word(&ledger, &word)),
            [pid(3), pid(1)]
        );
    }
}
