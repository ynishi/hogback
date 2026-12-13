//! The brief: what a reader who enters a ledger is given first.
//!
//! A ledger grows, and a reader takes in only so much. The brief shows the
//! current claims the schema selects, section by section, never more than
//! the schema's limit, and says how many it left out, so that the reader
//! knows what was not shown.
//!
//! ```text
//!  Ledger ──current_claims──┐
//!  Schema ──sections────────┼──> Brief
//!                           │      ├─ BriefPart*  title, lines shown, left_out
//!  Ledger ──replaced_by_this┤      │    └─ BriefLine*  a claim, what it replaced
//!  Ledger ──open_periods────┤      ├─ open periods, each with its wider periods
//!  Ledger ──periods_in_time─┘      ├─ the course: every period, by when it happened
//!                                  └─ elsewhere: current claims no section selects
//! ```
//!
//! # Invariants
//!
//! - Nothing is stored: the brief is derived from the ledger and the schema.
//! - Only current claims have a line. A retired claim is named under the
//!   claim it was retired into, so that the first read shows that the
//!   writer's mind changed there; a claim retired into nothing has no line,
//!   and the brief says how many there are.
//! - What a claim replaced is not counted against a limit: the limits count
//!   what holds now.
//! - The course of the work is part of the first read: every period, closed
//!   ones included, in the order its affairs happened and with the periods
//!   within it. The limits do not cut it.
//! - The brief says how recent it is: the latest day an affair happened and
//!   the latest time anything was written. A ledger knows nothing newer than
//!   its records, and a reader who is given a brief takes it for the present
//!   unless it says otherwise.
//! - A limit is the schema's to give or to leave out. With no limit nothing
//!   is cut.
//! - A cut never hides that there was a change of mind: a section says how
//!   many of the claims it left out replaced an earlier one, and the brief
//!   says how many claims of the ledger are retired.
//! - The claims shown over all sections number at most the schema's limit.
//!   Sections are filled in the schema's order, so an earlier section is
//!   never cut for a later one.
//! - What is not shown is counted, never dropped in silence: each section
//!   says how many of its claims it left out, and the brief says how many
//!   current claims no section selects.
//!
//! This module has no errors: every ledger and every schema have a brief.

use super::derive_claim::{current_claims, replaced_by_this};
use super::derive_period::{OpenPeriod, PeriodInTime, open_periods, periods_in_time};
use super::schema::{BriefSection, Order, Schema};
use super::time::Day;
use super::{Affair, Claim, ClaimId, Label, Ledger, Placement, Retirement, Timestamp, Title};

/// One claim of a brief, with what it replaced.
#[derive(Debug, Clone)]
pub struct BriefLine<'a> {
    claim: &'a Claim,
    replaced: Vec<&'a Claim>,
}

impl<'a> BriefLine<'a> {
    /// The claim, which holds now.
    #[must_use]
    pub const fn claim(&self) -> &'a Claim {
        self.claim
    }

    /// The claims retired into it, by id: each holds the reason it was
    /// retired. Empty when the claim replaced nothing.
    #[must_use]
    pub fn replaced(&self) -> &[&'a Claim] {
        &self.replaced
    }
}

/// One section of a brief, filled.
#[derive(Debug, Clone)]
pub struct BriefPart<'a> {
    section: &'a BriefSection,
    lines: Vec<BriefLine<'a>>,
    left_out: usize,
    left_out_replacing: usize,
}

impl<'a> BriefPart<'a> {
    /// The section of the schema this part fills: what it selects is how
    /// the claims it left out are listed.
    #[must_use]
    pub const fn section(&self) -> &'a BriefSection {
        self.section
    }

    /// The title of the section.
    #[must_use]
    pub const fn title(&self) -> &'a Title {
        self.section.title()
    }

    /// How many of the claims left out replaced an earlier claim.
    #[must_use]
    pub const fn left_out_replacing(&self) -> usize {
        self.left_out_replacing
    }

    /// The claims shown, in the section's order, each with what it replaced.
    #[must_use]
    pub fn lines(&self) -> &[BriefLine<'a>] {
        &self.lines
    }

    /// How many claims the section selects and does not show.
    #[must_use]
    pub const fn left_out(&self) -> usize {
        self.left_out
    }
}

/// What a reader who enters a ledger is given first.
#[derive(Debug, Clone)]
pub struct Brief<'a> {
    schema: &'a Label,
    parts: Vec<BriefPart<'a>>,
    open: Vec<OpenPeriod<'a>>,
    course: Vec<PeriodInTime<'a>>,
    last_happened: Option<Day>,
    last_written: Option<Timestamp>,
    elsewhere: usize,
    retired: usize,
    retired_into_nothing: usize,
}

