//! The views of the schema and the brief.

use serde::Serialize;

use hogback_core::app::SchemaReport;
use hogback_core::domain::{Allowed, Brief, BriefSection, Ledger, Schema};
use hogback_core::infra::time_text;

use super::item::render_course;
use super::{ClaimRow, PeriodInTimeRow, PeriodRow, Render, Text};

/// A period open now, with the wider periods it lies within.
#[derive(Debug, Serialize)]
struct OpenView {
    period: PeriodRow,
    within: Vec<PeriodRow>,
}

/// One claim of the brief, with the claims retired into it.
#[derive(Debug, Serialize)]
struct LineView {
    #[serde(flatten)]
    claim: ClaimRow,
    replaced: Vec<ClaimRow>,
}

/// One section of the brief.
#[derive(Debug, Serialize)]
struct SectionView {
    title: String,
    claims: Vec<LineView>,
    left_out: usize,
    /// How many of the claims left out replaced an earlier claim.
    left_out_replacing: usize,
    /// The command that lists every claim the section selects.
    list_with: String,
}

/// What a reader who enters a ledger is given first.
#[derive(Debug, Serialize)]
pub struct BriefView {
    schema: String,
    /// The latest day an affair happened; left out when there is none.
    #[serde(skip_serializing_if = "Option::is_none")]
    last_happened: Option<String>,
    /// The latest time anything was written; left out when nothing was.
    #[serde(skip_serializing_if = "Option::is_none")]
    last_written: Option<String>,
    open_periods: Vec<OpenView>,
    /// Every period, by when its affairs happened, each followed by the
    /// periods within it.
    periods: Vec<PeriodInTimeRow>,
    sections: Vec<SectionView>,
    shown: usize,
    elsewhere: usize,
    retired: usize,
    retired_into_nothing: usize,
}

/// The command that lists every claim a section selects.
fn list_command(section: &BriefSection) -> String {
    match section.value() {
        Some(value) => format!(
            "hogback claim list --classification {}={value}",
            section.name()
        ),
        None => "hogback claim list".to_owned(),
    }
}

impl BriefView {
    /// The view of `brief`, its subjects and periods named from `ledger`.
    pub fn new(ledger: &Ledger, brief: &Brief<'_>) -> BriefView {
        let open_periods = brief
            .open_periods()
            .iter()
            .map(|open| OpenView {
                period: PeriodRow::new(ledger, open.period()),
                within: open
                    .within()
                    .iter()
                    .map(|wider| PeriodRow::new(ledger, wider))
                    .collect(),
            })
            .collect();
        let sections = brief
            .parts()
            .iter()
            .map(|part| SectionView {
                title: part.title().as_str().to_owned(),
                claims: part
                    .lines()
                    .iter()
                    .map(|line| LineView {
                        claim: ClaimRow::new(ledger, line.claim()),
                        replaced: line
                            .replaced()
                            .iter()
                            .map(|old| ClaimRow::new(ledger, old))
                            .collect(),
                    })
                    .collect(),
                left_out: part.left_out(),
                left_out_replacing: part.left_out_replacing(),
                list_with: list_command(part.section()),
            })
            .collect();
        BriefView {
            schema: brief.schema().as_str().to_owned(),
            last_happened: brief.last_happened().map(|day| day.to_string()),
            last_written: brief.last_written().map(time_text::format),
            open_periods,
            periods: brief
                .course()
                .iter()
                .map(|line| PeriodInTimeRow::new(ledger, line))
                .collect(),
            sections,
            shown: brief.shown(),
            elsewhere: brief.elsewhere(),
            retired: brief.retired(),
            retired_into_nothing: brief.retired_into_nothing(),
        }
    }
}

impl Render for BriefView {
    fn render(&self, out: &mut Text) {
        out.line(0, &format!("brief (schema {})", self.schema));
        if let (Some(happened), Some(written)) = (&self.last_happened, &self.last_written) {
            out.line(
                0,
                &format!(
                    "as of: the last affair happened {happened}; last written {written}. \
                     Nothing later is in the ledger."
                ),
            );
        }
        render_course(out, &self.periods);
        for section in &self.sections {
            out.line(0, &format!("{}:", section.title));
            for line in &section.claims {
                out.line(1, &line.claim.line());
                for old in &line.replaced {
                    out.line(2, &old.replaced_line());
                }
            }
            if section.left_out > 0 {
                out.line(
                    1,
                    &format!(
                        "({} more not shown, {} of them replaced an earlier claim; all of \
                         them: {})",
                        section.left_out, section.left_out_replacing, section.list_with
                    ),
                );
            }
        }
        out.line(
            0,
            &format!(
                "current claims that no section above selects: {}",
                self.elsewhere
            ),
        );
        if self.retired > 0 {
            out.line(
                0,
                &format!(
                    "retired claims: {}, {} of them with nothing in their place \
                     (hogback claim list --state retired)",
                    self.retired, self.retired_into_nothing
                ),
            );
        }
    }
}

