//! Subjects: who or what affairs, claims and periods are about.
//!
//! A subject has one name and may have other names, and carries marks. A
//! change to a subject is a new version; the earlier versions remain.
//! Affairs, claims and periods refer to a subject by its [`SubjectId`].
//!
//! ```text
//!  Subject::new ──> v1 ──renamed / with_other_name / with_marks──> v2 ──> ...
//!                   (each returns the next version; the old one is untouched)
//!
//!  write path:  check_name_free(latest subjects, name, except) ── then write
//!  read path:   name_owners(latest subjects, name) ──> every SubjectId, by id
//!               name_owner(latest subjects, name)  ──> Option<SubjectId>
//! ```
//!
//! # Invariants
//!
//! - Within one version, no two of its names (the name and the other names)
//!   are equal by [`NameKey`](super::NameKey).
//! - Renaming keeps the old name as an other name, so the subject still
//!   answers to it. Renaming to one of its other names swaps the two.
//! - A change that changes nothing is refused.
//! - Over the set of subjects of a ledger: a name or an other name refers to
//!   exactly one subject, compared by key. This is a rule over the set, not
//!   over one subject, so it is checked by [`check_name_free`] against the
//!   latest versions passed in, and reported after the fact by
//!   [`find`](super::find) as a
//!   [`DuplicateSubjectName`](super::Inconsistency::DuplicateSubjectName).
//!
//! # Errors
//!
//! - [`SubjectError::NameRepeated`]: the subject already answers to this name
//!   under another spelling (names are compared without case). Use the name it
//!   has, or rename instead.
//! - [`SubjectError::NothingChanged`]: the change would give a version equal
//!   to the present one. Do not write it.
//! - [`SubjectError::NameTaken`]: another subject answers to the name. Choose
//!   another name, or refer to that subject.
//! - [`SubjectError::Version`]: the subject has no next version number.

use std::collections::BTreeSet;

use thiserror::Error;

use super::id::SubjectId;
use super::text::{Label, Name};
use super::version::{Version, VersionError};

/// Why a subject or a change to it was refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SubjectError {
    /// The subject already answers to this name, compared without case.
    #[error(
        "subject {subject} already answers to `{name}` (names are compared without case): \
         use the name it has, or rename it"
    )]
    NameRepeated {
        /// The subject.
        subject: SubjectId,
        /// The name given.
        name: Name,
    },
    /// The name to give up is not one of the subject's other names. A
    /// subject always keeps its name: rename it, then give the old name up.
    #[error(
        "`{name}` is not an other name of subject {subject}: only an other name can be given \
         up; to give up its name, rename the subject first"
    )]
    NotAnOtherName {
        /// The subject.
        subject: SubjectId,
        /// The name given.
        name: Name,
    },
    /// The change would give a version equal to the present one.
    #[error("the change to subject {subject} changes nothing: there is nothing to write")]
    NothingChanged {
        /// The subject.
        subject: SubjectId,
    },
    /// Another subject answers to the name.
    #[error(
        "`{name}` already names subject {owner} (names are compared without case): \
         choose another name, or refer to that subject"
    )]
    NameTaken {
        /// The name given.
        name: Name,
        /// The subject that answers to it.
        owner: SubjectId,
    },
    /// The subject has no next version number.
    #[error(transparent)]
    Version(#[from] VersionError),
}

/// One version of a subject.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subject {
    id: SubjectId,
    version: Version,
    name: Name,
    other_names: BTreeSet<Name>,
    marks: BTreeSet<Label>,
}

impl Subject {
    /// The first version of a new subject, with no other names.
    #[must_use]
    pub const fn new(id: SubjectId, name: Name, marks: BTreeSet<Label>) -> Subject {
        Subject {
            id,
            version: Version::FIRST,
            name,
            other_names: BTreeSet::new(),
            marks,
        }
    }

    /// Rebuilds one stored version, checking what one version must keep.
    ///
    /// # Errors
    ///
    /// [`SubjectError::NameRepeated`] when two of its names are equal by key.
    pub fn restore(
        id: SubjectId,
        version: Version,
        name: Name,
        other_names: BTreeSet<Name>,
        marks: BTreeSet<Label>,
    ) -> Result<Subject, SubjectError> {
        let mut keys = BTreeSet::from([name.key()]);
        for other in &other_names {
            if !keys.insert(other.key()) {
                return Err(SubjectError::NameRepeated {
                    subject: id,
                    name: other.clone(),
                });
            }
        }
        Ok(Subject {
            id,
            version,
            name,
            other_names,
            marks,
        })
    }

