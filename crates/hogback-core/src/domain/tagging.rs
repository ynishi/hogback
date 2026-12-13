//! Classifications, words, marks and tags: carried, not interpreted.
//!
//! Different uses of a ledger sort claims differently and attach different
//! words to affairs and periods. The core carries these values, can filter,
//! order and count by them, and gives none of them a meaning: which values
//! exist is declared per use, outside the core.
//!
//! ```text
//!  Claim    ── classifications: { Classification(name, value) }   part of what it holds
//!           └─ tags:            { Label }                          kept apart from it
//!  Affair   ── words:           { Word(kind, text) }
//!  Period   ── words:           { Word(kind, text) }
//!  Subject  ── marks:           { Label }
//! ```
//!
//! # Invariants
//!
//! - Names, values, word kinds, marks and tags are [`Label`]s, so only their
//!   form is checked.
//! - The text of a word is a [`WordText`]: one line, trimmed, not empty, at
//!   most [`WordText::MAX_CHARS`] characters.
//!
//! # Errors
//!
//! A refused word text is a [`TextError`] with [`TextKind::Word`]; the
//! [`text`](super::text) module doc says what each variant means.

use std::fmt;

use super::text::{Label, TextError, TextKind, check_single_line};

/// One classification of a claim: a name and a value, such as
/// `kind`=`decision`. The core gives no value a meaning.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Classification {
    name: Label,
    value: Label,
}

impl Classification {
    /// Makes a classification.
    #[must_use]
    pub const fn new(name: Label, value: Label) -> Classification {
        Classification { name, value }
    }

    /// Reads a classification written `name=value`, split at the first `=`;
    /// both sides are [`Label`]s. [`Display`](fmt::Display) writes it back in
    /// the same form.
    ///
    /// # Errors
    ///
    /// [`TextError::NotAPair`] when there is no `=`, or the [`TextError`] of
    /// a side that is not a label.
    pub fn parse(text: &str) -> Result<Classification, TextError> {
        let (name, value) = text.split_once('=').ok_or_else(|| TextError::NotAPair {
            text: text.to_owned(),
        })?;
        Ok(Classification::new(Label::new(name)?, Label::new(value)?))
    }

    /// What is classified.
    #[must_use]
    pub const fn name(&self) -> &Label {
        &self.name
    }

    /// The class given.
    #[must_use]
    pub const fn value(&self) -> &Label {
        &self.value
    }
}

impl fmt::Display for Classification {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}={}", self.name, self.value)
    }
}

/// The text of a [`Word`]: one line.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WordText(String);

impl WordText {
    /// The most characters the text of a word may have.
    pub const MAX_CHARS: usize = 200;

    /// Checks the text of a word and keeps it trimmed.
    ///
    /// # Errors
    ///
    /// [`TextError::Empty`], [`TextError::TooLong`], [`TextError::MultiLine`]
    /// or [`TextError::ControlCharacter`].
    pub fn new(text: &str) -> Result<WordText, TextError> {
        check_single_line(TextKind::Word, text, Self::MAX_CHARS).map(WordText)
    }

    /// The text as written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A word attached to an affair or a period: a kind and a text, such as
/// `place`=`the north office`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Word {
    kind: Label,
    text: WordText,
}

impl Word {
    /// Makes a word.
    #[must_use]
    pub const fn new(kind: Label, text: WordText) -> Word {
        Word { kind, text }
    }

    /// The kind of the word.
    #[must_use]
    pub const fn kind(&self) -> &Label {
        &self.kind
    }

    /// The text of the word.
    #[must_use]
    pub const fn text(&self) -> &WordText {
        &self.text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label(text: &str) -> Label {
        Label::new(text).unwrap()
    }

    #[test]
    fn classification_carries_its_parts() {
        let c = Classification::new(label("kind"), label("decision"));
        assert_eq!(c.name().as_str(), "kind");
        assert_eq!(c.value().as_str(), "decision");
        assert_eq!(c.to_string(), "kind=decision");
        let d = Classification::new(label("kind"), label("finding"));
        assert!(c < d);
    }

    #[test]
    fn classification_text_round_trips() {
        let c = Classification::parse("kind=decision").unwrap();
        assert_eq!(c, Classification::new(label("kind"), label("decision")));
        assert_eq!(Classification::parse(&c.to_string()).unwrap(), c);
        assert_eq!(
            Classification::parse("kind"),
            Err(TextError::NotAPair {
                text: "kind".to_owned()
            })
        );
        assert!(matches!(
            Classification::parse("kind=a=b"),
            Err(TextError::BadLabel { .. })
        ));
        assert!(matches!(
            Classification::parse("=decision"),
            Err(TextError::Empty { .. })
        ));
    }

    #[test]
    fn word_text_is_checked() {
        assert_eq!(WordText::new(" north ").unwrap().as_str(), "north");
        assert_eq!(
            WordText::new(""),
            Err(TextError::Empty {
                kind: TextKind::Word
            })
        );
        assert!(WordText::new("a\nb").is_err());
        assert!(WordText::new(&"w".repeat(201)).is_err());
        assert!(WordText::new(&"w".repeat(200)).is_ok());
    }

    #[test]
    fn word_carries_its_parts() {
        let word = Word::new(label("place"), WordText::new("office").unwrap());
        assert_eq!(word.kind().as_str(), "place");
        assert_eq!(word.text().as_str(), "office");
    }
}
