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
//!
//! # Usage
//!
//! One ledger from start to end with the `hogback` command: make it, add a
//! subject, make and open a period, write an affair placed in the period,
//! write a claim that stands on the affair, replace the claim with a reason,
//! read the ledger back and check it. The ids are shown as the command prints
//! them; each run makes its own.
//!
//! ```text
//! $ hogback init
//! made a ledger in .hogback
//! $ hogback subject add Ada --mark person
//! wrote subject 0190f2a4-7b1c-7d3e-8f00-0000000000a1 version 1
//! $ hogback period new "Release 1.4" --subject Ada --word goal="ship the importer"
//! wrote period 0190f2a4-7b1c-7d3e-8f00-000000000003 version 1
//! $ hogback period open "Release 1.4"
//! wrote period 0190f2a4-7b1c-7d3e-8f00-000000000003 version 2
//! ```
//!
//! The affair, in `affair.toml`:
//!
//! ```text
//! body = """
//! The release was cut from the main branch.
//! Two tests were skipped."""
//! about = ["Ada"]
//! on = "2026-12-12"
//!
//! [[sources]]
//! kind = "file"
//! target = "notes/release.md"
//! position = "12-40"
//! ```
//!
//! ```text
//! $ hogback affair write --file affair.toml --in "Release 1.4"
//! wrote affair 0190f2a4-7b1c-7d3e-8f00-000000000001
//! wrote placement 0190f2a4-7b1c-7d3e-8f00-000000000005 of affair 0190f2a4-7b1c-7d3e-8f00-000000000001 in period 0190f2a4-7b1c-7d3e-8f00-000000000003
//! ```
//!
//! The claim, in `claim.toml`, standing on that affair:
//!
//! ```text
//! about = ["Ada"]
//! title = "Releases are cut from main"
//! classifications = ["kind=decision"]
//! tags = ["release"]
//! grounds = ["0190f2a4-7b1c-7d3e-8f00-000000000001"]
//! body = "A release is cut from the main branch."
//! ```
//!
//! ```text
//! $ hogback claim write --file claim.toml
//! wrote claim 0190f2a4-7b1c-7d3e-8f00-000000000002 version 1
//! ```
//!
//! The writer comes to say otherwise. The new claim, in `replacement.toml`:
//!
//! ```text
//! about = ["Ada"]
//! title = "Releases are cut from a release branch"
//! classifications = ["kind=decision"]
//! tags = ["release"]
//! grounds = ["0190f2a4-7b1c-7d3e-8f00-000000000001"]
//! body = "A release is cut from its own release branch."
//! ```
//!
//! ```text
//! $ hogback claim replace 0190f2a4-7b1c-7d3e-8f00-000000000002 \
//!     --reason "Two tests were skipped on main." --file replacement.toml
//! wrote claim 0190f2a4-7b1c-7d3e-8f00-000000000004 version 1
//! wrote claim 0190f2a4-7b1c-7d3e-8f00-000000000002 version 2
//! $ hogback read
//! periods (by when their affairs happened):
//!   0190f2a4-7b1c-7d3e-8f00-000000000003  v2  open  2026-12-12  Release 1.4
//! current claims:
//!   0190f2a4-7b1c-7d3e-8f00-000000000004  v1  current  Releases are cut from a release branch
//! counts:
//!   affairs: 1
//!   claims current: 1
//!   claims retired: 1
//!   periods: 1
//!   subjects: 1
//!   loose affairs: 0
//!   unreadable: 0
//! $ hogback check
//! sound
//! ```
//!
//! `hogback claim show 0190f2a4-7b1c-7d3e-8f00-000000000002` then shows the
//! retired claim: its two versions and what each changed, its reason, and the
//! chain to the claim that holds now.
//!
//! # Command line
//!
//! ```text
//! hogback [--ledger <DIR>] [--json] <command>
//! ```
//!
//! `--ledger` names the directory of the ledger; it is `.hogback` in the
//! working directory when not given, and it is not searched for elsewhere.
//! `--json` prints the result as one JSON document. Both may be written
//! before or after the command. `hogback --help` and `hogback <command>
//! --help` list the commands and their arguments; that help comes from the
//! same definition that parses the command line.
//!
//! ## Commands
//!
//! Each writing command prints the id of every record it wrote, and the
//! version for a subject, a period or a claim.
//!
//! | command | does | example |
//! |---|---|---|
//! | `init` | makes a ledger in a new or empty directory | `hogback init` |
//! | `subject add <name> [--mark <label>]...` | adds a subject | `hogback subject add Ada --mark person` |
//! | `subject rename <subject> <name>` | renames it; the old name stays another name | `hogback subject rename Ada "Ada Lovelace"` |
//! | `subject alias <subject> <name>` | lets it answer also to a name | `hogback subject alias Ada "A. Lovelace"` |
//! | `subject mark <subject> [--mark <label>]...` | sets its marks | `hogback subject mark Ada --mark person --mark author` |
//! | `subject list` | one subject per line | `hogback subject list` |
//! | `subject show <subject>` | its versions and the claims about it | `hogback subject show Ada` |
//! | `period new <name> [--within <period>] [--subject <subject>]... [--word <kind>=<text>]... [--open]` | makes a period, unopened unless `--open` | `hogback period new "Week 50" --within "Release 1.4" --open` |
//! | `period open <period>` | opens it; a closed period can be opened again | `hogback period open "Week 50"` |
//! | `period close <period>` | closes an open period | `hogback period close "Week 50"` |
//! | `period rename <period> <name>` | renames it | `hogback period rename "Week 50" "Week 50, 2026"` |
//! | `period within <period> <wider>` | lets it lie within a wider period | `hogback period within "Week 50" "Release 1.4"` |
//! | `period take-out <period>` | lets it lie within none | `hogback period take-out "Week 50"` |
//! | `period subjects <period> [--subject <subject>]...` | sets its subjects | `hogback period subjects "Week 50" --subject Ada` |
//! | `period words <period> [--word <kind>=<text>]...` | sets its words | `hogback period words "Week 50" --word goal="close the bugs"` |
//! | `period list [--open]` | one period per line, in the order their affairs happened, with the days those cover; each followed by the periods within it, indented | `hogback period list --open` |
//! | `period show <period>` | its versions, what it holds, its span and scene | `hogback period show "Release 1.4"` |
//! | `affair write --file <path> [--in <period>]...` | writes an affair, placed in the periods of the file and of `--in` | `hogback affair write --file affair.toml --in "Week 50"` |
//! | `affair place <affair> --in <period>...` | places it in further periods | `hogback affair place 0190f2a4-7b1c-7d3e-8f00-000000000001 --in "Week 50"` |
//! | `affair list [filters]` | one affair per line, in reading order | `hogback affair list --subject Ada` |
//! | `affair show <affair>` | its periods, who was present, what refers back to it and stands on it | `hogback affair show 0190f2a4-7b1c-7d3e-8f00-000000000001` |
//! | `affair loose [filters]` | the affairs no claim has ever stood on | `hogback affair loose` |
//! | `claim write --file <path>` | writes a claim | `hogback claim write --file claim.toml` |
//! | `claim reword <claim> --file <path>` | the next version holds what the file says | `hogback claim reword 0190f2a4-7b1c-7d3e-8f00-000000000004 --file claim.toml` |
//! | `claim tag <claim> [--tag <label>]...` | sets its tags | `hogback claim tag 0190f2a4-7b1c-7d3e-8f00-000000000004 --tag release` |
//! | `claim retire <claim> --reason <text> [--into <claim>]` | retires it, replaced by a claim already written if named | `hogback claim retire 0190f2a4-7b1c-7d3e-8f00-000000000004 --reason "No longer done."` |
//! | `claim reinstate <claim>` | makes a retired claim current again | `hogback claim reinstate 0190f2a4-7b1c-7d3e-8f00-000000000004` |
//! | `claim replace <claim> --reason <text> --file <path>` | writes a new claim and retires the old one into it | `hogback claim replace 0190f2a4-7b1c-7d3e-8f00-000000000002 --reason "..." --file replacement.toml` |
//! | `claim list [--state current\|retired\|all] [filters]` | one claim per line, current ones unless `--state` says otherwise | `hogback claim list --state all --tag release` |
//! | `claim show <claim>` | its versions with what each changed, the chain to what holds now, what it replaced, who was present at its grounds | `hogback claim show 0190f2a4-7b1c-7d3e-8f00-000000000002` |
//! | `read` | every period in the order its affairs happened, the current claims, the counts | `hogback read` |
//! | `check` | every inconsistency and every unreadable item | `hogback check` |
//!
//! The filters of the claim listings are `--subject <subject>`, `--period
//! <period>`, `--classification <name>=<value>` and `--tag <label>`. The
//! filters of the affair listings are `--subject <subject>`, `--period
//! <period>` and `--word <kind>=<text>`: an affair carries no tag and no
//! classification, and giving one to an affair listing is a usage error
//! (exit 2). Those given are combined with AND, as `hogback_core::app::read`
//! says.
//!
//! Every change of a subject, a period or a claim takes `--expect <n>`: the
//! change is refused unless the latest version is `n`. Without it, the
//! command reads the latest version and passes that, so a change made by
//! another writer in between is still refused at write time.
//!
//! ## Naming things
//!
//! - A subject is named by its name or one of its other names, compared
//!   without case, by its id, or by a prefix of its id.
//! - A period is named by its name, compared without case, by its id, or by a
//!   prefix of its id.
//! - A claim and an affair are named by their id or a prefix of it.
//!
//! A prefix has at least 8 hexadecimal digits and names an item only when no
//! other id of its kind starts with it. Ids start with the time they were
//! made, so ids made within a minute or so of each other share their first 8
//! digits, and telling them apart takes a longer prefix. A name or prefix that answers to
//! nothing, or to more than one item, is refused, and the message lists the
//! ids that answer to it. The same rules hold for names and ids in input
//! files.
//!
//! ## Input files
//!
//! Structured input is a TOML file named by `--file`; keys not listed are
//! refused, and the values are checked by the domain as any value is. Lists
//! may be left out when empty.
//!
//! An affair (`affair write`):
//!
//! | key | holds |
//! |---|---|
//! | `body` | what happened, in the writer's words; required |
//! | `about` | the subjects it is about, by name or id |
//! | `on` | the day it happened, such as `2026-12`, `2026-12-12~` or `2026-11/2026-12-03` |
//! | `refs` | the earlier affairs it refers back to, by id |
//! | `periods` | the periods to place it in, by name or id; `--in` adds to them |
//! | `[[words]]` | `kind` (a label) and `text` |
//! | `[[sources]]` | `kind` (`file`, `commit`, `url` or `document`), `target`, and optionally `position` |
//!
//! A claim (`claim write`, `claim replace`, and `claim reword` without
//! `tags`):
//!
//! | key | holds |
//! |---|---|
//! | `body` | what the claim says; required |
//! | `about` | the subjects it is about, by name or id; at least one |
//! | `title` | a one-line title |
//! | `classifications` | `name=value` labels, such as `kind=decision` |
//! | `tags` | labels |
//! | `grounds` | the affairs it stands on, by id |
//! | `[[pointers]]` | the things kept outside it stands on: `kind` and `target` |
//!
//! ## Output
//!
//! Text, by default, is plain and line-oriented: ids in full, times of
//! writing in RFC 3339 UTC (`2026-12-13T04:05:06.789Z`), one item per line in
//! a listing, and indented detail in `show`. With `--json`, every command
//! prints one JSON document on stdout, built from the same result as the
//! text: a writing command prints `{"written": [{"kind", "id", "version"},
//! ...]}` (a placement has `affair` and `period` in place of `version`),
//! `read` prints `open_periods`, `periods` (each with its `depth` within
//! others and the `span` of its affairs), `claims_now`, `counts` and
//! `unreadable`, and
//! `check` prints `sound`, `inconsistencies` (each a `kind` and a `message`)
//! and `unreadable`. Errors go to stderr, as text, in both formats.
//!
//! ## Exit codes
//!
//! | code | promises |
//! |---|---|
//! | `0` | the command did what it was asked; for `check`, the ledger is sound |
//! | `1` | the command was refused or failed, and the message on stderr says why; nothing was written unless the message says what was |
//! | `2` | the command line is malformed (the argument parser's own error); nothing was read or written |
//! | `3` | from `check` only: the ledger was read and is not sound; every inconsistency and every unreadable item was printed |
//!
//! # Security
//!
//! The trust boundary is the ledger directory and the input files: both are
//! read as data, and nothing in them is executed or followed. The command
//! opens no network connection and never calls git; the ledger directory is
//! the one `--ledger` names. It reads no environment variable of its own.
//! Two of its dependencies read some, and none of them changes what is read
//! or written: the argument parser reads `NO_COLOR`, `CLICOLOR`,
//! `CLICOLOR_FORCE` and `TERM` to decide whether help and usage errors are
//! coloured, and the library that prints the chain of an error reads
//! `RUST_BACKTRACE` and `RUST_LIB_BACKTRACE`. A ledger is
//! plain text, and anyone with write access to its directory can change it;
//! a record changed after it was written is not detected by this tool, and
//! the history of git is where such a change shows. `hogback check` finds
//! what such a change breaks between records (a reference to nothing, two
//! subjects with one name, a file it cannot read), not a changed body.
//!
//! # Limitations
//!
//! - The ledger is not searched for: it is `--ledger`, or `.hogback` in the
//!   working directory.
//! - Classifications, tags, marks and word kinds have no schema in this
//!   version: any label is accepted.
//! - A placement of an affair in a period cannot be taken back.
//! - A record edited after it was written is not detected.
//! - The whole ledger is read on every command.
//! - A ledger on a file system without hard links cannot be written to.
#![warn(missing_docs)]

pub use hogback_core::*;
