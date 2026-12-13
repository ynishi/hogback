# hogback

A ledger of affairs, the claims that stand on them, and the periods that hold them

hogback keeps, for one writer (a project, an agent, a person), what happened, what the writer says about it, and the stretches of time the writer marks off. A record of what happened is never changed: what is learnt later is a new record that points back at the first. What the writer says stands on those records, and when the writer comes to say otherwise, the earlier statement is retired with a reason and with what replaced it, and stays readable. A reader who arrives later can tell what holds now, what it replaced, and what happened that made it change.

The words (affair, claim, period, subject, pointer) and the layers are in the crate documentation: `cargo doc --open`, starting at the `hogback` crate.

## Crates

| crate | role |
|---|---|
| `hogback` | Umbrella: the name users depend on and the `hogback` command (`cargo install hogback`). Re-exports the core; the command and what only it needs are behind the default `cli` feature, so a library user writes `default-features = false`. |
| `hogback-core` | Core (SDK): `domain` (pure rules and types), `app` (use cases and their ports), `infra` (adapters with real I/O). |

A server that someone hosts for others becomes a crate of its own,
`hogback-server`, with its own binary, when it is needed.

The layer rules are in `arch-lint.toml` and run with `cargo test`.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.
