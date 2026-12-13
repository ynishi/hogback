//! Naming subjects, and making, opening, closing and nesting periods.
//!
//! Subjects and periods are what affairs and claims are attached to, so they
//! are written before them. A clash of names is refused before anything is
//! written, by the rules of the domain over the latest versions read.
//!
//! ```text
//!  add_subject(store, ids, NewSubject)
//!    store.read(); check_name_free(latest subjects, name, none)
//!    Subject::new(ids.subject(), ...) ──> Shelf::add_version (v1)
//!
//!  make_period(store, ids, NewPeriod)
//!    store.read(); check_period_name_free(latest periods, name, none)
//!    check_period_refs(subjects, within, known subjects, known periods)
//!    check_within_acyclic(latest periods, id, within); Period::new
//!    ──> Shelf::add_version (v1, unopened)
//!
//!  change_subject / change_period(store, Change* { id, expected, change })
//!    store.read(); latest version .................. none: NoSuch*
//!    latest == expected ............................ else Stale
//!    the domain makes the next version (renamed, opened, placed_within, ...)
//!    after the checks of the set the change needs (name free, subjects and
//!    wider period in the ledger, no cycle)
//!    ──> Shelf::add_version (v n+1) ................ clash: StoreError::VersionClash
//! ```
//!
//! # Invariants
//!
//! - Every check is made before anything is written; a refused call writes
//!   nothing, and each call writes one version.
//! - A change names the version it was decided on; the [`Shelf`] refuses it
//!   again at write time if another writer came first, as for
//!   [claims](crate::app::claim#invariants).
//! - A subject name is free among the other subjects ([`check_name_free`]); a
//!   period name is free among the other periods ([`check_period_name_free`]).
//! - A period lies within a period of the ledger, and never in a cycle
//!   ([`check_within_acyclic`]). The subjects attached to it are in the
//!   ledger ([`check_period_refs`]).
//! - Making a period and opening it are two calls; a period is made
//!   unopened.
//! - Inconsistencies elsewhere in the ledger do not stop a write; see the
//!   [rule](crate::app#a-write-on-an-inconsistent-ledger).
//!
//! # Errors
//!
//! - [`UseCaseError::NoSuchSubject`], [`UseCaseError::NoSuchPeriod`]: the
//!   subject or the period changed is not in the ledger. Add or make it
//!   first, or correct the id.
//! - [`UseCaseError::Stale`]: `expected` is not the latest version. Read again
//!   and decide again.
//! - [`UseCaseError::Subject`]: the domain refused (a name taken by another
//!   subject, a name it already has, a change that changes nothing).
//! - [`UseCaseError::Period`]: the domain refused (a name taken by another
//!   period, a subject to attach or a wider period that is not in the ledger,
//!   lying within itself or in a cycle, opening an open period, closing one
//!   that is not open, a change that changes nothing).
//! - [`UseCaseError::Store`]: the store refused or failed; nothing was
//!   written.

use std::collections::BTreeSet;

use crate::domain::{
    AggregateRef, Label, Ledger, Name, Period, PeriodId, Subject, SubjectId, Version, Word,
    check_name_free, check_period_name_free, check_period_refs, check_within_acyclic,
};

use super::error::UseCaseError;
use super::guard::at_version;
use super::ports::{Ids, Shelf, Store};

/// A subject to add.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSubject {
    /// Its name; no other subject may answer to it.
    pub name: Name,
    /// Its marks.
    pub marks: BTreeSet<Label>,
}

/// One change to a subject; each makes the next version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubjectChange {
    /// Name it so; the present name becomes another name.
    Rename(Name),
    /// Let it answer also to this name.
    AddName(Name),
    /// Give up an other name. This is how two subjects that answer to one
    /// name, as after two copies of a ledger are brought together, are told
    /// apart again.
    DropName(Name),
    /// Carry these marks in place of the present ones.
    SetMarks(BTreeSet<Label>),
}

/// A change to a subject, and the version it was decided on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeSubject {
    /// The subject.
    pub subject: SubjectId,
    /// The version the caller read.
    pub expected: Version,
    /// The change.
    pub change: SubjectChange,
}

/// A period to make. It is made unopened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPeriod {
    /// Its name; no other period may have it.
    pub name: Name,
    /// The subjects attached to it, already in the ledger.
    pub subjects: BTreeSet<SubjectId>,
    /// Its words.
    pub words: BTreeSet<Word>,
    /// The wider period it lies within, already in the ledger.
    pub within: Option<PeriodId>,
}

/// One change to a period; each makes the next version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeriodChange {
    /// Open it; a closed period can be opened again.
    Open,
    /// Close it; only an open period.
    Close,
    /// Name it so.
    Rename(Name),
    /// Attach these subjects in place of the present ones.
    SetSubjects(BTreeSet<SubjectId>),
    /// Carry these words in place of the present ones.
    SetWords(BTreeSet<Word>),
    /// Let it lie within this wider period.
    PlaceWithin(PeriodId),
    /// Let it lie within no wider period.
    TakeOut,
}

