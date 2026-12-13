//! Checked texts: names, bodies, titles, reasons and labels.
//!
//! A text with rules is a type, made only through a constructor that checks
//! it. Two shapes of text exist:
//!
//! ```text
//!  single line   Name, Title, Label        trimmed, then stored;
//!                (and WordText, a pointer   no line break, no control
//!                 target, a position)       character
//!
//!  multi line    Body, Reason               stored as given; line breaks
//!                                           and tabs kept, no other control
//!                                           character; not blank
//! ```
//!
//! # Invariants
//!
//! - [`Name`]: trimmed, not empty, at most [`Name::MAX_CHARS`] characters, no
//!   control character. Names are compared for uniqueness by their
//!   [`NameKey`]: the Unicode lowercase of the trimmed text. Within a ledger a
//!   key answers to one subject (names and other names together), and a period
//!   name is unique by key among periods.
//! - [`Body`]: not blank, at most [`Body::MAX_CHARS`] characters, inner line
//!   breaks kept. A body may not be empty.
//! - [`Title`]: one line, trimmed, not empty, at most [`Title::MAX_CHARS`]
//!   characters.
//! - [`Reason`]: not blank, at most [`Reason::MAX_CHARS`] characters.
//! - [`Label`]: not empty, at most [`Label::MAX_CHARS`] characters, only
//!   lowercase ASCII letters, digits, `-`, `_` and `.`, and it starts with a
//!   letter or a digit. Labels are classifications, tags, word kinds and marks;
//!   the core gives none of them a meaning.
//!
//! Lengths count Unicode scalar values (`char`s), not bytes.
//!
//! # Errors
//!
//! Each [`TextError`] names which [`TextKind`] of text was refused.
//!
//! - [`TextError::Empty`]: nothing but whitespace was given. Write at least one
//!   visible character.
//! - [`TextError::TooLong`]: the text is over the limit of its kind. Shorten it.
//! - [`TextError::MultiLine`]: a one-line text holds a line break. Put it on
//!   one line.
//! - [`TextError::ControlCharacter`]: the text holds a control character that
//!   its kind does not allow. Remove it.
//! - [`TextError::BadLabel`]: a label holds a character outside its set, or
//!   starts with `-`, `_` or `.`. Use lowercase ASCII letters, digits, `-`, `_`
//!   and `.`, starting with a letter or a digit.
//! - [`TextError::NotAPair`]: a text written `name=value`, such as a
//!   [`Classification`](super::Classification), holds no `=`. Write the name,
//!   `=`, and the value.

use std::fmt;

use thiserror::Error;

/// Which kind of text a [`TextError`] is about.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TextKind {
    /// A [`Name`].
    Name,
    /// A [`Body`].
    Body,
    /// A [`Title`].
    Title,
    /// A [`Reason`].
    Reason,
    /// A [`Label`].
    Label,
    /// The text of a [`Word`](super::Word).
    Word,
    /// The target of a [`Pointer`](super::Pointer).
    PointerTarget,
    /// A [`Position`](super::Position) within what a pointer points at.
    Position,
}

impl fmt::Display for TextKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Name => "a name",
            Self::Body => "a body",
            Self::Title => "a title",
            Self::Reason => "a reason",
            Self::Label => "a label",
            Self::Word => "the text of a word",
            Self::PointerTarget => "the target of a pointer",
            Self::Position => "a position",
        };
        f.write_str(text)
    }
}

/// Why a text was refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TextError {
    /// Nothing but whitespace was given.
    #[error("{kind} is empty: write at least one visible character")]
    Empty {
        /// The kind of text.
        kind: TextKind,
    },
    /// The text is longer than its kind allows.
    #[error("{kind} is {length} characters long: shorten it to at most {max}")]
    TooLong {
        /// The kind of text.
        kind: TextKind,
        /// The length given, in characters.
        length: usize,
        /// The most its kind allows.
        max: usize,
    },
    /// A one-line text holds a line break.
    #[error("{kind} `{text}` spans more than one line: write it on one line")]
    MultiLine {
        /// The kind of text.
        kind: TextKind,
        /// The text given.
        text: String,
    },
    /// The text holds a control character its kind does not allow.
    #[error("{kind} holds the control character {character:?}: remove it")]
    ControlCharacter {
        /// The kind of text.
        kind: TextKind,
        /// The first control character found.
        character: char,
    },
    /// A label holds a character outside its set, or starts wrongly.
    #[error(
        "label `{text}` is not allowed: use only lowercase ASCII letters, digits, `-`, `_` \
         and `.`, and start with a letter or a digit"
    )]
    BadLabel {
        /// The text given.
        text: String,
    },
    /// A `name=value` text holds no `=`.
    #[error("`{text}` is not written `name=value`: put `=` between the name and the value")]
    NotAPair {
        /// The text given.
        text: String,
    },
}

