---
id: "01a26e38-1c76-74b6-b478-b9f744bc19a1"
key: "REQ-3"
grounds: ["F-3"]
title: "Claims, subjects and periods change only by a new version, and a claim is retired with a reason and what replaced it"
---
- A claim is always about a subject and stands on zero or more grounds; a ground is an affair or a pointer.
- A change to a claim, a subject or a period is a new version; the earlier versions remain.
- What a claim holds, its tags and its state are kept apart, and what a version changed is derived.
- A claim is current or retired. A retirement cannot be made without a reason and may name the claim that replaced it.
- Only the retired claim holds that link. Restoring the claim drops it.
- A chain of replacements does not come back to its start.
- A subject has one name and may have other names. Within a ledger a name refers to one subject.
- When two subjects come to answer to one name, there is a way for one of them to stop.
- A period has a name, a state (unopened, open, closed), attached subjects, words and optionally a wider period. No rule of a period compares times. Any number of periods may be open. Lying within does not form a cycle.
