//! End-to-end tests of the `hogback` command: the built binary run against a
//! ledger in a temporary directory.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

/// What one run of the command left.
struct Ran {
    code: i32,
    out: String,
    err: String,
}

fn hogback(dir: &Path, args: &[&str]) -> Ran {
    let output = Command::new(env!("CARGO_BIN_EXE_hogback"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    Ran {
        code: output.status.code().unwrap(),
        out: String::from_utf8(output.stdout).unwrap(),
        err: String::from_utf8(output.stderr).unwrap(),
    }
}

/// Runs a command that must succeed, and returns its stdout.
fn ok(dir: &Path, args: &[&str]) -> String {
    let ran = hogback(dir, args);
    assert_eq!(ran.code, 0, "{args:?} exited {}: {}", ran.code, ran.err);
    ran.out
}

/// Runs a command with `--json` that must succeed, and parses its stdout.
fn json(dir: &Path, args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    serde_json::from_str(&ok(dir, &all)).unwrap()
}

/// Every directory and file under `root`, with the bytes of each file.
fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    walk(root, root, &mut found);
    found.sort();
    found
}

fn walk(root: &Path, dir: &Path, found: &mut Vec<(PathBuf, Vec<u8>)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.unwrap().path();
        let relative = path.strip_prefix(root).unwrap().to_path_buf();
        if path.is_dir() {
            found.push((relative, Vec::new()));
            walk(root, &path, found);
        } else {
            found.push((relative, fs::read(&path).unwrap()));
        }
    }
}

/// Runs a command that must be refused with exit 1 and write nothing, and
/// returns its stderr.
fn refused(dir: &Path, args: &[&str]) -> String {
    let ledger = dir.join(".hogback");
    let before = snapshot(&ledger);
    let ran = hogback(dir, args);
    assert_eq!(
        ran.code, 1,
        "{args:?} exited {}: {}{}",
        ran.code, ran.out, ran.err
    );
    assert!(ran.out.is_empty(), "{args:?} printed {}", ran.out);
    assert!(ran.err.starts_with("error: "), "{args:?}: {}", ran.err);
    assert_eq!(snapshot(&ledger), before, "{args:?} wrote something");
    ran.err
}

/// The id on the line `wrote <kind> <id> ...` of `out`.
fn wrote(out: &str, kind: &str) -> String {
    let start = format!("wrote {kind} ");
    let line = out
        .lines()
        .find(|line| line.starts_with(&start))
        .unwrap_or_else(|| panic!("no `{start}` in {out}"));
    line.split_whitespace().nth(2).unwrap().to_owned()
}

fn written_id(value: &Value, index: usize) -> String {
    value["written"][index]["id"].as_str().unwrap().to_owned()
}

