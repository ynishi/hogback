//! One subject, period, affair or claim as a view: a line for listings and
//! indented detail for `show`.

use serde::Serialize;

use hogback_core::domain::{
    Affair, Claim, ClaimState, Ground, Ledger, Period, PeriodId, PeriodInTime, Pointer, Presence,
    Source, Span, Subject, SubjectId, Word,
};
use hogback_core::infra::time_text;

use super::Text;

/// An item named by its id, with its name when the ledger holds it.
#[derive(Debug, Serialize)]
pub struct Named {
    /// Its id.
    id: String,
    /// Its name; left out when the ledger does not hold the item.
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
}

impl Named {
    /// A subject, with its present name.
    pub fn subject(ledger: &Ledger, id: SubjectId) -> Named {
        Named {
            id: id.to_string(),
            name: ledger
                .latest_subject(id)
                .map(|subject| subject.name().to_string()),
        }
    }

    /// A period, with its present name.
    pub fn period(ledger: &Ledger, id: PeriodId) -> Named {
        Named {
            id: id.to_string(),
            name: ledger
                .latest_period(id)
                .map(|period| period.name().to_string()),
        }
    }

    /// `id  name`, or the id alone.
    pub fn line(&self) -> String {
        match &self.name {
            Some(name) => format!("{}  {name}", self.id),
            None => self.id.clone(),
        }
    }
}

/// A subject present at an affair, and how.
#[derive(Debug, Serialize)]
pub struct Present {
    /// The subject.
    #[serde(flatten)]
    subject: Named,
    /// `direct` or `hearsay`.
    presence: &'static str,
}

impl Present {
    /// The subject `id`, present as `presence`.
    pub fn new(ledger: &Ledger, id: SubjectId, presence: Presence) -> Present {
        let presence = match presence {
            Presence::Direct => "direct",
            Presence::Hearsay => "hearsay",
        };
        Present {
            subject: Named::subject(ledger, id),
            presence,
        }
    }

    /// `id  name  presence`.
    pub fn line(&self) -> String {
        format!("{}  {}", self.subject.line(), self.presence)
    }
}

/// A word: a kind and a text.
#[derive(Debug, Serialize)]
pub struct WordView {
    kind: String,
    text: String,
}

impl WordView {
    fn new(word: &Word) -> WordView {
        WordView {
            kind: word.kind().to_string(),
            text: word.text().as_str().to_owned(),
        }
    }

    fn line(&self) -> String {
        format!("{}={}", self.kind, self.text)
    }
}

/// A pointer to something kept outside.
#[derive(Debug, Serialize)]
pub struct PointerView {
    kind: String,
    target: String,
}

impl PointerView {
    fn new(pointer: &Pointer) -> PointerView {
        PointerView {
            kind: pointer.kind().to_string(),
            target: pointer.target().to_owned(),
        }
    }

    fn line(&self) -> String {
        format!("{}:{}", self.kind, self.target)
    }
}

/// A source of an affair.
#[derive(Debug, Serialize)]
pub struct SourceView {
    #[serde(flatten)]
    pointer: PointerView,
    #[serde(skip_serializing_if = "Option::is_none")]
    position: Option<String>,
}

impl SourceView {
    fn new(source: &Source) -> SourceView {
        SourceView {
            pointer: PointerView::new(source.pointer()),
            position: source
                .position()
                .map(|position| position.as_str().to_owned()),
        }
    }

    fn line(&self) -> String {
        match &self.position {
            Some(position) => format!("{} at {position}", self.pointer.line()),
            None => self.pointer.line(),
        }
    }
}

/// A ground of a claim: `{"affair": id}` or `{"pointer": {kind, target}}`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum GroundView {
    /// An affair, by id.
    Affair(String),
    /// A pointer.
    Pointer(PointerView),
}

impl GroundView {
    fn new(ground: &Ground) -> GroundView {
        match ground {
            Ground::Affair(affair) => GroundView::Affair(affair.to_string()),
            Ground::Pointer(pointer) => GroundView::Pointer(PointerView::new(pointer)),
        }
    }

    fn line(&self) -> String {
        match self {
            GroundView::Affair(id) => format!("affair {id}"),
            GroundView::Pointer(pointer) => format!("pointer {}", pointer.line()),
        }
    }
}

/// The first line of a text, for listings.
fn first_line(text: &str) -> &str {
    text.lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("")
        .trim()
}

/// One version of a subject.
#[derive(Debug, Serialize)]
pub struct SubjectRow {
    id: String,
    version: u32,
    name: String,
    other_names: Vec<String>,
    marks: Vec<String>,
}

impl SubjectRow {
    /// The view of `subject`.
    pub fn new(subject: &Subject) -> SubjectRow {
        SubjectRow {
            id: subject.id().to_string(),
            version: subject.version().get(),
            name: subject.name().to_string(),
            other_names: subject
                .other_names()
                .iter()
                .map(ToString::to_string)
                .collect(),
            marks: subject.marks().iter().map(ToString::to_string).collect(),
        }
    }

