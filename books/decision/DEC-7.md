---
id: "01a26e38-1c76-74b6-b478-ba0847b7e1b0"
key: "DEC-7"
rejected: ["A database file: it is binary, so a diff shows nothing and two branches cannot be merged", "One file to which records are appended: two branches that each add at its end conflict every time", "Overwriting the file of an aggregate: earlier versions would live only in the history of the repository, and the ledger could not say by itself what a claim said before", "Calling git from the tool: committing is the writer's act, and a ledger outside a repository would stop working", "Markdown with front matter: it needs a parser of its own, and TOML holds a long body as well", "Searching upward for the ledger directory: the caller names the directory, so a write cannot land in a ledger the caller did not mean"]
serves: ["REQ-7"]
title: "One record per file and one version per file named by its number, as TOML, written through a temporary file and a hard link"
---
Format 1:

```text
<ledger>/
  hogback.toml                  format = 1
  schema.toml                   optional (DEC-9)
  affairs/<affair id>.toml      one record, one file; only added
  placements/<placement id>.toml
  claims/<claim id>/<n>.toml    one version, one file; n = 1, 2, 3, ...
  periods/<period id>/<n>.toml
  subjects/<subject id>/<n>.toml
```

One record per file means two branches that each write records add different files, which merge. One version per file named by its number means two branches that each write the next version of one aggregate make the same path, which the merge stops on; and every earlier version is a file of the ledger.

**The stored form** is a type of `infra` with serde derives and unknown keys refused, mapped to and from the domain types; no domain type is written directly. Ids are in their canonical text, the time of writing is RFC 3339 in UTC with milliseconds, the day something happened is in the domain's notation, closed sets are their lowercase words, sets are sorted arrays, absent optional keys are left out, and `body` comes last among the top keys. A claim's state is `current`, or `retired` with `reason` and an optional `into`.

**Writing.** The whole text is written to a temporary file in the same directory whose name starts with `.`, the temporary file is hard-linked to the final name, and the temporary file is removed. The link fails when the final name exists, which is what keeps a write from overwriting; a half-written file is never under a final name. A record whose id is taken is refused with `AlreadyThere`. A version is added only when its number follows the highest one stored, and refused with `VersionClash` otherwise. When the version in the way is there and cannot be read (a merge left conflict markers in it), a reader's latest is the one before and reading again changes nothing, so the refusal is `Unavailable` instead and says so: which version, which file, why it cannot be read, and that `check` lists it. A directory that version control dropped because it was empty is made again on write, below a ledger directory that still holds its marker; when the marker is gone, the ledger directory was removed or moved after it was opened, the write is refused as `Unavailable`, and nothing is made. A file system without hard links cannot be written to.

**Reading.** The five directories are walked. A file that cannot be read, is not UTF-8, is not TOML (conflict markers land here), has an unknown or missing key, fails a constructor of the domain, or whose id or version differs from its path, is listed as unreadable with its path relative to the ledger and a reason, and the rest is read. So is a file where a directory is expected, a version file not named by a positive number without leading zeros, and anything in the ledger directory other than the marker, the schema and the five directories. A name that starts with `.` is skipped, a missing directory reads as empty, and a file that is not there is not unreadable.

**Making and opening.** `FileLedger::create` makes the directory if needed, refuses one that is already a ledger or holds anything else, and writes the marker and the five directories. `FileLedger::open` refuses a directory without the marker, a marker that cannot be read, and a format it does not know. The caller passes the directory; there is no search upward.

`UuidIds` makes UUID version 7 ids, so ids made in two copies do not collide. `SystemClock` reads the system clock. Nothing in the crate calls git.
