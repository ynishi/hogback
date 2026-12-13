---
id: "01a26e38-1c76-74b6-b478-ba0432b89cff"
key: "DEC-6"
rejected: ["Asynchronous ports: the program reads local files, computes once and prints; a hosted or networked adapter would be the reason to change that", "A current period kept by the core: which period the writer is in belongs to the caller, and the open periods are derived", "Serialization derives on the domain types: a file form would then fix the shape of the domain", "A use case that checks again what the domain checks: the rule would have two owners", "A transaction over several files: the store is plain files, so the order of the writes and an error that says what was written do the work", "One call that makes a period and opens it: they are two versions of the period"]
serves: ["REQ-6"]
title: "Three layers in hogback-core, synchronous ports declared by the use cases, and use cases that read, let the domain decide, and then write"
---
`hogback-core` has three layers, `infra -> app -> domain`. `arch-lint.toml` states the layering and what `domain` and `app` may not use (the file system, processes, the environment, the network, the system clock, randomness), and `crates/hogback-core/tests/architecture.rs` runs it under `cargo test`. `hogback` is the umbrella crate: it re-exports the core and holds the command behind the default `cli` feature.

**Ports** (`app::ports`), declared by their consumer and synchronous: `Journal` appends affairs and placements and refuses an id that is taken (`AlreadyThere`); `Shelf<T>` adds a version of a claim, a period or a subject, version 1 only when the aggregate is not there and version n+1 only when n is the latest (`VersionClash` otherwise); `ReadBook` reads the whole ledger into a `Reading` of the ledger and the items that could not be read; `SchemaBook` reads the schema (DEC-9); `Clock` gives the time of writing; `Ids` gives new ids. `Store` is the bound of a writing use case.

**Writing.** Each use case is a function generic over the ports. It reads the ledger, builds the new values through the domain (which checks references against the ids the ledger holds and names against the latest versions), and only then writes. Its inputs are structs of typed domain values; turning text into them is the caller's work.

- `write_affair` writes the affair, then one placement per period named; `place_affair` places an existing affair in further periods. The periods are in the call, and there is no default.
- `write_claim`; `change_claim` with `Reword`, `Retag`, `Retire { reason, into }` or `Reinstate`; `replace_claim`, which writes the new claim and then retires the old one into it.
- `add_subject`; `change_subject` with `Rename`, `AddName`, `DropName` or `SetMarks`.
- `make_period`, which makes it unopened; `change_period` with `Open`, `Close`, `Rename`, `SetSubjects`, `SetWords`, `PlaceWithin` or `TakeOut`.

A change of an existing aggregate takes `expected`, the version the caller read, and is refused with `Stale` when the latest differs; the store refuses again at the write, which is the guard that holds between two writers.

**A failure between two writes.** The affair is written before its placements, and the new claim before the retirement of the old one, so nothing written refers to something missing. `PartlyPlaced` lists the periods the affair was not placed in and is returned only when something was written; `PartlyReplaced` says the new claim is written and the old one is still current.

**Reading.** `read_book` reads once and returns a `Book` that owns the ledger. It lists affairs, claims (all, current, retired) and affairs never stood on under a `Filter` (a subject, a period, a classification, a tag, a word, combined with AND; a classification and a tag narrow claims only, a word affairs only), lists periods, subjects and open periods, and gives one view per item: a claim with its versions and what each changed, its chain, what it replaced and the scene of its grounds; a period with what it holds, its span, its scene and its nesting; an affair with its periods, who was present, what refers back and the claims standing on it; a subject with its versions and the claims about it. The whole ledger is read on each call.

`infra::memory` holds `MemoryLedger`, an adapter in memory with the same refusals as the file store, and a fixed clock and counting ids for tests.
