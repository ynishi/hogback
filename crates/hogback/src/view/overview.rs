//! The overview of `read` and the report of `check`.

use serde::Serialize;

use hogback_core::app::{Book, Filter, Report, Unreadable};
use hogback_core::domain::{Inconsistency, periods_in_time};

use super::item::{ClaimRow, Named, PeriodInTimeRow, PeriodRow, render_course};
use super::{Render, Text};

/// An item that could not be read.
#[derive(Debug, Serialize)]
pub struct UnreadableView {
    /// Where it is, relative to the ledger.
    location: String,
    /// Why it could not be read.
    reason: String,
}

impl UnreadableView {
    fn new(item: &Unreadable) -> UnreadableView {
        UnreadableView {
            location: item.location.clone(),
            reason: item.reason.clone(),
        }
    }

    fn line(&self) -> String {
        format!("{}: {}", self.location, self.reason)
    }
}

/// A period open now, with the wider periods it lies within.
#[derive(Debug, Serialize)]
pub struct OpenPeriodView {
    /// The period, latest version.
    #[serde(flatten)]
    period: PeriodRow,
    /// The wider periods it lies within, nearest first.
    wider: Vec<Named>,
}

/// How many of each there are.
#[derive(Debug, Serialize)]
pub struct Counts {
    affairs: usize,
    claims_current: usize,
    claims_retired: usize,
    periods: usize,
    subjects: usize,
    loose_affairs: usize,
    unreadable: usize,
}

impl Counts {
    fn lines(&self) -> Vec<String> {
        [
            ("affairs", self.affairs),
            ("claims current", self.claims_current),
            ("claims retired", self.claims_retired),
            ("periods", self.periods),
            ("subjects", self.subjects),
            ("loose affairs", self.loose_affairs),
            ("unreadable", self.unreadable),
        ]
        .into_iter()
        .map(|(key, count)| format!("{key}: {count}"))
        .collect()
    }
}

/// What a reader who arrives later wants first: the open periods, the
/// current claims and the counts.
#[derive(Debug, Serialize)]
pub struct Overview {
    open_periods: Vec<OpenPeriodView>,
    /// Every period, by when its affairs happened, each followed by the
    /// periods within it.
    periods: Vec<PeriodInTimeRow>,
    claims_now: Vec<ClaimRow>,
    counts: Counts,
    unreadable: Vec<UnreadableView>,
}

impl Overview {
    /// The overview of `book`.
    pub fn new(book: &Book) -> Overview {
        let ledger = book.ledger();
        let all = Filter::default();
        let open_periods = book
            .open_periods()
            .iter()
            .map(|open| OpenPeriodView {
                period: PeriodRow::new(ledger, open.period()),
                wider: open
                    .within()
                    .iter()
                    .map(|wider| Named::period(ledger, wider.id()))
                    .collect(),
            })
            .collect();
        let claims_now: Vec<ClaimRow> = book
            .claims_now(&all)
            .into_iter()
            .map(|claim| ClaimRow::new(ledger, claim))
            .collect();
        let counts = Counts {
            affairs: ledger.affairs().len(),
            claims_current: claims_now.len(),
            claims_retired: book.retired_claims(&all).len(),
            periods: ledger.periods().len(),
            subjects: ledger.subjects().len(),
            loose_affairs: book.never_stood_on(&all).len(),
            unreadable: book.unreadable().len(),
        };
        Overview {
            open_periods,
            periods: periods_in_time(ledger)
                .iter()
                .map(|line| PeriodInTimeRow::new(ledger, line))
                .collect(),
            claims_now,
            counts,
            unreadable: book.unreadable().iter().map(UnreadableView::new).collect(),
        }
    }
}

impl Render for Overview {
    fn render(&self, out: &mut Text) {
        render_course(out, &self.periods);
        out.line(0, "current claims:");
        for claim in &self.claims_now {
            out.line(1, &claim.line());
        }
        out.items(0, "counts", self.counts.lines());
        out.items(
            0,
            "unreadable",
            self.unreadable.iter().map(UnreadableView::line),
        );
    }
}

/// One inconsistency: its kind and the sentence that says what is wrong.
#[derive(Debug, Serialize)]
pub struct InconsistencyView {
    /// A short name of the rule broken.
    kind: &'static str,
    /// What is wrong and where.
    message: String,
}

impl InconsistencyView {
    fn new(found: &Inconsistency) -> InconsistencyView {
        let kind = match found {
            Inconsistency::DuplicateSubjectName { .. } => "duplicate-subject-name",
            Inconsistency::DuplicatePeriodName { .. } => "duplicate-period-name",
            Inconsistency::DuplicateAffair { .. } => "duplicate-affair",
            Inconsistency::MissingAffair { .. } => "missing-affair",
            Inconsistency::MissingSubject { .. } => "missing-subject",
            Inconsistency::MissingPeriod { .. } => "missing-period",
            Inconsistency::MissingClaim { .. } => "missing-claim",
            Inconsistency::VersionGap { .. } => "version-gap",
            Inconsistency::DuplicateVersion { .. } => "duplicate-version",
            Inconsistency::WithinCycle { .. } => "within-cycle",
            Inconsistency::ReplacementCycle { .. } => "replacement-cycle",
        };
        InconsistencyView {
            kind,
            message: found.to_string(),
        }
    }
}

/// What `check` found.
#[derive(Debug, Serialize)]
pub struct CheckView {
    /// Whether the ledger is sound: nothing inconsistent and nothing
    /// unreadable.
    sound: bool,
    inconsistencies: Vec<InconsistencyView>,
    unreadable: Vec<UnreadableView>,
}

impl CheckView {
    /// The view of `report`.
    pub fn new(report: &Report) -> CheckView {
        CheckView {
            sound: report.is_sound(),
            inconsistencies: report
                .inconsistencies
                .iter()
                .map(InconsistencyView::new)
                .collect(),
            unreadable: report.unreadable.iter().map(UnreadableView::new).collect(),
        }
    }

    /// Whether the ledger is sound.
    pub fn is_sound(&self) -> bool {
        self.sound
    }
}

impl Render for CheckView {
    fn render(&self, out: &mut Text) {
        if self.sound {
            out.line(0, "sound");
            return;
        }
        for found in &self.inconsistencies {
            out.line(0, &format!("inconsistent: {}", found.message));
        }
        for item in &self.unreadable {
            out.line(0, &format!("unreadable: {}", item.line()));
        }
    }
}
