---
id: "01a26e38-1c76-74b6-b478-ba007eb0cfc1"
key: "DEC-5"
rejected: ["A hash chain over the records: the one writer who holds the files can rebuild it, so it would prove nothing, and version control already shows a changed file", "Repairing on read: the tool cannot know which of two subjects was meant", "Refusing every write while the ledger is inconsistent: the fix is itself a write", "Stopping at the first problem: the writer would fix one and run again for the next", "Failing the whole read on one bad file: one file a merge marked would hide every other record"]
serves: ["REQ-5"]
title: "Inconsistencies are derived from the ledger as read and reported; a check lists them with the unreadable items and changes nothing"
---
`domain::find` takes a `Ledger` and returns every `Inconsistency`, sorted, none repeated:

- `DuplicateSubjectName`, `DuplicatePeriodName`: several subjects, or several periods, answer to one name;
- `DuplicateAffair`: two affairs with one id;
- `MissingAffair`, `MissingSubject`, `MissingPeriod`, `MissingClaim`: a reference to something that is not in the ledger, with the `Referrer` that holds it (the references and subjects of an affair, a ground or a subject of a claim version, the replacement of a claim, the affair or period of a placement, the wider period or an attached subject of a period);
- `VersionGap`: versions missing from a run, reported as one entry per run;
- `DuplicateVersion`: two versions with one number;
- `WithinCycle`, `ReplacementCycle`: periods that lie within each other, claims replaced by each other.

`concerning` picks the entries about one item. Nothing is repaired.

The other derivations skip what is missing: a placement into a period that is not there is ignored, a subject that is not there is left out of presence, and a chain says `Missing` or `Cycle` (DEC-4).

`app::check_ledger` reads once and returns a `Report` of the inconsistencies and of the items the store could not read; `is_sound` is true when both are empty. The writing use cases do not call it and do not refuse a write because the ledger is inconsistent elsewhere: they refuse what their own checks refuse.

Not detected: an affair whose file was changed after it was written. There is no hash chain; the history kept by version control is where such a change shows.
