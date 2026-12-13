//! Everything about one item, for `show`: built from the per-item views of
//! the [`Book`](hogback_core::app::Book).

use std::collections::BTreeMap;

use serde::Serialize;

use hogback_core::app::{AffairView, ClaimView, PeriodView, SubjectView};
use hogback_core::domain::{Affair, ChainEnd, ChangeKind, Claim, Ledger, Presence, SubjectId};

use super::item::{AffairRow, ClaimRow, Named, PeriodRow, Present, SubjectRow};
use super::{Render, Text};

fn present(ledger: &Ledger, presence: &BTreeMap<SubjectId, Presence>) -> Vec<Present> {
    presence
        .iter()
        .map(|(&subject, &how)| Present::new(ledger, subject, how))
        .collect()
}

fn affair_rows(ledger: &Ledger, affairs: &[&Affair]) -> Vec<AffairRow> {
    affairs
        .iter()
        .map(|&affair| AffairRow::new(ledger, affair))
        .collect()
}

fn claim_rows(ledger: &Ledger, claims: &[&Claim]) -> Vec<ClaimRow> {
    claims
        .iter()
        .map(|&claim| ClaimRow::new(ledger, claim))
        .collect()
}

/// Everything about one subject.
#[derive(Debug, Serialize)]
pub struct SubjectShow {
    /// The latest version.
    subject: SubjectRow,
    /// Every version, the latest last.
    versions: Vec<SubjectRow>,
    /// The claims about it, latest versions, in any state.
    claims_about: Vec<ClaimRow>,
}

impl SubjectShow {
    /// The view of `view`.
    pub fn new(ledger: &Ledger, view: &SubjectView<'_>) -> SubjectShow {
        SubjectShow {
            subject: SubjectRow::new(view.latest),
            versions: view
                .versions
                .iter()
                .map(|&version| SubjectRow::new(version))
                .collect(),
            claims_about: claim_rows(ledger, &view.claims_about),
        }
    }
}

impl Render for SubjectShow {
    fn render(&self, out: &mut Text) {
        self.subject.detail(out, 0);
        out.items(0, "versions", self.versions.iter().map(SubjectRow::line));
        out.items(
            0,
            "claims about it",
            self.claims_about.iter().map(ClaimRow::line),
        );
    }
}

/// The days a period's affairs cover.
#[derive(Debug, Serialize)]
pub struct SpanView {
    from: String,
    to: String,
}

/// Everything about one period.
#[derive(Debug, Serialize)]
pub struct PeriodShow {
    /// The latest version.
    period: PeriodRow,
    /// Every version, the latest last.
    versions: Vec<PeriodRow>,
    /// The periods that lie directly within it.
    inner: Vec<Named>,
    /// The affairs it holds by its own placements, in reading order.
    held: Vec<AffairRow>,
    /// The affairs it or a period within it holds, in reading order.
    held_with_inner: Vec<AffairRow>,
    /// The days its affairs cover; left out when it holds none.
    #[serde(skip_serializing_if = "Option::is_none")]
    span: Option<SpanView>,
    /// The subjects attached to it and those its affairs are about.
    scene: Vec<Named>,
    /// The affairs outside it that refer to an affair it holds.
    looked_back_by: Vec<AffairRow>,
}

impl PeriodShow {
    /// The view of `view`.
    pub fn new(ledger: &Ledger, view: &PeriodView<'_>) -> PeriodShow {
        PeriodShow {
            period: PeriodRow::new(ledger, view.latest),
            versions: view
                .versions
                .iter()
                .map(|&period| PeriodRow::new(ledger, period))
                .collect(),
            inner: view
                .inner
                .iter()
                .map(|period| Named::period(ledger, period.id()))
                .collect(),
            held: affair_rows(ledger, &view.held),
            held_with_inner: affair_rows(ledger, &view.held_with_inner),
            span: view.span.map(|span| SpanView {
                from: span.from().to_string(),
                to: span.to().to_string(),
            }),
            scene: view
                .scene
                .iter()
                .map(|&subject| Named::subject(ledger, subject))
                .collect(),
            looked_back_by: affair_rows(ledger, &view.looked_back_by),
        }
    }
}

impl Render for PeriodShow {
    fn render(&self, out: &mut Text) {
        self.period.detail(out, 0);
        if let Some(span) = &self.span {
            out.field(1, "span", &format!("{} to {}", span.from, span.to));
        }
        out.items(0, "versions", self.versions.iter().map(PeriodRow::line));
        out.items(0, "inner periods", self.inner.iter().map(Named::line));
        out.items(0, "holds", self.held.iter().map(AffairRow::line));
        out.items(
            0,
            "holds with inner periods",
            self.held_with_inner.iter().map(AffairRow::line),
        );
        out.items(0, "scene", self.scene.iter().map(Named::line));
        out.items(
            0,
            "looked back by",
            self.looked_back_by.iter().map(AffairRow::line),
        );
    }
}

