//! Adapters: the ports of [`crate::app`] implemented with real I/O.
//!
//! This is the only layer that touches the file system, the clock and
//! randomness. The outside world's formats and errors are translated here, at
//! the edge, so that nothing past this layer sees them: a stored form is a
//! type of this layer with a mapper to and from the domain, never a domain
//! type written out. It implements the ports and never calls a use case. An
//! adapter that grows large moves to a crate of its own.
//!
//! ```text
//!                        app::ports
//!   Journal, Shelf<T>, ReadBook          Clock              Ids
//!          │          │                    │                  │
//!          ▼          ▼                    ▼                  ▼
//!   files::FileLedger  memory::MemoryLedger  SystemClock    UuidIds
//!   (text files of     (in memory, for       FixedClock     SequenceIds
//!    one directory)     tests and embedding)  (memory)       (memory)
//! ```
//!
//! | module | holds |
//! |---|---|
//! | [`files`] | the ledger as text files: the format, writing once, reading back, making and opening a ledger |
//! | [`memory`] | the in-memory ledger, clock and ids |
//! | [`system`] | the system clock and UUID v7 ids |
//! | [`time_text`] | the time of writing as RFC 3339 text |
//!
//! # Invariants
//!
//! [`FileLedger`] and [`MemoryLedger`] keep the invariants of the
//! [ports](crate::app::ports#invariants-the-adapters-keep), and one set of
//! contract tests runs against both, so a test of a use case against the
//! memory adapter says what the files will do.
//!
//! # Errors
//!
//! Each module doc says what its errors mean: [`LedgerError`] in
//! [`files`], [`TimeTextError`] in [`time_text`]. The port methods report
//! [`StoreError`](crate::app::ports::StoreError), as the traits require.

pub mod files;
pub mod memory;
pub mod system;
pub mod time_text;

#[cfg(test)]
mod contract_tests;
#[cfg(test)]
pub(crate) mod test_fixtures;

pub use files::{FileLedger, LedgerError, PROJECT_SCHEMA, SchemaFileError, parse_schema};
pub use memory::{FixedClock, MemoryLedger, SequenceIds};
pub use system::{SystemClock, UuidIds};
pub use time_text::TimeTextError;
