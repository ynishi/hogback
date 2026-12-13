//! The use cases of `app`, run against the in-memory adapter.

use std::collections::BTreeSet;

use hogback_core::app::{
    Book, ChangeClaim, ChangePeriod, ChangeSubject, ClaimChange, Filter, Journal, NewAffair,
    NewClaim, NewPeriod, NewSubject, PeriodChange, Placing, Replace, Replaced, Shelf, StoreError,
    SubjectChange, UseCaseError, Written, add_subject, change_claim, change_period, change_subject,
    check_ledger, make_period, place_affair, read_book, replace_claim, write_affair, write_claim,
};
use hogback_core::domain::{
    Affair, AffairError, AffairId, AggregateRef, Body, ChainEnd, ChangeKind, Claim, ClaimError,
    ClaimId, Classification, Ground, Held, Inconsistency, Label, Name, PeriodError, PeriodId,
    PeriodState, Placement, PlacementError, PlacementId, Presence, Reason, Referrer, Subject,
    SubjectError, SubjectId, Timestamp, Version,
};
use hogback_core::infra::memory::{FixedClock, MemoryLedger, SequenceIds};

struct World {
    store: MemoryLedger,
    clock: FixedClock,
    ids: SequenceIds,
}

fn world() -> World {
    World {
        store: MemoryLedger::new(),
        clock: FixedClock::at_millis(1_700_000_000_000),
        ids: SequenceIds::new(),
    }
}

fn name(text: &str) -> Name {
    Name::new(text).unwrap()
}

fn label(text: &str) -> Label {
    Label::new(text).unwrap()
}

fn reason(text: &str) -> Reason {
    Reason::new(text).unwrap()
}

fn version(n: u32) -> Version {
    Version::new(n).unwrap()
}

fn at(ms: i64) -> Timestamp {
    Timestamp::from_millis(ms).unwrap()
}

fn held(text: &str, about: SubjectId, grounds: &[AffairId]) -> Held {
    Held::new(
        BTreeSet::new(),
        BTreeSet::from([about]),
        None,
        Body::new(text).unwrap(),
        grounds
            .iter()
            .map(|&affair| Ground::Affair(affair))
            .collect(),
    )
    .unwrap()
}

fn classified(text: &str, about: SubjectId, value: &str) -> Held {
    Held::new(
        BTreeSet::from([Classification::new(label("kind"), label(value))]),
        BTreeSet::from([about]),
        None,
        Body::new(text).unwrap(),
        BTreeSet::new(),
    )
    .unwrap()
}

fn new_affair(
    text: &str,
    about: &[SubjectId],
    refs: &[AffairId],
    periods: &[PeriodId],
) -> NewAffair {
    NewAffair {
        body: Body::new(text).unwrap(),
        about: about.iter().copied().collect(),
        words: BTreeSet::new(),
        refs: refs.iter().copied().collect(),
        on: None,
        sources: BTreeSet::new(),
        periods: periods.iter().copied().collect(),
    }
}

fn new_claim(held: Held) -> NewClaim {
    NewClaim {
        held,
        tags: BTreeSet::new(),
    }
}

fn retire(why: &str, into: Option<ClaimId>) -> ClaimChange {
    ClaimChange::Retire {
        reason: reason(why),
        into,
    }
}

fn claim_ids(claims: &[&Claim]) -> Vec<ClaimId> {
    claims.iter().map(|claim| claim.id()).collect()
}

fn affair_ids(affairs: &[&Affair]) -> Vec<AffairId> {
    affairs.iter().map(|affair| affair.id()).collect()
}

impl World {
    fn writes(&self) -> usize {
        self.store.write_count()
    }

    fn subject(&self, text: &str) -> SubjectId {
        let input = NewSubject {
            name: name(text),
            marks: BTreeSet::new(),
        };
        add_subject(&self.store, &self.ids, input).unwrap().id()
    }

    fn period(&self, text: &str, subjects: &[SubjectId]) -> PeriodId {
        let input = NewPeriod {
            name: name(text),
            subjects: subjects.iter().copied().collect(),
            words: BTreeSet::new(),
            within: None,
        };
        make_period(&self.store, &self.ids, input).unwrap().id()
    }

