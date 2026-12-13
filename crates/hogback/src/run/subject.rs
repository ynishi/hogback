//! `hogback subject ...`: add, rename, alias, mark, list and show subjects.

use hogback_core::app::{
    ChangeSubject, NewSubject, SubjectChange, add_subject_in_schema as add_subject,
    change_subject_in_schema as change_subject,
};
use hogback_core::domain::{Name, Subject};
use hogback_core::infra::UuidIds;

use crate::cli::{Expect, SubjectCommand};
use crate::error::CliError;
use crate::input;
use crate::resolve;
use crate::view::{SubjectList, SubjectRow, SubjectShow, View, Written, WrittenItem};

use super::{Session, expected};

/// Runs one subject command.
pub(super) fn run(at: &Session, command: &SubjectCommand) -> Result<View, CliError> {
    match command {
        SubjectCommand::Add { name, marks } => add(at, name, marks),
        SubjectCommand::Rename {
            subject,
            name,
            expect,
        } => change(at, subject, expect, SubjectChange::Rename(Name::new(name)?)),
        SubjectCommand::Alias {
            subject,
            name,
            expect,
        } => change(
            at,
            subject,
            expect,
            SubjectChange::AddName(Name::new(name)?),
        ),
        SubjectCommand::Unalias {
            subject,
            name,
            expect,
        } => change(
            at,
            subject,
            expect,
            SubjectChange::DropName(Name::new(name)?),
        ),
        SubjectCommand::Mark {
            subject,
            marks,
            expect,
        } => change(
            at,
            subject,
            expect,
            SubjectChange::SetMarks(input::labels(marks)?),
        ),
        SubjectCommand::List => Ok(list(at)),
        SubjectCommand::Show { subject } => show(at, subject),
    }
}

fn add(at: &Session, name: &str, marks: &[String]) -> Result<View, CliError> {
    let new = NewSubject {
        name: Name::new(name)?,
        marks: input::labels(marks)?,
    };
    let subject = add_subject(&at.ledger, &UuidIds, new)?;
    Ok(View::Written(Written::new(vec![WrittenItem::subject(
        &subject,
    )])))
}

fn change(
    at: &Session,
    subject: &str,
    expect: &Expect,
    change: SubjectChange,
) -> Result<View, CliError> {
    let subject = resolve::subject(&at.book, subject)?;
    let latest = at
        .book
        .ledger()
        .latest_subject(subject)
        .map(Subject::version);
    let next = change_subject(
        &at.ledger,
        ChangeSubject {
            subject,
            expected: expected(expect, latest)?,
            change,
        },
    )?;
    Ok(View::Written(Written::new(vec![WrittenItem::subject(
        &next,
    )])))
}

fn list(at: &Session) -> View {
    let rows = at
        .book
        .subjects()
        .into_iter()
        .map(SubjectRow::new)
        .collect();
    View::Subjects(SubjectList::new(rows))
}

fn show(at: &Session, text: &str) -> Result<View, CliError> {
    let id = resolve::subject(&at.book, text)?;
    let view = at.book.subject(id).ok_or_else(|| CliError::NotFound {
        kind: "subject",
        id: id.to_string(),
    })?;
    Ok(View::Subject(Box::new(SubjectShow::new(
        at.book.ledger(),
        &view,
    ))))
}