const AFFAIR: &str = r#"body = """
The release was cut from the main branch.
Two tests were skipped."""
about = ["Ada"]
on = "2026-12-12"

[[sources]]
kind = "file"
target = "notes/release.md"
position = "12-40"
"#;

fn claim_file(title: &str, body: &str, ground: &str) -> String {
    format!(
        "about = [\"Ada\"]\n\
         title = \"{title}\"\n\
         classifications = [\"kind=decision\"]\n\
         tags = [\"release\"]\n\
         grounds = [\"{ground}\"]\n\
         body = \"{body}\"\n"
    )
}

const OLD_TITLE: &str = "Releases are cut from main";
const OLD_BODY: &str = "A release is cut from the main branch.";
const NEW_TITLE: &str = "Releases are cut from a release branch";
const NEW_BODY: &str = "A release is cut from its own release branch.";
const REASON: &str = "Two tests were skipped on main.";

fn write_input(dir: &Path, name: &str, text: &str) {
    fs::write(dir.join(name), text).unwrap();
}

#[test]
fn the_worked_example_runs_from_start_to_end_in_text() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    assert_eq!(ok(d, &["init"]), "made a ledger in .hogback\n");
    let subject = wrote(
        &ok(d, &["subject", "add", "Ada", "--mark", "person"]),
        "subject",
    );
    let out = ok(
        d,
        &[
            "period",
            "new",
            "Release 1.4",
            "--subject",
            "Ada",
            "--word",
            "goal=ship the importer",
        ],
    );
    let period = wrote(&out, "period");
    assert_eq!(out, format!("wrote period {period} version 1\n"));
    assert_eq!(
        ok(d, &["period", "open", "Release 1.4"]),
        format!("wrote period {period} version 2\n")
    );

    write_input(d, "affair.toml", AFFAIR);
    let out = ok(
        d,
        &[
            "affair",
            "write",
            "--file",
            "affair.toml",
            "--in",
            "Release 1.4",
        ],
    );
    let affair = wrote(&out, "affair");
    assert!(out.contains(&format!("of affair {affair} in period {period}")));

    write_input(d, "claim.toml", &claim_file(OLD_TITLE, OLD_BODY, &affair));
    let old = wrote(&ok(d, &["claim", "write", "--file", "claim.toml"]), "claim");
    write_input(
        d,
        "replacement.toml",
        &claim_file(NEW_TITLE, NEW_BODY, &affair),
    );
    let out = ok(
        d,
        &[
            "claim",
            "replace",
            &old,
            "--reason",
            REASON,
            "--file",
            "replacement.toml",
        ],
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "{out}");
    let new = wrote(lines[0], "claim");
    assert_eq!(lines[0], format!("wrote claim {new} version 1"));
    assert_eq!(lines[1], format!("wrote claim {old} version 2"));

    let read = ok(d, &["read"]);
    assert!(
        read.contains(&format!("  {period}  v2  open  2026-12-12  Release 1.4\n")),
        "{read}"
    );
    assert!(
        read.contains(&format!("  {new}  v1  current  {NEW_TITLE}\n")),
        "{read}"
    );
    for count in [
        "affairs: 1",
        "claims current: 1",
        "claims retired: 1",
        "periods: 1",
        "subjects: 1",
        "loose affairs: 0",
        "unreadable: 0",
    ] {
        assert!(read.contains(count), "{count} not in {read}");
    }
    assert_eq!(ok(d, &["check"]), "sound\n");

    let show = ok(d, &["claim", "show", &old]);
    for part in [
        "state: retired".to_owned(),
        format!("into: {new}"),
        "changed state".to_owned(),
        format!("ends: holds {new}"),
        REASON.to_owned(),
    ] {
        assert!(show.contains(&part), "{part} not in {show}");
    }
    assert!(ok(d, &["subject", "show", "ada"]).contains(&subject));
}

#[test]
fn the_worked_example_runs_from_start_to_end_in_json() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    assert_eq!(json(d, &["init"])["ledger"], ".hogback");
    let added = json(d, &["subject", "add", "Ada", "--mark", "person"]);
    assert_eq!(added["written"][0]["kind"], "subject");
    assert_eq!(added["written"][0]["version"], 1);
    let made = json(
        d,
        &["period", "new", "Release 1.4", "--subject", "Ada", "--open"],
    );
    let period = written_id(&made, 0);
    assert_eq!(made["written"][1]["id"], period.as_str());
    assert_eq!(made["written"][1]["version"], 2);

    write_input(d, "affair.toml", AFFAIR);
    let wrote_affair = json(
        d,
        &[
            "affair",
            "write",
            "--file",
            "affair.toml",
            "--in",
            "Release 1.4",
        ],
    );
    assert_eq!(wrote_affair["written"][0]["kind"], "affair");
    let affair = written_id(&wrote_affair, 0);
    assert_eq!(wrote_affair["written"][1]["kind"], "placement");
    assert_eq!(wrote_affair["written"][1]["affair"], affair.as_str());
    assert_eq!(wrote_affair["written"][1]["period"], period.as_str());

    write_input(d, "claim.toml", &claim_file(OLD_TITLE, OLD_BODY, &affair));
    let old = written_id(&json(d, &["claim", "write", "--file", "claim.toml"]), 0);
    write_input(
        d,
        "replacement.toml",
        &claim_file(NEW_TITLE, NEW_BODY, &affair),
    );
    let replaced = json(
        d,
        &[
            "claim",
            "replace",
            &old,
            "--reason",
            REASON,
            "--file",
            "replacement.toml",
        ],
    );
    let new = written_id(&replaced, 0);
    assert_eq!(replaced["written"][0]["version"], 1);
    assert_eq!(replaced["written"][1]["id"], old.as_str());
    assert_eq!(replaced["written"][1]["version"], 2);

    let read = json(d, &["read"]);
    assert_eq!(read["open_periods"][0]["id"], period.as_str());
    assert_eq!(read["open_periods"][0]["name"], "Release 1.4");
    assert_eq!(read["claims_now"][0]["id"], new.as_str());
    assert_eq!(read["claims_now"][0]["about"][0]["name"], "Ada");
    assert_eq!(read["counts"]["affairs"], 1);
    assert_eq!(read["counts"]["claims_current"], 1);
    assert_eq!(read["counts"]["claims_retired"], 1);
    assert_eq!(read["counts"]["loose_affairs"], 0);

    let check = json(d, &["check"]);
    assert_eq!(check["sound"], true);
    assert_eq!(check["inconsistencies"].as_array().unwrap().len(), 0);

    let show = json(d, &["claim", "show", &old]);
    assert_eq!(show["claim"]["state"], "retired");
    assert_eq!(show["claim"]["reason"], REASON);
    assert_eq!(show["claim"]["into"], new.as_str());
    assert_eq!(show["versions"][1]["changed"][0], "state");
    assert_eq!(show["chain"]["end"], "holds");
    assert_eq!(show["chain"]["end_claim"], new.as_str());
    assert_eq!(show["claim"]["grounds"][0]["affair"], affair.as_str());

    let affair_show = json(d, &["affair", "show", &affair]);
    assert_eq!(affair_show["periods"][0]["name"], "Release 1.4");
    assert_eq!(affair_show["presence"][0]["presence"], "direct");
}

/// A ledger with the subject `Ada`, the unopened period `Week 50`, one
/// affair and one claim on it; returns the claim's id.
fn small_ledger(d: &Path) -> String {
    ok(d, &["init"]);
    ok(d, &["subject", "add", "Ada"]);
    ok(d, &["period", "new", "Week 50", "--subject", "Ada"]);
    write_input(d, "affair.toml", AFFAIR);
    let affair = wrote(
        &ok(
            d,
            &[
                "affair",
                "write",
                "--file",
                "affair.toml",
                "--in",
                "Week 50",
            ],
        ),
        "affair",
    );
    write_input(d, "claim.toml", &claim_file(OLD_TITLE, OLD_BODY, &affair));
    wrote(&ok(d, &["claim", "write", "--file", "claim.toml"]), "claim")
}

#[test]
fn every_refusal_exits_1_and_writes_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    let claim = small_ledger(d);
    write_input(d, "no-subject.toml", "body = \"Nobody said it.\"\n");
    write_input(d, "unknown-key.toml", "body = \"x\"\ncolour = \"red\"\n");
    write_input(d, "bad-day.toml", "body = \"x\"\non = \"last week\"\n");
    write_input(
        d,
        "tagged.toml",
        &claim_file(NEW_TITLE, NEW_BODY, "").replace("grounds = [\"\"]\n", ""),
    );

    refused(d, &["init"]);
    refused(d, &["subject", "add", "ada"]);
    let err = refused(d, &["subject", "add", "Bob", "--mark", "Not A Label"]);
    assert!(err.contains("label `Not A Label` is not allowed"), "{err}");
    refused(d, &["period", "new", "week 50"]);
    let err = refused(d, &["period", "close", "Week 50"]);
    assert!(err.contains("not open"), "{err}");
    let err = refused(d, &["period", "open", "Nowhere"]);
    assert!(err.contains("no period answers to `Nowhere`"), "{err}");
    let err = refused(d, &["claim", "write", "--file", "no-subject.toml"]);
    assert!(err.contains("at least one subject"), "{err}");
    let err = refused(d, &["affair", "write", "--file", "missing.toml"]);
    assert!(err.contains("could not read"), "{err}");
    let err = refused(d, &["affair", "write", "--file", "unknown-key.toml"]);
    assert!(err.contains("unknown field"), "{err}");
    let err = refused(d, &["affair", "write", "--file", "bad-day.toml"]);
    assert!(err.contains("not a day"), "{err}");
    let err = refused(
        d,
        &[
            "claim",
            "retire",
            &claim,
            "--reason",
            "x",
            "--into",
            "ffffffff-ffff-ffff-ffff-ffffffffffff",
        ],
    );
    assert!(err.contains("not in the ledger"), "{err}");
    let err = refused(d, &["claim", "reword", &claim, "--file", "tagged.toml"]);
    assert!(err.contains("tags"), "{err}");
    let err = refused(d, &["subject", "rename", "Ada", "Bob", "--expect", "0"]);
    assert!(err.contains("version 0"), "{err}");
    let err = refused(d, &["claim", "reinstate", &claim]);
    assert!(!err.is_empty());
    let err = refused(d, &["--ledger", "nowhere", "read"]);
    assert!(err.contains("is not a ledger"), "{err}");
    assert!(!d.join("nowhere").exists());
}

#[test]
fn a_malformed_command_line_exits_2_and_writes_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    ok(d, &["init"]);
    let before = snapshot(&d.join(".hogback"));
    for args in [
        &["frobnicate"][..],
        &["subject"][..],
        &["period", "new"][..],
        &["claim", "list", "--state", "bogus"][..],
        &["period", "new", "P", "--word", "no-equals-sign"][..],
        &["affair", "place", "0190f2a4"][..],
        &["affair", "list", "--tag", "release"][..],
        &["affair", "list", "--classification", "kind=state"][..],
        &["affair", "loose", "--tag", "release"][..],
    ] {
        let ran = hogback(d, args);
        assert_eq!(ran.code, 2, "{args:?} exited {}: {}", ran.code, ran.err);
    }
    assert_eq!(snapshot(&d.join(".hogback")), before);
}

#[test]
fn names_and_id_prefixes_resolve_and_ambiguous_or_unknown_ones_are_refused() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    ok(d, &["init"]);
    let ada = written_id(&json(d, &["subject", "add", "Ada"]), 0);
    ok(d, &["subject", "alias", "Ada", "A. Lovelace"]);
    for name in ["ada", "a. lovelace", ada.as_str(), &ada[..8]] {
        assert!(ok(d, &["subject", "show", name]).contains(&ada), "{name}");
    }
    let period = written_id(&json(d, &["period", "new", "Week 50", "--open"]), 0);
    assert!(ok(d, &["period", "show", &period[..8]]).contains("Week 50"));
    assert!(ok(d, &["period", "show", "WEEK 50"]).contains(&period));

    write_input(d, "affair.toml", AFFAIR);
    let affair = written_id(
        &json(
            d,
            &[
                "affair",
                "write",
                "--file",
                "affair.toml",
                "--in",
                &period[..8],
            ],
        ),
        0,
    );
    write_input(
        d,
        "claim.toml",
        &claim_file(OLD_TITLE, OLD_BODY, &affair[..8]),
    );
    let claim = written_id(&json(d, &["claim", "write", "--file", "claim.toml"]), 0);
    let shown = json(d, &["claim", "show", &claim[..8]]);
    assert_eq!(shown["claim"]["grounds"][0]["affair"], affair.as_str());

    let err = refused(d, &["subject", "show", "Nobody"]);
    assert!(err.contains("no subject answers to `Nobody`"), "{err}");
    let err = refused(d, &["claim", "show", "hello"]);
    assert!(err.contains("is not the id of a claim"), "{err}");
    let err = refused(d, &["claim", "show", "00000000"]);
    assert!(err.contains("no claim answers"), "{err}");
    let err = refused(d, &["affair", "show", "0000000"]);
    assert!(err.contains("is not the id of an affair"), "{err}");

    let bob = written_id(&json(d, &["subject", "add", "Bob"]), 0);
    let common: String = ada
        .chars()
        .zip(bob.chars())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a)
        .collect();
    if common.chars().filter(|&c| c != '-').count() >= 8 {
        let err = refused(d, &["subject", "show", &common]);
        assert!(err.contains("more than one subject"), "{err}");
        assert!(err.contains(&ada) && err.contains(&bob), "{err}");
    }
    let longer = &ada[..common.len() + 1];
    if longer.chars().filter(|&c| c != '-').count() >= 8 {
        assert!(ok(d, &["subject", "show", longer]).contains("name: Ada"));
    }
}

#[test]
fn a_stale_expected_version_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    ok(d, &["init"]);
    let ada = wrote(&ok(d, &["subject", "add", "Ada"]), "subject");
    assert_eq!(
        ok(
            d,
            &[
                "subject", "mark", "Ada", "--mark", "person", "--expect", "1"
            ]
        ),
        format!("wrote subject {ada} version 2\n")
    );
    let err = refused(
        d,
        &[
            "subject", "mark", "Ada", "--mark", "author", "--expect", "1",
        ],
    );
    assert!(err.contains("at version 2, not at version 1"), "{err}");
    assert_eq!(
        ok(d, &["subject", "mark", "Ada", "--mark", "author"]),
        format!("wrote subject {ada} version 3\n")
    );
}

/// Runs `check`, which must find the ledger not sound, and returns its stdout.
fn not_sound(d: &Path) -> String {
    let ran = hogback(d, &["check"]);
    assert_eq!(
        ran.code, 3,
        "check exited {}: {}{}",
        ran.code, ran.out, ran.err
    );
    ran.out
}

#[test]
fn check_exits_3_on_a_file_holding_conflict_markers() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    ok(d, &["init"]);
    let ada = wrote(&ok(d, &["subject", "add", "Ada"]), "subject");
    let file = d.join(".hogback/subjects").join(&ada).join("1.toml");
    let text = fs::read_to_string(&file).unwrap();
    fs::write(
        &file,
        format!("<<<<<<< HEAD\n{text}=======\n{text}>>>>>>> other\n"),
    )
    .unwrap();
    let out = not_sound(d);
    assert!(
        out.contains(&format!("unreadable: subjects/{ada}/1.toml")),
        "{out}"
    );
    let ran = hogback(d, &["--json", "check"]);
    assert_eq!(ran.code, 3);
    let report: Value = serde_json::from_str(&ran.out).unwrap();
    assert_eq!(report["sound"], false);
    assert_eq!(
        report["unreadable"][0]["location"],
        format!("subjects/{ada}/1.toml").as_str()
    );
    assert!(ok(d, &["read"]).contains("unreadable: 1"));
}

#[test]
fn check_exits_3_when_a_deleted_file_leaves_a_reference_dangling() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    ok(d, &["init"]);
    ok(d, &["subject", "add", "Ada"]);
    write_input(d, "affair.toml", AFFAIR);
    let affair = wrote(
        &ok(d, &["affair", "write", "--file", "affair.toml"]),
        "affair",
    );
    write_input(d, "claim.toml", &claim_file(OLD_TITLE, OLD_BODY, &affair));
    let claim = wrote(&ok(d, &["claim", "write", "--file", "claim.toml"]), "claim");
    fs::remove_file(d.join(".hogback/affairs").join(format!("{affair}.toml"))).unwrap();
    let out = not_sound(d);
    assert!(out.contains("inconsistent: "), "{out}");
    assert!(out.contains(&format!("affair {affair}")), "{out}");
    assert!(out.contains(&format!("claim {claim}")), "{out}");
    assert!(out.contains("is not in the ledger"), "{out}");
}

/// Copies every record and version of the ledger under `from` into the
/// ledger under `to`, as a merge of two copies would.
fn copy_records(from: &Path, to: &Path) {
    for kind in ["affairs", "placements", "claims", "periods", "subjects"] {
        copy_tree(
            &from.join(".hogback").join(kind),
            &to.join(".hogback").join(kind),
        );
    }
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_tree(&path, &target);
        } else {
            fs::copy(&path, &target).unwrap();
        }
    }
}

#[test]
fn check_exits_3_on_two_subjects_with_one_name_from_two_copies() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    for d in [first.path(), second.path()] {
        ok(d, &["init"]);
        ok(d, &["subject", "add", "Ada"]);
    }
    copy_records(second.path(), first.path());
    let out = not_sound(first.path());
    assert!(out.contains("all answer to the name"), "{out}");
    let err = refused(first.path(), &["subject", "show", "Ada"]);
    assert!(err.contains("more than one subject"), "{err}");
    assert!(ok(first.path(), &["read"]).contains("subjects: 2"));
}

/// One copy of a ledger: a subject, an open period, an affair placed in it
/// and a claim on the affair.
fn one_copy(d: &Path, subject: &str, period: &str) {
    ok(d, &["init"]);
    ok(d, &["subject", "add", subject]);
    ok(
        d,
        &["period", "new", period, "--subject", subject, "--open"],
    );
    write_input(
        d,
        "affair.toml",
        &AFFAIR.replace("[\"Ada\"]", &format!("[\"{subject}\"]")),
    );
    let affair = wrote(
        &ok(
            d,
            &["affair", "write", "--file", "affair.toml", "--in", period],
        ),
        "affair",
    );
    write_input(
        d,
        "claim.toml",
        &claim_file(OLD_TITLE, OLD_BODY, &affair).replace("[\"Ada\"]", &format!("[\"{subject}\"]")),
    );
    ok(d, &["claim", "write", "--file", "claim.toml"]);
}

#[test]
fn two_copies_written_apart_and_brought_together_read_and_check() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    one_copy(first.path(), "Ada", "Week 50");
    one_copy(second.path(), "Bob", "Week 51");
    copy_records(second.path(), first.path());
    let read = json(first.path(), &["read"]);
    assert_eq!(read["counts"]["subjects"], 2);
    assert_eq!(read["counts"]["periods"], 2);
    assert_eq!(read["counts"]["affairs"], 2);
    assert_eq!(read["counts"]["claims_current"], 2);
    assert_eq!(read["counts"]["unreadable"], 0);
    assert_eq!(read["open_periods"].as_array().unwrap().len(), 2);
    assert_eq!(ok(first.path(), &["check"]), "sound\n");
}

#[test]
fn help_of_the_command_and_of_a_subcommand_succeeds() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    let top = ok(d, &["--help"]);
    for command in [
        "init", "subject", "period", "affair", "claim", "read", "check",
    ] {
        assert!(top.contains(command), "{command} not in {top}");
    }
    let replace = ok(d, &["claim", "replace", "--help"]);
    assert!(
        replace.contains("--reason") && replace.contains("--file"),
        "{replace}"
    );
    assert!(!d.join(".hogback").exists());
}

#[test]
fn the_help_of_a_command_that_takes_a_file_shows_what_the_file_holds() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    let affair = ok(d, &["affair", "write", "--help"]);
    for shown in ["body", "about", "periods", "[[sources]]", "Example:"] {
        assert!(affair.contains(shown), "{shown} not in {affair}");
    }
    for command in ["write", "reword", "replace"] {
        let claim = ok(d, &["claim", command, "--help"]);
        for shown in ["classifications", "\"kind=state\"", "grounds", "Example:"] {
            assert!(claim.contains(shown), "{shown} not in {claim}");
        }
    }
    let schema = ok(d, &["schema", "set", "--help"]);
    for shown in ["brief_limit", "[[classification]]", "[[brief]]"] {
        assert!(schema.contains(shown), "{shown} not in {schema}");
    }
}

#[test]
fn the_brief_names_under_a_claim_what_it_replaced_and_why() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    let old = small_ledger(d);
    ok(d, &["schema", "project"]);

    let before = ok(d, &["brief"]);
    assert!(before.contains(OLD_TITLE), "{before}");
    assert!(!before.contains("replaced"), "{before}");

    write_input(
        d,
        "new.toml",
        &format!(
            "about = [\"Ada\"]\ntitle = \"{NEW_TITLE}\"\n\
             classifications = [\"kind=decision\"]\nbody = \"{NEW_BODY}\"\n"
        ),
    );
    ok(
        d,
        &[
            "claim", "replace", &old, "--reason", REASON, "--file", "new.toml",
        ],
    );

    let after = ok(d, &["brief"]);
    let named = format!("replaced {old}  {OLD_TITLE} (because: {REASON})");
    assert!(after.contains(NEW_TITLE), "{after}");
    assert!(after.contains(&named), "{after}");
    assert_eq!(after.matches(OLD_TITLE).count(), 1, "{after}");

    let value = json(d, &["brief"]);
    let decided = value["sections"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|section| section["claims"].as_array().unwrap())
        .find(|claim| claim["title"] == NEW_TITLE)
        .unwrap();
    assert_eq!(decided["replaced"][0]["id"], old.as_str());
    assert_eq!(decided["replaced"][0]["reason"], REASON);
    assert_eq!(value["retired"], 1);
    assert_eq!(value["retired_into_nothing"], 0);
    assert_eq!(value["last_happened"], "2026-12-12");
    let written = value["last_written"].as_str().unwrap();
    assert!(
        after.lines().nth(1).unwrap().starts_with(&format!(
            "as of: the last affair happened 2026-12-12; last written {written}."
        )),
        "{after}"
    );
    assert!(
        after.contains("retired claims: 1, 0 of them with nothing in their place"),
        "{after}"
    );
}

/// Writes an affair that happened `on` that day, placed in `period`.
fn affair_in(d: &Path, period: &str, on: &str) {
    write_input(
        d,
        "dated.toml",
        &format!("body = \"Something happened.\"\nabout = [\"Ada\"]\non = \"{on}\"\n"),
    );
    ok(
        d,
        &["affair", "write", "--file", "dated.toml", "--in", period],
    );
}

#[test]
fn affairs_are_narrowed_by_what_they_carry() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    ok(d, &["init"]);
    ok(d, &["subject", "add", "Ada"]);
    ok(d, &["subject", "add", "Bob"]);
    ok(d, &["period", "new", "Week 50", "--open"]);
    write_input(
        d,
        "north.toml",
        "body = \"Met in the north office.\"\nabout = [\"Ada\"]\n\n\
         [[words]]\nkind = \"place\"\ntext = \"the north office\"\n",
    );
    write_input(
        d,
        "south.toml",
        "body = \"Met in the south office.\"\nabout = [\"Bob\"]\n",
    );
    ok(
        d,
        &["affair", "write", "--file", "north.toml", "--in", "Week 50"],
    );
    ok(d, &["affair", "write", "--file", "south.toml"]);

    let all = ok(d, &["affair", "list"]);
    assert!(all.contains("north office") && all.contains("south office"));
    let by_word = ok(d, &["affair", "list", "--word", "place=the north office"]);
    assert!(
        by_word.contains("north office") && !by_word.contains("south office"),
        "{by_word}"
    );
    let by_subject = ok(d, &["affair", "loose", "--subject", "Bob"]);
    assert!(
        by_subject.contains("south office") && !by_subject.contains("north office"),
        "{by_subject}"
    );
    let by_period = ok(d, &["affair", "list", "--period", "Week 50"]);
    assert!(
        by_period.contains("north office") && !by_period.contains("south office"),
        "{by_period}"
    );
    let none = ok(d, &["affair", "list", "--word", "place=nowhere"]);
    assert!(!none.contains("office"), "{none}");
}

#[test]
fn periods_are_laid_out_by_when_their_affairs_happened() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    ok(d, &["init"]);
    ok(d, &["subject", "add", "Ada"]);
    ok(d, &["period", "new", "Zeta", "--open"]);
    ok(d, &["period", "new", "Alpha", "--open"]);
    ok(
        d,
        &["period", "new", "Inner", "--within", "Alpha", "--open"],
    );
    ok(d, &["period", "new", "Empty"]);
    affair_in(d, "Alpha", "2026-03-05");
    affair_in(d, "Inner", "2026-02-01");
    affair_in(d, "Zeta", "2026-01-10");
    ok(d, &["period", "close", "Zeta"]);

    let list = ok(d, &["period", "list"]);
    let lines: Vec<&str> = list.lines().collect();
    assert_eq!(lines.len(), 4, "{list}");
    assert!(lines[0].ends_with("closed  2026-01-10  Zeta"), "{list}");
    assert!(
        lines[1].ends_with("open  2026-02-01 to 2026-03-05  Alpha"),
        "{list}"
    );
    assert!(
        lines[2].starts_with("  ") && lines[2].ends_with("open  2026-02-01  Inner"),
        "{list}"
    );
    assert!(
        !lines[3].starts_with(' ') && lines[3].ends_with("unopened  no affairs  Empty"),
        "{list}"
    );

    let open = ok(d, &["period", "list", "--open"]);
    assert!(!open.contains("Zeta") && !open.contains("Empty"), "{open}");
    assert!(open.lines().all(|line| !line.starts_with(' ')), "{open}");

    let value = json(d, &["period", "list"]);
    assert_eq!(value["periods"][2]["name"], "Inner");
    assert_eq!(value["periods"][2]["depth"], 1);
    assert_eq!(value["periods"][1]["span"]["from"], "2026-02-01");
    assert_eq!(value["periods"][1]["span"]["to"], "2026-03-05");
    assert!(value["periods"][3].get("span").is_none());

    ok(d, &["schema", "project"]);
    for first_read in [ok(d, &["brief"]), ok(d, &["read"])] {
        assert!(
            first_read.starts_with("brief")
                || first_read.starts_with("periods (by when their affairs happened):"),
            "{first_read}"
        );
        assert!(
            first_read.contains("closed  2026-01-10  Zeta"),
            "{first_read}"
        );
        let zeta = first_read.find("Zeta").unwrap();
        let alpha = first_read.find("Alpha").unwrap();
        let inner = first_read.find("Inner").unwrap();
        assert!(zeta < alpha && alpha < inner, "{first_read}");
    }
    assert_eq!(json(d, &["brief"])["periods"][0]["name"], "Zeta");
    assert_eq!(json(d, &["read"])["periods"][0]["name"], "Zeta");
}

#[test]
fn a_brief_that_is_cut_says_what_it_hides_and_how_to_list_it() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    let old = small_ledger(d);
    ok(d, &["schema", "project"]);
    write_input(
        d,
        "new.toml",
        &format!(
            "about = [\"Ada\"]\ntitle = \"{NEW_TITLE}\"\n\
             classifications = [\"kind=decision\"]\nbody = \"{NEW_BODY}\"\n"
        ),
    );
    ok(
        d,
        &[
            "claim", "replace", &old, "--reason", REASON, "--file", "new.toml",
        ],
    );
    write_input(
        d,
        "later.toml",
        "about = [\"Ada\"]\ntitle = \"Tags are signed\"\n\
         classifications = [\"kind=decision\"]\nbody = \"Every release tag is signed.\"\n",
    );
    ok(d, &["claim", "write", "--file", "later.toml"]);

    let whole = ok(d, &["brief"]);
    assert!(whole.contains(NEW_TITLE) && whole.contains("Tags are signed"));
    assert!(!whole.contains("not shown"), "{whole}");

    write_input(
        d,
        "cut.toml",
        "name = \"cut\"\n\n[[classification]]\nname = \"kind\"\narity = \"one\"\n\n\
         [[brief]]\ntitle = \"Decided\"\nclassification = \"kind\"\nvalue = \"decision\"\n\
         limit = 1\n",
    );
    ok(d, &["schema", "set", "--file", "cut.toml"]);
    let cut = ok(d, &["brief"]);
    assert!(cut.contains("Tags are signed"), "{cut}");
    assert!(!cut.contains(NEW_TITLE), "{cut}");
    assert!(
        cut.contains(
            "(1 more not shown, 1 of them replaced an earlier claim; all of them: hogback \
             claim list --classification kind=decision)"
        ),
        "{cut}"
    );
    let listed = ok(d, &["claim", "list", "--classification", "kind=decision"]);
    assert!(listed.contains(NEW_TITLE), "{listed}");
}

#[test]
fn a_refusal_by_the_schema_says_what_is_allowed_and_writes_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    ok(d, &["init"]);
    ok(d, &["schema", "project"]);
    ok(d, &["subject", "add", "the importer"]);
    let before = snapshot(&d.join(".hogback"));

    write_input(
        d,
        "rumour.toml",
        "about = [\"the importer\"]\nclassifications = [\"kind=rumour\"]\nbody = \"It is said.\"\n",
    );
    let wrong_value = refused(d, &["claim", "write", "--file", "rumour.toml"]);
    assert!(
        wrong_value.contains("which takes: aim, decision, state"),
        "{wrong_value}"
    );

    write_input(
        d,
        "bare.toml",
        "about = [\"the importer\"]\nbody = \"No kind at all.\"\n",
    );
    let missing = refused(d, &["claim", "write", "--file", "bare.toml"]);
    assert!(
        missing.contains("is required") && missing.contains("aim, decision, state"),
        "{missing}"
    );

    write_input(
        d,
        "mood.toml",
        "about = [\"the importer\"]\nclassifications = [\"kind=state\", \"mood=calm\"]\n\
         body = \"Calm.\"\n",
    );
    let undeclared = refused(d, &["claim", "write", "--file", "mood.toml"]);
    assert!(
        undeclared.contains("which declares: area, kind"),
        "{undeclared}"
    );

    assert_eq!(snapshot(&d.join(".hogback")), before);
}
