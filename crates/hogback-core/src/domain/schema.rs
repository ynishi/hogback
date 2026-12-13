//! The schema of one use of a ledger: which classifications, marks and words
//! it has, and how its brief is laid out.
//!
//! The core carries classifications, tags, words and marks without giving any
//! value a meaning ([`super::tagging`]). A schema is where one use says what
//! its values are: a project sorts its claims into what it aims at and what
//! it is, another use sorts them differently, and the core serves both.
//!
//! ```text
//!  Schema
//!   ├─ ClassificationRule*   name, one or many, the values allowed, required?
//!   ├─ marks                 which marks a subject may carry
//!   ├─ affair words          which kinds of word an affair may carry
//!   ├─ period words          which kinds of word a period may carry
//!   └─ BriefSection*         which claims the brief shows, how many, in what order
//!
//!  write:  values ──Schema::check_*──> [] (allowed) | [Violation, ...] (refused)
//!  read:   Ledger + Schema ──find_violations──> [SchemaFinding, ...]
//! ```
//!
//! # Invariants
//!
//! - A classification is declared once. A rule that names its values names at
//!   least one.
//! - A section of the brief selects a declared classification, and a value
//!   the rule allows. The limit of a section and the limit of the whole brief
//!   may each be left out, and then nothing is cut; a limit that is given is
//!   at least 1.
//! - A schema reports and never repairs: [`find_violations`] lists what a
//!   ledger holds that the schema does not allow, such as what was written
//!   before the schema changed.
//! - What cannot change is not checked after the fact: a retired claim and
//!   an affair were written under the schema of their day and stay readable
//!   as they were. Only what a new version can bring within the schema is
//!   listed.
//!
//! # Errors
//!
//! [`SchemaError`] is a schema that cannot be built; each variant names the
//! rule or the section to fix. [`Violation`] is one thing a schema does not
//! allow; it names the classification, the mark or the word.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use thiserror::Error;

use super::{Claim, ClaimId, Classification, Label, Ledger, PeriodId, SubjectId, Title, Word};

/// Whether a claim may carry one value of a classification or several.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Arity {
    /// At most one value.
    One,
    /// Any number of values.
    Many,
}

impl Arity {
    /// Both arities.
    pub const ALL: [Arity; 2] = [Arity::One, Arity::Many];

    /// The lowercase word: `one` or `many`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::One => "one",
            Self::Many => "many",
        }
    }

    /// The arity a word names.
    ///
    /// # Errors
    ///
    /// [`SchemaError::UnknownWord`] when the text is neither `one` nor `many`.
    pub fn parse(text: &str) -> Result<Arity, SchemaError> {
        Self::ALL
            .into_iter()
            .find(|arity| arity.as_str() == text)
            .ok_or_else(|| SchemaError::UnknownWord {
                what: "an arity",
                text: text.to_owned(),
                allowed: "`one` or `many`",
            })
    }
}

impl fmt::Display for Arity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Which values are allowed: any, or the ones of a closed set.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Allowed {
    /// Any value.
    Any,
    /// Only these values.
    Of(BTreeSet<Label>),
}

/// `any value`, or the values of the closed set separated by commas: what a
/// refusal shows so that the writer can fix the call without a second
/// command.
impl fmt::Display for Allowed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Any => f.write_str("any value"),
            Self::Of(values) => f.write_str(&joined(values)),
        }
    }
}

/// The labels separated by commas, in order.
fn joined(labels: &BTreeSet<Label>) -> String {
    labels
        .iter()
        .map(Label::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}

impl Allowed {
    /// Whether `value` is allowed.
    #[must_use]
    pub fn allows(&self, value: &Label) -> bool {
        match self {
            Self::Any => true,
            Self::Of(values) => values.contains(value),
        }
    }

    /// The closed set, when there is one.
    #[must_use]
    pub const fn values(&self) -> Option<&BTreeSet<Label>> {
        match self {
            Self::Any => None,
            Self::Of(values) => Some(values),
        }
    }
}

/// How one classification is used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassificationRule {
    name: Label,
    arity: Arity,
    values: Allowed,
    required: bool,
}

impl ClassificationRule {
    /// A rule for the classification `name`.
    ///
    /// # Errors
    ///
    /// [`SchemaError::NoValues`] when `values` is a closed set with nothing in
    /// it: no claim could carry the classification.
    pub fn new(
        name: Label,
        arity: Arity,
        values: Allowed,
        required: bool,
    ) -> Result<ClassificationRule, SchemaError> {
        if values.values().is_some_and(BTreeSet::is_empty) {
            return Err(SchemaError::NoValues { name });
        }
        Ok(ClassificationRule {
            name,
            arity,
            values,
            required,
        })
    }