fn check_length(kind: TextKind, text: &str, max: usize) -> Result<(), TextError> {
    let length = text.chars().count();
    if length > max {
        return Err(TextError::TooLong { kind, length, max });
    }
    Ok(())
}

/// Checks a one-line text and returns it trimmed.
pub(crate) fn check_single_line(
    kind: TextKind,
    text: &str,
    max: usize,
) -> Result<String, TextError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(TextError::Empty { kind });
    }
    if trimmed.contains(['\n', '\r']) {
        return Err(TextError::MultiLine {
            kind,
            text: trimmed.to_owned(),
        });
    }
    if let Some(character) = trimmed.chars().find(|c| c.is_control()) {
        return Err(TextError::ControlCharacter { kind, character });
    }
    check_length(kind, trimmed, max)?;
    Ok(trimmed.to_owned())
}

/// Checks a text that may span lines and returns it as given.
fn check_multi_line(kind: TextKind, text: &str, max: usize) -> Result<String, TextError> {
    if text.trim().is_empty() {
        return Err(TextError::Empty { kind });
    }
    if let Some(character) = text
        .chars()
        .find(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err(TextError::ControlCharacter { kind, character });
    }
    check_length(kind, text, max)?;
    Ok(text.to_owned())
}

/// The name of a subject or a period.
///
/// Ordered by its text; compared for uniqueness by [`Name::key`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Name(String);

impl Name {
    /// The most characters a name may have.
    pub const MAX_CHARS: usize = 200;

    /// Checks a name and keeps it trimmed.
    ///
    /// # Errors
    ///
    /// [`TextError::Empty`], [`TextError::TooLong`], [`TextError::MultiLine`]
    /// or [`TextError::ControlCharacter`].
    pub fn new(text: &str) -> Result<Name, TextError> {
        check_single_line(TextKind::Name, text, Self::MAX_CHARS).map(Name)
    }

    /// The name as written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The form this name is compared by for uniqueness: its Unicode
    /// lowercase.
    #[must_use]
    pub fn key(&self) -> NameKey {
        NameKey(self.0.to_lowercase())
    }
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The form a [`Name`] is compared by: the Unicode lowercase of its trimmed
/// text. Made only by [`Name::key`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NameKey(String);

impl NameKey {
    /// The key as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for NameKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The body of an affair or a claim. Kept as given, line breaks included.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Body(String);

impl Body {
    /// The most characters a body may have.
    pub const MAX_CHARS: usize = 100_000;

    /// Checks a body.
    ///
    /// # Errors
    ///
    /// [`TextError::Empty`], [`TextError::TooLong`] or
    /// [`TextError::ControlCharacter`] (line breaks and tabs are allowed).
    pub fn new(text: &str) -> Result<Body, TextError> {
        check_multi_line(TextKind::Body, text, Self::MAX_CHARS).map(Body)
    }

    /// The body as written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The title of a claim: one line.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Title(String);

impl Title {
    /// The most characters a title may have.
    pub const MAX_CHARS: usize = 200;

    /// Checks a title and keeps it trimmed.
    ///
    /// # Errors
    ///
    /// [`TextError::Empty`], [`TextError::TooLong`], [`TextError::MultiLine`]
    /// or [`TextError::ControlCharacter`].
    pub fn new(text: &str) -> Result<Title, TextError> {
        check_single_line(TextKind::Title, text, Self::MAX_CHARS).map(Title)
    }

    /// The title as written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The reason a claim was retired. Kept as given, line breaks included.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Reason(String);

impl Reason {
    /// The most characters a reason may have.
    pub const MAX_CHARS: usize = 10_000;

    /// Checks a reason.
    ///
    /// # Errors
    ///
    /// [`TextError::Empty`], [`TextError::TooLong`] or
    /// [`TextError::ControlCharacter`] (line breaks and tabs are allowed).
    pub fn new(text: &str) -> Result<Reason, TextError> {
        check_multi_line(TextKind::Reason, text, Self::MAX_CHARS).map(Reason)
    }

    /// The reason as written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A short token: a classification name or value, a tag, a word kind or a
/// mark. The core gives no label a meaning.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Label(String);

impl Label {
    /// The most characters a label may have.
    pub const MAX_CHARS: usize = 64;