    fn affair(&self, input: NewAffair) -> Result<Written, UseCaseError> {
        write_affair(&self.store, &self.clock, &self.ids, input)
    }

    fn claim(&self, held: Held, tags: &[&str]) -> Result<Claim, UseCaseError> {
        let input = NewClaim {
            held,
            tags: tags.iter().copied().map(label).collect(),
        };
        write_claim(&self.store, &self.clock, &self.ids, input)
    }

    fn change(
        &self,
        claim: ClaimId,
        expected: u32,
        change: ClaimChange,
    ) -> Result<Claim, UseCaseError> {
        let input = ChangeClaim {
            claim,
            expected: version(expected),
            change,
        };
        change_claim(&self.store, &self.clock, input)
    }

    fn change_period(
        &self,
        period: PeriodId,
        expected: u32,
        change: PeriodChange,
    ) -> Result<(), UseCaseError> {
        let input = ChangePeriod {
            period,
            expected: version(expected),
            change,
        };
        change_period(&self.store, input).map(|_| ())
    }

    fn replace(&self, old: ClaimId, expected: u32, held: Held) -> Result<(), UseCaseError> {
        self.replacing(old, expected, held).map(|_| ())
    }

    fn replacing(&self, old: ClaimId, expected: u32, held: Held) -> Result<Replaced, UseCaseError> {
        let input = Replace {
            old,
            expected: version(expected),
            reason: reason("learnt better"),
            new: new_claim(held),
        };
        replace_claim(&self.store, &self.clock, &self.ids, input)
    }

    fn book(&self) -> Book {
        read_book(&self.store).unwrap()
    }
}

// --- affairs ---------------------------------------------------------------

#[test]
fn an_affair_is_written_with_its_placements() {
    let w = world();
    let ann = w.subject("Ann");
    let first = w.period("first", &[]);
    let second = w.period("second", &[]);
    let before = w.writes();

    let written = w
        .affair(new_affair("it rained", &[ann], &[], &[first, second]))
        .unwrap();

    assert_eq!(w.writes(), before + 3);
    assert_eq!(written.placements.len(), 2);
    let id = written.affair.id();
    assert!(written.placements.iter().all(|p| p.affair() == id));
    assert!(
        written
            .placements
            .iter()
            .all(|p| p.at() == written.affair.at())
    );
    let book = w.book();
    let view = book.affair(id).unwrap();
    assert_eq!(view.periods.len(), 2);
    assert_eq!(view.presence.get(&ann), Some(&Presence::Hearsay));
}

#[test]
fn an_affair_in_no_period_is_allowed() {
    let w = world();
    let written = w.affair(new_affair("alone", &[], &[], &[])).unwrap();
    assert!(written.placements.is_empty());
    assert_eq!(w.book().affairs(&Filter::default()).len(), 1);
}

#[test]
fn a_refused_affair_writes_nothing() {
    let w = world();
    let ann = w.subject("Ann");
    let before = w.writes();

    let no_period = PeriodId::from_u128(999);
    let refused = w.affair(new_affair("x", &[ann], &[], &[no_period]));
    assert_eq!(
        refused,
        Err(UseCaseError::Placement(PlacementError::UnknownPeriod {
            missing: no_period
        }))
    );

    let no_subject = SubjectId::from_u128(998);
    let refused = w.affair(new_affair("x", &[no_subject], &[], &[]));
    assert!(matches!(
        refused,
        Err(UseCaseError::Affair(AffairError::UnknownSubject { missing, .. }))
            if missing == no_subject
    ));

    let no_affair = AffairId::from_u128(997);
    let refused = w.affair(new_affair("x", &[], &[no_affair], &[]));
    assert!(matches!(
        refused,
        Err(UseCaseError::Affair(AffairError::UnknownAffair { missing, .. }))
            if missing == no_affair
    ));

    assert_eq!(w.writes(), before);
    assert!(w.book().affairs(&Filter::default()).is_empty());
}