/// A change to a period, and the version it was decided on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangePeriod {
    /// The period.
    pub period: PeriodId,
    /// The version the caller read.
    pub expected: Version,
    /// The change.
    pub change: PeriodChange,
}

/// Adds a subject at version 1.
///
/// # Errors
///
/// See the [module doc](crate::app::naming#errors).
pub fn add_subject<S: Store, I: Ids>(
    store: &S,
    ids: &I,
    input: NewSubject,
) -> Result<Subject, UseCaseError> {
    let ledger = store.read()?.ledger;
    check_name_free(ledger.latest_subjects(), &input.name, None)?;
    let subject = Subject::new(ids.subject(), input.name, input.marks);
    <S as Shelf<Subject>>::add_version(store, &subject)?;
    Ok(subject)
}

/// Adds the next version of a subject, made by one change.
///
/// # Errors
///
/// See the [module doc](crate::app::naming#errors).
pub fn change_subject<S: Store>(store: &S, input: ChangeSubject) -> Result<Subject, UseCaseError> {
    let ledger = store.read()?.ledger;
    let present = at_version(
        ledger.latest_subject(input.subject),
        AggregateRef::Subject(input.subject),
        input.expected,
    )?;
    let next = next_subject(&ledger, present, input.change)?;
    <S as Shelf<Subject>>::add_version(store, &next)?;
    Ok(next)
}

/// Makes a period at version 1, unopened.
///
/// # Errors
///
/// See the [module doc](crate::app::naming#errors).
pub fn make_period<S: Store, I: Ids>(
    store: &S,
    ids: &I,
    input: NewPeriod,
) -> Result<Period, UseCaseError> {
    let ledger = store.read()?.ledger;
    check_period_name_free(ledger.latest_periods(), &input.name, None)?;
    check_period_refs(
        &input.subjects,
        input.within,
        &ledger.known_subjects(),
        &ledger.known_periods(),
    )?;
    let id = ids.period();
    if let Some(within) = input.within {
        check_within_acyclic(ledger.latest_periods(), id, within)?;
    }
    let period = Period::new(id, input.name, input.subjects, input.words, input.within)?;
    <S as Shelf<Period>>::add_version(store, &period)?;
    Ok(period)
}

/// Adds the next version of a period, made by one change.
///
/// # Errors
///
/// See the [module doc](crate::app::naming#errors).
pub fn change_period<S: Store>(store: &S, input: ChangePeriod) -> Result<Period, UseCaseError> {
    let ledger = store.read()?.ledger;
    let present = at_version(
        ledger.latest_period(input.period),
        AggregateRef::Period(input.period),
        input.expected,
    )?;
    let next = next_period(&ledger, present, input.change)?;
    <S as Shelf<Period>>::add_version(store, &next)?;
    Ok(next)
}

/// The next version of `present`, made by `change`.
fn next_subject(
    ledger: &Ledger,
    present: &Subject,
    change: SubjectChange,
) -> Result<Subject, UseCaseError> {
    let next = match change {
        SubjectChange::Rename(name) => {
            check_name_free(ledger.latest_subjects(), &name, Some(present.id()))?;
            present.renamed(name)?
        }
        SubjectChange::AddName(name) => {
            check_name_free(ledger.latest_subjects(), &name, Some(present.id()))?;
            present.with_other_name(name)?
        }
        SubjectChange::DropName(name) => present.without_other_name(&name)?,
        SubjectChange::SetMarks(marks) => present.with_marks(marks)?,
    };
    Ok(next)
}

/// The next version of `present`, made by `change`.
fn next_period(
    ledger: &Ledger,
    present: &Period,
    change: PeriodChange,
) -> Result<Period, UseCaseError> {
    let next = match change {
        PeriodChange::Open => present.opened()?,
        PeriodChange::Close => present.closed()?,
        PeriodChange::Rename(name) => {
            check_period_name_free(ledger.latest_periods(), &name, Some(present.id()))?;
            present.renamed(name)?
        }
        PeriodChange::SetSubjects(subjects) => {
            check_period_refs(
                &subjects,
                None,
                &ledger.known_subjects(),
                &ledger.known_periods(),
            )?;
            present.with_subjects(subjects)?
        }
        PeriodChange::SetWords(words) => present.with_words(words)?,
        PeriodChange::PlaceWithin(within) => {
            check_period_refs(
                &BTreeSet::new(),
                Some(within),
                &ledger.known_subjects(),
                &ledger.known_periods(),
            )?;
            let next = present.placed_within(Some(within))?;
            check_within_acyclic(ledger.latest_periods(), present.id(), within)?;
            next
        }
        PeriodChange::TakeOut => present.placed_within(None)?,
    };
    Ok(next)
}