    /// `id  vN  name`.
    pub fn line(&self) -> String {
        format!("{}  v{}  {}", self.id, self.version, self.name)
    }

    /// The indented detail.
    pub(super) fn detail(&self, out: &mut Text, indent: usize) {
        out.line(indent, &format!("subject {}", self.id));
        out.field(indent + 1, "version", &self.version.to_string());
        out.field(indent + 1, "name", &self.name);
        out.joined(indent + 1, "other names", &self.other_names);
        out.joined(indent + 1, "marks", &self.marks);
    }
}

/// One version of a period.
#[derive(Debug, Serialize)]
pub struct PeriodRow {
    id: String,
    version: u32,
    name: String,
    state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    within: Option<Named>,
    subjects: Vec<Named>,
    words: Vec<WordView>,
}

impl PeriodRow {
    /// The view of `period`, its subjects and wider period named from
    /// `ledger`.
    pub fn new(ledger: &Ledger, period: &Period) -> PeriodRow {
        PeriodRow {
            id: period.id().to_string(),
            version: period.version().get(),
            name: period.name().to_string(),
            state: period.state().to_string(),
            within: period.within().map(|wider| Named::period(ledger, wider)),
            subjects: period
                .subjects()
                .iter()
                .map(|&subject| Named::subject(ledger, subject))
                .collect(),
            words: period.words().iter().map(WordView::new).collect(),
        }
    }

    /// `id  vN  state  name`.
    pub fn line(&self) -> String {
        format!(
            "{}  v{}  {}  {}",
            self.id, self.version, self.state, self.name
        )
    }

    /// The indented detail.
    pub(super) fn detail(&self, out: &mut Text, indent: usize) {
        out.line(indent, &format!("period {}", self.id));
        out.field(indent + 1, "version", &self.version.to_string());
        out.field(indent + 1, "name", &self.name);
        out.field(indent + 1, "state", &self.state);
        if let Some(within) = &self.within {
            out.field(indent + 1, "within", &within.line());
        }
        out.items(
            indent + 1,
            "subjects",
            self.subjects.iter().map(Named::line),
        );
        out.items(indent + 1, "words", self.words.iter().map(WordView::line));
    }
}

/// The days a period's affairs cover.
#[derive(Debug, Serialize)]
pub struct SpanView {
    from: String,
    to: String,
}

impl SpanView {
    /// The view of `span`.
    pub fn new(span: Span) -> SpanView {
        SpanView {
            from: span.from().to_string(),
            to: span.to().to_string(),
        }
    }

    /// `from to to`, or the one day when both are the same.
    pub fn text(&self) -> String {
        if self.from == self.to {
            self.from.clone()
        } else {
            format!("{} to {}", self.from, self.to)
        }
    }
}

/// A period in the course of the ledger: the period, how deep it lies within
/// others, and when its affairs happened.
#[derive(Debug, Serialize)]
pub struct PeriodInTimeRow {
    #[serde(flatten)]
    period: PeriodRow,
    /// How many periods it lies within, one inside the other.
    depth: usize,
    /// The days its affairs cover, those of its inner periods included; left
    /// out when none of them holds an affair.
    #[serde(skip_serializing_if = "Option::is_none")]
    span: Option<SpanView>,
}

impl PeriodInTimeRow {
    /// The view of `line`, named from `ledger`.
    pub fn new(ledger: &Ledger, line: &PeriodInTime<'_>) -> PeriodInTimeRow {
        PeriodInTimeRow {
            period: PeriodRow::new(ledger, line.period()),
            depth: line.depth(),
            span: line.span().map(SpanView::new),
        }
    }

    /// The same row as one that lies within none, for a listing that leaves
    /// its wider periods out.
    pub fn flat(mut self) -> PeriodInTimeRow {
        self.depth = 0;
        self
    }

    /// How many periods it lies within.
    pub fn depth(&self) -> usize {
        self.depth
    }

    /// `id  vN  state  from to to  name`, or `no affairs` for the days.
    pub fn line(&self) -> String {
        let days = self
            .span
            .as_ref()
            .map_or_else(|| "no affairs".to_owned(), SpanView::text);
        format!(
            "{}  v{}  {}  {days}  {}",
            self.period.id, self.period.version, self.period.state, self.period.name
        )
    }
}

/// The course of a ledger as lines: a heading, then every period indented by
/// how deep it lies within others.
pub(super) fn render_course(out: &mut Text, rows: &[PeriodInTimeRow]) {
    out.line(0, "periods (by when their affairs happened):");
    for row in rows {
        out.line(1 + row.depth(), &row.line());
    }
}

/// An affair.
#[derive(Debug, Serialize)]
pub struct AffairRow {
    id: String,
    at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    on: Option<String>,
    about: Vec<Named>,
    words: Vec<WordView>,
    refs: Vec<String>,
    sources: Vec<SourceView>,
    body: String,
}