#[test]
fn a_store_failing_between_affair_and_placements_leaves_nothing_dangling() {
    let w = world();
    let first = w.period("first", &[]);
    let second = w.period("second", &[]);
    w.store.fail_after(1);

    let failed = w.affair(new_affair("half", &[], &[], &[first, second]));

    let Err(UseCaseError::PartlyPlaced {
        affair, unplaced, ..
    }) = failed
    else {
        panic!("expected PartlyPlaced, got {failed:?}");
    };
    assert_eq!(unplaced, BTreeSet::from([first, second]));
    let report = check_ledger(&w.store).unwrap();
    assert!(report.is_sound(), "{report:?}");
    assert!(w.book().affair(affair).is_some());
}

#[test]
fn an_affair_is_placed_in_further_periods() {
    let w = world();
    let first = w.period("first", &[]);
    let later = w.period("later", &[]);
    let id = w
        .affair(new_affair("moved on", &[], &[], &[first]))
        .unwrap()
        .affair
        .id();

    let input = Placing {
        affair: id,
        periods: BTreeSet::from([later]),
    };
    let placed = place_affair(&w.store, &w.clock, &w.ids, input).unwrap();

    assert_eq!(placed.len(), 1);
    let book = w.book();
    assert_eq!(book.period(later).unwrap().held.len(), 1);
    assert_eq!(book.affair(id).unwrap().periods.len(), 2);
}

#[test]
fn placing_an_affair_not_in_the_ledger_writes_nothing() {
    let w = world();
    let first = w.period("first", &[]);
    let before = w.writes();
    let missing = AffairId::from_u128(999);
    let input = Placing {
        affair: missing,
        periods: BTreeSet::from([first]),
    };

    let refused = place_affair(&w.store, &w.clock, &w.ids, input);

    assert_eq!(refused, Err(UseCaseError::NoSuchAffair { affair: missing }));
    assert_eq!(w.writes(), before);
}

// --- claims ----------------------------------------------------------------

#[test]
fn a_claim_is_written_and_reworded() {
    let w = world();
    let ann = w.subject("Ann");
    let ground = w
        .affair(new_affair("seen", &[ann], &[], &[]))
        .unwrap()
        .affair
        .id();
    let claim = w.claim(held("Ann was there", ann, &[ground]), &[]).unwrap();
    assert_eq!(claim.version(), Version::FIRST);

    let reworded = ClaimChange::Reword(held("Ann was there early", ann, &[ground]));
    let next = w.change(claim.id(), 1, reworded).unwrap();

    assert_eq!(next.version(), version(2));
    let book = w.book();
    let view = book.claim(claim.id()).unwrap();
    assert_eq!(view.versions.len(), 2);
    assert!(view.versions[0].changed.is_empty());
    assert_eq!(view.versions[1].changed, BTreeSet::from([ChangeKind::Held]));
    assert_eq!(book.affair(ground).unwrap().claims_standing_on.len(), 1);
}

#[test]
fn a_claim_on_a_missing_ground_writes_nothing() {
    let w = world();
    let ann = w.subject("Ann");
    let before = w.writes();
    let missing = AffairId::from_u128(999);

    let refused = w.claim(held("no ground", ann, &[missing]), &[]);

    assert_eq!(
        refused,
        Err(UseCaseError::Claim(ClaimError::UnknownAffair { missing }))
    );
    assert_eq!(w.writes(), before);
}

#[test]
fn a_change_from_a_stale_version_writes_nothing() {
    let w = world();
    let ann = w.subject("Ann");
    let claim = w.claim(held("one", ann, &[]), &[]).unwrap().id();
    let tags = BTreeSet::from([label("draft")]);
    w.change(claim, 1, ClaimChange::Retag(tags)).unwrap();
    let before = w.writes();

    let refused = w.change(claim, 1, ClaimChange::Reword(held("two", ann, &[])));

    assert_eq!(
        refused,
        Err(UseCaseError::Stale {
            aggregate: AggregateRef::Claim(claim),
            expected: version(1),
            latest: version(2),
        })
    );
    assert_eq!(w.writes(), before);
}