    /// The next version, named `name`; the present name becomes an other name.
    ///
    /// # Errors
    ///
    /// [`SubjectError::NothingChanged`] when `name` is the present name, or
    /// [`SubjectError::Version`].
    pub fn renamed(&self, name: Name) -> Result<Subject, SubjectError> {
        if name == self.name {
            return Err(self.nothing_changed());
        }
        let key = name.key();
        let mut other_names: BTreeSet<Name> = self
            .other_names
            .iter()
            .filter(|other| other.key() != key)
            .cloned()
            .collect();
        if self.name.key() != key {
            other_names.insert(self.name.clone());
        }
        self.next(name, other_names, self.marks.clone())
    }

    /// The next version, answering also to `name`.
    ///
    /// # Errors
    ///
    /// [`SubjectError::NothingChanged`] when it already has exactly this name,
    /// [`SubjectError::NameRepeated`] when it has it under another spelling,
    /// or [`SubjectError::Version`].
    pub fn with_other_name(&self, name: Name) -> Result<Subject, SubjectError> {
        if self.names().any(|present| *present == name) {
            return Err(self.nothing_changed());
        }
        let key = name.key();
        if self.names().any(|present| present.key() == key) {
            return Err(SubjectError::NameRepeated {
                subject: self.id,
                name,
            });
        }
        let mut other_names = self.other_names.clone();
        other_names.insert(name);
        self.next(self.name.clone(), other_names, self.marks.clone())
    }

    /// The next version, no longer answering to the other name `name`. The
    /// earlier versions keep it.
    ///
    /// This is the way out when two subjects answer to one name, as after
    /// two copies of a ledger are brought together: one of them gives the
    /// name up.
    ///
    /// # Errors
    ///
    /// [`SubjectError::NotAnOtherName`] when `name` is the subject's name (it
    /// always has one: rename it instead) or is not among its other names,
    /// or [`SubjectError::Version`].
    pub fn without_other_name(&self, name: &Name) -> Result<Subject, SubjectError> {
        let key = name.key();
        let other_names: BTreeSet<Name> = self
            .other_names
            .iter()
            .filter(|other| other.key() != key)
            .cloned()
            .collect();
        if other_names.len() == self.other_names.len() {
            return Err(SubjectError::NotAnOtherName {
                subject: self.id,
                name: name.clone(),
            });
        }
        self.next(self.name.clone(), other_names, self.marks.clone())
    }

    /// The next version, with `marks` in place of the present marks.
    ///
    /// # Errors
    ///
    /// [`SubjectError::NothingChanged`] when the marks are the same, or
    /// [`SubjectError::Version`].
    pub fn with_marks(&self, marks: BTreeSet<Label>) -> Result<Subject, SubjectError> {
        if marks == self.marks {
            return Err(self.nothing_changed());
        }
        self.next(self.name.clone(), self.other_names.clone(), marks)
    }

    fn next(
        &self,
        name: Name,
        other_names: BTreeSet<Name>,
        marks: BTreeSet<Label>,
    ) -> Result<Subject, SubjectError> {
        Ok(Subject {
            id: self.id,
            version: self.version.next()?,
            name,
            other_names,
            marks,
        })
    }

    const fn nothing_changed(&self) -> SubjectError {
        SubjectError::NothingChanged { subject: self.id }
    }

    /// The identity, shared by all versions.
    #[must_use]
    pub const fn id(&self) -> SubjectId {
        self.id
    }

    /// The number of this version.
    #[must_use]
    pub const fn version(&self) -> Version {
        self.version
    }

    /// The name.
    #[must_use]
    pub const fn name(&self) -> &Name {
        &self.name
    }

    /// The other names it answers to.
    #[must_use]
    pub const fn other_names(&self) -> &BTreeSet<Name> {
        &self.other_names
    }

    /// Its marks.
    #[must_use]
    pub const fn marks(&self) -> &BTreeSet<Label> {
        &self.marks
    }

    /// Every name it answers to: the name, then the other names.
    pub fn names(&self) -> impl Iterator<Item = &Name> {
        std::iter::once(&self.name).chain(self.other_names.iter())
    }

    fn answers_to(&self, name: &Name) -> bool {
        let key = name.key();
        self.names().any(|present| present.key() == key)
    }
}

