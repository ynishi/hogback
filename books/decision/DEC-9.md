---
id: "01a26e38-1c76-74b6-b478-ba10519177f5"
key: "DEC-9"
rejected: ["Meanings for classification values in the core: it would serve one use only", "Checking every affair and every retired claim against the present schema: neither can change, so narrowing a schema would leave findings nothing could ever clear", "Keeping the versions of the schema as records of the ledger: the schema is how one use reads the ledger, not something that happened, and version control keeps what it was", "Refusing through the schema what it does not speak about, such as retiring a claim, renaming a subject or opening a period", "Rewriting what the ledger holds when the schema changes: records are not edited"]
serves: ["REQ-9"]
title: "A schema is a value of the domain read from `schema.toml`; the writing use cases ask it first, and the check lists only what a new version can bring within it"
---
**The schema** (`domain::schema`). A `Schema` has a name, one `ClassificationRule` per classification, the marks allowed on a subject, the kinds of word allowed on an affair and on a period, the sections of the brief and the limit of the brief (DEC-10). A rule has a name, an arity (`one` or `many`), the values allowed (any, or a closed set that is not empty) and whether it is required. A classification is declared once.

`Schema::check_classifications` returns what a set of classifications holds that the schema does not allow: a classification that is not declared, a value that is not allowed, several values where one is taken, and a required classification that is missing. `check_marks`, `check_affair_words` and `check_period_words` do the same for marks and kinds of word. Each returns every `Violation`, not the first. A violation carries what is allowed, and its message says it: the values a classification takes, the classifications the schema declares, the marks and the kinds of word it allows. The writer can fix the call from the refusal, without a second command.

**Writing within a schema** (`app::schema`). `write_claim_in_schema`, `change_claim_in_schema`, `replace_claim_in_schema`, `write_affair_in_schema`, `add_subject_in_schema`, `change_subject_in_schema`, `make_period_in_schema` and `change_period_in_schema` read the schema through the `SchemaBook` port, ask it about what the call carries, refuse with `InSchemaError::Refused` listing the violations, and otherwise run the use case of the same name. With no schema they are that use case. Only a rewording of a claim, a change of a subject's marks and a change of a period's words are asked about among the changes; retiring, reinstating, retagging, renaming, opening, closing and nesting are not the schema's to refuse.

**Checking** (`domain::find_violations`, `app::check_schema`). The current claims and the latest versions of the subjects and periods are checked, because each can be brought within the schema by a new version. A retired claim and an affair are not: they were written under the schema of their day and stay as they were. The words of an affair are checked when it is written.

**The file.** `schema.toml` in the ledger directory:

```text
name = "project"
brief_limit = 40                  # left out: no limit
marks = ["person", "repo"]        # left out: any mark
affair_words = ["place"]          # left out: any kind of word
period_words = ["goal"]           # left out: any kind of word

[[classification]]
name = "kind"
arity = "one"                     # or "many"
values = ["aim", "state"]         # left out: any value
required = true                   # left out: false
```

Unknown keys are refused. The file is not a record: `FileLedger::write_schema` replaces it as a whole, and only once the text parsed and built a schema, so a refused text writes nothing. What the ledger already holds is not rewritten. A ledger without the file has no schema; a file that cannot be read makes `SchemaBook::schema` fail.

`PROJECT_SCHEMA` is a schema for a project's ledger: `kind` is required and takes one of `aim`, `state` and `decision`; `area` takes any number of values of any name.

**Command.** `schema show` prints the schema; `schema set --file <path>` and `schema project` make a file or the built-in schema the schema of the ledger; `schema check` lists what the ledger holds that the schema does not allow and exits 3 when there is any. The writing commands go through the use cases above.
