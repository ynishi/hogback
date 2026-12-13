---
id: "01a26e38-1c76-74b6-b478-ba0cac38a01f"
key: "DEC-8"
rejected: ["A table of commands beside the parser: it would drift from it", "Bodies passed on the command line: the shell cuts and mangles long text", "Separate code for the text and the JSON output: the two would come to say different things", "One non-zero exit code: a script could not tell a refusal from an unsound ledger", "Remembering the period the writer is in: the periods are named on each call, and `read` lists the open ones"]
serves: ["REQ-8"]
title: "The `hogback` command: clap types as the one description, TOML files for structured input, one view per result rendered as text or JSON, and four exit codes"
---
The command is the binary of the `hogback` package, behind the default `cli` feature, so a library user who turns the default features off does not build it.

**Global options.** `--ledger <DIR>` names the ledger directory (default `.hogback`, relative to the working directory). `--json` prints one JSON document instead of text.

**Commands.**

- `init`
- `subject add | rename | alias | unalias | mark | list | show`
- `period new [--within] [--subject] [--word] [--open] | open | close | rename | within | take-out | subjects | words | list [--open] | show`
- `affair write --file [--in] | place --in | list | show | loose`
- `claim write --file | reword --file | tag | retire --reason [--into] | reinstate | replace --reason --file | list [--state current|retired|all] | show`
- `read`: every period in the order its affairs happened (DEC-4), the current claims, and counts
- `check`: every inconsistency and every unreadable item
- `brief` and `schema show | set | project | check` (DEC-9, DEC-10)

`period list`, `read` and `brief` print the periods the same way: one line each with the id, the version, the state, the days its affairs cover (one day, `from to to`, or `no affairs`) and the name, a period followed by the periods within it, indented. `period list --open` prints the open ones in that order, without indentation. With `--json` each period carries `depth` and `span`; `read` and `brief` keep `open_periods` beside `periods`. The help of `period new` and `period words` says that the days of a period are read from its affairs.

The clap types in `cli.rs` are the only description of these; help and the checks of the shape of an argument come from them.

**Input.** The parts of an affair (`body`, `about`, `on`, `refs`, `periods`, `words`, `sources`) and of a claim (`body`, `about`, `title`, `classifications`, `tags`, `grounds`, `pointers`) are read from a TOML file given with `--file`; unknown keys are refused. The help of each command that takes a file (`affair write`, `claim write`, `claim reword`, `claim replace`, `schema set`) lists the keys of the file and shows one example that uses them all. The key list and the example are kept beside the form in `input.rs`, and a test parses the examples as the forms, so the help cannot show a file the command refuses. Short values (a name, a reason, a tag, an id) are arguments. Text is turned into domain values by the domain's constructors, and a refusal carries the domain's message.

**Naming things.** A subject or a period is named by its id, a prefix of its id of at least 8 hexadecimal digits, or its name; a claim or an affair by its id or such a prefix. A name or a prefix that answers to nothing, or to more than one item, is refused.

**Versions.** A change of an existing subject, period or claim passes the latest version read as the version it was decided on; `--expect <N>` pins the version the caller saw.

**Output.** Each result is one view struct, rendered as plain lines or serialized as JSON, so the two cannot differ in content. A writing command prints the kind, id and version of each thing written.

**Exit codes.** 0: done. 1: refused or failed. 2: a malformed command line. 3: from `check` and `schema check`, the ledger was read and is not sound, or holds something its schema does not allow.

`period new --open` is two calls of use cases, because making and opening are two versions of the period; when the second fails, the error names the period that was made.

**A command that wrote part of what it was asked.** The store can fail between two writes of one command: `affair write` and `affair place` (the affair or some placements written), `claim replace` (the new claim written, the old one not retired) and `period new --open` (the period made, not opened). The command then prints what was written on stdout, in the usual form, text or JSON, and after it the error on stderr, which says what is missing and how to finish; it exits 1. A script gets the ids as it does after a success. These, and a result that could not be printed after everything was written (the message says the write was done and not to repeat the command), are the only cases in which exit 1 follows a write.

**Filters.** A listing takes only the conditions that narrow it. Claim listings take `--subject`, `--period`, `--classification` and `--tag`; affair listings take `--subject`, `--period` and `--word <kind>=<text>`. An affair carries no tag and no classification, so giving one to an affair listing is a usage error (exit 2), not a condition that is taken and ignored.

**What is read from the environment.** The command reads no environment variable of its own. The argument parser reads `NO_COLOR`, `CLICOLOR`, `CLICOLOR_FORCE` and `TERM` to decide whether help and usage errors are coloured, and the library that prints the chain of an error reads `RUST_BACKTRACE` and `RUST_LIB_BACKTRACE`; none of them changes what is read or written. The crate doc says exactly this.