/// Every subject that answers to `name`, by key, through its name or one of
/// its other names, among the given latest versions, ordered by id, each
/// once. More than one only on an inconsistent ledger.
pub fn name_owners<'a>(
    subjects: impl IntoIterator<Item = &'a Subject>,
    name: &Name,
) -> Vec<SubjectId> {
    let owners: BTreeSet<SubjectId> = subjects
        .into_iter()
        .filter(|subject| subject.answers_to(name))
        .map(Subject::id)
        .collect();
    owners.into_iter().collect()
}

/// The subject that answers to `name`, by key, among the given latest
/// versions; the one with the lowest id when several do (an inconsistent
/// ledger, where [`name_owners`] lists them all).
pub fn name_owner<'a>(
    subjects: impl IntoIterator<Item = &'a Subject>,
    name: &Name,
) -> Option<SubjectId> {
    name_owners(subjects, name).first().copied()
}

/// Checks that no subject other than `except` answers to `name`, among the
/// given latest versions.
///
/// # Errors
///
/// [`SubjectError::NameTaken`] naming the subject that answers to it.
pub fn check_name_free<'a>(
    subjects: impl IntoIterator<Item = &'a Subject>,
    name: &Name,
    except: Option<SubjectId>,
) -> Result<(), SubjectError> {
    let owner = subjects
        .into_iter()
        .filter(|subject| Some(subject.id()) != except)
        .find(|subject| subject.answers_to(name));
    match owner {
        Some(owner) => Err(SubjectError::NameTaken {
            name: name.clone(),
            owner: owner.id(),
        }),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(text: &str) -> Name {
        Name::new(text).unwrap()
    }

    fn label(text: &str) -> Label {
        Label::new(text).unwrap()
    }

    fn subject(id: u128, text: &str) -> Subject {
        Subject::new(SubjectId::from_u128(id), name(text), BTreeSet::new())
    }

    #[test]
    fn new_is_version_one() {
        let s = subject(1, "Ada");
        assert_eq!(s.version(), Version::FIRST);
        assert_eq!(s.id(), SubjectId::from_u128(1));
        assert_eq!(s.name(), &name("Ada"));
        assert!(s.other_names().is_empty());
        assert!(s.marks().is_empty());
    }

    #[test]
    fn renamed_keeps_old_name_and_leaves_self_untouched() {
        let s = subject(1, "Ada");
        let r = s.renamed(name("Countess")).unwrap();
        assert_eq!(r.version().get(), 2);
        assert_eq!(r.name(), &name("Countess"));
        assert_eq!(r.other_names(), &BTreeSet::from([name("Ada")]));
        assert_eq!(s.name(), &name("Ada"));
        assert_eq!(s.version(), Version::FIRST);
        let names: Vec<&str> = r.names().map(Name::as_str).collect();
        assert_eq!(names, ["Countess", "Ada"]);
    }

    #[test]
    fn renamed_to_an_other_name_swaps() {
        let s = subject(1, "Ada").renamed(name("Countess")).unwrap();
        let back = s.renamed(name("ada")).unwrap();
        assert_eq!(back.name(), &name("ada"));
        assert_eq!(back.other_names(), &BTreeSet::from([name("Countess")]));
    }

    #[test]
    fn renamed_by_case_only_drops_old_spelling() {
        let s = subject(1, "ada");
        let r = s.renamed(name("Ada")).unwrap();
        assert_eq!(r.name(), &name("Ada"));
        assert!(r.other_names().is_empty());
    }

    #[test]
    fn an_other_name_can_be_given_up_and_the_name_cannot() {
        let s = subject(1, "Ada").renamed(name("Ada Lovelace")).unwrap();
        // Renaming kept the old name; giving it up is a new version.
        let freed = s.without_other_name(&name("ada")).unwrap();
        assert!(freed.other_names().is_empty());
        assert_eq!(freed.name(), &name("Ada Lovelace"));
        assert_eq!(freed.version().get(), 3);
        // The earlier version still answers to it.
        assert!(s.names().any(|n| n.key() == name("Ada").key()));
        for not_other in ["Ada Lovelace", "Grace"] {
            assert_eq!(
                freed.without_other_name(&name(not_other)),
                Err(SubjectError::NotAnOtherName {
                    subject: SubjectId::from_u128(1),
                    name: name(not_other),
                })
            );
        }
    }

    #[test]
    fn renamed_to_same_is_refused() {
        let s = subject(1, "Ada");
        assert_eq!(
            s.renamed(name("Ada")),
            Err(SubjectError::NothingChanged {
                subject: SubjectId::from_u128(1)
            })
        );
    }

    #[test]
    fn with_other_name() {
        let s = subject(1, "Ada");
        let o = s.with_other_name(name("Lovelace")).unwrap();
        assert_eq!(o.version().get(), 2);
        assert_eq!(o.other_names(), &BTreeSet::from([name("Lovelace")]));
        assert_eq!(
            o.with_other_name(name("Lovelace")),
            Err(SubjectError::NothingChanged {
                subject: SubjectId::from_u128(1)
            })
        );
        assert_eq!(
            o.with_other_name(name("LOVELACE")),
            Err(SubjectError::NameRepeated {
                subject: SubjectId::from_u128(1),
                name: name("LOVELACE")
            })
        );
        assert!(matches!(
            o.with_other_name(name("ada")),
            Err(SubjectError::NameRepeated { .. })
        ));
    }

    #[test]
    fn with_marks() {
        let s = subject(1, "Ada");
        let marks = BTreeSet::from([label("person")]);
        let m = s.with_marks(marks.clone()).unwrap();
        assert_eq!(m.marks(), &marks);
        assert!(matches!(
            m.with_marks(marks),
            Err(SubjectError::NothingChanged { .. })
        ));
    }

    #[test]
    fn version_overflow_is_refused() {
        let s = Subject::restore(
            SubjectId::from_u128(1),
            Version::new(u32::MAX).unwrap(),
            name("Ada"),
            BTreeSet::new(),
            BTreeSet::new(),
        )
        .unwrap();
        assert_eq!(
            s.renamed(name("B")),
            Err(SubjectError::Version(VersionError::Overflow {
                version: u32::MAX
            }))
        );
    }

    #[test]
    fn restore_checks_names_by_key() {
        let id = SubjectId::from_u128(1);
        let v2 = Version::new(2).unwrap();
        let ok = Subject::restore(
            id,
            v2,
            name("Ada"),
            BTreeSet::from([name("Lovelace")]),
            BTreeSet::new(),
        )
        .unwrap();
        assert_eq!(ok.version(), v2);
        assert_eq!(
            Subject::restore(
                id,
                v2,
                name("Ada"),
                BTreeSet::from([name("ADA")]),
                BTreeSet::new()
            ),
            Err(SubjectError::NameRepeated {
                subject: id,
                name: name("ADA")
            })
        );
        assert!(
            Subject::restore(
                id,
                v2,
                name("Ada"),
                BTreeSet::from([name("Bee"), name("bee")]),
                BTreeSet::new()
            )
            .is_err()
        );
    }

    #[test]
    fn name_owner_finds_by_key_over_all_names() {
        let a = subject(1, "Ada").with_other_name(name("Lovelace")).unwrap();
        let b = subject(2, "Babbage");
        let all = [a, b];
        assert_eq!(
            name_owner(&all, &name("lovelace")),
            Some(SubjectId::from_u128(1))
        );
        assert_eq!(
            name_owner(&all, &name("BABBAGE")),
            Some(SubjectId::from_u128(2))
        );
        assert_eq!(name_owner(&all, &name("Turing")), None);
    }

    #[test]
    fn name_owners_lists_every_owner_by_id() {
        // Subjects 3 and 1 both answer to "ada" (an inconsistent ledger).
        let all = [
            subject(3, "Bea").with_other_name(name("ADA")).unwrap(),
            subject(2, "Babbage"),
            subject(1, "Ada"),
        ];
        assert_eq!(
            name_owners(&all, &name("ada")),
            [SubjectId::from_u128(1), SubjectId::from_u128(3)]
        );
        assert_eq!(
            name_owner(&all, &name("ada")),
            Some(SubjectId::from_u128(1))
        );
        assert!(name_owners(&all, &name("Turing")).is_empty());
    }

    #[test]
    fn check_name_free_respects_except() {
        let all = [subject(1, "Ada"), subject(2, "Babbage")];
        assert!(check_name_free(&all, &name("Turing"), None).is_ok());
        assert_eq!(
            check_name_free(&all, &name("ada"), None),
            Err(SubjectError::NameTaken {
                name: name("ada"),
                owner: SubjectId::from_u128(1)
            })
        );
        assert!(check_name_free(&all, &name("ada"), Some(SubjectId::from_u128(1))).is_ok());
        assert!(check_name_free(&all, &name("ada"), Some(SubjectId::from_u128(2))).is_err());
    }
}
