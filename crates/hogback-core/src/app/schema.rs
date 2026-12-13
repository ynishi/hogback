//! Writing within a schema, checking a ledger against it, and the brief.
//!
//! A ledger with a schema ([`SchemaBook`]) takes only what the schema allows.
//! Each function here reads the schema, asks it about what the call carries,
//! and then runs the use case of the same name; a ledger with no schema takes
//! anything, and the function is the plain use case.
//!
//! ```text
//! write path
//!
//!  *_in_schema(store, ..) ──SchemaBook::schema──> Schema?
//!        │ Schema::check_* on the classifications, marks or words of the call
//!        ├─ violations ──> InSchemaError::Refused        (nothing written)
//!        └─ none ───────> the use case ──> what it wrote
//!
//! read path
//!
//!  check_schema(source) ──> SchemaReport { schema, findings }
//!  brief_of(book, schema) ──> Brief
//! ```
//!
//! # Invariants
//!
//! - The schema decides: this module holds no rule about a classification, a
//!   mark or a word. It asks [`Schema`] and passes the answer on.
//! - A refused call writes nothing: the schema is asked before the use case
//!   runs.
//! - A change that does not touch what a schema rules (retiring a claim,
//!   renaming a subject, opening a period) is never refused by it.
//! - [`check_schema`] writes nothing and lists everything.
//!
//! # Errors
//!
//! [`InSchemaError::Refused`] lists every violation of the call: change the
//! values, or change the schema. [`InSchemaError::UseCase`] is the refusal or
//! failure of the use case itself, with its own meaning; a schema that is
//! there and cannot be read arrives through it as a store error.

use thiserror::Error;

use crate::domain::{
    Brief, Claim, Label, Period, Schema, SchemaFinding, Subject, Violation, brief,
    find_violations,
};

use super::affair::{NewAffair, Written, write_affair};
use super::claim::{
    ChangeClaim, ClaimChange, NewClaim, Replace, Replaced, change_claim, replace_claim,
    write_claim,
};
use super::error::UseCaseError;
use super::naming::{
    ChangePeriod, ChangeSubject, NewPeriod, NewSubject, PeriodChange, SubjectChange, add_subject,
    change_period, change_subject, make_period,
};
use super::ports::{Clock, Ids, ReadBook, SchemaBook, Store, StoreError};
use super::read::Book;

/// Why a write within a schema did not go through.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum InSchemaError {
    /// The schema does not allow what the call carries. Nothing was written.
    #[error("the schema `{schema}` does not allow this: {}", listed(.violations))]
    Refused {
        /// The name of the schema.
        schema: Label,
        /// Everything it does not allow, sorted.
        violations: Vec<Violation>,
    },
    /// The use case refused or failed.
    #[error(transparent)]
    UseCase(#[from] UseCaseError),
}

fn listed(violations: &[Violation]) -> String {
    violations
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("; ")
}

impl From<StoreError> for InSchemaError {
    fn from(error: StoreError) -> InSchemaError {
        InSchemaError::UseCase(UseCaseError::from(error))
    }
}

/// Asks the schema of `store`, if it has one, and refuses on any violation.
fn allow<S: SchemaBook>(
    store: &S,
    ask: impl FnOnce(&Schema) -> Vec<Violation>,
) -> Result<(), InSchemaError> {
    let Some(schema) = store.schema()? else {
        return Ok(());
    };
    let violations = ask(&schema);
    if violations.is_empty() {
        Ok(())
    } else {
        Err(InSchemaError::Refused {
            schema: schema.name().clone(),
            violations,
        })
    }
}

/// [`write_claim`], once the schema allows the classifications of the claim.
///
/// # Errors
///
/// See the [module doc](crate::app::schema#errors).
pub fn write_claim_in_schema<S: Store + SchemaBook, C: Clock, I: Ids>(
    store: &S,
    clock: &C,
    ids: &I,
    input: NewClaim,
) -> Result<Claim, InSchemaError> {
    allow(store, |schema| {
        schema.check_classifications(input.held.classifications())
    })?;
    Ok(write_claim(store, clock, ids, input)?)
}

/// [`change_claim`], once the schema allows the classifications of a
/// rewording. Other changes are not the schema's to refuse.
///
/// # Errors
///
/// See the [module doc](crate::app::schema#errors).
pub fn change_claim_in_schema<S: Store + SchemaBook, C: Clock>(
    store: &S,
    clock: &C,
    input: ChangeClaim,
) -> Result<Claim, InSchemaError> {
    if let ClaimChange::Reword(held) = &input.change {
        allow(store, |schema| {
            schema.check_classifications(held.classifications())
        })?;
    }
    Ok(change_claim(store, clock, input)?)
}

