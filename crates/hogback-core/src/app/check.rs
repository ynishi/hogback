//! Checking a ledger: every inconsistency and every item that could not be
//! read, and nothing changed.
//!
//! After a merge or a hand edit the writer needs to know whether the ledger
//! still holds together. [`check_ledger`] reads it once and reports.
//!
//! ```text
//!  check_ledger(source) ──ReadBook::read──> Reading { ledger, unreadable }
//!                                             │
//!                         find(&ledger) ──────┤
//!                                             ▼
//!                      Report { inconsistencies, unreadable } ──is_sound()
//! ```
//!
//! # Invariants
//!
//! - Nothing is written.
//! - It does not stop at the first problem: every inconsistency [`find`]
//!   derives and every unreadable item is listed.
//! - It reports and never repairs. The writing use cases do not call it and
//!   do not refuse a write because of what it reports; see the
//!   [rule](crate::app#a-write-on-an-inconsistent-ledger).
//!
//! # Errors
//!
//! [`check_ledger`] fails only when the store cannot be used at all
//! ([`StoreError`]). Problems of the ledger are not errors: they are the
//! report.

use crate::domain::{Inconsistency, find};

use super::ports::{ReadBook, Reading, StoreError, Unreadable};

/// What a check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// Every place where a rule over the records is broken, sorted, none
    /// repeated.
    pub inconsistencies: Vec<Inconsistency>,
    /// Every item that could not be read; it is in no other answer.
    pub unreadable: Vec<Unreadable>,
}

impl Report {
    /// Whether the ledger is sound: nothing inconsistent and nothing
    /// unreadable.
    #[must_use]
    pub fn is_sound(&self) -> bool {
        self.inconsistencies.is_empty() && self.unreadable.is_empty()
    }
}

/// Reads the ledger once and reports every inconsistency and every item that
/// could not be read.
///
/// # Errors
///
/// [`StoreError`] when the store cannot be used at all.
pub fn check_ledger<R: ReadBook>(source: &R) -> Result<Report, StoreError> {
    let Reading { ledger, unreadable } = source.read()?;
    Ok(Report {
        inconsistencies: find(&ledger),
        unreadable,
    })
}