/// The rule of one classification.
#[derive(Debug, Serialize)]
struct RuleView {
    name: String,
    arity: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    values: Option<Vec<String>>,
    required: bool,
}

/// One section of the brief, as the schema declares it.
#[derive(Debug, Serialize)]
struct DeclaredSection {
    title: String,
    classification: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    limit: Option<usize>,
    order: &'static str,
}

/// The schema of a ledger.
#[derive(Debug, Serialize)]
pub struct SchemaView {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    brief_limit: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    marks: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    affair_words: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    period_words: Option<Vec<String>>,
    classifications: Vec<RuleView>,
    brief: Vec<DeclaredSection>,
}

/// The values of a closed set, as texts; `None` when anything is allowed.
fn values_of(allowed: &Allowed) -> Option<Vec<String>> {
    allowed
        .values()
        .map(|values| values.iter().map(ToString::to_string).collect())
}

/// `any`, or the values separated by commas.
fn shown(values: Option<&Vec<String>>) -> String {
    values.map_or_else(|| "any".to_owned(), |values| values.join(", "))
}

impl SchemaView {
    /// The view of `schema`.
    pub fn new(schema: &Schema) -> SchemaView {
        SchemaView {
            name: schema.name().as_str().to_owned(),
            brief_limit: schema.brief_limit(),
            marks: values_of(schema.marks()),
            affair_words: values_of(schema.affair_words()),
            period_words: values_of(schema.period_words()),
            classifications: schema
                .rules()
                .map(|rule| RuleView {
                    name: rule.name().as_str().to_owned(),
                    arity: rule.arity().as_str(),
                    values: values_of(rule.values()),
                    required: rule.is_required(),
                })
                .collect(),
            brief: schema
                .sections()
                .iter()
                .map(|section| DeclaredSection {
                    title: section.title().as_str().to_owned(),
                    classification: section.name().as_str().to_owned(),
                    value: section.value().map(ToString::to_string),
                    limit: section.limit(),
                    order: section.order().as_str(),
                })
                .collect(),
        }
    }
}

impl Render for SchemaView {
    fn render(&self, out: &mut Text) {
        out.field(0, "schema", &self.name);
        let limit = self
            .brief_limit
            .map_or_else(|| "none".to_owned(), |limit| limit.to_string());
        out.field(0, "brief limit", &limit);
        out.field(0, "marks", &shown(self.marks.as_ref()));
        out.field(0, "affair words", &shown(self.affair_words.as_ref()));
        out.field(0, "period words", &shown(self.period_words.as_ref()));
        out.line(0, "classifications:");
        for rule in &self.classifications {
            let required = if rule.required { ", required" } else { "" };
            out.line(
                1,
                &format!(
                    "{} ({}{required}): {}",
                    rule.name,
                    rule.arity,
                    shown(rule.values.as_ref())
                ),
            );
        }
        out.line(0, "brief:");
        for section in &self.brief {
            let value = section.value.as_deref().unwrap_or("*");
            let limit = section
                .limit
                .map_or_else(|| "all".to_owned(), |limit| limit.to_string());
            out.line(
                1,
                &format!(
                    "{}: {}={value}, {limit}, {} first",
                    section.title, section.classification, section.order
                ),
            );
        }
    }
}

/// One item of a ledger that holds something its schema does not allow.
#[derive(Debug, Serialize)]
struct FindingView {
    item: String,
    problem: String,
}

/// What a ledger holds that its schema does not allow.
#[derive(Debug, Serialize)]
pub struct SchemaCheckView {
    #[serde(skip_serializing_if = "Option::is_none")]
    schema: Option<String>,
    within: bool,
    findings: Vec<FindingView>,
}

impl SchemaCheckView {
    /// The view of `report`.
    pub fn new(report: &SchemaReport) -> SchemaCheckView {
        SchemaCheckView {
            schema: report.schema.as_ref().map(ToString::to_string),
            within: report.is_within(),
            findings: report
                .findings
                .iter()
                .map(|finding| FindingView {
                    item: finding.item.to_string(),
                    problem: finding.violation.to_string(),
                })
                .collect(),
        }
    }

    /// Whether the ledger holds nothing its schema does not allow.
    pub fn is_within(&self) -> bool {
        self.within
    }
}

impl Render for SchemaCheckView {
    fn render(&self, out: &mut Text) {
        match &self.schema {
            None => out.line(0, "the ledger has no schema: anything is allowed"),
            Some(schema) if self.within => {
                out.line(0, &format!("everything is within the schema {schema}"));
            }
            Some(schema) => {
                out.line(0, &format!("not within the schema {schema}:"));
                for finding in &self.findings {
                    out.line(1, &format!("{}: {}", finding.item, finding.problem));
                }
            }
        }
    }
}
