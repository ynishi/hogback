---
id: "01a26e38-1c76-74b6-b478-ba0b6f44968c"
key: "REQ-8"
grounds: ["F-8"]
title: "One command writes, changes, reads back and checks a ledger, holds no rule of its own, and can be driven by a script"
---
- The command writes affairs, claims, periods and subjects, retires and replaces claims, reads the ledger back and checks it.
- It parses, calls the use cases and prints; every refusal is the domain's or a use case's.
- The definition of the argument parser is the only description of the commands.
- Structured input is read from a file.
- Every result can be printed as text or as one JSON document, both made from the same value.
- A writing command prints the id and version of what it wrote.
- The exit code tells done from refused, from a malformed command line, and from a ledger that is not sound.
- A ledger written separately in two copies and brought together can still be read and checked.