#[test]
fn a_change_to_a_claim_not_in_the_ledger_is_refused() {
    let w = world();
    let missing = ClaimId::from_u128(999);

    let refused = w.change(missing, 1, ClaimChange::Reinstate);

    assert_eq!(refused, Err(UseCaseError::NoSuchClaim { claim: missing }));
    assert_eq!(w.writes(), 0);
}

#[test]
fn retiring_into_a_missing_claim_or_into_itself_writes_nothing() {
    let w = world();
    let ann = w.subject("Ann");
    let claim = w.claim(held("one", ann, &[]), &[]).unwrap().id();
    let before = w.writes();
    let missing = ClaimId::from_u128(999);

    let refused = w.change(claim, 1, retire("wrong", Some(missing)));
    assert_eq!(
        refused,
        Err(UseCaseError::Claim(ClaimError::UnknownClaim { missing }))
    );

    let refused = w.change(claim, 1, retire("wrong", Some(claim)));
    assert_eq!(
        refused,
        Err(UseCaseError::Claim(ClaimError::RetiredIntoItself { claim }))
    );

    assert_eq!(w.writes(), before);
}

#[test]
fn a_retired_claim_cannot_be_reworded_and_writes_nothing() {
    let w = world();
    let ann = w.subject("Ann");
    let claim = w.claim(held("one", ann, &[]), &[]).unwrap().id();
    w.change(claim, 1, retire("no longer", None)).unwrap();
    let before = w.writes();

    let refused = w.change(claim, 2, ClaimChange::Reword(held("two", ann, &[])));

    assert_eq!(
        refused,
        Err(UseCaseError::Claim(ClaimError::Retired { claim }))
    );
    assert_eq!(w.writes(), before);
}

#[test]
fn reinstating_drops_the_replacement_link() {
    let w = world();
    let ann = w.subject("Ann");
    let old = w.claim(held("old", ann, &[]), &[]).unwrap().id();
    let new = w.claim(held("new", ann, &[]), &[]).unwrap().id();
    w.change(old, 1, retire("replaced", Some(new))).unwrap();

    let back = w.change(old, 2, ClaimChange::Reinstate).unwrap();

    assert!(back.state().is_current());
    let book = w.book();
    assert!(book.claim(new).unwrap().replaced.is_empty());
    let view = book.claim(old).unwrap();
    assert!(matches!(view.chain.end(), ChainEnd::Holds(end) if end.id() == old));
    assert_eq!(book.claims_now(&Filter::default()).len(), 2);
}

#[test]
fn replace_writes_the_new_claim_and_retires_the_old_into_it() {
    let w = world();
    let ann = w.subject("Ann");
    let old = w.claim(held("old", ann, &[]), &[]).unwrap().id();
    let before = w.writes();

    let replaced = w.replacing(old, 1, held("new", ann, &[])).unwrap();

    assert_eq!(w.writes(), before + 2);
    let new = replaced.new.id();
    assert_eq!(replaced.old.id(), old);
    let into = replaced.old.state().retirement().and_then(|r| r.into());
    assert_eq!(into, Some(new));
    let book = w.book();
    let view = book.claim(new).unwrap();
    assert_eq!(claim_ids(&view.replaced), vec![old]);
    assert_eq!(claim_ids(&book.claims_now(&Filter::default())), vec![new]);
}

#[test]
fn replace_failing_between_its_writes_leaves_two_current_claims() {
    let w = world();
    let ann = w.subject("Ann");
    let old = w.claim(held("old", ann, &[]), &[]).unwrap().id();
    w.store.fail_after(1);

    let failed = w.replacing(old, 1, held("new", ann, &[]));

    let Err(UseCaseError::PartlyReplaced { old: left, new, .. }) = failed else {
        panic!("expected PartlyReplaced, got {failed:?}");
    };
    assert_eq!(left, old);
    let book = w.book();
    assert_eq!(book.claims_now(&Filter::default()).len(), 2);
    assert!(book.claim(new).is_some());
    assert!(check_ledger(&w.store).unwrap().is_sound());
}

