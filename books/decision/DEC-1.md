---
id: "01a26e38-1c76-74b6-b478-b9f00b2ddc26"
key: "DEC-1"
rejected: ["Ids as a counter: two copies of a ledger would give the same number to different records", "A timestamp for the day something happened: it forces a precision the writer does not have", "The whole of EDTF: a writer uses few of its forms, and every accepted form has to be ordered against the others", "An open set of pointer kinds: a kind nobody declared cannot be read by the next reader", "Names compared exactly: `Ada` and `ada` would be two subjects", "Meanings for classification values in the core: it would then serve one use only"]
serves: ["REQ-1"]
title: "Ids are distinct newtypes over a 128-bit value made outside; texts, labels, days and pointers are checked types of the domain"
---
All of this is in `domain`, which uses the standard library and `thiserror` and nothing else.

**Ids.** `AffairId`, `ClaimId`, `PeriodId`, `SubjectId` and `PlacementId` are separate types over a private 128-bit value. The text form is the canonical one: 32 lowercase hexadecimal digits grouped 8-4-4-4-12. They order by that value. The value is made outside the domain; the adapter makes UUID version 7 values, so an id made in a later millisecond sorts later, and within one millisecond the order is fixed but arbitrary. `IdPrefix` is 8 to 32 hexadecimal digits and matches the ids that start with them.

**Texts.** `Name` (a subject or a period): trimmed, one line, not empty, at most 200 characters, no control characters; two names are the same when their lowercase forms (`NameKey`) are. `Body`: not empty, at most 100 000 characters, line breaks kept. `Title`: one line, at most 200. `Reason`: not empty, at most 10 000. `Label` (classifications, tags, kinds of word, marks): 1 to 64 of lowercase ASCII letters, digits, `-`, `_` and `.`, starting with a letter or a digit.

**Time.** `Timestamp` is the time of writing: milliseconds since the Unix epoch in UTC, from 0 to the end of the year 9999. `OccurredOn` is the day something happened: a year, a year and month, or a day, each optionally approximate, or a span from one such point to another whose start is not after its end. Its notation is `2026`, `2026-12`, `2026-12-13`, a trailing `~` for approximate, and `A/B` for a span.

**Reading order.** Affairs are read by the earliest day the form can mean, then by the time of writing, then by id. An affair that says no day is ordered by the UTC day it was written. The order is total and does not depend on the order files are read in.

**Pointers.** A `Pointer` is a kind (`file`, `commit`, `url`, `document`) and a target of one line, at most 2 000 characters. A `Source` of an affair is a pointer and an optional `Position` within it (one line, at most 500 characters).

**Carried, not interpreted.** A `Classification` is a name and a value, both labels, written `name=value`. A `Word` is a kind (a label) and a text of one line, at most 200 characters. Tags and marks are labels. The domain can filter, order and count by them and attaches no meaning to any.

**Versions.** `Version` starts at 1; 0 is refused.
