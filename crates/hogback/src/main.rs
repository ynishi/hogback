//! The `hogback` command: parses arguments, calls the library,
//! prints the result. It is built only with the `cli` feature (on by default).
//!
//! The argument parser's definition is the only description of the commands:
//! help, the command list and validation come from it, not from a second
//! hand-kept table. Structured input is read from a file argument, not pasted
//! into the command line.
//!
//! A long-running process of the same user (a daemon, a watcher) is a
//! subcommand of this command. A server that someone hosts for others is a
//! package of its own, `hogback-server`, with its own binary.

fn main() {}
