//! The ports: what the use cases need from the outside world.
//!
//! Each port is a trait declared here, by its consumer, and implemented in
//! [`crate::infra`]. A use case names the ports it needs as bounds, so a test
//! runs it against the in-memory adapter and the command runs it against the
//! files of a ledger.
//!
//! ```text
//! write path                               read path
//!
//! use case ──> Clock, Ids   (values in)    use case ──> ReadBook ──> Reading
//!     │                                                                │
//!     ├──> ReadBook         (check first)                   Ledger + Unreadable
//!     ├──> Journal          (append a record)
//!     └──> Shelf<T>         (add the next version)
//! ```
//!
//! # The ports are synchronous
//!
//! Every port method returns its result, not a future. In this version the
//! only store is a directory of local files read and written by one command,
//! so there is nothing to wait for that a runtime would help with, and no
//! runtime is needed. A hosted or networked adapter would be the reason to
//! make the ports asynchronous.
//!
//! # Invariants the adapters keep
//!
//! - [`Journal`] only adds. An id that is already there is refused with
//!   [`StoreError::AlreadyThere`]; nothing is overwritten.
//! - [`Shelf`] only adds versions. Version 1 is added when the aggregate is not
//!   there; version `n + 1` is added when `n` is the latest. Anything else is
//!   refused with [`StoreError::VersionClash`], which is how two writers that
//!   started from the same version are told apart.
//! - [`ReadBook`] changes nothing and never fails on one bad item: an item that
//!   cannot be read is listed in [`Reading::unreadable`] and the rest is read.
//!
//! # Errors
//!
//! [`StoreError`] is what an adapter reports. `AlreadyThere` and `VersionClash`
//! mean the caller acted on a stale view: read again and decide again.
//! `Unavailable` means the store itself could not be used (a directory that
//! cannot be read or written); the detail says why.

use std::fmt;

use crate::domain::{
    Affair, AffairId, Claim, ClaimId, Ledger, Period, PeriodId, Placement, PlacementId, Schema,
    Subject, SubjectId, Timestamp, Version, Versioned,
};

/// The kind of a versioned aggregate, for messages and for the place it is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AggregateKind {
    /// A claim.
    Claim,
    /// A period.
    Period,
    /// A subject.
    Subject,
}

impl AggregateKind {
    /// The lowercase word for this kind.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Claim => "claim",
            Self::Period => "period",
            Self::Subject => "subject",
        }
    }
}

impl fmt::Display for AggregateKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The kind of an append-only record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RecordKind {
    /// An affair.
    Affair,
    /// A placement of an affair in a period.
    Placement,
}

impl RecordKind {
    /// The lowercase word for this kind.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Affair => "affair",
            Self::Placement => "placement",
        }
    }
}

impl fmt::Display for RecordKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What a store reports when it cannot do what was asked.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StoreError {
    /// A record with this id is already in the ledger. Records are never
    /// overwritten: make a new id.
    #[error("the {kind} {id} is already in the ledger; a record is never overwritten")]
    AlreadyThere {
        /// The kind of record.
        kind: RecordKind,
        /// The id, in its canonical text form.
        id: String,
    },
    /// The version offered is not the one that follows the latest stored
    /// version. Read the aggregate again and decide again.
    #[error(
        "the {kind} {id} cannot take version {offered}: {}; read it again and repeat the change",
        latest_text(.latest)
    )]
    VersionClash {
        /// The kind of aggregate.
        kind: AggregateKind,
        /// The id, in its canonical text form.
        id: String,
        /// The version the caller tried to add.
        offered: Version,
        /// The latest version in the store; `None` when the aggregate is not
        /// there.
        latest: Option<Version>,
    },
    /// The store could not be read or written.
    #[error("the ledger could not be used: {detail}")]
    Unavailable {
        /// Why, in the adapter's words.
        detail: String,
    },
}

/// The latest stored version, in the words of [`StoreError::VersionClash`].
fn latest_text(latest: &Option<Version>) -> String {
    match latest {
        Some(latest) => format!("the latest stored version is {latest}"),
        None => "it is not in the ledger yet".to_owned(),
    }
}

