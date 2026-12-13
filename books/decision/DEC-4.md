---
id: "01a26e38-1c76-74b6-b478-b9fc44845e41"
key: "DEC-4"
rejected: ["Storing what holds now beside the records: a merge would have to merge it, and a hand edit could make it disagree", "Presence read from the latest version of a period: restating a period's subjects later would change who had been at an affair", "A wider period that holds what the periods within it hold: the writer named the inner period, and the wider one is asked for separately", "Counting only current claims when asking whether an affair was ever stood on: replacing a claim that had many grounds by one with few would bring the dropped affairs back as never used", "Following a chain of replacements when the retirement is written: the end of the chain changes later, and the stored end would be wrong"]
serves: ["REQ-4"]
title: "A ledger is assembled as values, and every answer is a function over it that counts every version where the past is asked about"
---
`Ledger::assemble` takes every affair, placement and version read and groups them; it never fails, so a ledger that a merge broke is still a ledger (DEC-5 says what is wrong with it). `History<T>` is the versions of one aggregate in order, never empty, with `latest`.

**Periods** (`derive_period`). `held_affairs`: the affairs placed in the period, each once, in reading order. A wider period does not hold what its inner periods hold; `held_affairs_with_inner` includes them when asked. `span`: from the earliest to the latest day of the held affairs, an affair with no day counting by the day it was written; none when the period holds nothing. `ever_attached`: the subjects attached in any version of the period. `scene`: those together with the subjects the held affairs are about. `looked_back_by`: affairs the period does not hold that refer to one it holds. `open_periods`: the periods whose latest state is open, each with its chain of wider periods, nearest first, by name. `wider_chain` and `inner_periods` give the nesting; both stop on a missing period or a cycle.

**Affairs** (`derive_affair`). `present_at`: a subject is present directly when it was attached, in any version, to a period that holds the affair; a subject the affair is about that was never so attached is present by hearsay; direct wins. `referred_back_by`: the affairs whose references name it. `never_stood_on`: the affairs that no version of any claim, current or retired, has had as a ground. `claims_standing_on`: the latest versions whose grounds include it.

**Claims** (`derive_claim`). `replaced_by_this`: the claims whose latest state is retired into this one. `chain_from`: the claims reached by following the replacement from a claim, ending in `Holds` (a current claim), `EndsRetired` (a retired claim with no replacement: its reason is the answer), `Missing` (the replacement is not in the ledger) or `Cycle`. `scene_of_grounds`: the presence over the affairs a claim stands on. `current_claims` and `retired_claims` list the latest versions by state.

**By what is carried.** Claims by subject, classification and tag; affairs and periods by word; subjects by mark and by name; counts by classification, word and mark. These read the latest versions.

Where a question is about the past (who was there, whether an affair was ever stood on), every version counts. Where it is about now (what is open, what holds), the latest version does.
