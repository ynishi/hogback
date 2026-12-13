---
id: "01a26e38-1c76-74b6-b478-ba14282924d9"
key: "DEC-10"
rejected: ["A fixed first read in the core: what a reader needs first differs by use", "Cutting silently at the limit: the reader would take what was shown for the whole", "A summary written by a model at read time: it is not the writer's statement, and it differs from one read to the next", "Retired claims as lines of their own in the brief: the brief is what holds now, and a claim retired into nothing is found by listing retired claims", "Only a count of what a claim replaced: the reader would need a second command to learn what changed and why", "Following the chain of replacements to its start: the claim before the last one is reached from the one named", "Counting what was replaced against the limits: the limits bound what holds now", "Ordering by when a claim was first written: a claim that was reworded says something newer than its first version did"]
serves: ["REQ-10"]
title: "The brief is derived from the current claims and the schema's sections, filled in order within one limit, with counts of what is not shown"
---
A `BriefSection` of the schema has a title, the classification it selects (a name, and a value or any value), an optional limit of at least 1, and an order (`newest` or `oldest`). A section selects a declared classification and a value its rule allows; the schema is refused otherwise. The schema has one limit for the whole brief, at least 1.

`domain::brief` takes a ledger and a schema and returns a `Brief`:

- one part per section, in the schema's order. A part holds the current claims the section selects, ordered by the time the latest version was written (then by id), newest or oldest first, cut to the section's limit and to what is left of the brief's limit, and the number of claims it selects and does not show. Each claim shown is a `BriefLine`: the claim and the claims whose latest state is retired into it (`replaced_by_this`), by id;
- the periods open now, each with the wider periods it lies within;
- the number of current claims no section selects.

Sections are filled in order, so an earlier section is never cut for a later one. A claim that two sections select is shown in both. Only current claims have a line. What a claim replaced is not counted against a limit. Nothing is stored: the link is held by the retired claim, and the brief reads it backwards.

In `schema.toml`:

```text
[[brief]]
title = "Where it is heading"
classification = "kind"
value = "aim"                     # left out: any value
limit = 10                        # left out: all
order = "oldest"                  # or "newest"; left out: newest
```

The built-in project schema has three sections: the aims, all of them, oldest first; the state and the decisions, up to 15 each, newest first; and a limit of 40 for the whole.

The command `brief` prints it and is refused, with how to set a schema, when the ledger has none. Under a claim it prints one line for each claim it replaced:

```text
What was decided:
  <id>  v1  current  Releases are cut from a release branch
    replaced <id>  Releases are cut from main (because: Two tests were skipped on main.)
```

The reason is cut to its first line. With `--json` each claim of a section has a `replaced` array of the retired claims in full.
