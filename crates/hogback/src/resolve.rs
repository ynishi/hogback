//! Naming things on the command line and in input files: subjects and
//! periods by name or id, claims and affairs by id, and ids by a prefix.
//!
//! ```text
//!  text ──full id──────────────────────────> that id (the use case checks it is there)
//!       ──name (compared without case) ──┐
//!       ──id prefix, at least 8 digits ──┴─> every match in the book
//!                                              one ──> that id
//!                                              none ──> Unknown
//!                                              more ──> Ambiguous
//! ```
//!
//! A full id is passed on as it is, so a use case refuses an id the ledger
//! does not hold with its own message. A name is resolved against the latest
//! versions read: for a subject its name and its other names, for a period its
//! name. A name and a prefix that answer to different items are ambiguous
//! together. Ids are UUID v7 values, which start with the time they were
//! made, so ids made close together share their first digits; a prefix names
//! an item only when no other id starts with it.

use std::collections::BTreeSet;
use std::fmt::Display;

use hogback_core::app::Book;
use hogback_core::domain::{AffairId, ClaimId, IdError, Name, PeriodId, Subject, SubjectId};

use crate::error::CliError;

/// The fewest hexadecimal digits a prefix of an id must have.
const MIN_PREFIX_DIGITS: usize = 8;

/// The subject named by `text`: its id, its name or another name, or a
/// prefix of its id.
pub fn subject(book: &Book, text: &str) -> Result<SubjectId, CliError> {
    if let Ok(id) = SubjectId::parse(text) {
        return Ok(id);
    }
    let mut found = by_prefix(text, book.ledger().subjects().keys().copied());
    if let Ok(name) = Name::new(text) {
        let key = name.key();
        found.extend(
            book.subjects()
                .into_iter()
                .filter(|subject| subject.names().any(|other| other.key() == key))
                .map(Subject::id),
        );
    }
    exactly_one("subject", text, found)
}

/// The period named by `text`: its id, its name, or a prefix of its id.
pub fn period(book: &Book, text: &str) -> Result<PeriodId, CliError> {
    if let Ok(id) = PeriodId::parse(text) {
        return Ok(id);
    }
    let mut found = by_prefix(text, book.ledger().periods().keys().copied());
    if let Ok(name) = Name::new(text) {
        let key = name.key();
        found.extend(
            book.periods()
                .into_iter()
                .filter(|period| period.name().key() == key)
                .map(|period| period.id()),
        );
    }
    exactly_one("period", text, found)
}

/// The claim named by `text`: its id or a prefix of it.
pub fn claim(book: &Book, text: &str) -> Result<ClaimId, CliError> {
    let kind = Kind {
        word: "claim",
        with_article: "a claim",
    };
    by_id_only(
        kind,
        text,
        ClaimId::parse,
        book.ledger().claims().keys().copied(),
    )
}

/// The affair named by `text`: its id or a prefix of it.
pub fn affair(book: &Book, text: &str) -> Result<AffairId, CliError> {
    let kind = Kind {
        word: "affair",
        with_article: "an affair",
    };
    by_id_only(
        kind,
        text,
        AffairId::parse,
        book.ledger().affairs().keys().copied(),
    )
}

/// The words for a kind of item, in messages.
#[derive(Clone, Copy)]
struct Kind {
    word: &'static str,
    with_article: &'static str,
}

/// Each of `texts` resolved by `one`, as a set.
pub fn all<T: Ord, S: AsRef<str>>(
    book: &Book,
    texts: impl IntoIterator<Item = S>,
    one: fn(&Book, &str) -> Result<T, CliError>,
) -> Result<BTreeSet<T>, CliError> {
    texts
        .into_iter()
        .map(|text| one(book, text.as_ref()))
        .collect()
}

/// An item named only by its id or a prefix of it.
fn by_id_only<Id: Copy + Ord + Display>(
    kind: Kind,
    text: &str,
    parse: fn(&str) -> Result<Id, IdError>,
    ids: impl Iterator<Item = Id>,
) -> Result<Id, CliError> {
    if let Ok(id) = parse(text) {
        return Ok(id);
    }
    if !is_prefix(text) {
        return Err(CliError::NotAnId {
            kind: kind.with_article,
            text: text.to_owned(),
        });
    }
    exactly_one(kind.word, text, by_prefix(text, ids))
}

/// The ids whose canonical text starts with `text`, when `text` is a prefix
/// long enough to look for.
fn by_prefix<Id: Ord + Display>(text: &str, ids: impl Iterator<Item = Id>) -> BTreeSet<Id> {
    if !is_prefix(text) {
        return BTreeSet::new();
    }
    ids.filter(|id| id.to_string().starts_with(text)).collect()
}

/// Whether `text` can be the start of an id: lowercase hexadecimal digits and
/// `-`, with at least [`MIN_PREFIX_DIGITS`] digits.
fn is_prefix(text: &str) -> bool {
    let well_formed = text
        .chars()
        .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c) || c == '-');
    let digits = text.chars().filter(|&c| c != '-').count();
    well_formed && digits >= MIN_PREFIX_DIGITS
}

/// The one id found, or why there is not one.
fn exactly_one<Id: Copy + Ord + Display>(
    kind: &'static str,
    text: &str,
    found: BTreeSet<Id>,
) -> Result<Id, CliError> {
    let mut ids = found.iter();
    match (ids.next(), ids.next()) {
        (Some(&id), None) => Ok(id),
        (None, _) => Err(CliError::Unknown {
            kind,
            text: text.to_owned(),
        }),
        (Some(_), Some(_)) => Err(CliError::Ambiguous {
            kind,
            text: text.to_owned(),
            candidates: found.iter().map(ToString::to_string).collect(),
        }),
    }
}