/// Everything about one affair.
#[derive(Debug, Serialize)]
pub struct AffairShow {
    /// The affair.
    affair: AffairRow,
    /// The periods it is placed in.
    periods: Vec<Named>,
    /// Who was present at it, directly or by hearsay.
    presence: Vec<Present>,
    /// The later affairs that refer back to it.
    referred_back_by: Vec<AffairRow>,
    /// The claims standing on it now, latest versions.
    claims_standing_on: Vec<ClaimRow>,
}

impl AffairShow {
    /// The view of `view`.
    pub fn new(ledger: &Ledger, view: &AffairView<'_>) -> AffairShow {
        AffairShow {
            affair: AffairRow::new(ledger, view.affair),
            periods: view
                .periods
                .iter()
                .map(|period| Named::period(ledger, period.id()))
                .collect(),
            presence: present(ledger, &view.presence),
            referred_back_by: affair_rows(ledger, &view.referred_back_by),
            claims_standing_on: claim_rows(ledger, &view.claims_standing_on),
        }
    }
}

impl Render for AffairShow {
    fn render(&self, out: &mut Text) {
        self.affair.detail(out, 0);
        out.items(0, "periods", self.periods.iter().map(Named::line));
        out.items(0, "present", self.presence.iter().map(Present::line));
        out.items(
            0,
            "referred back by",
            self.referred_back_by.iter().map(AffairRow::line),
        );
        out.items(
            0,
            "claims standing on it",
            self.claims_standing_on.iter().map(ClaimRow::line),
        );
    }
}

/// One version of a claim, and what it changed from the one before.
#[derive(Debug, Serialize)]
pub struct ClaimVersionView {
    /// The version.
    #[serde(flatten)]
    claim: ClaimRow,
    /// `held`, `tags`, `state`; empty for the first version.
    changed: Vec<&'static str>,
}

impl ClaimVersionView {
    fn line(&self) -> String {
        let changed = if self.changed.is_empty() {
            "written".to_owned()
        } else {
            format!("changed {}", self.changed.join(", "))
        };
        format!(
            "v{}  {}  {}  {changed}",
            self.claim.version(),
            self.claim.at(),
            self.claim.state()
        )
    }
}

/// The replacements followed from a claim to what holds now.
#[derive(Debug, Serialize)]
pub struct ChainView {
    /// The latest version of every claim reached, the starting claim first.
    steps: Vec<ClaimRow>,
    /// `holds`, `ends-retired`, `missing` or `cycle`.
    end: &'static str,
    /// The claim the end names.
    end_claim: String,
}

/// Everything about one claim.
#[derive(Debug, Serialize)]
pub struct ClaimShow {
    /// The latest version.
    claim: ClaimRow,
    /// Every version, the latest last, with what each changed.
    versions: Vec<ClaimVersionView>,
    /// The chain of replacements to what holds now.
    chain: ChainView,
    /// The claims retired into it.
    replaced: Vec<ClaimRow>,
    /// Who was present at the affairs it stands on.
    scene: Vec<Present>,
}

impl ClaimShow {
    /// The view of `view`.
    pub fn new(ledger: &Ledger, view: &ClaimView<'_>) -> ClaimShow {
        let (end, end_claim) = match view.chain.end() {
            ChainEnd::Holds(claim) => ("holds", claim.id()),
            ChainEnd::EndsRetired(claim) => ("ends-retired", claim.id()),
            ChainEnd::Missing(claim) => ("missing", claim),
            ChainEnd::Cycle(claim) => ("cycle", claim),
        };
        ClaimShow {
            claim: ClaimRow::new(ledger, view.latest),
            versions: view
                .versions
                .iter()
                .map(|version| ClaimVersionView {
                    claim: ClaimRow::new(ledger, version.claim),
                    changed: version
                        .changed
                        .iter()
                        .map(|&kind| change_word(kind))
                        .collect(),
                })
                .collect(),
            chain: ChainView {
                steps: claim_rows(ledger, view.chain.steps()),
                end,
                end_claim: end_claim.to_string(),
            },
            replaced: claim_rows(ledger, &view.replaced),
            scene: present(ledger, &view.scene),
        }
    }
}

fn change_word(kind: ChangeKind) -> &'static str {
    match kind {
        ChangeKind::Held => "held",
        ChangeKind::Tags => "tags",
        ChangeKind::State => "state",
    }
}

impl Render for ClaimShow {
    fn render(&self, out: &mut Text) {
        self.claim.detail(out, 0);
        out.items(
            0,
            "versions",
            self.versions.iter().map(ClaimVersionView::line),
        );
        out.line(0, "chain:");
        for step in &self.chain.steps {
            out.line(1, &step.line());
        }
        out.field(
            1,
            "ends",
            &format!("{} {}", self.chain.end, self.chain.end_claim),
        );
        out.items(0, "replaced", self.replaced.iter().map(ClaimRow::line));
        out.items(
            0,
            "scene of its grounds",
            self.scene.iter().map(Present::line),
        );
    }
}