impl<'a> Brief<'a> {
    /// The name of the schema the brief follows.
    #[must_use]
    pub const fn schema(&self) -> &'a Label {
        self.schema
    }

    /// The sections, in the schema's order.
    #[must_use]
    pub fn parts(&self) -> &[BriefPart<'a>] {
        &self.parts
    }

    /// The periods open now, each with the wider periods it lies within.
    #[must_use]
    pub fn open_periods(&self) -> &[OpenPeriod<'a>] {
        &self.open
    }

    /// Every period, open, closed or unopened, as the course of the ledger:
    /// by when its affairs happened, each followed by the periods within it.
    #[must_use]
    pub fn course(&self) -> &[PeriodInTime<'a>] {
        &self.course
    }

    /// The latest day any affair of the ledger happened; `None` when it
    /// holds no affair. What the ledger says is no newer than its records:
    /// a reader compares this day with today.
    #[must_use]
    pub const fn last_happened(&self) -> Option<Day> {
        self.last_happened
    }

    /// When the ledger was last written to: the latest time of writing of
    /// an affair, a placement or a version of a claim; `None` when it holds
    /// none of them.
    #[must_use]
    pub const fn last_written(&self) -> Option<Timestamp> {
        self.last_written
    }

    /// How many current claims no section selects.
    #[must_use]
    pub const fn elsewhere(&self) -> usize {
        self.elsewhere
    }

    /// How many claims of the ledger are retired now.
    #[must_use]
    pub const fn retired(&self) -> usize {
        self.retired
    }

    /// How many of the retired claims were retired into no claim: given up
    /// with nothing in their place, and so named nowhere in the brief.
    #[must_use]
    pub const fn retired_into_nothing(&self) -> usize {
        self.retired_into_nothing
    }

    /// How many claims the brief shows over all its sections.
    #[must_use]
    pub fn shown(&self) -> usize {
        self.parts.iter().map(|part| part.lines.len()).sum()
    }
}

/// The brief of `ledger` under `schema`.
#[must_use]
pub fn brief<'a>(ledger: &'a Ledger, schema: &'a Schema) -> Brief<'a> {
    let current = current_claims(ledger);
    let mut room = schema.brief_limit();
    let mut parts = Vec::new();
    for section in schema.sections() {
        let part = fill(ledger, section, &current, room);
        room = room.map(|room| room.saturating_sub(part.lines.len()));
        parts.push(part);
    }
    let elsewhere = current
        .iter()
        .filter(|claim| !selected_by_any(schema, claim))
        .count();
    let retirements: Vec<Option<ClaimId>> = ledger
        .latest_claims()
        .filter_map(|claim| claim.state().retirement())
        .map(Retirement::into)
        .collect();
    Brief {
        schema: schema.name(),
        parts,
        open: open_periods(ledger),
        course: periods_in_time(ledger),
        last_happened: ledger.affairs().values().map(Affair::latest).max(),
        last_written: last_written(ledger),
        elsewhere,
        retired: retirements.len(),
        retired_into_nothing: retirements.iter().filter(|into| into.is_none()).count(),
    }
}

/// The latest time of writing of an affair, a placement or a version of a
/// claim.
fn last_written(ledger: &Ledger) -> Option<Timestamp> {
    let affairs = ledger.affairs().values().map(Affair::at);
    let placements = ledger.placements().iter().map(Placement::at);
    let claims = ledger
        .claims()
        .values()
        .flat_map(|history| history.versions())
        .map(Claim::at);
    affairs.chain(placements).chain(claims).max()
}

/// The section filled from `current`, showing at most `room` claims; all it
/// selects when neither it nor `room` gives a limit.
fn fill<'a>(
    ledger: &'a Ledger,
    section: &'a BriefSection,
    current: &[&'a Claim],
    room: Option<usize>,
) -> BriefPart<'a> {
    let mut selected: Vec<&Claim> = current
        .iter()
        .copied()
        .filter(|claim| section.selects(claim.held().classifications()))
        .collect();
    selected.sort_by_key(|claim| (claim.at(), claim.id()));
    if section.order() == Order::Newest {
        selected.reverse();
    }
    let take = section
        .limit()
        .unwrap_or(selected.len())
        .min(room.unwrap_or(selected.len()))
        .min(selected.len());
    let cut = selected.split_off(take);
    let left_out_replacing = cut
        .iter()
        .filter(|claim| !replaced_by_this(ledger, claim.id()).is_empty())
        .count();
    let lines = selected
        .into_iter()
        .map(|claim| BriefLine {
            claim,
            replaced: replaced_by_this(ledger, claim.id()),
        })
        .collect();
    BriefPart {
        section,
        lines,
        left_out: cut.len(),
        left_out_replacing,
    }
}