    /// The name of the classification.
    #[must_use]
    pub const fn name(&self) -> &Label {
        &self.name
    }

    /// Whether a claim carries one value or several.
    #[must_use]
    pub const fn arity(&self) -> Arity {
        self.arity
    }

    /// The values allowed.
    #[must_use]
    pub const fn values(&self) -> &Allowed {
        &self.values
    }

    /// Whether every claim must carry the classification.
    #[must_use]
    pub const fn is_required(&self) -> bool {
        self.required
    }
}

/// The order of the claims of a section of the brief.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Order {
    /// The version written last comes first.
    Newest,
    /// The version written first comes first.
    Oldest,
}

impl Order {
    /// Both orders.
    pub const ALL: [Order; 2] = [Order::Newest, Order::Oldest];

    /// The lowercase word: `newest` or `oldest`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Newest => "newest",
            Self::Oldest => "oldest",
        }
    }

    /// The order a word names.
    ///
    /// # Errors
    ///
    /// [`SchemaError::UnknownWord`] when the text is neither `newest` nor
    /// `oldest`.
    pub fn parse(text: &str) -> Result<Order, SchemaError> {
        Self::ALL
            .into_iter()
            .find(|order| order.as_str() == text)
            .ok_or_else(|| SchemaError::UnknownWord {
                what: "an order",
                text: text.to_owned(),
                allowed: "`newest` or `oldest`",
            })
    }
}

impl fmt::Display for Order {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One section of the brief: the current claims with one classification,
/// all of them or up to a limit, in an order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BriefSection {
    title: Title,
    name: Label,
    value: Option<Label>,
    limit: Option<usize>,
    order: Order,
}

impl BriefSection {
    /// A section that shows the claims classified `name`, with the value
    /// `value` when one is given and with any value otherwise.
    ///
    /// # Errors
    ///
    /// [`SchemaError::ZeroLimit`] when `limit` is 0: leave the section out
    /// instead.
    pub fn new(
        title: Title,
        name: Label,
        value: Option<Label>,
        limit: Option<usize>,
        order: Order,
    ) -> Result<BriefSection, SchemaError> {
        if limit == Some(0) {
            return Err(SchemaError::ZeroLimit {
                section: title.as_str().to_owned(),
            });
        }
        Ok(BriefSection {
            title,
            name,
            value,
            limit,
            order,
        })
    }

    /// The title of the section.
    #[must_use]
    pub const fn title(&self) -> &Title {
        &self.title
    }

    /// The classification the section selects.
    #[must_use]
    pub const fn name(&self) -> &Label {
        &self.name
    }

    /// The value the section selects; `None` for any value.
    #[must_use]
    pub const fn value(&self) -> Option<&Label> {
        self.value.as_ref()
    }

    /// How many claims the section shows at most; `None` for all.
    #[must_use]
    pub const fn limit(&self) -> Option<usize> {
        self.limit
    }

    /// The order of its claims.
    #[must_use]
    pub const fn order(&self) -> Order {
        self.order
    }

    /// Whether the section shows a claim with these classifications.
    #[must_use]
    pub fn selects(&self, classifications: &BTreeSet<Classification>) -> bool {
        classifications.iter().any(|classification| {
            classification.name() == &self.name
                && self
                    .value
                    .as_ref()
                    .is_none_or(|value| classification.value() == value)
        })
    }
}

/// The parts a schema is made of, for [`Schema::new`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaParts {
    /// The name of the schema.
    pub name: Label,
    /// The rules of the classifications.
    pub rules: Vec<ClassificationRule>,
    /// The marks a subject may carry.
    pub marks: Allowed,
    /// The kinds of word an affair may carry.
    pub affair_words: Allowed,
    /// The kinds of word a period may carry.
    pub period_words: Allowed,
    /// The sections of the brief, in the order they are shown.
    pub sections: Vec<BriefSection>,
    /// How many claims the whole brief shows at most; `None` for no limit.
    pub brief_limit: Option<usize>,
}

/// The schema of one use of a ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schema {
    name: Label,
    rules: BTreeMap<Label, ClassificationRule>,
    marks: Allowed,
    affair_words: Allowed,
    period_words: Allowed,
    sections: Vec<BriefSection>,
    brief_limit: Option<usize>,
}

