---
id: "01a26e38-1c76-74b6-b478-b9f4e900fbf6"
key: "DEC-2"
rejected: ["Editing an affair and keeping a history of the edits: a reader could no longer tell what a claim stood on when it was made", "A list of affairs inside the period: adding to it would rewrite the period, and two writers adding at once would clash", "Taking a placement back: it is not needed to say what happened, and a later affair can say a placement was mistaken", "Refusing a placement into a period that is closed or not yet opened: the writer, not the state, says where an affair belongs", "Requiring an affair to be about a subject: something can happen before anyone has named what it concerns"]
serves: ["REQ-2"]
title: "An affair has no mutator, and a placement is an append-only record of one affair in one period"
---
`Affair` holds a body, the subjects it is about (possibly none), words, references to earlier affairs, the time of writing, the day it happened (optional) and its sources. It has accessors and nothing that changes it.

`Affair::write` makes one from an `AffairDraft` and refuses a reference to an affair that is not known, a reference to itself, and a subject that is not known. The known ids are passed in as values. `Affair::restore` is for the storage mapper: it checks what one affair can check alone; a dangling reference in a stored ledger is found on read (DEC-5).

`Placement` holds an id, a period, an affair and the time it was written, and is never changed. `check_placement_refs` refuses a placement whose period or affair is not known. The same affair placed in the same period twice is harmless: derivations count it once. A mistaken placement is not taken back.