#[test]
fn replace_from_a_stale_version_writes_nothing() {
    let w = world();
    let ann = w.subject("Ann");
    let old = w.claim(held("old", ann, &[]), &[]).unwrap().id();
    let tags = BTreeSet::from([label("x")]);
    w.change(old, 1, ClaimChange::Retag(tags)).unwrap();
    let before = w.writes();

    let refused = w.replace(old, 1, held("new", ann, &[]));

    assert!(matches!(refused, Err(UseCaseError::Stale { .. })));
    assert_eq!(w.writes(), before);
}

// --- subjects and periods --------------------------------------------------

#[test]
fn a_subject_name_taken_is_refused_and_writes_nothing() {
    let w = world();
    let ann = w.subject("Ann");
    let before = w.writes();
    let input = NewSubject {
        name: name("ANN"),
        marks: BTreeSet::new(),
    };

    let refused = add_subject(&w.store, &w.ids, input);

    assert!(matches!(
        refused,
        Err(UseCaseError::Subject(SubjectError::NameTaken { owner, .. })) if owner == ann
    ));
    assert_eq!(w.writes(), before);
}

#[test]
fn a_subject_is_renamed_and_keeps_its_old_name() {
    let w = world();
    let ann = w.subject("Ann");
    let bob = w.subject("Bob");

    let input = ChangeSubject {
        subject: ann,
        expected: version(1),
        change: SubjectChange::Rename(name("Anne")),
    };
    let renamed = change_subject(&w.store, input).unwrap();
    assert_eq!(renamed.name().as_str(), "Anne");
    assert!(renamed.other_names().contains(&name("Ann")));

    let before = w.writes();
    let input = ChangeSubject {
        subject: bob,
        expected: version(1),
        change: SubjectChange::AddName(name("ann")),
    };
    let refused = change_subject(&w.store, input);
    assert!(matches!(
        refused,
        Err(UseCaseError::Subject(SubjectError::NameTaken { owner, .. })) if owner == ann
    ));
    assert_eq!(w.writes(), before);
}

#[test]
fn a_period_is_made_opened_and_closed() {
    let w = world();
    let period = w.period("sprint", &[]);
    w.change_period(period, 1, PeriodChange::Open).unwrap();
    assert_eq!(w.book().open_periods().len(), 1);
    w.change_period(period, 2, PeriodChange::Close).unwrap();

    let book = w.book();
    assert!(book.open_periods().is_empty());
    let view = book.period(period).unwrap();
    assert_eq!(view.latest.state(), PeriodState::Closed);
    assert_eq!(view.versions.len(), 3);
}

#[test]
fn refused_period_changes_write_nothing() {
    let w = world();
    let first = w.period("first", &[]);
    let wider = w.period("wider", &[]);
    let before = w.writes();

    let refused = w.change_period(first, 1, PeriodChange::Close);
    assert!(matches!(
        refused,
        Err(UseCaseError::Period(PeriodError::NotOpen { .. }))
    ));

    let refused = w.change_period(first, 1, PeriodChange::Rename(name("WIDER")));
    assert!(matches!(
        refused,
        Err(UseCaseError::Period(PeriodError::NameTaken { owner, .. })) if owner == wider
    ));

    let no_subject = SubjectId::from_u128(999);
    let change = PeriodChange::SetSubjects(BTreeSet::from([no_subject]));
    let refused = w.change_period(first, 1, change);
    assert_eq!(
        refused,
        Err(UseCaseError::Period(PeriodError::UnknownSubject {
            missing: no_subject
        }))
    );

    let no_period = PeriodId::from_u128(998);
    let refused = w.change_period(first, 1, PeriodChange::PlaceWithin(no_period));
    assert_eq!(
        refused,
        Err(UseCaseError::Period(PeriodError::UnknownPeriod {
            missing: no_period
        }))
    );

    let refused = w.change_period(first, 2, PeriodChange::Open);
    assert!(matches!(refused, Err(UseCaseError::Stale { .. })));

    assert_eq!(w.writes(), before);
}

