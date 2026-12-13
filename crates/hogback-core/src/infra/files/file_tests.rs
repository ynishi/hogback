//! What only the file store does: making and opening a ledger, telling apart
//! what cannot be read, the bytes it writes, and two copies brought together.
//! What both stores promise is in the contract tests of `infra`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::app::ports::{Journal, ReadBook, Shelf, StoreError, Unreadable};
use crate::domain::{Claim, Period, Subject};
use crate::infra::test_fixtures as fx;

use super::mapper::{affair_to_dto, claim_to_dto, encode};
use super::{FileLedger, LedgerError};

fn new_ledger(dir: &Path) -> FileLedger {
    FileLedger::create(&dir.join("ledger")).unwrap()
}

fn write_sample(ledger: &FileLedger) {
    let sample = fx::sample();
    for affair in &sample.affairs {
        ledger.append_affair(affair).unwrap();
    }
    for placement in &sample.placements {
        ledger.append_placement(placement).unwrap();
    }
    for claim in &sample.claims {
        Shelf::<Claim>::add_version(ledger, claim).unwrap();
    }
    for period in &sample.periods {
        Shelf::<Period>::add_version(ledger, period).unwrap();
    }
    for subject in &sample.subjects {
        Shelf::<Subject>::add_version(ledger, subject).unwrap();
    }
}

/// Every file under `root`, by its path relative to `root`.
fn files_under(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let relative = path.strip_prefix(root).unwrap().to_path_buf();
                files.insert(relative, fs::read(path).unwrap());
            }
        }
    }
    files
}

/// Copies every file under `from` that `to` does not have.
fn copy_missing(from: &Path, to: &Path) {
    for (relative, bytes) in files_under(from) {
        let target = to.join(relative);
        if !target.exists() {
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::write(target, bytes).unwrap();
        }
    }
}

fn locations(unreadable: &[Unreadable]) -> Vec<&str> {
    unreadable
        .iter()
        .map(|item| item.location.as_str())
        .collect()
}

#[test]
fn create_makes_the_marker_and_the_directories() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("new").join("ledger");
    let ledger = FileLedger::create(&root).unwrap();
    assert_eq!(ledger.root(), root.as_path());
    assert_eq!(
        fs::read_to_string(root.join("hogback.toml")).unwrap(),
        "format = 1\n"
    );
    for name in ["affairs", "placements", "claims", "periods", "subjects"] {
        assert!(root.join(name).is_dir(), "{name}");
    }
    assert_eq!(FileLedger::open(&root).unwrap(), ledger);
}

#[test]
fn create_refuses_a_ledger_a_foreign_directory_and_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let ledger = new_ledger(dir.path());
    let again = FileLedger::create(ledger.root());
    assert!(matches!(again, Err(LedgerError::AlreadyALedger { .. })));
    let foreign = dir.path().join("foreign");
    fs::create_dir(&foreign).unwrap();
    fs::write(foreign.join("notes.txt"), "mine").unwrap();
    assert!(matches!(
        FileLedger::create(&foreign),
        Err(LedgerError::NotEmpty { .. })
    ));
    assert_eq!(fs::read_dir(foreign).unwrap().count(), 1);
    let file = dir.path().join("file");
    fs::write(&file, "").unwrap();
    assert!(matches!(
        FileLedger::create(&file),
        Err(LedgerError::NotADirectory { .. })
    ));
}

#[test]
fn open_refuses_what_is_not_a_ledger_of_format_one() {
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(
        FileLedger::open(dir.path()),
        Err(LedgerError::NotALedger { .. })
    ));
    assert!(matches!(
        FileLedger::open(&dir.path().join("absent")),
        Err(LedgerError::NotALedger { .. })
    ));
    let marker = dir.path().join("hogback.toml");
    fs::write(&marker, "format = 2\n").unwrap();
    assert!(matches!(
        FileLedger::open(dir.path()),
        Err(LedgerError::UnknownFormat { found: 2, .. })
    ));
    for broken in [
        "format = \"one\"\n",
        "format = 1\nowner = \"me\"\n",
        "<<<<<<< ours\n",
    ] {
        fs::write(&marker, broken).unwrap();
        let opened = FileLedger::open(dir.path());
        assert!(
            matches!(opened, Err(LedgerError::UnreadableMarker { .. })),
            "{broken}"
        );
    }
    fs::write(marker, "format = 1\n").unwrap();
    assert!(FileLedger::open(dir.path()).is_ok());
}

