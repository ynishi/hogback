//! The use cases: read what they need, decide with [`crate::domain`], record
//! the outcome.
//!
//! What a use case needs from the outside world is a port: a trait declared
//! here, by its consumer ([`ports`]), and implemented in [`crate::infra`].
//! Code here calls ports, never the file system, a process, the environment,
//! a clock or a random source directly. A use case is a function generic over
//! the ports it needs; its input is a plain struct of values already typed by
//! the domain (parsing text is the caller's job), and its output is a domain
//! value or a small struct of this layer.
//!
//! ```text
//!  write path (affair, claim, naming)
//!
//!   input struct ──> use case ──ReadBook::read──> Ledger
//!                        │  the domain decides: checking constructors and the
//!                        │  rules over the set, against ledger.known_*() and
//!                        │  the latest versions
//!                        │  refused ──> UseCaseError, nothing written
//!                        ▼
//!                    Clock, Ids (values in) ──> Journal / Shelf<T> ──> the value written
//!
//!  read path (read, check)
//!
//!   source ──ReadBook::read──> Reading ──> Book    (derivations of the domain)
//!                                      └─> Report  (find + unreadable)
//! ```
//!
//! | module | holds |
//! |---|---|
//! | [`affair`] | writing an affair, placing it in periods |
//! | [`claim`] | writing, changing and replacing a claim |
//! | [`naming`] | subjects, and making, opening, closing and nesting periods |
//! | [`read`] | reading the ledger back, narrowed by a filter |
//! | [`check`] | reporting what is inconsistent or unreadable |
//! | [`error`] | the one error of the use cases |
//! | [`ports`] | what the use cases need from the outside world |
//!
//! # Invariants
//!
//! - A writing use case checks everything before it writes anything: a
//!   refused call writes nothing.
//! - A use case decides nothing the domain decides: it reads, calls the
//!   domain type or function that owns the rule, and records the outcome.
//!   That the ids a value names are in the ledger is a rule of the domain
//!   too (its `check_*` functions). What a use case checks itself is only
//!   that the item the call applies to is in the ledger, and that the version
//!   a change was decided on is the latest.
//! - A call that writes more than one thing orders its writes so that a
//!   failure in the middle leaves nothing that refers to something missing:
//!   an affair before its placements, a new claim before the retirement into
//!   it. Each module says what is left in that case, and the error names it
//!   ([`UseCaseError::PartlyPlaced`], [`UseCaseError::PartlyReplaced`]).
//! - A change to a claim, a period or a subject names the version it was
//!   decided on; the [`Shelf`] refuses a version that does not follow the
//!   latest, which is what keeps two writers from silently overwriting each
//!   other.
//! - The read path writes nothing.
//!
//! # A write on an inconsistent ledger
//!
//! The writing use cases do not refuse to write to a ledger that has
//! inconsistencies elsewhere, or items that could not be read: they refuse
//! only what their own checks refuse. [`check_ledger`] is how the writer
//! finds out, and is run when the writer wants it. A refusal here would stop
//! every write after one bad merge, including the writes that repair it.
//!
//! # Errors
//!
//! Every use case returns [`UseCaseError`]; its [module doc](crate::app::error) says what
//! each variant means and how to fix it. The read path returns
//! [`StoreError`], which converts into it.

pub mod affair;
pub mod check;
pub mod claim;
pub mod error;
mod guard;
pub mod naming;
pub mod ports;
pub mod read;
pub mod schema;

pub use affair::{NewAffair, Placing, Written, place_affair, write_affair};
pub use check::{Report, check_ledger};
pub use claim::{
    ChangeClaim, ClaimChange, NewClaim, Replace, Replaced, change_claim, replace_claim,
    write_claim,
};
pub use error::UseCaseError;
pub use naming::{
    ChangePeriod, ChangeSubject, NewPeriod, NewSubject, PeriodChange, SubjectChange,
    add_subject, change_period, change_subject, make_period,
};
pub use ports::*;
pub use schema::{
    InSchemaError, SchemaReport, add_subject_in_schema, brief_of, change_claim_in_schema,
    change_period_in_schema, change_subject_in_schema, check_schema, make_period_in_schema,
    replace_claim_in_schema, write_affair_in_schema, write_claim_in_schema,
};
pub use read::{
    AffairView, Book, ClaimVersion, ClaimView, Filter, PeriodView, SubjectView, read_book,
};
