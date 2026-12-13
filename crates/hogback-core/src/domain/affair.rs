//! Affairs: what happened, written once and never changed.
//!
//! An affair holds a body, the subjects it is about, words, the day it
//! happened (if said), its sources, references to earlier affairs, and the
//! time it was written. There is no way to change an affair once it is made:
//! what is learnt later is a new affair that refers back to it.
//!
//! ```text
//!  write path:  AffairDraft ──Affair::write(draft, known affairs, known subjects)──> Affair
//!                             refuses: a reference to itself,
//!                                      a reference to an affair not known,
//!                                      a subject not known
//!
//!  read path:   stored parts ──AffairDraft──Affair::restore(draft)──> Affair
//!                             refuses only a reference to itself; a dangling
//!                             reference is reported by `find`
//! ```
//!
//! # Invariants
//!
//! - An affair never refers to itself.
//! - Written through [`Affair::write`], every reference and subject named
//!   exists in the values passed in. An affair may be about no subject, and
//!   its body may not be empty (a [`Body`] guarantees it).
//! - An affair's place in the reading order is its
//!   [`ReadingKey`]: see the
//!   [reading order](super::time#reading-order).
//!
//! # Errors
//!
//! - [`AffairError::RefersToItself`]: the affair names its own id among its
//!   references. Remove it.
//! - [`AffairError::UnknownAffair`]: a reference names an affair that does not
//!   exist. Write that affair first, or correct the id.
//! - [`AffairError::UnknownSubject`]: the affair is about a subject that does
//!   not exist. Add the subject first, or correct the id.

use std::collections::BTreeSet;

use thiserror::Error;

use super::id::{AffairId, SubjectId};
use super::pointer::Source;
use super::tagging::Word;
use super::text::Body;
use super::time::{Day, OccurredOn, ReadingKey, Timestamp, reading_key};

/// Why an affair was refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AffairError {
    /// The affair refers to itself.
    #[error("affair {affair} refers to itself: remove its own id from its references")]
    RefersToItself {
        /// The affair.
        affair: AffairId,
    },
    /// A reference names an affair that does not exist.
    #[error(
        "affair {affair} refers to affair {missing}, which does not exist: write that affair \
         first, or correct the id"
    )]
    UnknownAffair {
        /// The affair being written.
        affair: AffairId,
        /// The affair referred to.
        missing: AffairId,
    },
    /// The affair is about a subject that does not exist.
    #[error(
        "affair {affair} is about subject {missing}, which does not exist: add the subject \
         first, or correct the id"
    )]
    UnknownSubject {
        /// The affair being written.
        affair: AffairId,
        /// The subject named.
        missing: SubjectId,
    },
}

/// The parts of an affair before it is checked. It has no rule of its own, so
/// callers build it field by field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AffairDraft {
    /// The identity of the affair, made outside.
    pub id: AffairId,
    /// What happened, in the writer's words.
    pub body: Body,
    /// The subjects it is about; may be empty.
    pub about: BTreeSet<SubjectId>,
    /// Words attached to it.
    pub words: BTreeSet<Word>,
    /// Earlier affairs it refers back to.
    pub refs: BTreeSet<AffairId>,
    /// When it was written.
    pub at: Timestamp,
    /// The day it happened, if said.
    pub on: Option<OccurredOn>,
    /// Where it comes from.
    pub sources: BTreeSet<Source>,
}

/// Something that happened, as its writer wrote it. Immutable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Affair {
    id: AffairId,
    body: Body,
    about: BTreeSet<SubjectId>,
    words: BTreeSet<Word>,
    refs: BTreeSet<AffairId>,
    at: Timestamp,
    on: Option<OccurredOn>,
    sources: BTreeSet<Source>,
}

impl Affair {
    /// Writes a new affair, checking its references and subjects against the
    /// affairs and subjects that exist.
    ///
    /// # Errors
    ///
    /// The first of [`AffairError::RefersToItself`],
    /// [`AffairError::UnknownAffair`] and [`AffairError::UnknownSubject`]
    /// found.
    pub fn write(
        draft: AffairDraft,
        known_affairs: &BTreeSet<AffairId>,
        known_subjects: &BTreeSet<SubjectId>,
    ) -> Result<Affair, AffairError> {
        let affair = Self::restore(draft)?;
        if let Some(&missing) = affair.refs.difference(known_affairs).next() {
            return Err(AffairError::UnknownAffair {
                affair: affair.id,
                missing,
            });
        }
        if let Some(&missing) = affair.about.difference(known_subjects).next() {
            return Err(AffairError::UnknownSubject {
                affair: affair.id,
                missing,
            });
        }
        Ok(affair)
    }

    /// Rebuilds a stored affair, checking only what one affair can check
    /// alone. Dangling references are reported by [`find`](super::find).
    ///
    /// # Errors
    ///
    /// [`AffairError::RefersToItself`].
    pub fn restore(draft: AffairDraft) -> Result<Affair, AffairError> {
        let AffairDraft {
            id,
            body,
            about,
            words,
            refs,
            at,
            on,
            sources,
        } = draft;
        if refs.contains(&id) {
            return Err(AffairError::RefersToItself { affair: id });
        }
        Ok(Affair {
            id,
            body,
            about,
            words,
            refs,
            at,
            on,
            sources,
        })
    }