    /// Checks a label. It is not trimmed: surrounding whitespace is refused.
    ///
    /// # Errors
    ///
    /// [`TextError::Empty`], [`TextError::TooLong`] or [`TextError::BadLabel`].
    pub fn new(text: &str) -> Result<Label, TextError> {
        let Some(first) = text.chars().next() else {
            return Err(TextError::Empty {
                kind: TextKind::Label,
            });
        };
        let allowed =
            |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.');
        let starts_well = first.is_ascii_lowercase() || first.is_ascii_digit();
        if !starts_well || !text.chars().all(allowed) {
            return Err(TextError::BadLabel {
                text: text.to_owned(),
            });
        }
        check_length(TextKind::Label, text, Self::MAX_CHARS)?;
        Ok(Label(text.to_owned()))
    }

    /// The label as written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Label {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_is_trimmed() {
        let name = Name::new("  Ada Lovelace \t").unwrap();
        assert_eq!(name.as_str(), "Ada Lovelace");
        assert_eq!(name.to_string(), "Ada Lovelace");
    }

    #[test]
    fn name_key_is_lowercase() {
        let a = Name::new("Ada").unwrap();
        let b = Name::new("aDA").unwrap();
        assert_ne!(a, b);
        assert_eq!(a.key(), b.key());
        assert_eq!(a.key().as_str(), "ada");
        let unicode = Name::new("ÉCOLE").unwrap();
        assert_eq!(unicode.key().as_str(), "école");
    }

    #[test]
    fn name_refusals() {
        assert_eq!(
            Name::new("   "),
            Err(TextError::Empty {
                kind: TextKind::Name
            })
        );
        assert_eq!(
            Name::new("a\nb"),
            Err(TextError::MultiLine {
                kind: TextKind::Name,
                text: "a\nb".to_owned()
            })
        );
        assert_eq!(
            Name::new("a\u{7}b"),
            Err(TextError::ControlCharacter {
                kind: TextKind::Name,
                character: '\u{7}'
            })
        );
        assert_eq!(
            Name::new("a\tb"),
            Err(TextError::ControlCharacter {
                kind: TextKind::Name,
                character: '\t'
            })
        );
        let long = "é".repeat(201);
        assert_eq!(
            Name::new(&long),
            Err(TextError::TooLong {
                kind: TextKind::Name,
                length: 201,
                max: 200
            })
        );
        assert!(Name::new(&"é".repeat(200)).is_ok());
    }

    #[test]
    fn body_keeps_lines_and_refuses_blank() {
        let body = Body::new("  first\n\tsecond\n").unwrap();
        assert_eq!(body.as_str(), "  first\n\tsecond\n");
        assert_eq!(
            Body::new(" \n "),
            Err(TextError::Empty {
                kind: TextKind::Body
            })
        );
        assert!(matches!(
            Body::new("a\u{0}"),
            Err(TextError::ControlCharacter { .. })
        ));
        assert!(Body::new(&"x".repeat(100_000)).is_ok());
        assert!(matches!(
            Body::new(&"x".repeat(100_001)),
            Err(TextError::TooLong { .. })
        ));
    }

    #[test]
    fn title_is_one_line() {
        assert_eq!(Title::new(" A title ").unwrap().as_str(), "A title");
        assert!(matches!(
            Title::new("a\r\nb"),
            Err(TextError::MultiLine { .. })
        ));
        assert!(matches!(Title::new(""), Err(TextError::Empty { .. })));
        assert!(matches!(
            Title::new(&"t".repeat(201)),
            Err(TextError::TooLong { .. })
        ));
    }

    #[test]
    fn reason_limits() {
        let reason = Reason::new("it was wrong\nbecause").unwrap();
        assert_eq!(reason.as_str(), "it was wrong\nbecause");
        assert!(matches!(Reason::new("  "), Err(TextError::Empty { .. })));
        assert!(matches!(
            Reason::new(&"r".repeat(10_001)),
            Err(TextError::TooLong { .. })
        ));
    }

    #[test]
    fn label_accepts_its_set() {
        for text in ["a", "0", "kind.sub-part_2", "z9"] {
            assert_eq!(Label::new(text).unwrap().as_str(), text);
        }
        assert!(Label::new(&"a".repeat(64)).is_ok());
    }

    #[test]
    fn label_refusals() {
        assert_eq!(
            Label::new(""),
            Err(TextError::Empty {
                kind: TextKind::Label
            })
        );
        for text in ["-a", "_a", ".a", "A", "a b", " a", "é", "a/b"] {
            assert_eq!(
                Label::new(text),
                Err(TextError::BadLabel {
                    text: text.to_owned()
                }),
                "{text}"
            );
        }
        assert_eq!(
            Label::new(&"a".repeat(65)),
            Err(TextError::TooLong {
                kind: TextKind::Label,
                length: 65,
                max: 64
            })
        );
    }

    #[test]
    fn error_messages_say_how_to_fix() {
        let message = Name::new("").unwrap_err().to_string();
        assert_eq!(
            message,
            "a name is empty: write at least one visible character"
        );
    }
}
