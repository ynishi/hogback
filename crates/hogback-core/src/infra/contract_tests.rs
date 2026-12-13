//! The contract of a store, run against [`MemoryLedger`] and [`FileLedger`]:
//! what the ports promise, checked the same way on both adapters.

use std::collections::BTreeSet;

use crate::app::ports::{AggregateKind, Journal, ReadBook, RecordKind, Shelf, Store, StoreError};
use crate::domain::{
    Affair, AffairDraft, Body, Claim, Ledger, Period, Placement, Subject, Version,
};

use super::test_fixtures::{self as fx, Sample};
use super::{FileLedger, MemoryLedger};

fn write_sample<S: Store>(store: &S, sample: &Sample) {
    for affair in &sample.affairs {
        store.append_affair(affair).unwrap();
    }
    for placement in &sample.placements {
        store.append_placement(placement).unwrap();
    }
    for claim in &sample.claims {
        Shelf::<Claim>::add_version(store, claim).unwrap();
    }
    for period in &sample.periods {
        Shelf::<Period>::add_version(store, period).unwrap();
    }
    for subject in &sample.subjects {
        Shelf::<Subject>::add_version(store, subject).unwrap();
    }
}

fn read_clean<S: ReadBook>(store: &S) -> Ledger {
    let reading = store.read().unwrap();
    assert_eq!(reading.unreadable, Vec::new());
    reading.ledger
}

fn reads_back_what_was_written<S: Store>(store: &S) {
    let sample = fx::sample();
    write_sample(store, &sample);
    let ledger = read_clean(store);
    assert_eq!(ledger, sample.ledger());
    let versions: Vec<&Claim> = ledger.claim(fx::C2).unwrap().versions().collect();
    assert_eq!(versions, vec![&sample.claims[0], &sample.claims[1]]);
}

fn journal_refuses_a_second_record<S: Store>(store: &S) {
    let first = fx::affair_one();
    store.append_affair(&first).unwrap();
    let second = Affair::restore(AffairDraft {
        id: first.id(),
        body: Body::new("Another text under the same id.").unwrap(),
        about: BTreeSet::new(),
        words: BTreeSet::new(),
        refs: BTreeSet::new(),
        at: first.at(),
        on: None,
        sources: BTreeSet::new(),
    })
    .unwrap();
    let refused = Err(StoreError::AlreadyThere {
        kind: RecordKind::Affair,
        id: fx::A1.to_string(),
    });
    assert_eq!(store.append_affair(&second), refused);
    let placement = Placement::new(fx::PL5, fx::P3, fx::A1, fx::at(fx::T1));
    store.append_placement(&placement).unwrap();
    let again = Placement::new(fx::PL5, fx::P7, fx::A6, fx::at(fx::T1 + 5));
    let refused = Err(StoreError::AlreadyThere {
        kind: RecordKind::Placement,
        id: fx::PL5.to_string(),
    });
    assert_eq!(store.append_placement(&again), refused);
    let ledger = read_clean(store);
    assert_eq!(ledger.affair(fx::A1), Some(&first));
    assert_eq!(ledger.affairs().len(), 1);
    assert_eq!(ledger.placements(), &[placement]);
}

fn shelf_refuses_version_one_twice<S: Store>(store: &S) {
    let claim = fx::claim_two();
    Shelf::<Claim>::add_version(store, &claim).unwrap();
    let clash = Err(StoreError::VersionClash {
        kind: AggregateKind::Claim,
        id: fx::C2.to_string(),
        offered: Version::FIRST,
        latest: Some(Version::FIRST),
    });
    assert_eq!(Shelf::<Claim>::add_version(store, &claim), clash);
    let subject = fx::subject_one();
    Shelf::<Subject>::add_version(store, &subject).unwrap();
    let clash = Err(StoreError::VersionClash {
        kind: AggregateKind::Subject,
        id: fx::S1.to_string(),
        offered: Version::FIRST,
        latest: Some(Version::FIRST),
    });
    assert_eq!(Shelf::<Subject>::add_version(store, &subject), clash);
    let ledger = read_clean(store);
    assert_eq!(ledger.claim(fx::C2).unwrap().versions().count(), 1);
    assert_eq!(ledger.subject(fx::S1).unwrap().versions().count(), 1);
}

