---
id: "01a26e38-1c76-74b6-b478-ba14282924d9"
key: "DEC-10"
rejected: ["A fixed first read in the core: what a reader needs first differs by use", "Cutting silently at the limit: the reader would take what was shown for the whole", "A summary written by a model at read time: it is not the writer's statement, and it differs from one read to the next", "Retired claims as lines of their own in the brief: the brief is what holds now, and a claim retired into nothing is found by listing retired claims", "Only a count of what a claim replaced: the reader would need a second command to learn what changed and why", "Following the chain of replacements to its start: the claim before the last one is reached from the one named", "Counting what was replaced against the limits: the limits bound what holds now", "Ordering by when a claim was first written: a claim that was reworded says something newer than its first version did", "Only the open periods in the brief: a ledger whose work is done has none, and the reader took an open period for work in progress when the history only stopped there", "A freshness or an expiry on a claim: when a claim stops holding is said by retiring it, and the brief says only how recent the records are", "A limit every schema must give: a brief written out and read part by part need not fit one screen, and a long one still pays", "A weight or a pin on a claim to keep it in a cut brief: the schema's sections and their limits are where the writer says what is shown", "Filling a cut section first with the claims that replaced others: the order would no longer be the one the schema names; the section counts them instead"]
serves: ["REQ-10"]
title: "The brief is derived from the current claims and the schema's sections, filled in order within the limits the schema gives, and says what it does not show"
---
A `BriefSection` of the schema has a title, the classification it selects (a name, and a value or any value), an optional limit of at least 1, and an order (`newest` or `oldest`). A section selects a declared classification and a value its rule allows; the schema is refused otherwise. The schema may give one limit for the whole brief, at least 1. A limit that is left out, of a section or of the whole, cuts nothing.

`domain::brief` takes a ledger and a schema and returns a `Brief`:

- one part per section, in the schema's order. A part holds the current claims the section selects, ordered by the time the latest version was written (then by id), newest or oldest first, cut to the section's limit and to what is left of the brief's limit, the number of claims it selects and does not show, and how many of those replaced an earlier claim. Each claim shown is a `BriefLine`: the claim and the claims whose latest state is retired into it (`replaced_by_this`), by id;
- the periods open now, each with the wider periods it lies within;
- the course of the ledger: every period by when its affairs happened, each followed by the periods within it (`periods_in_time`, DEC-4). No limit cuts it;
- the latest day any affair happened, and the latest time an affair, a placement or a version of a claim was written; neither when the ledger holds none;
- the number of current claims no section selects;
- the number of claims of the ledger that are retired, and how many of those were retired into no claim.

Sections are filled in order, so an earlier section is never cut for a later one. A claim that two sections select is shown in both. Only current claims have a line. What a claim replaced is not counted against a limit. Nothing is stored: the link is held by the retired claim, and the brief reads it backwards.

A cut does not hide that a mind changed. The `replaced` lines exist only for the claims shown, so a section that leaves claims out says how many of them replaced an earlier one, and the count of retired claims tells the reader whether the lines shown are all there is. A claim retired into nothing has no line anywhere; it is in the second count.

In `schema.toml`:

```text
[[brief]]
title = "Where it is heading"
classification = "kind"
value = "aim"                     # left out: any value
limit = 10                        # left out: all
order = "oldest"                  # or "newest"; left out: newest
```

The built-in project schema has three sections: the aims, oldest first; the state and the decisions, newest first. It gives no limit, for a section or for the whole: the brief of a project is written out and read part by part, and every aim, state and decision is in it. A ledger whose schema was set from the built-in one before keeps the schema it has until `schema project` is run again.

The command `brief` prints it and is refused, with how to set a schema, when the ledger has none. Its second line says how recent the ledger is (`as of: the last affair happened 2026-08-27; last written 2026-12-13T14:02:49.802Z. Nothing later is in the ledger.`; `last_happened` and `last_written` with `--json`), so that a reader given the brief has a day to compare with today. Whether a claim still holds outside the ledger is not judged: the brief says what was recorded and when. Then come the periods, as `period list` prints them (DEC-8), so that a closed period and the days of each are in the first read. Under a claim it prints one line for each claim it replaced:

```text
What was decided:
  <id>  v1  current  Releases are cut from a release branch
    replaced <id>  Releases are cut from main (because: Two tests were skipped on main.)
```

The reason is cut to its first line. With `--json` each claim of a section has a `replaced` array of the retired claims in full.

A section that leaves claims out says so with the command that lists all it selects, and the brief ends with the counts:

```text
  (7 more not shown, 6 of them replaced an earlier claim; all of them: hogback claim list --classification kind=decision)
current claims that no section above selects: 0
retired claims: 9, 1 of them with nothing in their place (hogback claim list --state retired)
```

The line of retired claims is left out when there are none. With `--json` a section has `left_out`, `left_out_replacing` and `list_with`, and the brief has `retired` and `retired_into_nothing`.