impl Schema {
    /// A schema made of `parts`.
    ///
    /// # Errors
    ///
    /// [`SchemaError`] when a classification is declared twice, a section
    /// selects a classification that is not declared or a value its rule does
    /// not allow, or the limit of the brief is 0.
    pub fn new(parts: SchemaParts) -> Result<Schema, SchemaError> {
        if parts.brief_limit == Some(0) {
            return Err(SchemaError::ZeroBriefLimit);
        }
        let mut rules = BTreeMap::new();
        for rule in parts.rules {
            let name = rule.name().clone();
            if rules.insert(name.clone(), rule).is_some() {
                return Err(SchemaError::DeclaredTwice { name });
            }
        }
        for section in &parts.sections {
            check_section(&rules, section)?;
        }
        Ok(Schema {
            name: parts.name,
            rules,
            marks: parts.marks,
            affair_words: parts.affair_words,
            period_words: parts.period_words,
            sections: parts.sections,
            brief_limit: parts.brief_limit,
        })
    }

    /// The name of the schema.
    #[must_use]
    pub const fn name(&self) -> &Label {
        &self.name
    }

    /// The rules of the classifications, by name.
    pub fn rules(&self) -> impl Iterator<Item = &ClassificationRule> {
        self.rules.values()
    }

    /// The rule of one classification.
    #[must_use]
    pub fn rule(&self, name: &Label) -> Option<&ClassificationRule> {
        self.rules.get(name)
    }

    /// The marks a subject may carry.
    #[must_use]
    pub const fn marks(&self) -> &Allowed {
        &self.marks
    }

    /// The kinds of word an affair may carry.
    #[must_use]
    pub const fn affair_words(&self) -> &Allowed {
        &self.affair_words
    }

    /// The kinds of word a period may carry.
    #[must_use]
    pub const fn period_words(&self) -> &Allowed {
        &self.period_words
    }

    /// The sections of the brief, in the order they are shown.
    #[must_use]
    pub fn sections(&self) -> &[BriefSection] {
        &self.sections
    }

    /// How many claims the whole brief shows at most; `None` when the schema
    /// gives no limit and nothing is cut for the whole.
    #[must_use]
    pub const fn brief_limit(&self) -> Option<usize> {
        self.brief_limit
    }

    /// What the classifications of a claim hold that this schema does not
    /// allow; empty when they are allowed.
    #[must_use]
    pub fn check_classifications(
        &self,
        classifications: &BTreeSet<Classification>,
    ) -> Vec<Violation> {
        let mut found = Vec::new();
        let mut counts: BTreeMap<&Label, usize> = BTreeMap::new();
        for classification in classifications {
            let name = classification.name();
            *counts.entry(name).or_insert(0) += 1;
            match self.rules.get(name) {
                None => found.push(Violation::NotDeclared {
                    name: name.clone(),
                    declared: self.rules.keys().cloned().collect(),
                }),
                Some(rule) if !rule.values().allows(classification.value()) => {
                    found.push(Violation::ValueNotAllowed {
                        name: name.clone(),
                        value: classification.value().clone(),
                        allowed: rule.values().clone(),
                    });
                }
                Some(_) => {}
            }
        }
        for rule in self.rules.values() {
            let count = counts.get(rule.name()).copied().unwrap_or(0);
            if count > 1 && rule.arity() == Arity::One {
                found.push(Violation::MoreThanOne {
                    name: rule.name().clone(),
                });
            }
            if count == 0 && rule.is_required() {
                found.push(Violation::Missing {
                    name: rule.name().clone(),
                    allowed: rule.values().clone(),
                });
            }
        }
        found.sort();
        found.dedup();
        found
    }

    /// The marks of a subject that this schema does not allow.
    #[must_use]
    pub fn check_marks(&self, marks: &BTreeSet<Label>) -> Vec<Violation> {
        marks
            .iter()
            .filter(|mark| !self.marks.allows(mark))
            .map(|mark| Violation::MarkNotAllowed {
                mark: mark.clone(),
                allowed: self.marks.clone(),
            })
            .collect()
    }

    /// The kinds of word of an affair that this schema does not allow.
    #[must_use]
    pub fn check_affair_words(&self, words: &BTreeSet<Word>) -> Vec<Violation> {
        kinds_not_allowed(&self.affair_words, words)
            .into_iter()
            .map(|kind| Violation::AffairWordNotAllowed {
                kind,
                allowed: self.affair_words.clone(),
            })
            .collect()
    }