    /// Its place in the reading order.
    #[must_use]
    pub fn reading_key(&self) -> ReadingKey {
        reading_key(self.on.as_ref(), self.at, self.id.as_u128())
    }

    /// The first day it can have happened: the earliest day of
    /// [`on`](Self::on), or the UTC day it was written when it says none.
    #[must_use]
    pub fn earliest(&self) -> Day {
        self.on.map_or_else(|| self.at.day(), |on| on.earliest())
    }

    /// The last day it can have happened: the latest day of
    /// [`on`](Self::on), or the UTC day it was written when it says none.
    #[must_use]
    pub fn latest(&self) -> Day {
        self.on.map_or_else(|| self.at.day(), |on| on.latest())
    }

    /// The identity.
    #[must_use]
    pub const fn id(&self) -> AffairId {
        self.id
    }

    /// What happened.
    #[must_use]
    pub const fn body(&self) -> &Body {
        &self.body
    }

    /// The subjects it is about.
    #[must_use]
    pub const fn about(&self) -> &BTreeSet<SubjectId> {
        &self.about
    }

    /// The words attached to it.
    #[must_use]
    pub const fn words(&self) -> &BTreeSet<Word> {
        &self.words
    }

    /// The earlier affairs it refers back to.
    #[must_use]
    pub const fn refs(&self) -> &BTreeSet<AffairId> {
        &self.refs
    }

    /// When it was written.
    #[must_use]
    pub const fn at(&self) -> Timestamp {
        self.at
    }

    /// The day it happened, if said.
    #[must_use]
    pub const fn on(&self) -> Option<&OccurredOn> {
        self.on.as_ref()
    }

    /// Where it comes from.
    #[must_use]
    pub const fn sources(&self) -> &BTreeSet<Source> {
        &self.sources
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(id: u128) -> AffairDraft {
        AffairDraft {
            id: AffairId::from_u128(id),
            body: Body::new("it happened").unwrap(),
            about: BTreeSet::new(),
            words: BTreeSet::new(),
            refs: BTreeSet::new(),
            at: Timestamp::from_millis(1_797_120_000_000).unwrap(),
            on: None,
            sources: BTreeSet::new(),
        }
    }

    #[test]
    fn write_with_nothing_to_check() {
        let affair = Affair::write(draft(1), &BTreeSet::new(), &BTreeSet::new()).unwrap();
        assert_eq!(affair.id(), AffairId::from_u128(1));
        assert_eq!(affair.body().as_str(), "it happened");
        assert!(affair.about().is_empty());
        assert!(affair.words().is_empty());
        assert!(affair.refs().is_empty());
        assert!(affair.sources().is_empty());
        assert_eq!(affair.on(), None);
    }

    #[test]
    fn write_refuses_self_reference() {
        let mut d = draft(1);
        d.refs.insert(AffairId::from_u128(1));
        let known = BTreeSet::from([AffairId::from_u128(1)]);
        assert_eq!(
            Affair::write(d.clone(), &known, &BTreeSet::new()),
            Err(AffairError::RefersToItself {
                affair: AffairId::from_u128(1)
            })
        );
        assert!(Affair::restore(d).is_err());
    }

    #[test]
    fn write_refuses_unknown_affair() {
        let mut d = draft(3);
        d.refs.insert(AffairId::from_u128(1));
        d.refs.insert(AffairId::from_u128(2));
        let known = BTreeSet::from([AffairId::from_u128(1)]);
        assert_eq!(
            Affair::write(d.clone(), &known, &BTreeSet::new()),
            Err(AffairError::UnknownAffair {
                affair: AffairId::from_u128(3),
                missing: AffairId::from_u128(2)
            })
        );
        let both = BTreeSet::from([AffairId::from_u128(1), AffairId::from_u128(2)]);
        assert!(Affair::write(d, &both, &BTreeSet::new()).is_ok());
    }

    #[test]
    fn write_refuses_unknown_subject() {
        let mut d = draft(1);
        d.about.insert(SubjectId::from_u128(9));
        assert_eq!(
            Affair::write(d.clone(), &BTreeSet::new(), &BTreeSet::new()),
            Err(AffairError::UnknownSubject {
                affair: AffairId::from_u128(1),
                missing: SubjectId::from_u128(9)
            })
        );
        let known = BTreeSet::from([SubjectId::from_u128(9)]);
        assert!(Affair::write(d, &BTreeSet::new(), &known).is_ok());
    }

    #[test]
    fn restore_keeps_dangling_references() {
        let mut d = draft(1);
        d.refs.insert(AffairId::from_u128(7));
        d.about.insert(SubjectId::from_u128(8));
        let affair = Affair::restore(d).unwrap();
        assert!(affair.refs().contains(&AffairId::from_u128(7)));
    }

    #[test]
    fn days_fall_back_to_the_day_written() {
        let plain = Affair::restore(draft(1)).unwrap();
        let written = Day::new(2026, 12, 13).unwrap();
        assert_eq!(plain.earliest(), written);
        assert_eq!(plain.latest(), written);
        let mut d = draft(2);
        d.on = Some(OccurredOn::parse("2026-11").unwrap());
        let said = Affair::restore(d).unwrap();
        assert_eq!(said.earliest(), Day::new(2026, 11, 1).unwrap());
        assert_eq!(said.latest(), Day::new(2026, 11, 30).unwrap());
        assert!(said.reading_key() < plain.reading_key());
    }
}