fn shelf_refuses_a_skipped_version<S: Store>(store: &S) {
    let first = fx::period_three();
    let second = first.opened().unwrap();
    let third = second.closed().unwrap();
    // 0 stands for "not in the ledger yet".
    let clash = |offered: u32, latest: u32| {
        Err(StoreError::VersionClash {
            kind: AggregateKind::Period,
            id: fx::P3.to_string(),
            offered: Version::new(offered).unwrap(),
            latest: Version::new(latest).ok(),
        })
    };
    assert_eq!(Shelf::<Period>::add_version(store, &second), clash(2, 0));
    Shelf::<Period>::add_version(store, &first).unwrap();
    assert_eq!(Shelf::<Period>::add_version(store, &third), clash(3, 1));
    Shelf::<Period>::add_version(store, &second).unwrap();
    Shelf::<Period>::add_version(store, &third).unwrap();
    let ledger = read_clean(store);
    assert_eq!(ledger.latest_period(fx::P3), Some(&third));
    assert_eq!(ledger.period(fx::P3).unwrap().versions().count(), 3);
}

fn latest_version_follows_the_versions<S: Store>(store: &S) {
    let second = Version::new(2).unwrap();
    assert_eq!(Shelf::<Claim>::latest_version(store, fx::C2), Ok(None));
    assert_eq!(Shelf::<Period>::latest_version(store, fx::P3), Ok(None));
    assert_eq!(Shelf::<Subject>::latest_version(store, fx::S1), Ok(None));
    Shelf::<Claim>::add_version(store, &fx::claim_two()).unwrap();
    assert_eq!(
        Shelf::<Claim>::latest_version(store, fx::C2),
        Ok(Some(Version::FIRST))
    );
    Shelf::<Claim>::add_version(store, &fx::claim_two_retired()).unwrap();
    assert_eq!(
        Shelf::<Claim>::latest_version(store, fx::C2),
        Ok(Some(second))
    );
    assert_eq!(Shelf::<Claim>::latest_version(store, fx::C4), Ok(None));
    Shelf::<Period>::add_version(store, &fx::period_three()).unwrap();
    assert_eq!(
        Shelf::<Period>::latest_version(store, fx::P3),
        Ok(Some(Version::FIRST))
    );
    Shelf::<Subject>::add_version(store, &fx::subject_one()).unwrap();
    assert_eq!(
        Shelf::<Subject>::latest_version(store, fx::S1),
        Ok(Some(Version::FIRST))
    );
}

fn an_empty_ledger_reads_as_empty<S: Store>(store: &S) {
    assert_eq!(read_clean(store), Ledger::default());
}

/// Runs `test` against a new file ledger in a temporary directory.
fn with_files(test: impl FnOnce(&FileLedger)) {
    let dir = tempfile::tempdir().unwrap();
    let ledger = FileLedger::create(&dir.path().join("ledger")).unwrap();
    test(&ledger);
}

/// For each contract function, a module with one test per adapter.
macro_rules! contract {
    ($($name:ident),* $(,)?) => {
        $(
            mod $name {
                #[test]
                fn memory() {
                    super::$name(&super::MemoryLedger::new());
                }

                #[test]
                fn files() {
                    super::with_files(super::$name);
                }
            }
        )*
    };
}

contract!(
    reads_back_what_was_written,
    journal_refuses_a_second_record,
    shelf_refuses_version_one_twice,
    shelf_refuses_a_skipped_version,
    latest_version_follows_the_versions,
    an_empty_ledger_reads_as_empty,
);

#[test]
fn a_memory_store_told_to_fail_writes_nothing() {
    let store = MemoryLedger::new();
    store.fail_after(0);
    assert!(matches!(
        store.append_affair(&fx::affair_one()),
        Err(StoreError::Unavailable { .. })
    ));
    assert_eq!(store.write_count(), 0);
    assert_eq!(read_clean(&store), Ledger::default());
}
