//! The results of the commands, as views rendered two ways.
//!
//! Each result is one struct of this module, built from the domain's values
//! once; [`View::text`] renders it as lines and [`View::json`] as one JSON
//! document, so the two cannot drift apart. No domain type is serialized: the
//! views hold only strings, numbers and other views.
//!
//! ```text
//!  use case / Book ──> View (Written, Subjects, Claim, Overview, Check, ...)
//!                        ├─text()──> plain lines: ids in full, times RFC 3339,
//!                        │           one item per line in listings,
//!                        │           indented detail in `show`
//!                        └─json()──> one JSON document
//! ```

mod extra;
mod item;
mod overview;
mod show;

use serde::Serialize;

use hogback_core::domain::{Affair, AffairId, Claim, ClaimId, Period, Placement, Subject};

pub use extra::{BriefView, SchemaCheckView, SchemaView};
pub use item::{AffairRow, ClaimRow, PeriodInTimeRow, PeriodRow, SubjectRow};
pub use overview::{CheckView, Overview};
pub use show::{AffairShow, ClaimShow, PeriodShow, SubjectShow};

/// The result of a command. The views of one item are boxed, so that the
/// variants stay close in size.
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum View {
    /// A ledger was made.
    Made(Made),
    /// Records or versions were written.
    Written(Written),
    /// A listing of subjects.
    Subjects(SubjectList),
    /// One subject.
    Subject(Box<SubjectShow>),
    /// A listing of periods.
    Periods(PeriodList),
    /// One period.
    Period(Box<PeriodShow>),
    /// A listing of affairs.
    Affairs(AffairList),
    /// One affair.
    Affair(Box<AffairShow>),
    /// A listing of claims.
    Claims(ClaimList),
    /// One claim.
    Claim(Box<ClaimShow>),
    /// The overview of `read`.
    Overview(Overview),
    /// The report of `check`.
    Check(CheckView),
    /// The brief.
    Brief(BriefView),
    /// The schema of the ledger.
    Schema(SchemaView),
    /// The report of `schema check`.
    SchemaCheck(SchemaCheckView),
}

impl View {
    /// Whether this is the result of a command that wrote to the ledger.
    pub fn is_written(&self) -> bool {
        matches!(self, Self::Written(_))
    }

    /// The result as plain lines, each ended by a line break.
    pub fn text(&self) -> String {
        let mut out = Text::default();
        match self {
            Self::Made(view) => view.render(&mut out),
            Self::Written(view) => view.render(&mut out),
            Self::Subjects(view) => view.render(&mut out),
            Self::Subject(view) => view.render(&mut out),
            Self::Periods(view) => view.render(&mut out),
            Self::Period(view) => view.render(&mut out),
            Self::Affairs(view) => view.render(&mut out),
            Self::Affair(view) => view.render(&mut out),
            Self::Claims(view) => view.render(&mut out),
            Self::Claim(view) => view.render(&mut out),
            Self::Overview(view) => view.render(&mut out),
            Self::Check(view) => view.render(&mut out),
            Self::Brief(view) => view.render(&mut out),
            Self::Schema(view) => view.render(&mut out),
            Self::SchemaCheck(view) => view.render(&mut out),
        }
        out.0
    }

    /// The result as one JSON document, ended by a line break.
    pub fn json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self).map(|mut document| {
            document.push('\n');
            document
        })
    }
}

/// Plain lines being written.
#[derive(Debug, Default)]
struct Text(String);

impl Text {
    /// One line, indented by `indent` steps of two spaces.
    fn line(&mut self, indent: usize, text: &str) {
        for _ in 0..indent {
            self.0.push_str("  ");
        }
        self.0.push_str(text);
        self.0.push('\n');
    }

    /// `key: value` on one line.
    fn field(&mut self, indent: usize, key: &str, value: &str) {
        self.line(indent, &format!("{key}: {value}"));
    }

    /// `key: a, b, c` on one line, left out when there is nothing.
    fn joined(&mut self, indent: usize, key: &str, values: &[String]) {
        if !values.is_empty() {
            self.field(indent, key, &values.join(", "));
        }
    }

    /// `key:` and then each line of `text`, one step further in.
    fn block(&mut self, indent: usize, key: &str, text: &str) {
        self.line(indent, &format!("{key}:"));
        for line in text.lines() {
            self.line(indent + 1, line);
        }
    }

    /// `key:` and then one line per item, one step further in; left out
    /// when there is nothing.
    fn items(&mut self, indent: usize, key: &str, lines: impl IntoIterator<Item = String>) {
        let mut lines = lines.into_iter().peekable();
        if lines.peek().is_some() {
            self.line(indent, &format!("{key}:"));
            for line in lines {
                self.line(indent + 1, &line);
            }
        }
    }
}

/// A view that can be written as plain lines.
trait Render {
    /// Writes the view to `out`.
    fn render(&self, out: &mut Text);
}

/// A ledger was made.
#[derive(Debug, Serialize)]
pub struct Made {
    /// The directory of the ledger, as given.
    ledger: String,
}

impl Made {
    /// The ledger made in `ledger`.
    pub fn new(ledger: String) -> Made {
        Made { ledger }
    }
}

impl Render for Made {
    fn render(&self, out: &mut Text) {
        out.line(0, &format!("made a ledger in {}", self.ledger));
    }
}

