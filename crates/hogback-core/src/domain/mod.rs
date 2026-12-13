//! The rules and types of the problem, in its own words.
//!
//! Pure: nothing here touches the file system, a process, the environment, the
//! network, the clock or a random source. A value that comes from outside
//! (an id, the time of writing, a file's contents) is passed in by the caller;
//! the domain never makes an id or reads a time. A value with rules is a type,
//! not a `String`: an enum for a closed set, a newtype that checks its input
//! for anything else.
//!
//! # The model
//!
//! One ledger belongs to one writer. Records are only added; aggregates change
//! by adding a new version; what holds now is derived on read.
//!
//! ```text
//!  Period (name, state, words, attached subjects, within?)            versioned
//!    │ holds: Placement (id, period, affair, at)                       record, append-only
//!    ▼
//!  Affair (id, body, about, words, refs, at, on?, sources)             record, immutable
//!    ▲ grounds (an affair, or a pointer)
//!  Claim (held: classifications, about, title?, body, grounds | tags | state)   versioned
//!         state: Current | Retired { reason, into? }
//!  Subject (name, other names, marks)                                  versioned
//! ```
//!
//! # Write path and read path
//!
//! ```text
//!  write:  values from outside ──checking constructors──> record / next version
//!          (Affair::write, Claim::write, Claim::reworded, Period::opened, ...)
//!          rules over a set are checked against the latest versions passed in:
//!          check_name_free, check_period_name_free, check_within_acyclic,
//!          check_replacement_acyclic
//!          the ids named are in the ledger, checked against its known ids:
//!          check_grounds, check_period_refs, check_placement_refs,
//!          check_replacement_known
//!
//!  read:   stored parts ──restore──> values ──Ledger::assemble──> Ledger
//!          Ledger ──derive_period / derive_affair / derive_claim / derive_subject──>
//!                   what holds now
//!          Ledger ──find──> what a merge or a hand edit broke
//!                   └─concerning(item)──> what cannot be answered about one item
//! ```
//!
//! # Map
//!
//! | module | holds |
//! |---|---|
//! | [`id`] | the ids of affairs, claims, periods, subjects, placements, and prefixes of ids |
//! | [`text`] | checked texts: names and their keys, bodies, titles, reasons, labels |
//! | [`time`] | the time of writing, the day something happened, the reading order |
//! | [`mod@pointer`] | pointers to things kept outside, and the sources of affairs |
//! | [`tagging`] | classifications and words, carried and not interpreted |
//! | [`version`] | version numbers of aggregates |
//! | [`subject`] | subjects, and the rule that a name refers to one subject |
//! | [`affair`] | affairs, written once |
//! | [`claim`] | claims, their grounds, versions and retirement |
//! | [`period`] | periods, their states and nesting |
//! | [`placement`] | the record that an affair is in a period |
//! | [`ledger`] | a ledger as values, and the history of an aggregate |
//! | [`derive_period`] | what a period holds, spans and shows; periods by name, nesting and word |
//! | [`derive_affair`] | who was present at an affair, what became of it; affairs by word |
//! | [`derive_claim`] | what a claim replaced, what holds now, and filters |
//! | [`derive_subject`] | subjects by name and by mark |
//! | [`inconsistency`] | what is inconsistent in a ledger, and which item it concerns |
//! | [`schema`] | what one use of a ledger allows: its classifications, marks and words |
//! | [`mod@brief`] | what a reader who enters a ledger is given first |
//!
//! Each module doc states its invariants and what each of its errors means.

pub mod affair;
pub mod brief;
pub mod claim;
pub mod derive_affair;
pub mod derive_claim;
pub mod derive_period;
pub mod derive_subject;
pub mod id;
pub mod inconsistency;
pub mod ledger;
pub mod period;
pub mod placement;
pub mod pointer;
pub mod schema;
pub mod subject;
pub mod tagging;
pub mod text;
pub mod time;
pub mod version;

pub use affair::{Affair, AffairDraft, AffairError};
pub use brief::{Brief, BriefLine, BriefPart, brief};
pub use claim::{
    ChangeKind, Claim, ClaimError, ClaimState, Ground, Held, Retirement, check_grounds,
    check_replacement_acyclic, check_replacement_known,
};
pub use derive_affair::{
    Presence, affairs_with_word, claims_standing_on, count_affairs_by_word, never_stood_on,
    present_at, referred_back_by,
};
pub use derive_claim::{
    Chain, ChainEnd, chain_from, claims_about, claims_classified, claims_tagged,
    count_by_classification, current_claims, replaced_by_this, retired_claims, scene_of_grounds,
};
pub use derive_period::{
    OpenPeriod, PeriodInTime, Span, ever_attached, held_affairs, held_affairs_with_inner,
    inner_periods, looked_back_by, open_periods, periods_by_name, periods_in_time, periods_of,
    periods_with_word, scene, span, span_with_inner, wider_chain,
};
pub use derive_subject::{count_subjects_by_mark, subjects_by_name, subjects_marked};
pub use id::{AffairId, ClaimId, IdError, IdPrefix, PeriodId, PlacementId, SubjectId};
pub use inconsistency::{AggregateRef, Inconsistency, ItemRef, Referrer, concerning, find};
pub use ledger::{History, Ledger, Versioned};
pub use period::{
    Period, PeriodError, PeriodState, check_period_name_free, check_period_refs,
    check_within_acyclic, period_name_owner, period_name_owners,
};
pub use placement::{Placement, PlacementError, check_placement_refs};
pub use pointer::{Pointer, PointerError, PointerKind, Position, Source};
pub use schema::{
    Allowed, Arity, BriefSection, ClassificationRule, Order, Schema, SchemaError, SchemaFinding,
    SchemaItem, SchemaParts, Violation, find_violations,
};
pub use subject::{Subject, SubjectError, check_name_free, name_owner, name_owners};
pub use tagging::{Classification, Word, WordText};
pub use text::{Body, Label, Name, NameKey, Reason, TextError, TextKind, Title};
pub use time::{
    Day, Moment, OccurredOn, Precision, ReadingKey, TimeError, Timestamp, Year, YearMonth,
    reading_key,
};
pub use version::{Version, VersionError};