#[test]
fn files_land_where_the_layout_says() {
    let dir = tempfile::tempdir().unwrap();
    let ledger = new_ledger(dir.path());
    write_sample(&ledger);
    let mut names: Vec<String> = files_under(ledger.root())
        .into_keys()
        .map(|path| path.to_string_lossy().replace('\\', "/"))
        .collect();
    names.sort();
    let id = |n: u128| format!("0190f2a4-7b1c-7d3e-8f00-{n:012x}");
    let mut expected = vec![
        "hogback.toml".to_owned(),
        format!("affairs/{}.toml", id(0x01)),
        format!("affairs/{}.toml", id(0x06)),
        format!("placements/{}.toml", id(0x05)),
        format!("placements/{}.toml", id(0x08)),
        format!("claims/{}/1.toml", id(0x02)),
        format!("claims/{}/2.toml", id(0x02)),
        format!("claims/{}/1.toml", id(0x04)),
        format!("periods/{}/1.toml", id(0x03)),
        format!("periods/{}/2.toml", id(0x03)),
        format!("periods/{}/1.toml", id(0x07)),
        format!("subjects/{}/1.toml", id(0xa1)),
        format!("subjects/{}/2.toml", id(0xa1)),
        format!("subjects/{}/1.toml", id(0xa2)),
    ];
    expected.sort();
    assert_eq!(names, expected);
}

#[test]
fn the_text_of_a_file_is_the_documented_format() {
    let dir = tempfile::tempdir().unwrap();
    let ledger = new_ledger(dir.path());
    write_sample(&ledger);
    let text = |relative: &str| fs::read_to_string(ledger.root().join(relative)).unwrap();
    assert_eq!(
        text("subjects/0190f2a4-7b1c-7d3e-8f00-0000000000a1/2.toml"),
        "id = \"0190f2a4-7b1c-7d3e-8f00-0000000000a1\"\n\
         version = 2\n\
         name = \"Ada Lovelace\"\n\
         other_names = [\"Ada\"]\n\
         marks = [\"person\"]\n"
    );
    assert_eq!(
        text("placements/0190f2a4-7b1c-7d3e-8f00-000000000005.toml"),
        "id = \"0190f2a4-7b1c-7d3e-8f00-000000000005\"\n\
         period = \"0190f2a4-7b1c-7d3e-8f00-000000000003\"\n\
         affair = \"0190f2a4-7b1c-7d3e-8f00-000000000001\"\n\
         at = \"2026-12-13T04:05:06.789Z\"\n"
    );
}

#[test]
fn the_same_values_give_the_same_bytes() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let one = new_ledger(first.path());
    let other = new_ledger(second.path());
    write_sample(&one);
    write_sample(&other);
    assert_eq!(files_under(one.root()), files_under(other.root()));
}