/// What a writing command wrote, in the order it was written.
#[derive(Debug, Serialize)]
pub struct Written {
    /// One entry per record or version written.
    written: Vec<WrittenItem>,
}

impl Written {
    /// The items written, in order.
    pub fn new(written: Vec<WrittenItem>) -> Written {
        Written { written }
    }

    /// The same, with `first` written before the rest.
    pub fn after(mut self, first: WrittenItem) -> Written {
        self.written.insert(0, first);
        self
    }
}

impl Render for Written {
    fn render(&self, out: &mut Text) {
        for item in &self.written {
            out.line(0, &item.line());
        }
    }
}

/// One record or version written.
#[derive(Debug, Serialize)]
pub struct WrittenItem {
    /// `subject`, `period`, `affair`, `placement` or `claim`.
    kind: &'static str,
    /// Its id.
    id: String,
    /// The version written, for a subject, a period or a claim.
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<u32>,
    /// The affair placed, for a placement.
    #[serde(skip_serializing_if = "Option::is_none")]
    affair: Option<String>,
    /// The period it was placed in, for a placement.
    #[serde(skip_serializing_if = "Option::is_none")]
    period: Option<String>,
}

impl WrittenItem {
    fn versioned(kind: &'static str, id: String, version: u32) -> WrittenItem {
        WrittenItem {
            kind,
            id,
            version: Some(version),
            affair: None,
            period: None,
        }
    }

    /// A version of a subject.
    pub fn subject(subject: &Subject) -> WrittenItem {
        Self::versioned("subject", subject.id().to_string(), subject.version().get())
    }

    /// A version of a period.
    pub fn period(period: &Period) -> WrittenItem {
        Self::versioned("period", period.id().to_string(), period.version().get())
    }

    /// A version of a claim.
    pub fn claim(claim: &Claim) -> WrittenItem {
        Self::versioned("claim", claim.id().to_string(), claim.version().get())
    }

    /// Version 1 of a claim known only by its id: the new claim of a
    /// replacement that failed before the old one was retired.
    pub fn first_version_of_claim(claim: ClaimId) -> WrittenItem {
        Self::versioned("claim", claim.to_string(), 1)
    }

    /// An affair.
    pub fn affair(affair: &Affair) -> WrittenItem {
        Self::affair_id(affair.id())
    }

    /// An affair known only by its id.
    pub fn affair_id(affair: AffairId) -> WrittenItem {
        WrittenItem {
            kind: "affair",
            id: affair.to_string(),
            version: None,
            affair: None,
            period: None,
        }
    }

    /// A placement of an affair in a period.
    pub fn placement(placement: &Placement) -> WrittenItem {
        WrittenItem {
            kind: "placement",
            id: placement.id().to_string(),
            version: None,
            affair: Some(placement.affair().to_string()),
            period: Some(placement.period().to_string()),
        }
    }

    fn line(&self) -> String {
        let mut line = format!("wrote {} {}", self.kind, self.id);
        if let Some(version) = self.version {
            line.push_str(&format!(" version {version}"));
        }
        if let (Some(affair), Some(period)) = (&self.affair, &self.period) {
            line.push_str(&format!(" of affair {affair} in period {period}"));
        }
        line
    }
}

/// A listing of subjects.
#[derive(Debug, Serialize)]
pub struct SubjectList {
    /// The subjects, by name.
    subjects: Vec<SubjectRow>,
}

impl SubjectList {
    /// The listing of `subjects`.
    pub fn new(subjects: Vec<SubjectRow>) -> SubjectList {
        SubjectList { subjects }
    }
}

impl Render for SubjectList {
    fn render(&self, out: &mut Text) {
        for row in &self.subjects {
            out.line(0, &row.line());
        }
    }
}

/// A listing of periods.
#[derive(Debug, Serialize)]
pub struct PeriodList {
    /// The periods, by when their affairs happened, each followed by the
    /// periods within it.
    periods: Vec<PeriodInTimeRow>,
}

impl PeriodList {
    /// The listing of `periods`.
    pub fn new(periods: Vec<PeriodInTimeRow>) -> PeriodList {
        PeriodList { periods }
    }
}

impl Render for PeriodList {
    fn render(&self, out: &mut Text) {
        for row in &self.periods {
            out.line(row.depth(), &row.line());
        }
    }
}

/// A listing of affairs.
#[derive(Debug, Serialize)]
pub struct AffairList {
    /// The affairs, in reading order.
    affairs: Vec<AffairRow>,
}

impl AffairList {
    /// The listing of `affairs`.
    pub fn new(affairs: Vec<AffairRow>) -> AffairList {
        AffairList { affairs }
    }
}

impl Render for AffairList {
    fn render(&self, out: &mut Text) {
        for row in &self.affairs {
            out.line(0, &row.line());
        }
    }
}

/// A listing of claims.
#[derive(Debug, Serialize)]
pub struct ClaimList {
    /// The claims, latest versions, by id.
    claims: Vec<ClaimRow>,
}

impl ClaimList {
    /// The listing of `claims`.
    pub fn new(claims: Vec<ClaimRow>) -> ClaimList {
        ClaimList { claims }
    }
}

impl Render for ClaimList {
    fn render(&self, out: &mut Text) {
        for row in &self.claims {
            out.line(0, &row.line());
        }
    }
}