fn selected_by_any(schema: &Schema, claim: &Claim) -> bool {
    schema
        .sections()
        .iter()
        .any(|section| section.selects(claim.held().classifications()))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::domain::schema::{Allowed, Arity, ClassificationRule, SchemaParts};
    use crate::domain::{
        Body, Claim, ClaimId, Classification, Held, Reason, Subject, SubjectId, Timestamp,
    };

    fn label(text: &str) -> Label {
        Label::new(text).unwrap()
    }

    fn section(title: &str, value: &str, limit: Option<usize>, order: Order) -> BriefSection {
        BriefSection::new(
            Title::new(title).unwrap(),
            label("kind"),
            Some(label(value)),
            limit,
            order,
        )
        .unwrap()
    }

    fn schema(sections: Vec<BriefSection>, brief_limit: usize) -> Schema {
        schema_of(sections, Some(brief_limit))
    }

    fn schema_of(sections: Vec<BriefSection>, brief_limit: Option<usize>) -> Schema {
        let kind = ClassificationRule::new(label("kind"), Arity::One, Allowed::Any, false).unwrap();
        Schema::new(SchemaParts {
            name: label("project"),
            rules: vec![kind],
            marks: Allowed::Any,
            affair_words: Allowed::Any,
            period_words: Allowed::Any,
            sections,
            brief_limit,
        })
        .unwrap()
    }

    fn subject() -> Subject {
        Subject::new(
            SubjectId::from_u128(900),
            crate::domain::Name::new("the project").unwrap(),
            BTreeSet::new(),
        )
    }

    fn claim(n: u128, kind: Option<&str>) -> Claim {
        let classifications = kind
            .map(|value| Classification::new(label("kind"), label(value)))
            .into_iter()
            .collect();
        let held = Held::new(
            classifications,
            [SubjectId::from_u128(900)].into_iter().collect(),
            None,
            Body::new(&format!("claim {n}")).unwrap(),
            BTreeSet::new(),
        )
        .unwrap();
        let at = Timestamp::from_millis(i64::try_from(n).unwrap() * 1_000).unwrap();
        Claim::write(ClaimId::from_u128(n), at, held, BTreeSet::new())
    }

    fn ledger(claims: Vec<Claim>) -> Ledger {
        Ledger::assemble(Vec::new(), Vec::new(), claims, Vec::new(), vec![subject()])
    }

    fn ids(part: &BriefPart<'_>) -> Vec<u128> {
        part.lines()
            .iter()
            .map(|line| line.claim().id().as_u128())
            .collect()
    }

    #[test]
    fn sections_select_order_and_count_what_they_leave_out() {
        let ledger = ledger(vec![
            claim(1, Some("aim")),
            claim(2, Some("state")),
            claim(3, Some("aim")),
            claim(4, Some("aim")),
            claim(5, None),
        ]);
        let schema = schema(
            vec![
                section("Aims", "aim", Some(2), Order::Newest),
                section("State", "state", None, Order::Oldest),
            ],
            10,
        );
        let brief = brief(&ledger, &schema);
        assert_eq!(ids(&brief.parts()[0]), vec![4, 3]);
        assert_eq!(brief.parts()[0].left_out(), 1);
        assert_eq!(ids(&brief.parts()[1]), vec![2]);
        assert_eq!(brief.parts()[1].left_out(), 0);
        assert_eq!(brief.elsewhere(), 1);
        assert_eq!(brief.shown(), 3);
    }

    #[test]
    fn the_whole_brief_stays_within_its_limit() {
        let ledger = ledger(vec![
            claim(1, Some("aim")),
            claim(2, Some("aim")),
            claim(3, Some("state")),
            claim(4, Some("state")),
        ]);
        let schema = schema(
            vec![
                section("Aims", "aim", None, Order::Oldest),
                section("State", "state", None, Order::Oldest),
            ],
            3,
        );
        let brief = brief(&ledger, &schema);
        assert_eq!(ids(&brief.parts()[0]), vec![1, 2]);
        assert_eq!(ids(&brief.parts()[1]), vec![3]);
        assert_eq!(brief.parts()[1].left_out(), 1);
        assert_eq!(brief.shown(), 3);
    }

    #[test]
    fn a_retired_claim_is_not_shown() {
        let old = claim(1, Some("aim"));
        let retired = old
            .retired(
                Timestamp::from_millis(9_000).unwrap(),
                Reason::new("no longer the aim").unwrap(),
                None,
            )
            .unwrap();
        let ledger = ledger(vec![old, retired, claim(2, Some("aim"))]);
        let schema = schema(vec![section("Aims", "aim", None, Order::Oldest)], 10);
        let brief = brief(&ledger, &schema);
        assert_eq!(ids(&brief.parts()[0]), vec![2]);
        assert!(brief.parts()[0].lines()[0].replaced().is_empty());
        assert_eq!(brief.elsewhere(), 0);
    }

    #[test]
    fn a_claim_names_what_was_retired_into_it() {
        let old = claim(1, Some("aim"));
        let replaced = old
            .retired(
                Timestamp::from_millis(9_000).unwrap(),
                Reason::new("the aim was narrowed").unwrap(),
                Some(ClaimId::from_u128(2)),
            )
            .unwrap();
        let ledger = ledger(vec![
            old,
            replaced,
            claim(2, Some("aim")),
            claim(3, Some("aim")),
        ]);
        let schema = schema(vec![section("Aims", "aim", Some(2), Order::Oldest)], 2);
        let brief = brief(&ledger, &schema);
        let lines = brief.parts()[0].lines();
        assert_eq!(ids(&brief.parts()[0]), vec![2, 3]);
        let named: Vec<u128> = lines[0]
            .replaced()
            .iter()
            .map(|claim| claim.id().as_u128())
            .collect();
        assert_eq!(named, vec![1]);
        assert!(lines[1].replaced().is_empty());
        assert_eq!(brief.shown(), 2);
        assert_eq!(brief.parts()[0].left_out(), 0);
        assert_eq!(brief.retired(), 1);
        assert_eq!(brief.retired_into_nothing(), 0);
    }

    #[test]
    fn the_brief_says_when_the_ledger_was_last_written() {
        let schema = schema(vec![section("Aims", "aim", None, Order::Oldest)], 10);
        let empty = ledger(Vec::new());
        assert_eq!(brief(&empty, &schema).last_written(), None);
        assert_eq!(brief(&empty, &schema).last_happened(), None);

        let old = claim(1, Some("aim"));
        let gone = old
            .retired(
                Timestamp::from_millis(9_000).unwrap(),
                Reason::new("no longer the aim").unwrap(),
                None,
            )
            .unwrap();
        let ledger = ledger(vec![old, gone, claim(2, Some("aim"))]);
        assert_eq!(
            brief(&ledger, &schema).last_written(),
            Some(Timestamp::from_millis(9_000).unwrap())
        );
    }

    #[test]
    fn with_no_limit_nothing_is_cut() {
        let ledger = ledger((1..=30).map(|n| claim(n, Some("aim"))).collect());
        let schema = schema_of(vec![section("Aims", "aim", None, Order::Oldest)], None);
        let brief = brief(&ledger, &schema);
        assert_eq!(brief.shown(), 30);
        assert_eq!(brief.parts()[0].left_out(), 0);
    }

    #[test]
    fn a_cut_says_how_many_changes_of_mind_it_hides() {
        let retire = |old: &Claim, into: Option<u128>| {
            old.retired(
                Timestamp::from_millis(90_000).unwrap(),
                Reason::new("it changed").unwrap(),
                into.map(ClaimId::from_u128),
            )
            .unwrap()
        };
        let (first, second, third) = (
            claim(1, Some("aim")),
            claim(2, Some("aim")),
            claim(3, Some("aim")),
        );
        let (first_gone, second_gone, third_gone) = (
            retire(&first, Some(4)),
            retire(&second, Some(6)),
            retire(&third, None),
        );
        let ledger = ledger(vec![
            first,
            first_gone,
            second,
            second_gone,
            third,
            third_gone,
            claim(4, Some("aim")),
            claim(5, Some("aim")),
            claim(6, Some("aim")),
        ]);
        let schema = schema(vec![section("Aims", "aim", Some(1), Order::Newest)], 10);
        let brief = brief(&ledger, &schema);
        let part = &brief.parts()[0];
        assert_eq!(ids(part), vec![6]);
        assert_eq!(part.left_out(), 2);
        assert_eq!(part.left_out_replacing(), 1);
        assert_eq!(brief.retired(), 3);
        assert_eq!(brief.retired_into_nothing(), 1);
    }
}
