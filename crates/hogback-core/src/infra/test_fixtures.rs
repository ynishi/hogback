//! Domain values for the tests of this layer: one small ledger that uses every
//! field, every kind of ground and source, and both states of a claim.

use std::collections::BTreeSet;

use crate::domain::{
    Affair, AffairDraft, AffairId, Body, Claim, ClaimId, Classification, Ground, Held, Label,
    Ledger, Name, OccurredOn, Period, PeriodId, Placement, PlacementId, Pointer, PointerKind,
    Position, Reason, Source, Subject, SubjectId, Timestamp, Title, Word, WordText,
};

const BASE: u128 = 0x0190_f2a4_7b1c_7d3e_8f00_0000_0000_0000;

pub(crate) const A1: AffairId = AffairId::from_u128(BASE + 0x01);
pub(crate) const C2: ClaimId = ClaimId::from_u128(BASE + 0x02);
pub(crate) const P3: PeriodId = PeriodId::from_u128(BASE + 0x03);
pub(crate) const C4: ClaimId = ClaimId::from_u128(BASE + 0x04);
pub(crate) const PL5: PlacementId = PlacementId::from_u128(BASE + 0x05);
pub(crate) const A6: AffairId = AffairId::from_u128(BASE + 0x06);
pub(crate) const P7: PeriodId = PeriodId::from_u128(BASE + 0x07);
pub(crate) const PL8: PlacementId = PlacementId::from_u128(BASE + 0x08);
pub(crate) const S1: SubjectId = SubjectId::from_u128(BASE + 0xa1);
pub(crate) const S2: SubjectId = SubjectId::from_u128(BASE + 0xa2);

/// 2026-12-13T04:05:06.789Z
pub(crate) const T1: i64 = 1_797_134_706_789;
/// 2026-12-14T09:00:00.000Z
pub(crate) const T_RETIRED: i64 = 1_797_238_800_000;

pub(crate) fn at(ms: i64) -> Timestamp {
    Timestamp::from_millis(ms).unwrap()
}

pub(crate) fn label(text: &str) -> Label {
    Label::new(text).unwrap()
}

pub(crate) fn labels(texts: &[&str]) -> BTreeSet<Label> {
    texts.iter().map(|text| label(text)).collect()
}

fn word(kind: &str, text: &str) -> Word {
    Word::new(label(kind), WordText::new(text).unwrap())
}

fn pointer(kind: PointerKind, target: &str) -> Pointer {
    Pointer::new(kind, target).unwrap()
}

/// An affair about `S1`, with words, a day and a source with a position.
pub(crate) fn affair_one() -> Affair {
    Affair::restore(AffairDraft {
        id: A1,
        body: Body::new("The release was cut from the main branch.\nTwo tests were skipped.")
            .unwrap(),
        about: BTreeSet::from([S1]),
        words: BTreeSet::from([word("place", "the north office")]),
        refs: BTreeSet::new(),
        at: at(T1),
        on: Some(OccurredOn::parse("2026-12-12").unwrap()),
        sources: BTreeSet::from([Source::new(
            pointer(PointerKind::File, "notes/release.md"),
            Some(Position::new("12-40").unwrap()),
        )]),
    })
    .unwrap()
}

/// An affair about nothing that refers back to `A1`, with awkward text.
pub(crate) fn affair_six() -> Affair {
    Affair::restore(AffairDraft {
        id: A6,
        body: Body::new("Said \"ship it\" -- and a tab\there,\na backslash \\ and 'quotes'.\n")
            .unwrap(),
        about: BTreeSet::new(),
        words: BTreeSet::new(),
        refs: BTreeSet::from([A1]),
        at: at(T1 + 1_000),
        on: Some(OccurredOn::parse("2026-11~/2026-12-03").unwrap()),
        sources: BTreeSet::from([Source::new(pointer(PointerKind::Commit, "4f2a9c1"), None)]),
    })
    .unwrap()
}

/// Version 1 of `C2`: current, standing on `A1` and a URL.
pub(crate) fn claim_two() -> Claim {
    let held = Held::new(
        BTreeSet::from([Classification::new(label("kind"), label("decision"))]),
        BTreeSet::from([S1]),
        Some(Title::new("Releases are cut from main").unwrap()),
        Body::new("A release is cut from the main branch.").unwrap(),
        BTreeSet::from([
            Ground::Affair(A1),
            Ground::Pointer(pointer(
                PointerKind::Url,
                "https://example.org/release-policy",
            )),
        ]),
    )
    .unwrap();
    Claim::write(C2, at(T1 + 211), held, labels(&["process", "release"]))
}

/// Version 2 of `C2`: retired into `C4`.
pub(crate) fn claim_two_retired() -> Claim {
    claim_two()
        .retired(
            at(T_RETIRED),
            Reason::new("Releases now come from a release branch.").unwrap(),
            Some(C4),
        )
        .unwrap()
}

/// Version 1 of `C4`: no title, no ground, two subjects.
pub(crate) fn claim_four() -> Claim {
    let held = Held::new(
        BTreeSet::new(),
        BTreeSet::from([S1, S2]),
        None,
        Body::new("A release is cut from a release branch.\n\nThe branch is named after it.")
            .unwrap(),
        BTreeSet::new(),
    )
    .unwrap();
    Claim::write(C4, at(T_RETIRED), held, BTreeSet::new())
}

/// Version 1 of `P3`, unopened.
pub(crate) fn period_three() -> Period {
    Period::new(
        P3,
        Name::new("Release 1.4").unwrap(),
        BTreeSet::from([S1]),
        BTreeSet::from([word("goal", "ship the importer")]),
        None,
    )
    .unwrap()
}

/// Version 1 of `P7`, within `P3`.
pub(crate) fn period_seven() -> Period {
    Period::new(
        P7,
        Name::new("Week 50").unwrap(),
        BTreeSet::new(),
        BTreeSet::new(),
        Some(P3),
    )
    .unwrap()
}

/// Version 1 of `S1`.
pub(crate) fn subject_one() -> Subject {
    Subject::new(S1, Name::new("Ada").unwrap(), labels(&["person"]))
}

/// Everything of the sample ledger, in id order, versions in order.
pub(crate) struct Sample {
    pub(crate) affairs: Vec<Affair>,
    pub(crate) placements: Vec<Placement>,
    pub(crate) claims: Vec<Claim>,
    pub(crate) periods: Vec<Period>,
    pub(crate) subjects: Vec<Subject>,
}

pub(crate) fn sample() -> Sample {
    let subject = subject_one();
    let period = period_three();
    Sample {
        affairs: vec![affair_one(), affair_six()],
        placements: vec![
            Placement::new(PL5, P3, A1, at(T1)),
            Placement::new(PL8, P7, A6, at(T1 + 1_000)),
        ],
        claims: vec![claim_two(), claim_two_retired(), claim_four()],
        periods: vec![period.clone(), period.opened().unwrap(), period_seven()],
        subjects: vec![
            subject.clone(),
            subject.renamed(Name::new("Ada Lovelace").unwrap()).unwrap(),
            Subject::new(S2, Name::new("Importer").unwrap(), BTreeSet::new()),
        ],
    }
}

impl Sample {
    /// The ledger these values make.
    pub(crate) fn ledger(&self) -> Ledger {
        Ledger::assemble(
            self.affairs.clone(),
            self.placements.clone(),
            self.claims.clone(),
            self.periods.clone(),
            self.subjects.clone(),
        )
    }
}