    /// The kinds of word of a period that this schema does not allow.
    #[must_use]
    pub fn check_period_words(&self, words: &BTreeSet<Word>) -> Vec<Violation> {
        kinds_not_allowed(&self.period_words, words)
            .into_iter()
            .map(|kind| Violation::PeriodWordNotAllowed {
                kind,
                allowed: self.period_words.clone(),
            })
            .collect()
    }
}

/// A section selects a declared classification and a value its rule allows.
fn check_section(
    rules: &BTreeMap<Label, ClassificationRule>,
    section: &BriefSection,
) -> Result<(), SchemaError> {
    let Some(rule) = rules.get(section.name()) else {
        return Err(SchemaError::SectionSelectsUndeclared {
            section: section.title().as_str().to_owned(),
            name: section.name().clone(),
        });
    };
    match section.value() {
        Some(value) if !rule.values().allows(value) => Err(SchemaError::SectionSelectsNoValue {
            section: section.title().as_str().to_owned(),
            name: section.name().clone(),
            value: value.clone(),
        }),
        _ => Ok(()),
    }
}

/// The kinds among `words` that `allowed` does not hold, each once.
fn kinds_not_allowed(allowed: &Allowed, words: &BTreeSet<Word>) -> BTreeSet<Label> {
    words
        .iter()
        .map(Word::kind)
        .filter(|kind| !allowed.allows(kind))
        .cloned()
        .collect()
}

/// A schema that cannot be built.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SchemaError {
    /// A classification has two rules. Keep one.
    #[error("the classification `{name}` is declared twice; keep one rule for it")]
    DeclaredTwice {
        /// The classification.
        name: Label,
    },
    /// A rule names its values and names none. Name at least one value, or
    /// allow any.
    #[error(
        "the classification `{name}` allows no value; name at least one, or leave the values out \
         to allow any"
    )]
    NoValues {
        /// The classification.
        name: Label,
    },
    /// A section of the brief selects a classification with no rule. Declare
    /// the classification, or change the section.
    #[error(
        "the section `{section}` of the brief selects the classification `{name}`, which is not \
         declared"
    )]
    SectionSelectsUndeclared {
        /// The title of the section.
        section: String,
        /// The classification it selects.
        name: Label,
    },
    /// A section of the brief selects a value its classification does not
    /// allow, so it could never show a claim.
    #[error(
        "the section `{section}` of the brief selects `{name}={value}`, a value the \
         classification does not allow"
    )]
    SectionSelectsNoValue {
        /// The title of the section.
        section: String,
        /// The classification it selects.
        name: Label,
        /// The value it selects.
        value: Label,
    },
    /// A section has a limit of 0. Leave the section out, or raise the limit.
    #[error("the section `{section}` of the brief has a limit of 0; leave it out instead")]
    ZeroLimit {
        /// The title of the section.
        section: String,
    },
    /// The whole brief has a limit of 0. Give a limit of at least 1, or
    /// leave it out for no limit.
    #[error("the brief has a limit of 0; give a limit of at least 1, or leave it out for no limit")]
    ZeroBriefLimit,
    /// A word is not one of a closed set.
    #[error("`{text}` is not {what}; write {allowed}")]
    UnknownWord {
        /// What the word should have been, with its article.
        what: &'static str,
        /// The text given.
        text: String,
        /// The words allowed.
        allowed: &'static str,
    },
}