impl AffairRow {
    /// The view of `affair`, its subjects named from `ledger`.
    pub fn new(ledger: &Ledger, affair: &Affair) -> AffairRow {
        AffairRow {
            id: affair.id().to_string(),
            at: time_text::format(affair.at()),
            on: affair.on().map(ToString::to_string),
            about: affair
                .about()
                .iter()
                .map(|&subject| Named::subject(ledger, subject))
                .collect(),
            words: affair.words().iter().map(WordView::new).collect(),
            refs: affair.refs().iter().map(ToString::to_string).collect(),
            sources: affair.sources().iter().map(SourceView::new).collect(),
            body: affair.body().as_str().to_owned(),
        }
    }

    /// `id  written  on  first line of the body`; `-` when no day is said.
    pub fn line(&self) -> String {
        format!(
            "{}  {}  {}  {}",
            self.id,
            self.at,
            self.on.as_deref().unwrap_or("-"),
            first_line(&self.body)
        )
    }

    /// The indented detail.
    pub(super) fn detail(&self, out: &mut Text, indent: usize) {
        out.line(indent, &format!("affair {}", self.id));
        out.field(indent + 1, "written", &self.at);
        if let Some(on) = &self.on {
            out.field(indent + 1, "on", on);
        }
        out.items(indent + 1, "about", self.about.iter().map(Named::line));
        out.items(indent + 1, "words", self.words.iter().map(WordView::line));
        out.items(indent + 1, "refs", self.refs.iter().cloned());
        out.items(
            indent + 1,
            "sources",
            self.sources.iter().map(SourceView::line),
        );
        out.block(indent + 1, "body", &self.body);
    }
}

/// One version of a claim.
#[derive(Debug, Serialize)]
pub struct ClaimRow {
    id: String,
    version: u32,
    at: String,
    state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    into: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    about: Vec<Named>,
    classifications: Vec<String>,
    tags: Vec<String>,
    grounds: Vec<GroundView>,
    body: String,
}

impl ClaimRow {
    /// The view of `claim`, its subjects named from `ledger`.
    pub fn new(ledger: &Ledger, claim: &Claim) -> ClaimRow {
        let held = claim.held();
        let retirement = claim.state().retirement();
        ClaimRow {
            id: claim.id().to_string(),
            version: claim.version().get(),
            at: time_text::format(claim.at()),
            state: match claim.state() {
                ClaimState::Current => "current",
                ClaimState::Retired(_) => "retired",
            },
            reason: retirement.map(|retired| retired.reason().as_str().to_owned()),
            into: retirement
                .and_then(|retired| retired.into())
                .map(|into| into.to_string()),
            title: held.title().map(|title| title.as_str().to_owned()),
            about: held
                .about()
                .iter()
                .map(|&subject| Named::subject(ledger, subject))
                .collect(),
            classifications: held
                .classifications()
                .iter()
                .map(ToString::to_string)
                .collect(),
            tags: claim.tags().iter().map(ToString::to_string).collect(),
            grounds: held.grounds().iter().map(GroundView::new).collect(),
            body: held.body().as_str().to_owned(),
        }
    }

    /// The version number.
    pub fn version(&self) -> u32 {
        self.version
    }

    /// The time this version was written.
    pub fn at(&self) -> &str {
        &self.at
    }

    /// `current` or `retired`.
    pub fn state(&self) -> &str {
        self.state
    }

    /// `id  vN  state  title`, or the first line of the body when it has no
    /// title.
    pub fn line(&self) -> String {
        let headline = match &self.title {
            Some(title) => title.as_str(),
            None => first_line(&self.body),
        };
        format!("{}  v{}  {}  {headline}", self.id, self.version, self.state)
    }

    /// `replaced id  title: reason`, for a claim named under the claim it was
    /// retired into. The reason is cut to its first line.
    pub fn replaced_line(&self) -> String {
        let headline = match &self.title {
            Some(title) => title.as_str(),
            None => first_line(&self.body),
        };
        match &self.reason {
            Some(reason) => format!(
                "replaced {}  {headline} (because: {})",
                self.id,
                first_line(reason)
            ),
            None => format!("replaced {}  {headline}", self.id),
        }
    }

    /// The indented detail.
    pub(super) fn detail(&self, out: &mut Text, indent: usize) {
        out.line(indent, &format!("claim {}", self.id));
        out.field(indent + 1, "version", &self.version.to_string());
        out.field(indent + 1, "written", &self.at);
        out.field(indent + 1, "state", self.state);
        if let Some(reason) = &self.reason {
            out.block(indent + 1, "reason", reason);
        }
        if let Some(into) = &self.into {
            out.field(indent + 1, "into", into);
        }
        if let Some(title) = &self.title {
            out.field(indent + 1, "title", title);
        }
        out.items(indent + 1, "about", self.about.iter().map(Named::line));
        out.joined(indent + 1, "classifications", &self.classifications);
        out.joined(indent + 1, "tags", &self.tags);
        out.items(
            indent + 1,
            "grounds",
            self.grounds.iter().map(GroundView::line),
        );
        out.block(indent + 1, "body", &self.body);
    }
}