#[test]
fn nesting_periods_refuses_a_cycle() {
    let w = world();
    let inner = w.period("inner", &[]);
    let outer = w.period("outer", &[]);
    w.change_period(inner, 1, PeriodChange::PlaceWithin(outer))
        .unwrap();
    let before = w.writes();

    let refused = w.change_period(outer, 1, PeriodChange::PlaceWithin(inner));

    assert!(matches!(
        refused,
        Err(UseCaseError::Period(PeriodError::WithinCycle { .. }))
    ));
    assert_eq!(w.writes(), before);
    let book = w.book();
    assert_eq!(book.period(outer).unwrap().inner.len(), 1);
    let wider = book.period(inner).unwrap().wider.map(|period| period.id());
    assert_eq!(wider, Some(outer));

    w.change_period(inner, 2, PeriodChange::TakeOut).unwrap();
    assert!(w.book().period(inner).unwrap().wider.is_none());
}

#[test]
fn making_a_period_checks_its_name_subjects_and_wider_period() {
    let w = world();
    w.period("taken", &[]);
    let before = w.writes();
    let new_period = |text: &str, subjects: BTreeSet<SubjectId>, within: Option<PeriodId>| {
        let input = NewPeriod {
            name: name(text),
            subjects,
            words: BTreeSet::new(),
            within,
        };
        make_period(&w.store, &w.ids, input)
    };

    let refused = new_period("Taken", BTreeSet::new(), None);
    assert!(matches!(
        refused,
        Err(UseCaseError::Period(PeriodError::NameTaken { .. }))
    ));

    let no_period = PeriodId::from_u128(999);
    let refused = new_period("new", BTreeSet::new(), Some(no_period));
    assert_eq!(
        refused,
        Err(UseCaseError::Period(PeriodError::UnknownPeriod {
            missing: no_period
        }))
    );

    let no_subject = SubjectId::from_u128(998);
    let refused = new_period("new", BTreeSet::from([no_subject]), None);
    assert_eq!(
        refused,
        Err(UseCaseError::Period(PeriodError::UnknownSubject {
            missing: no_subject
        }))
    );

    assert_eq!(w.writes(), before);
}

// --- reading back ----------------------------------------------------------

#[test]
fn the_chain_is_followed_through_two_retirements() {
    let w = world();
    let ann = w.subject("Ann");
    let a = w.claim(held("a", ann, &[]), &[]).unwrap().id();
    let b = w.claim(held("b", ann, &[]), &[]).unwrap().id();
    let c = w.claim(held("c", ann, &[]), &[]).unwrap().id();
    w.change(a, 1, retire("b says it better", Some(b))).unwrap();
    w.change(b, 1, retire("c says it better", Some(c))).unwrap();

    let book = w.book();
    let view = book.claim(a).unwrap();

    assert_eq!(claim_ids(view.chain.steps()), vec![a, b, c]);
    assert!(matches!(view.chain.end(), ChainEnd::Holds(end) if end.id() == c));
    assert_eq!(book.retired_claims(&Filter::default()).len(), 2);
}

#[test]
fn listings_are_narrowed_by_the_filter() {
    let w = world();
    let ann = w.subject("Ann");
    let bob = w.subject("Bob");
    let sprint = w.period("sprint", &[bob]);
    let in_sprint = w
        .affair(new_affair("in the sprint", &[ann], &[], &[sprint]))
        .unwrap()
        .affair
        .id();
    let outside = w
        .affair(new_affair("outside", &[ann], &[in_sprint], &[]))
        .unwrap()
        .affair
        .id();
    let on_sprint = w
        .claim(held("from the sprint", ann, &[in_sprint]), &["kept"])
        .unwrap()
        .id();
    let decision = w
        .claim(classified("a decision", bob, "decision"), &[])
        .unwrap()
        .id();
    let finding = w
        .claim(classified("a finding", ann, "finding"), &["kept"])
        .unwrap()
        .id();
    let book = w.book();

    let by_period = Filter {
        period: Some(sprint),
        ..Filter::default()
    };
    assert_eq!(affair_ids(&book.affairs(&by_period)), vec![in_sprint]);
    assert_eq!(claim_ids(&book.claims(&by_period)), vec![on_sprint]);

    // Bob is attached to the sprint, so he is present at what it holds.
    let by_bob = Filter {
        subject: Some(bob),
        ..Filter::default()
    };
    assert_eq!(affair_ids(&book.affairs(&by_bob)), vec![in_sprint]);
    assert_eq!(claim_ids(&book.claims(&by_bob)), vec![decision]);

    let by_class = Filter {
        classification: Some(Classification::new(label("kind"), label("finding"))),
        ..Filter::default()
    };
    assert_eq!(claim_ids(&book.claims(&by_class)), vec![finding]);

    let kept_about_ann = Filter {
        subject: Some(ann),
        tag: Some(label("kept")),
        ..Filter::default()
    };
    let kept = claim_ids(&book.claims(&kept_about_ann));
    assert_eq!(kept, vec![on_sprint, finding]);

    let never = book.never_stood_on(&Filter::default());
    assert_eq!(affair_ids(&never), vec![outside]);
    let period = book.period(sprint).unwrap();
    assert_eq!(affair_ids(&period.looked_back_by), vec![outside]);
    assert!(period.span.is_some());
}