/// An aggregate a [`Shelf`] keeps: it has an id and a kind besides its version.
pub trait Shelved: Versioned + Clone {
    /// The type of its id.
    type Id: Copy + Ord + fmt::Display;
    /// The kind, for messages and for where it is kept.
    const KIND: AggregateKind;
    /// The id of the aggregate this is a version of.
    fn shelf_id(&self) -> Self::Id;
}

impl Shelved for Claim {
    type Id = ClaimId;
    const KIND: AggregateKind = AggregateKind::Claim;
    fn shelf_id(&self) -> ClaimId {
        self.id()
    }
}

impl Shelved for Period {
    type Id = PeriodId;
    const KIND: AggregateKind = AggregateKind::Period;
    fn shelf_id(&self) -> PeriodId {
        self.id()
    }
}

impl Shelved for Subject {
    type Id = SubjectId;
    const KIND: AggregateKind = AggregateKind::Subject;
    fn shelf_id(&self) -> SubjectId {
        self.id()
    }
}

/// Appends the records of a ledger. Nothing is changed or removed.
pub trait Journal {
    /// Adds an affair. Refused with [`StoreError::AlreadyThere`] when the id is
    /// taken.
    fn append_affair(&self, affair: &Affair) -> Result<(), StoreError>;

    /// Adds a placement. Refused with [`StoreError::AlreadyThere`] when the id
    /// is taken.
    fn append_placement(&self, placement: &Placement) -> Result<(), StoreError>;
}

/// Keeps the versions of one kind of aggregate. Versions are only added.
pub trait Shelf<T: Shelved> {
    /// Adds `next` as the next version of its aggregate.
    ///
    /// Version 1 is added only when the aggregate is not there, and version
    /// `n + 1` only when `n` is the latest stored. Otherwise the call is refused
    /// with [`StoreError::VersionClash`] and nothing is written.
    fn add_version(&self, next: &T) -> Result<(), StoreError>;

    /// The latest stored version number of this aggregate, or `None` when it is
    /// not there.
    fn latest_version(&self, id: T::Id) -> Result<Option<Version>, StoreError>;
}

/// One item of a ledger that could not be read.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Unreadable {
    /// Where it is, in the store's words (for the file store, a path relative
    /// to the ledger).
    pub location: String,
    /// Why it could not be read.
    pub reason: String,
}

impl fmt::Display for Unreadable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.location, self.reason)
    }
}

/// A ledger as it was read: what could be read, and what could not.
#[derive(Debug, Clone)]
pub struct Reading {
    /// Everything that could be read, assembled.
    pub ledger: Ledger,
    /// The items that could not be read. They are not in `ledger`.
    pub unreadable: Vec<Unreadable>,
}

/// Reads a whole ledger. Changes nothing.
pub trait ReadBook {
    /// Reads every record and every version.
    ///
    /// One bad item does not fail the read: it is listed in
    /// [`Reading::unreadable`]. An error means the store itself could not be
    /// used.
    fn read(&self) -> Result<Reading, StoreError>;
}

/// Reads the schema of a ledger: what its use allows. Changes nothing.
pub trait SchemaBook {
    /// The schema, or `None` when the ledger has none and allows anything.
    ///
    /// A schema that is there and cannot be read is an error, not `None`: a
    /// write must not go through as if nothing were declared.
    fn schema(&self) -> Result<Option<Schema>, StoreError>;
}

/// The time of writing. The domain never reads a clock; a use case asks this
/// port once and passes the value in.
pub trait Clock {
    /// The present moment.
    fn now(&self) -> Timestamp;
}

/// New ids. The domain never makes an id; a use case asks this port and passes
/// the value in. Ids made independently in two copies of a ledger must not
/// collide.
pub trait Ids {
    /// A new id for an affair.
    fn affair(&self) -> AffairId;
    /// A new id for a claim.
    fn claim(&self) -> ClaimId;
    /// A new id for a period.
    fn period(&self) -> PeriodId;
    /// A new id for a subject.
    fn subject(&self) -> SubjectId;
    /// A new id for a placement.
    fn placement(&self) -> PlacementId;
}

/// Everything a writing use case needs from a ledger's store, as one bound.
pub trait Store: Journal + Shelf<Claim> + Shelf<Period> + Shelf<Subject> + ReadBook {}

impl<S> Store for S where S: Journal + Shelf<Claim> + Shelf<Period> + Shelf<Subject> + ReadBook {}
