---
id: "01a26e38-1c76-74b6-b478-ba0741c26520"
key: "REQ-7"
grounds: ["F-7"]
title: "A ledger is a directory of text files that version control can diff and merge, written without overwriting and read without failing on one bad file"
---
- A ledger is one directory and belongs to one writer.
- Its records and versions are text a person can read.
- Records written separately on two branches merge without a conflict.
- Two branches that each write the next version of the same aggregate conflict, on one path.
- Earlier versions stay in the ledger itself, not only in the history of the repository.
- A write never overwrites and never leaves a half-written file under a final name.
- The same value always gives the same bytes.
- One file that cannot be read does not fail the read: it is listed with the reason, and the rest is read. A file that is missing and a file that cannot be read are told apart.
- A directory is made into a ledger once, and opening a directory that is not a ledger, or one of an unknown format, is refused.
- The version control system is never called; the ledger works in a directory that is not under it.