// --- checking --------------------------------------------------------------

#[test]
fn check_reports_what_was_written_past_the_use_cases() {
    let w = world();
    let written = w.affair(new_affair("fine", &[], &[], &[])).unwrap();
    assert!(check_ledger(&w.store).unwrap().is_sound());
    let missing = PeriodId::from_u128(999);
    let stray = Placement::new(
        PlacementId::from_u128(998),
        missing,
        written.affair.id(),
        at(1),
    );
    w.store.append_placement(&stray).unwrap();
    let before = w.writes();

    let report = check_ledger(&w.store).unwrap();

    assert_eq!(w.writes(), before);
    assert!(!report.is_sound());
    assert!(report.unreadable.is_empty());
    assert_eq!(
        report.inconsistencies,
        vec![Inconsistency::MissingPeriod {
            referrer: Referrer::PlacementPeriod(stray.id()),
            period: missing,
        }]
    );
}

#[test]
fn check_lists_every_problem_not_only_the_first() {
    let w = world();
    let ann = w.subject("Ann");
    let claim = w.claim(held("one", ann, &[]), &[]).unwrap();
    // A second subject answering to the same name, written straight to the shelf.
    let twin = Subject::new(SubjectId::from_u128(900), name("ann"), BTreeSet::new());
    <MemoryLedger as Shelf<Subject>>::add_version(&w.store, &twin).unwrap();
    // A retirement into a claim that is not there, written straight to the shelf.
    let missing = ClaimId::from_u128(901);
    let stray = claim.retired(at(2), reason("gone"), Some(missing)).unwrap();
    <MemoryLedger as Shelf<Claim>>::add_version(&w.store, &stray).unwrap();

    let report = check_ledger(&w.store).unwrap();

    assert_eq!(
        report.inconsistencies.len(),
        2,
        "{:?}",
        report.inconsistencies
    );
    assert!(matches!(
        report.inconsistencies[0],
        Inconsistency::DuplicateSubjectName { .. }
    ));
    assert_eq!(
        report.inconsistencies[1],
        Inconsistency::MissingClaim {
            referrer: Referrer::ClaimInto(claim.id()),
            claim: missing,
        }
    );
}

#[test]
fn a_write_is_not_refused_because_the_ledger_is_inconsistent_elsewhere() {
    let w = world();
    let stray = Placement::new(
        PlacementId::from_u128(998),
        PeriodId::from_u128(999),
        AffairId::from_u128(997),
        at(1),
    );
    w.store.append_placement(&stray).unwrap();
    assert!(!check_ledger(&w.store).unwrap().is_sound());

    assert!(w.affair(new_affair("still written", &[], &[], &[])).is_ok());
}

#[test]
fn a_store_error_is_passed_through() {
    let w = world();
    w.store.fail_after(0);
    let input = NewSubject {
        name: name("Ann"),
        marks: BTreeSet::new(),
    };

    let failed = add_subject(&w.store, &w.ids, input);

    assert!(matches!(
        failed,
        Err(UseCaseError::Store(StoreError::Unavailable { .. }))
    ));
}
