//! A ledger of affairs, the claims that stand on them, and the periods that hold them
//!
//! hogback keeps, for one writer (a project, an agent, a person), what
//! happened, what the writer says about it, and the stretches of time the
//! writer marks off. A record of what happened is never changed: what is learnt
//! later is a new record that points back at the first. What the writer says
//! stands on those records, and when the writer comes to say otherwise, the
//! earlier statement is retired with a reason and with what replaced it, and
//! stays readable. A reader who arrives later can tell what holds now, what it
//! replaced, and what happened that made it change.
//!
//! The umbrella crate: the one name users depend on, and the
//! `hogback` command (`src/main.rs`, behind the default `cli`
//! feature). The code lives in `hogback-core`; this crate re-exports
//! it. A library user writes `default-features = false` to leave out what only
//! the command needs. Its doc is the front page of the project's
//! documentation.
//!
//! # Glossary
//!
//! - **Affair**: something that happened, as its writer wrote it. It never
//!   changes once written, and it may point back at affairs written before it.
//!   The word keeps it apart from an event of a system, which is a change of
//!   state that a program emits and handles.
//! - **Claim**: one thing the writer says. It stands on affairs and pointers,
//!   keeps every version of itself, and is current or retired.
//! - **Ground**: an affair or a pointer that a claim stands on.
//! - **Period**: a stretch the writer marks off and names (a discussion, a
//!   piece of work, a phase). The clock does not measure it: a period holds the
//!   affairs put in it, and may lie within a wider period.
//! - **Subject**: who or what an affair or a claim is about.
//! - **Pointer**: a reference to something kept outside (a file, a commit, a
//!   document). hogback does not hold what it points at.
//!
//! # Map
//!
//! - [`domain`]: the types and rules of affairs, claims, periods, subjects and
//!   pointers.
//! - [`app`]: the use cases that write and read them, and the ports those use
//!   cases need.
//! - [`infra`]: the adapters behind the ports.
//! - The command: `src/main.rs` of this package.
//!
//! # Layers
//!
//! ```text
//! hogback (lib, and the command with `cli`) ──> hogback-core
//!
//! hogback-core:   infra ──> app ──> domain
//! ```
//!
//! `hogback` is what a user depends on and installs; it adds the command to
//! what `hogback-core` exports. In `hogback-core`, `domain` decides, `app`
//! runs a use case through its ports, and `infra` is the only layer that
//! touches the outside world. `arch-lint.toml` at the workspace root states
//! these rules, and `cargo test` fails when code breaks them.
//!
//! # Compatibility
//!
//! Before version 1.0, a minor version may change the library's API, the
//! command line and the stored format.
#![warn(missing_docs)]

pub use hogback_core::*;