/// One thing a schema does not allow.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Error)]
pub enum Violation {
    /// A classification the schema does not declare.
    #[error(
        "the classification `{name}` is not declared by the schema, which declares: {}",
        joined(.declared)
    )]
    NotDeclared {
        /// The classification.
        name: Label,
        /// The classifications the schema declares.
        declared: BTreeSet<Label>,
    },
    /// A value its classification does not allow.
    #[error("`{value}` is not a value of the classification `{name}`, which takes: {allowed}")]
    ValueNotAllowed {
        /// The classification.
        name: Label,
        /// The value.
        value: Label,
        /// The values the classification takes.
        allowed: Allowed,
    },
    /// Several values of a classification that takes one.
    #[error("the classification `{name}` takes one value, and several are given")]
    MoreThanOne {
        /// The classification.
        name: Label,
    },
    /// No value of a classification every claim must carry.
    #[error("the classification `{name}` is required, and none is given; it takes: {allowed}")]
    Missing {
        /// The classification.
        name: Label,
        /// The values the classification takes.
        allowed: Allowed,
    },
    /// A mark the schema does not allow on a subject.
    #[error("the mark `{mark}` is not allowed by the schema, which allows: {allowed}")]
    MarkNotAllowed {
        /// The mark.
        mark: Label,
        /// The marks the schema allows.
        allowed: Allowed,
    },
    /// A kind of word the schema does not allow on an affair.
    #[error(
        "a word of the kind `{kind}` is not allowed on an affair by the schema, which allows: \
         {allowed}"
    )]
    AffairWordNotAllowed {
        /// The kind of word.
        kind: Label,
        /// The kinds of word the schema allows on an affair.
        allowed: Allowed,
    },
    /// A kind of word the schema does not allow on a period.
    #[error(
        "a word of the kind `{kind}` is not allowed on a period by the schema, which allows: \
         {allowed}"
    )]
    PeriodWordNotAllowed {
        /// The kind of word.
        kind: Label,
        /// The kinds of word the schema allows on a period.
        allowed: Allowed,
    },
}

/// The item of a ledger a [`SchemaFinding`] is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SchemaItem {
    /// A claim, at its latest version.
    Claim(ClaimId),
    /// A period, at its latest version.
    Period(PeriodId),
    /// A subject, at its latest version.
    Subject(SubjectId),
}

impl fmt::Display for SchemaItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Claim(id) => write!(f, "claim {id}"),
            Self::Period(id) => write!(f, "period {id}"),
            Self::Subject(id) => write!(f, "subject {id}"),
        }
    }
}

/// One item of a ledger that holds something its schema does not allow.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SchemaFinding {
    /// The item.
    pub item: SchemaItem,
    /// What it holds that is not allowed.
    pub violation: Violation,
}

impl fmt::Display for SchemaFinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.item, self.violation)
    }
}

/// Everything a ledger holds that `schema` does not allow, sorted.
///
/// The current claims and the latest versions of the subjects and periods
/// are checked: each can be brought within the schema by a new version. A
/// retired claim and an affair are not: neither can change, so one written
/// under an earlier schema would be a finding nothing could ever clear. The
/// words of an affair are checked when it is written.
#[must_use]
pub fn find_violations(ledger: &Ledger, schema: &Schema) -> Vec<SchemaFinding> {
    let mut found = Vec::new();
    let mut add = |item: SchemaItem, violations: Vec<Violation>| {
        found.extend(
            violations
                .into_iter()
                .map(|violation| SchemaFinding { item, violation }),
        );
    };
    for claim in ledger.latest_claims().filter(|claim| is_current(claim)) {
        add(
            SchemaItem::Claim(claim.id()),
            schema.check_classifications(claim.held().classifications()),
        );
    }
    for subject in ledger.latest_subjects() {
        add(
            SchemaItem::Subject(subject.id()),
            schema.check_marks(subject.marks()),
        );
    }
    for period in ledger.latest_periods() {
        add(
            SchemaItem::Period(period.id()),
            schema.check_period_words(period.words()),
        );
    }
    found.sort();
    found
}