/// [`replace_claim`], once the schema allows the classifications of the new
/// claim.
///
/// # Errors
///
/// See the [module doc](crate::app::schema#errors).
pub fn replace_claim_in_schema<S: Store + SchemaBook, C: Clock, I: Ids>(
    store: &S,
    clock: &C,
    ids: &I,
    input: Replace,
) -> Result<Replaced, InSchemaError> {
    allow(store, |schema| {
        schema.check_classifications(input.new.held.classifications())
    })?;
    Ok(replace_claim(store, clock, ids, input)?)
}

/// [`write_affair`], once the schema allows the kinds of its words.
///
/// # Errors
///
/// See the [module doc](crate::app::schema#errors).
pub fn write_affair_in_schema<S: Store + SchemaBook, C: Clock, I: Ids>(
    store: &S,
    clock: &C,
    ids: &I,
    input: NewAffair,
) -> Result<Written, InSchemaError> {
    allow(store, |schema| schema.check_affair_words(&input.words))?;
    Ok(write_affair(store, clock, ids, input)?)
}

/// [`add_subject`], once the schema allows its marks.
///
/// # Errors
///
/// See the [module doc](crate::app::schema#errors).
pub fn add_subject_in_schema<S: Store + SchemaBook, I: Ids>(
    store: &S,
    ids: &I,
    input: NewSubject,
) -> Result<Subject, InSchemaError> {
    allow(store, |schema| schema.check_marks(&input.marks))?;
    Ok(add_subject(store, ids, input)?)
}

/// [`change_subject`], once the schema allows the marks of a change of marks.
///
/// # Errors
///
/// See the [module doc](crate::app::schema#errors).
pub fn change_subject_in_schema<S: Store + SchemaBook>(
    store: &S,
    input: ChangeSubject,
) -> Result<Subject, InSchemaError> {
    if let SubjectChange::SetMarks(marks) = &input.change {
        allow(store, |schema| schema.check_marks(marks))?;
    }
    Ok(change_subject(store, input)?)
}

/// [`make_period`], once the schema allows the kinds of its words.
///
/// # Errors
///
/// See the [module doc](crate::app::schema#errors).
pub fn make_period_in_schema<S: Store + SchemaBook, I: Ids>(
    store: &S,
    ids: &I,
    input: NewPeriod,
) -> Result<Period, InSchemaError> {
    allow(store, |schema| schema.check_period_words(&input.words))?;
    Ok(make_period(store, ids, input)?)
}

/// [`change_period`], once the schema allows the kinds of the words of a
/// change of words.
///
/// # Errors
///
/// See the [module doc](crate::app::schema#errors).
pub fn change_period_in_schema<S: Store + SchemaBook>(
    store: &S,
    input: ChangePeriod,
) -> Result<Period, InSchemaError> {
    if let PeriodChange::SetWords(words) = &input.change {
        allow(store, |schema| schema.check_period_words(words))?;
    }
    Ok(change_period(store, input)?)
}

/// What a ledger holds that its schema does not allow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaReport {
    /// The name of the schema; `None` when the ledger has none.
    pub schema: Option<Label>,
    /// Every finding, sorted. Empty when there is no schema.
    pub findings: Vec<SchemaFinding>,
}

impl SchemaReport {
    /// Whether the ledger holds nothing its schema does not allow.
    #[must_use]
    pub fn is_within(&self) -> bool {
        self.findings.is_empty()
    }
}

/// Reads the ledger and its schema once and lists everything the ledger holds
/// that the schema does not allow. Writes nothing.
///
/// # Errors
///
/// [`StoreError`] when the ledger or its schema cannot be read.
pub fn check_schema<R: ReadBook + SchemaBook>(source: &R) -> Result<SchemaReport, StoreError> {
    let Some(schema) = source.schema()? else {
        return Ok(SchemaReport {
            schema: None,
            findings: Vec::new(),
        });
    };
    let ledger = source.read()?.ledger;
    Ok(SchemaReport {
        schema: Some(schema.name().clone()),
        findings: find_violations(&ledger, &schema),
    })
}

/// The brief of a book under a schema: what a reader who enters is given
/// first.
#[must_use]
pub fn brief_of<'a>(book: &'a Book, schema: &'a Schema) -> Brief<'a> {
    brief(book.ledger(), schema)
}
