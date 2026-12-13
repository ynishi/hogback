//! The ledger as text files in one directory: [`FileLedger`].
//!
//! A ledger belongs in the repository of the project it speaks about, where
//! its records are diffed, reviewed and merged with the work. So it is kept
//! as plain TOML files, one per record and one per version, laid out so that
//! git merges what can be merged and stops on what cannot. git itself is never
//! called: a ledger works in a directory that is not under git, and committing
//! is the writer's act.
//!
//! # The format, version 1
//!
//! ```text
//!  <ledger>/
//!    hogback.toml                   format = 1
//!    affairs/<affair id>.toml       one record, one file; only added
//!    placements/<placement id>.toml
//!    claims/<claim id>/<n>.toml     one version, one file; n = 1, 2, 3, ...
//!    periods/<period id>/<n>.toml
//!    subjects/<subject id>/<n>.toml
//! ```
//!
//! Ids are written in their canonical text (`0190f2a4-7b1c-7d3e-8f00-0123456789ab`)
//! and `n` in decimal without leading zeros.
//!
//! Why this shape:
//!
//! - **One record per file**, named by its id: records written separately on
//!   two branches of a git repository are different paths, so they merge
//!   without a conflict.
//! - **One version per file, named by its number**: two branches that each
//!   write the next version of the same claim, period or subject both write
//!   `<id>/<n>.toml`, so they collide on one path and git stops the merge
//!   instead of silently keeping one. And the earlier versions stay in the
//!   ledger itself, not only in the history of git.
//! - **Text a person can read and diff**: TOML, with the short fields first
//!   and the body last, so a review reads a record top to bottom.
//!
//! ## The files
//!
//! Each file is the TOML form of one struct of this layer, never of a domain
//! type: a mapper turns it into domain values through the domain's checking
//! constructors. Keys a file does not know are refused. Optional keys and
//! empty lists are left out. Times of writing are RFC 3339 UTC with
//! milliseconds ([`time_text`](crate::infra::time_text)); the day something
//! happened (`on`) is in the domain's own notation
//! ([`OccurredOn`](crate::domain::OccurredOn)); kinds and states are their
//! lowercase words; sets are arrays in the domain's order. The same value
//! always gives the same bytes. As this version writes them:
//!
//! `hogback.toml`:
//!
//! ```toml
//! format = 1
//! ```
//!
//! `affairs/0190f2a4-7b1c-7d3e-8f00-000000000001.toml`:
//!
//! ```toml
//! id = "0190f2a4-7b1c-7d3e-8f00-000000000001"
//! at = "2026-12-13T04:05:06.789Z"
//! on = "2026-12-12"
//! about = ["0190f2a4-7b1c-7d3e-8f00-0000000000a1"]
//! body = """
//! The release was cut from the main branch.
//! Two tests were skipped."""
//!
//! [[words]]
//! kind = "place"
//! text = "the north office"
//!
//! [[sources]]
//! kind = "file"
//! target = "notes/release.md"
//! position = "12-40"
//! ```
//!
//! `placements/0190f2a4-7b1c-7d3e-8f00-000000000005.toml`:
//!
//! ```toml
//! id = "0190f2a4-7b1c-7d3e-8f00-000000000005"
//! period = "0190f2a4-7b1c-7d3e-8f00-000000000003"
//! affair = "0190f2a4-7b1c-7d3e-8f00-000000000001"
//! at = "2026-12-13T04:05:06.789Z"
//! ```
//!
//! `claims/0190f2a4-7b1c-7d3e-8f00-000000000002/1.toml`, a current claim
//! (`grounds` are affairs, `[[pointers]]` the grounds kept outside):
//!
//! ```toml
//! id = "0190f2a4-7b1c-7d3e-8f00-000000000002"
//! version = 1
//! at = "2026-12-13T04:05:07.000Z"
//! state = "current"
//! title = "Releases are cut from main"
//! about = ["0190f2a4-7b1c-7d3e-8f00-0000000000a1"]
//! classifications = ["kind=decision"]
//! tags = [
//!     "process",
//!     "release",
//! ]
//! grounds = ["0190f2a4-7b1c-7d3e-8f00-000000000001"]
//! body = "A release is cut from the main branch."
//!
//! [[pointers]]
//! kind = "url"
//! target = "https://example.org/release-policy"
//! ```
//!
//! `claims/0190f2a4-7b1c-7d3e-8f00-000000000002/2.toml`, the same claim
//! retired (`into` is left out when nothing replaced it):
//!
//! ```toml
//! id = "0190f2a4-7b1c-7d3e-8f00-000000000002"
//! version = 2
//! at = "2026-12-14T09:00:00.000Z"
//! state = "retired"
//! into = "0190f2a4-7b1c-7d3e-8f00-000000000004"
//! reason = "Releases now come from a release branch."
//! title = "Releases are cut from main"
//! about = ["0190f2a4-7b1c-7d3e-8f00-0000000000a1"]
//! classifications = ["kind=decision"]
//! tags = [
//!     "process",
//!     "release",
//! ]
//! grounds = ["0190f2a4-7b1c-7d3e-8f00-000000000001"]
//! body = "A release is cut from the main branch."
//!
//! [[pointers]]
//! kind = "url"
//! target = "https://example.org/release-policy"
//! ```
//!
//! `periods/0190f2a4-7b1c-7d3e-8f00-000000000003/2.toml`:
//!
//! ```toml
//! id = "0190f2a4-7b1c-7d3e-8f00-000000000003"
//! version = 2
//! name = "Release 1.4"
//! state = "open"
//! subjects = ["0190f2a4-7b1c-7d3e-8f00-0000000000a1"]
//!
//! [[words]]
//! kind = "goal"
//! text = "ship the importer"
//! ```
//!
//! `subjects/0190f2a4-7b1c-7d3e-8f00-0000000000a1/2.toml`:
//!
//! ```toml
//! id = "0190f2a4-7b1c-7d3e-8f00-0000000000a1"
//! version = 2
//! name = "Ada Lovelace"
//! other_names = ["Ada"]
//! marks = ["person"]
//! ```
//!
//! # Writing a file
//!
//! ```text
//!  append_affair / append_placement            add_version
//!   │                                           │ latest = highest <n>.toml in <kind>/<id>/
//!   │                                           │ offered != latest + 1 ──> VersionClash
//!   ▼                                           ▼
//!  to_dto ──> TOML text ──> .<name>.<process>.<k>.tmp   (full text, synced, same directory)
//!                              │ hard_link(temporary, final)
//!                              │   final is there ──> AlreadyThere / VersionClash, nothing changed
//!                              ▼
//!                           final name ──> the temporary file is removed (also on failure)
//! ```
//!
//! A file is never half written under its final name and never overwritten.
//! The full text goes to a temporary file in the same directory, whose name
//! starts with `.`; then a hard link gives it the final name. Making a hard
//! link fails when the final name is taken, and that failure is the guard
//! against overwriting: a record whose id is taken is refused with
//! [`StoreError::AlreadyThere`], and a version that another writer made first
//! with [`StoreError::VersionClash`]. A rename was not used because it
//! replaces a file that is there. The temporary file is removed afterwards; if
//! that fails, what is left starts with `.` and every reader skips it.
//!
//! # Reading a ledger
//!
//! ```text
//!  read ──> for each of affairs, placements, claims, periods, subjects
//!            ├─ missing directory ──> empty
//!            ├─ name starting with `.` ──> skipped
//!            ├─ a file vanished since it was listed ──> missing, skipped
//!            ├─ anything that does not fit ──> Unreadable { location, reason }
//!            └─ file ──> UTF-8 ──> TOML ──> DTO ──> mapper ──> name matches content
//!                                                                  │
//!       Ledger::assemble(everything that could be read) <──────────┘
//! ```
//!
//! An item that cannot be read does not stop the read: it is listed in
//! [`Reading::unreadable`](crate::app::ports::Reading::unreadable), sorted,
//! with its location relative to the ledger root (`/` between parts) and the
//! reason, and the rest is read. Unreadable are: a file that cannot be read,
//! is not UTF-8, is not TOML (the markers of an unresolved merge conflict are
//! named as such), has an unknown or a missing key, holds a value a domain
//! constructor refuses, or holds an id or a version other than its path says;
//! and entries that do not fit the layout: a file where a directory is
//! expected and the reverse, a version file not named `<n>.toml`, a record
//! file not named `<id>.toml`, and anything in the root besides
//! `hogback.toml` and the five directories. A file that is missing is not
//! unreadable: a missing directory reads as an empty one.
//!
//! Repeated ids and gaps between versions are not refused here:
//! [`Ledger::assemble`](crate::domain::Ledger::assemble) keeps them and
//! [`find`](crate::domain::find) reports them.
//!
//! # Making and opening a ledger
//!
//! [`FileLedger::create`] makes a ledger in a new or empty directory: it
//! refuses a directory that holds `hogback.toml` or anything else, so it never
//! takes over files that are not its own. It writes `hogback.toml` first (the
//! same way as any file, so two makers cannot both succeed) and then the five
//! directories. [`FileLedger::open`] refuses a directory with no
//! `hogback.toml`, a marker it cannot read, and a format it does not know. The
//! directory is always passed in: nothing here searches for it.
//!
//! # Invariants
//!
//! - Files are only added, never changed or removed.
//! - Version `n` of an aggregate is written only when `n - 1` is the highest
//!   version file there (or `n` is 1 and there is none).
//! - Reading changes nothing.
//!
//! # Errors
//!
//! [`LedgerError`], from making or opening a ledger:
//!
//! - [`LedgerError::NotALedger`]: no `hogback.toml` in the directory (or no
//!   directory). Pass the directory of a ledger, or make one there.
//! - [`LedgerError::AlreadyALedger`]: making a ledger where there is one. Open
//!   it instead.
//! - [`LedgerError::NotEmpty`]: making a ledger in a directory that holds
//!   other things. Choose a new or empty directory.
//! - [`LedgerError::NotADirectory`]: the path is a file. Pass a directory.
//! - [`LedgerError::UnreadableMarker`]: `hogback.toml` is not UTF-8, not
//!   TOML, or holds other keys than `format`. Restore it to `format = 1`.
//! - [`LedgerError::UnknownFormat`]: the ledger declares a format this
//!   version does not read. Use a version of hogback that reads it.
//! - [`LedgerError::Io`]: the file system refused (permissions, a full disk).
//!   The message names the path and the operation.
//!
//! [`StoreError`], from the ports: `AlreadyThere` and `VersionClash` as the
//! [ports](crate::app::ports#errors) say, and `Unavailable` when a directory
//! of the ledger cannot be listed or a file cannot be written (permissions, a
//! full disk, a file system without hard links); the detail names the path.
//!
//! # Limits
//!
//! - Every read lists and parses the whole ledger.
//! - The file system must support hard links (local file systems do; some
//!   network and FAT file systems do not), or every write is `Unavailable`.
//! - The text of a written file is synced; the directory entry is not, so a
//!   crash of the machine right after a write may lose the last file.

mod bootstrap;
mod dto;
mod layout;
mod mapper;
mod read;
pub mod schema_file;
mod store;
mod write;

#[cfg(test)]
mod file_tests;

use std::io;
use std::path::Path;

pub use bootstrap::{FileLedger, LedgerError};
pub use schema_file::{PROJECT_SCHEMA, SchemaFileError, parse_schema};

use crate::app::ports::StoreError;

/// A store that could not be used: what was being done, to which path, and
/// what the file system said.
fn unavailable(action: &str, path: &Path, error: &io::Error) -> StoreError {
    StoreError::Unavailable {
        detail: format!("could not {action} {}: {error}", path.display()),
    }
}