#[test]
fn what_cannot_be_read_is_listed_and_the_rest_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let ledger = new_ledger(dir.path());
    write_sample(&ledger);
    let root = ledger.root();
    let affair_text = encode(&affair_to_dto(&fx::affair_one())).unwrap();
    let a = |n: u128| format!("affairs/0190f2a4-7b1c-7d3e-8f00-{n:012x}.toml");
    let claims = format!("claims/{}", fx::C2);
    let files = [
        (a(0x10), "id = [not toml".to_owned()),
        (a(0x11), format!("{affair_text}colour = \"red\"\n")),
        (
            a(0x12),
            format!("<<<<<<< ours\n{affair_text}=======\n>>>>>>> theirs\n"),
        ),
        (a(0x13), affair_text.clone()),
        (a(0x14), affair_text.replace("2026-12-12", "2026-02-30")),
        ("affairs/readme.md".to_owned(), "stray".to_owned()),
        (
            format!("{claims}/3.toml"),
            encode(&claim_to_dto(&fx::claim_two())).unwrap(),
        ),
        (format!("{claims}/01.toml"), "id = 1\n".to_owned()),
        ("claims/stray.toml".to_owned(), "a file".to_owned()),
        ("notes.txt".to_owned(), "not a ledger file".to_owned()),
    ];
    for (location, text) in &files {
        fs::write(root.join(location), text).unwrap();
    }
    fs::create_dir(root.join(a(0x15))).unwrap();
    fs::write(root.join(a(0x16)), [0xff_u8, 0xfe, 0x00]).unwrap();

    let reading = ledger.read().unwrap();
    let mut expected: Vec<String> = files.iter().map(|(location, _)| location.clone()).collect();
    expected.push(a(0x15));
    expected.push(a(0x16));
    expected.sort();
    assert_eq!(locations(&reading.unreadable), expected);
    assert_eq!(reading.ledger, fx::sample().ledger());
    let reason_of = |location: &str| {
        reading
            .unreadable
            .iter()
            .find(|item| item.location == location)
            .map(|item| item.reason.clone())
            .unwrap()
    };
    assert!(reason_of(&a(0x11)).contains("colour"));
    assert!(reason_of(&a(0x12)).contains("conflict"));
    assert!(reason_of(&a(0x13)).contains("its name says"));
    assert!(reason_of(&a(0x14)).contains("`on`"));
    assert!(reason_of(&a(0x16)).contains("UTF-8"));
    assert!(reason_of(&format!("{claims}/3.toml")).contains("version 3"));
}

#[test]
fn hidden_files_are_skipped_and_missing_directories_are_empty() {
    let dir = tempfile::tempdir().unwrap();
    let ledger = new_ledger(dir.path());
    write_sample(&ledger);
    let root = ledger.root();
    fs::write(root.join("affairs/.1.toml.4711.0.tmp"), "half").unwrap();
    fs::write(
        root.join(format!("claims/{}/.3.toml.4711.1.tmp", fx::C2)),
        "half",
    )
    .unwrap();
    fs::create_dir(root.join(".git")).unwrap();
    let reading = ledger.read().unwrap();
    assert_eq!(reading.unreadable, Vec::new());
    assert_eq!(reading.ledger, fx::sample().ledger());

    let empty = new_ledger(&dir.path().join("empty"));
    for name in ["affairs", "placements", "claims", "periods", "subjects"] {
        fs::remove_dir(empty.root().join(name)).unwrap();
    }
    let reading = empty.read().unwrap();
    assert_eq!(reading.unreadable, Vec::new());
    assert_eq!(reading.ledger, crate::domain::Ledger::default());
}

#[test]
fn a_write_after_the_directories_are_gone_makes_them_again() {
    let dir = tempfile::tempdir().unwrap();
    let ledger = new_ledger(dir.path());
    for name in ["affairs", "claims"] {
        fs::remove_dir(ledger.root().join(name)).unwrap();
    }
    ledger.append_affair(&fx::affair_one()).unwrap();
    Shelf::<Claim>::add_version(&ledger, &fx::claim_two()).unwrap();
    assert_eq!(ledger.read().unwrap().ledger.affairs().len(), 1);
}

