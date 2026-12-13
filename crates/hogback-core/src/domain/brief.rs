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
//!  Ledger ──open_periods────┘      ├─ open periods, each with its wider periods
//!                                  └─ elsewhere: current claims no section selects
//! ```
//!
//! # Invariants
//!
//! - Nothing is stored: the brief is derived from the ledger and the schema.
//! - Only current claims have a line. A retired claim is named under the
//!   claim it was retired into, so that the first read shows that the
//!   writer's mind changed there; a claim retired into nothing is not in the
//!   brief.
//! - What a claim replaced is not counted against a limit: the limits count
//!   what holds now.
//! - The claims shown over all sections number at most the schema's limit.
//!   Sections are filled in the schema's order, so an earlier section is
//!   never cut for a later one.
//! - What is not shown is counted, never dropped in silence: each section
//!   says how many of its claims it left out, and the brief says how many
//!   current claims no section selects.
//!
//! This module has no errors: every ledger and every schema have a brief.

use super::derive_claim::{current_claims, replaced_by_this};
use super::derive_period::{OpenPeriod, open_periods};
use super::schema::{BriefSection, Order, Schema};
use super::{Claim, Label, Ledger, Title};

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
    title: &'a Title,
    lines: Vec<BriefLine<'a>>,
    left_out: usize,
}

impl<'a> BriefPart<'a> {
    /// The title of the section.
    #[must_use]
    pub const fn title(&self) -> &'a Title {
        self.title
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
    elsewhere: usize,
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

    /// How many current claims no section selects.
    #[must_use]
    pub const fn elsewhere(&self) -> usize {
        self.elsewhere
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
        room = room.saturating_sub(part.lines.len());
        parts.push(part);
    }
    let elsewhere = current
        .iter()
        .filter(|claim| !selected_by_any(schema, claim))
        .count();
    Brief {
        schema: schema.name(),
        parts,
        open: open_periods(ledger),
        elsewhere,
    }
}

/// The section filled from `current`, showing at most `room` claims.
fn fill<'a>(
    ledger: &'a Ledger,
    section: &'a BriefSection,
    current: &[&'a Claim],
    room: usize,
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
    let take = section.limit().unwrap_or(selected.len()).min(room);
    let left_out = selected.len().saturating_sub(take);
    selected.truncate(take);
    let lines = selected
        .into_iter()
        .map(|claim| BriefLine {
            claim,
            replaced: replaced_by_this(ledger, claim.id()),
        })
        .collect();
    BriefPart {
        title: section.title(),
        lines,
        left_out,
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
    }
}