fn is_current(claim: &Claim) -> bool {
    claim.state().is_current()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label(text: &str) -> Label {
        Label::new(text).unwrap()
    }

    fn classification(text: &str) -> Classification {
        Classification::parse(text).unwrap()
    }

    fn values(texts: &[&str]) -> Allowed {
        Allowed::Of(texts.iter().map(|text| label(text)).collect())
    }

    fn project() -> Schema {
        let kind = ClassificationRule::new(
            label("kind"),
            Arity::One,
            values(&["aim", "state", "decision"]),
            true,
        )
        .unwrap();
        let area =
            ClassificationRule::new(label("area"), Arity::Many, Allowed::Any, false).unwrap();
        let aims = BriefSection::new(
            Title::new("Where it is heading").unwrap(),
            label("kind"),
            Some(label("aim")),
            None,
            Order::Oldest,
        )
        .unwrap();
        Schema::new(SchemaParts {
            name: label("project"),
            rules: vec![kind, area],
            marks: values(&["person", "repo"]),
            affair_words: Allowed::Any,
            period_words: values(&["goal"]),
            sections: vec![aims],
            brief_limit: Some(10),
        })
        .unwrap()
    }

    fn set(texts: &[&str]) -> BTreeSet<Classification> {
        texts.iter().map(|text| classification(text)).collect()
    }

    #[test]
    fn allowed_classifications_pass() {
        let schema = project();
        assert!(schema.check_classifications(&set(&["kind=aim"])).is_empty());
        assert!(
            schema
                .check_classifications(&set(&["kind=state", "area=cli", "area=store"]))
                .is_empty()
        );
    }

    #[test]
    fn each_violation_is_named() {
        let schema = project();
        let kinds = values(&["aim", "state", "decision"]);
        assert_eq!(
            schema.check_classifications(&set(&[])),
            vec![Violation::Missing {
                name: label("kind"),
                allowed: kinds.clone(),
            }]
        );
        let refused = schema.check_classifications(&set(&["kind=wish"]));
        assert_eq!(
            refused,
            vec![Violation::ValueNotAllowed {
                name: label("kind"),
                value: label("wish"),
                allowed: kinds,
            }]
        );
        // The refusal says what is allowed, so the writer needs no second
        // command to fix the call.
        assert_eq!(
            refused[0].to_string(),
            "`wish` is not a value of the classification `kind`, which takes: aim, decision, state"
        );
        assert_eq!(
            schema.check_classifications(&set(&["kind=aim", "kind=state"])),
            vec![Violation::MoreThanOne {
                name: label("kind")
            }]
        );
        assert_eq!(
            schema.check_classifications(&set(&["kind=aim", "mood=calm"])),
            vec![Violation::NotDeclared {
                name: label("mood"),
                declared: [label("area"), label("kind")].into_iter().collect(),
            }]
        );
    }

    #[test]
    fn marks_and_words_are_checked() {
        let schema = project();
        let marks: BTreeSet<Label> = [label("person"), label("team")].into_iter().collect();
        assert_eq!(
            schema.check_marks(&marks),
            vec![Violation::MarkNotAllowed {
                mark: label("team"),
                allowed: values(&["person", "repo"]),
            }]
        );
        let word = |kind: &str| {
            Word::new(
                label(kind),
                crate::domain::WordText::new("something").unwrap(),
            )
        };
        let words: BTreeSet<Word> = [word("goal"), word("place")].into_iter().collect();
        assert!(schema.check_affair_words(&words).is_empty());
        assert_eq!(
            schema.check_period_words(&words),
            vec![Violation::PeriodWordNotAllowed {
                kind: label("place"),
                allowed: values(&["goal"]),
            }]
        );
    }

    #[test]
    fn a_schema_that_cannot_hold_is_refused() {
        let rule = |name: &str| {
            ClassificationRule::new(label(name), Arity::One, Allowed::Any, false).unwrap()
        };
        let parts = |rules: Vec<ClassificationRule>, sections: Vec<BriefSection>, limit: usize| {
            SchemaParts {
                name: label("x"),
                rules,
                marks: Allowed::Any,
                affair_words: Allowed::Any,
                period_words: Allowed::Any,
                sections,
                brief_limit: Some(limit),
            }
        };
        assert_eq!(
            Schema::new(parts(vec![rule("kind"), rule("kind")], vec![], 5)),
            Err(SchemaError::DeclaredTwice {
                name: label("kind")
            })
        );
        assert_eq!(
            Schema::new(parts(vec![], vec![], 0)),
            Err(SchemaError::ZeroBriefLimit)
        );
        let section = BriefSection::new(
            Title::new("Aims").unwrap(),
            label("kind"),
            None,
            None,
            Order::Newest,
        )
        .unwrap();
        assert!(matches!(
            Schema::new(parts(vec![], vec![section], 5)),
            Err(SchemaError::SectionSelectsUndeclared { .. })
        ));
        assert!(matches!(
            ClassificationRule::new(label("kind"), Arity::One, values(&[]), false),
            Err(SchemaError::NoValues { .. })
        ));
        assert!(matches!(
            BriefSection::new(
                Title::new("Aims").unwrap(),
                label("kind"),
                None,
                Some(0),
                Order::Newest
            ),
            Err(SchemaError::ZeroLimit { .. })
        ));
    }

    #[test]
    fn words_of_closed_sets_parse() {
        assert_eq!(Arity::parse("one"), Ok(Arity::One));
        assert_eq!(Order::parse("oldest"), Ok(Order::Oldest));
        assert!(Arity::parse("two").is_err());
        assert!(Order::parse("random").is_err());
    }
}