#[test]
fn two_copies_written_apart_read_as_one_ledger() {
    let base = tempfile::tempdir().unwrap();
    let ours = new_ledger(&base.path().join("ours"));
    let theirs = new_ledger(&base.path().join("theirs"));
    let sample = fx::sample();
    ours.append_affair(&sample.affairs[0]).unwrap();
    Shelf::<Subject>::add_version(&ours, &sample.subjects[0]).unwrap();
    Shelf::<Claim>::add_version(&ours, &sample.claims[0]).unwrap();
    theirs.append_affair(&sample.affairs[1]).unwrap();
    Shelf::<Period>::add_version(&theirs, &sample.periods[0]).unwrap();
    Shelf::<Claim>::add_version(&theirs, &sample.claims[2]).unwrap();
    let our_files = files_under(ours.root());
    let their_files = files_under(theirs.root());
    let shared: Vec<&PathBuf> = our_files
        .keys()
        .filter(|path| their_files.contains_key(*path))
        .collect();
    assert_eq!(shared, vec![&PathBuf::from("hogback.toml")]);

    copy_missing(theirs.root(), ours.root());
    let reading = ours.read().unwrap();
    assert_eq!(reading.unreadable, Vec::new());
    assert_eq!(reading.ledger.affairs().len(), 2);
    assert_eq!(reading.ledger.claims().len(), 2);
    assert!(reading.ledger.period(fx::P3).is_some());
    assert!(reading.ledger.subject(fx::S1).is_some());
}

#[test]
fn the_next_version_written_on_both_copies_collides_on_one_path() {
    let base = tempfile::tempdir().unwrap();
    let ours = new_ledger(&base.path().join("ours"));
    let theirs = new_ledger(&base.path().join("theirs"));
    let first = fx::claim_two();
    for copy in [&ours, &theirs] {
        Shelf::<Claim>::add_version(copy, &first).unwrap();
    }
    Shelf::<Claim>::add_version(&ours, &fx::claim_two_retired()).unwrap();
    let reworded = first
        .retagged(fx::at(fx::T1 + 9), fx::labels(&["policy"]))
        .unwrap();
    Shelf::<Claim>::add_version(&theirs, &reworded).unwrap();
    let path = PathBuf::from(format!("claims/{}/2.toml", fx::C2));
    let ours_text = files_under(ours.root()).remove(&path).unwrap();
    let theirs_text = files_under(theirs.root()).remove(&path).unwrap();
    assert_ne!(ours_text, theirs_text);
}

#[test]
fn a_write_after_the_ledger_directory_is_gone_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let ledger = new_ledger(dir.path());
    let root = ledger.root().to_path_buf();
    fs::remove_dir_all(&root).unwrap();

    let affair = ledger.append_affair(&fx::affair_one()).unwrap_err();
    assert!(
        matches!(&affair, StoreError::Unavailable { detail } if detail.contains("no longer a ledger")),
        "{affair}"
    );
    let claim = Shelf::<Claim>::add_version(&ledger, &fx::claim_two()).unwrap_err();
    assert!(
        matches!(&claim, StoreError::Unavailable { detail } if detail.contains("no longer a ledger")),
        "{claim}"
    );
    assert!(!root.exists());
}

#[test]
fn a_version_that_cannot_be_read_is_named_when_it_is_in_the_way() {
    let dir = tempfile::tempdir().unwrap();
    let ledger = new_ledger(dir.path());
    Shelf::<Claim>::add_version(&ledger, &fx::claim_two()).unwrap();
    let second = fx::claim_two_retired();
    Shelf::<Claim>::add_version(&ledger, &second).unwrap();
    let path = ledger.root().join(format!("claims/{}/2.toml", fx::C2));
    fs::write(&path, "<<<<<<< ours\nstate = \"current\"\n=======\n").unwrap();

    // A reader skips version 2, so a writer offers version 2 again.
    let reading = ledger.read().unwrap();
    assert_eq!(
        reading
            .ledger
            .latest_claim(second.id())
            .unwrap()
            .version()
            .get(),
        1
    );
    let refused = Shelf::<Claim>::add_version(&ledger, &second).unwrap_err();
    let StoreError::Unavailable { detail } = &refused else {
        panic!("{refused}");
    };
    assert!(
        detail.contains("version 2 of the claim") && detail.contains("cannot be read"),
        "{detail}"
    );
    assert!(
        detail.contains("2.toml") && detail.contains("check"),
        "{detail}"
    );

    // A version that is there and can be read is still a clash.
    fs::write(&path, encode(&claim_to_dto(&second)).unwrap()).unwrap();
    assert!(matches!(
        Shelf::<Claim>::add_version(&ledger, &second),
        Err(StoreError::VersionClash { .. })
    ));
}
