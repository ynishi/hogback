//! Pointers to things kept outside the ledger, and the sources of affairs.
//!
//! A [`Pointer`] names something kept elsewhere (a file, a commit, a URL, a
//! document) and holds none of its content: copying it in would duplicate it,
//! and the copy would go stale. A pointer is a value inside an affair or a
//! claim, not a record with an id of its own.
//!
//! ```text
//!  Source ── Pointer ── kind: file | commit | url | document
//!     │            └── target: "src/lib.rs", "4f2a9c1", "https://..."
//!     └──── Position (optional): "12-40", "section 3", "00:14:05"
//! ```
//!
//! # Invariants
//!
//! - The kinds of pointer are a closed set, [`PointerKind`].
//! - A target is one line, trimmed, not empty, at most
//!   [`Pointer::MAX_TARGET_CHARS`] characters. Its form is not checked beyond
//!   that: what a target means is up to whoever follows it.
//! - A [`Position`] is one line, trimmed, not empty, at most
//!   [`Position::MAX_CHARS`] characters: a line range, a section, a time code.
//!
//! # Errors
//!
//! - [`PointerError::UnknownKind`]: the name of a kind is not one of `file`,
//!   `commit`, `url`, `document`. Use one of those.
//! - [`PointerError::Text`]: the target or the position was refused; the
//!   inner [`TextError`] says why and how to fix it.

use std::fmt;

use thiserror::Error;

use super::text::{TextError, TextKind, check_single_line};

/// Why a pointer or a position was refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PointerError {
    /// The name of a kind is not one of the known kinds.
    #[error("`{text}` is not a kind of pointer: use `file`, `commit`, `url` or `document`")]
    UnknownKind {
        /// The name given.
        text: String,
    },
    /// The target or the position was refused.
    #[error(transparent)]
    Text(#[from] TextError),
}

/// What kind of thing a [`Pointer`] names.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PointerKind {
    /// A file, by path.
    File,
    /// A commit of a version control system.
    Commit,
    /// A URL.
    Url,
    /// A document, by title or reference.
    Document,
}

impl PointerKind {
    /// Every kind, in order.
    pub const ALL: [PointerKind; 4] = [Self::File, Self::Commit, Self::Url, Self::Document];

    /// The lowercase name of the kind.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Commit => "commit",
            Self::Url => "url",
            Self::Document => "document",
        }
    }

    /// Reads a kind from its lowercase name.
    ///
    /// # Errors
    ///
    /// [`PointerError::UnknownKind`] for any other text.
    pub fn parse(text: &str) -> Result<PointerKind, PointerError> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str() == text)
            .ok_or_else(|| PointerError::UnknownKind {
                text: text.to_owned(),
            })
    }
}

impl fmt::Display for PointerKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A reference to something kept outside the ledger. Ordered by kind, then
/// target.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Pointer {
    kind: PointerKind,
    target: String,
}

impl Pointer {
    /// The most characters a target may have.
    pub const MAX_TARGET_CHARS: usize = 2_000;

    /// Checks the target and makes a pointer; the target is kept trimmed.
    ///
    /// # Errors
    ///
    /// [`PointerError::Text`] when the target is empty, too long, or not one
    /// line.
    pub fn new(kind: PointerKind, target: &str) -> Result<Pointer, PointerError> {
        let target = check_single_line(TextKind::PointerTarget, target, Self::MAX_TARGET_CHARS)?;
        Ok(Pointer { kind, target })
    }

    /// What kind of thing it names.
    #[must_use]
    pub const fn kind(&self) -> PointerKind {
        self.kind
    }

    /// What it names.
    #[must_use]
    pub fn target(&self) -> &str {
        &self.target
    }
}

impl fmt::Display for Pointer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.kind, self.target)
    }
}

/// A place within what a pointer points at: a line range, a section, a time
/// code.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Position(String);

impl Position {
    /// The most characters a position may have.
    pub const MAX_CHARS: usize = 500;

    /// Checks a position and keeps it trimmed.
    ///
    /// # Errors
    ///
    /// [`PointerError::Text`] when it is empty, too long, or not one line.
    pub fn new(text: &str) -> Result<Position, PointerError> {
        let text = check_single_line(TextKind::Position, text, Self::MAX_CHARS)?;
        Ok(Position(text))
    }

    /// The position as written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Where an affair comes from: a pointer, and optionally a position within
/// what it points at.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Source {
    pointer: Pointer,
    position: Option<Position>,
}

impl Source {
    /// Makes a source.
    #[must_use]
    pub const fn new(pointer: Pointer, position: Option<Position>) -> Source {
        Source { pointer, position }
    }

    /// What the source points at.
    #[must_use]
    pub const fn pointer(&self) -> &Pointer {
        &self.pointer
    }

    /// Where within it, if said.
    #[must_use]
    pub const fn position(&self) -> Option<&Position> {
        self.position.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_names_round_trip() {
        for kind in PointerKind::ALL {
            assert_eq!(PointerKind::parse(kind.as_str()).unwrap(), kind);
            assert_eq!(kind.to_string(), kind.as_str());
        }
        assert_eq!(
            PointerKind::parse("File"),
            Err(PointerError::UnknownKind {
                text: "File".to_owned()
            })
        );
        assert!(PointerKind::parse("path").is_err());
    }

    #[test]
    fn pointer_target_is_checked() {
        let pointer = Pointer::new(PointerKind::File, " src/lib.rs ").unwrap();
        assert_eq!(pointer.kind(), PointerKind::File);
        assert_eq!(pointer.target(), "src/lib.rs");
        assert_eq!(pointer.to_string(), "file:src/lib.rs");
        assert_eq!(
            Pointer::new(PointerKind::Url, " "),
            Err(PointerError::Text(TextError::Empty {
                kind: TextKind::PointerTarget
            }))
        );
        assert!(Pointer::new(PointerKind::Url, "a\nb").is_err());
        assert!(Pointer::new(PointerKind::Url, &"u".repeat(2_000)).is_ok());
        assert!(Pointer::new(PointerKind::Url, &"u".repeat(2_001)).is_err());
    }

    #[test]
    fn position_is_checked() {
        assert_eq!(Position::new(" 12-40 ").unwrap().as_str(), "12-40");
        assert!(Position::new("").is_err());
        assert!(Position::new("1\n2").is_err());
        assert!(Position::new(&"p".repeat(501)).is_err());
    }

    #[test]
    fn sources_order_by_pointer_then_position() {
        let file = Pointer::new(PointerKind::File, "a").unwrap();
        let commit = Pointer::new(PointerKind::Commit, "a").unwrap();
        let plain = Source::new(file.clone(), None);
        let placed = Source::new(file.clone(), Some(Position::new("1").unwrap()));
        let other = Source::new(commit, None);
        assert!(plain < placed);
        assert!(placed < other);
        assert_eq!(plain.pointer(), &file);
        assert_eq!(plain.position(), None);
    }
}
