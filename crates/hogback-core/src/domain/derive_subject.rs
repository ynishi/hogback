//! Subjects listed, filtered and counted by their marks, derived from the
//! records.
//!
//! Nothing here is stored; each function maps a [`Ledger`] to a value.
//!
//! ```text
//!  latest subjects ──(name key, then id)──> subjects_by_name
//!                  ──(marks)──────────────> subjects_marked, count_subjects_by_mark
//! ```
//!
//! # Rules
//!
//! - Every function reads the latest version of each subject.
//! - Listings are ordered by name key (the name compared without case), then
//!   by id, as the listings of periods are.
//!
//! This module refuses nothing, so it has no error.

use std::collections::BTreeMap;

use super::ledger::Ledger;
use super::subject::Subject;
use super::text::Label;

/// The latest version of every subject, ordered by name key (then id).
#[must_use]
pub fn subjects_by_name(ledger: &Ledger) -> Vec<&Subject> {
    let mut subjects: Vec<&Subject> = ledger.latest_subjects().collect();
    subjects.sort_by_cached_key(|subject| (subject.name().key(), subject.id()));
    subjects
}

/// The latest versions of the subjects that carry `mark`, ordered by name
/// key (then id).
#[must_use]
pub fn subjects_marked<'a>(ledger: &'a Ledger, mark: &Label) -> Vec<&'a Subject> {
    subjects_by_name(ledger)
        .into_iter()
        .filter(|subject| subject.marks().contains(mark))
        .collect()
}

/// How many subjects carry each mark, in their latest versions.
#[must_use]
pub fn count_subjects_by_mark(ledger: &Ledger) -> BTreeMap<Label, usize> {
    let mut counts = BTreeMap::new();
    for subject in ledger.latest_subjects() {
        for mark in subject.marks() {
            *counts.entry(mark.clone()).or_insert(0) += 1;
        }
    }
    counts
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::domain::SubjectId;
    use crate::domain::ledger::tests::{ledger_of, sid, subject};

    fn label(text: &str) -> Label {
        Label::new(text).unwrap()
    }

    fn ids(subjects: &[&Subject]) -> Vec<SubjectId> {
        subjects.iter().map(|subject| subject.id()).collect()
    }

    #[test]
    fn listed_by_name_filtered_and_counted_by_mark() {
        let person = label("person");
        let author = label("author");
        let bea = subject(1, "bea")
            .with_marks(BTreeSet::from([person.clone(), author.clone()]))
            .unwrap();
        let ada = subject(3, "Ada")
            .with_marks(BTreeSet::from([person.clone()]))
            .unwrap();
        // Subject 2 was a person in its first version only.
        let cy = subject(2, "Cy")
            .with_marks(BTreeSet::from([person.clone()]))
            .unwrap();
        let cy_now = cy.with_marks(BTreeSet::new()).unwrap();
        let ledger = ledger_of(vec![], vec![], vec![], vec![], vec![bea, ada, cy, cy_now]);
        assert_eq!(ids(&subjects_by_name(&ledger)), [sid(3), sid(1), sid(2)]);
        assert_eq!(ids(&subjects_marked(&ledger, &person)), [sid(3), sid(1)]);
        assert_eq!(ids(&subjects_marked(&ledger, &author)), [sid(1)]);
        assert_eq!(
            count_subjects_by_mark(&ledger),
            BTreeMap::from([(author, 1), (person, 2)])
        );
    }
}
