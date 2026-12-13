//! Reading a ledger back: what holds now, what it replaced, and what happened.
//!
//! [`read_book`] reads the whole ledger once and returns a [`Book`], which
//! owns what was read. The methods of a book call the derivations of the
//! domain on it; a view of one item ([`ClaimView`], [`PeriodView`],
//! [`AffairView`], [`SubjectView`]) gathers everything about that item in one
//! call, borrowing from the book. Nothing here writes.
//!
//! ```text
//!  read_book(source) ──ReadBook::read──> Reading ──> Book (owns Ledger + Unreadable)
//!
//!  Book ──affairs(filter) ......... reading order            Ledger::affairs_in_reading_order
//!       ──claims(filter) .......... latest, any state        Ledger::latest_claims
//!       ──claims_now(filter) ...... latest, current          current_claims
//!       ──retired_claims(filter) .. latest, retired          retired_claims
//!       ──never_stood_on(filter) .. never a ground           never_stood_on
//!       ──open_periods ............ open now, with wider     open_periods
//!       ──claim(id) ──> ClaimView   versions + changes, chain_from, replaced_by_this,
//!                                   scene_of_grounds
//!       ──period(id) ─> PeriodView  held_affairs(_with_inner), span, scene, looked_back_by
//!       ──affair(id) ─> AffairView  periods_of, present_at, referred_back_by,
//!                                   claims_standing_on
//!       ──subject(id) > SubjectView versions, claims_about
//! ```
//!
//! # Filter
//!
//! A [`Filter`] narrows the listings of affairs and claims. Each field is
//! optional, and the fields set are combined with AND; the default filter
//! keeps everything.
//!
//! - `subject`: an affair the subject is present at, directly or by hearsay
//!   ([`present_at`]); a claim about the subject ([`claims_about`]).
//! - `period`: an affair the period holds by its own placements
//!   ([`held_affairs`]); a claim whose latest version stands on such an
//!   affair.
//! - `classification`, `tag`: a claim that carries it ([`claims_classified`],
//!   [`claims_tagged`]). Affairs carry neither, so these two leave the affair
//!   listings as they are.
//! - `word`: an affair that carries the word. Claims carry none, so it leaves
//!   the claim listings as they are.
//!
//! A caller that offers these to a user offers each listing only the fields
//! that narrow it, so that a condition is never taken and ignored.
//!
//! # Invariants
//!
//! - Nothing is written, and the ledger is read once per [`read_book`].
//! - Every answer is a derivation of the domain over what was read; an item
//!   that could not be read is in [`Book::unreadable`] and in no answer.
//! - On an inconsistent ledger the answers skip what is missing, as the
//!   derivations do; [`check_ledger`](crate::app::check_ledger) names it.
//!
//! # Errors
//!
//! [`read_book`] fails only when the store cannot be used at all
//! ([`StoreError`]); one bad item does not fail it. A lookup of an id the
//! ledger does not hold returns `None`.

use std::collections::{BTreeMap, BTreeSet};

use crate::domain::{
    Affair, AffairId, Chain, ChangeKind, Claim, ClaimId, Classification, History, Label, Ledger,
    OpenPeriod, Period, PeriodId, Presence, Span, Subject, SubjectId, Word, chain_from,
    claims_about, claims_classified, claims_standing_on, claims_tagged, count_by_classification,
    current_claims, held_affairs, held_affairs_with_inner, looked_back_by, never_stood_on,
    open_periods, periods_of, present_at, referred_back_by, replaced_by_this, retired_claims,
    scene, scene_of_grounds, span,
};

use super::ports::{ReadBook, Reading, StoreError, Unreadable};

/// What narrows a listing of affairs or claims; see the
/// [module doc](crate::app::read#filter). The default keeps everything.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    /// Only what concerns this subject.
    pub subject: Option<SubjectId>,
    /// Only what this period holds, or claims standing on it.
    pub period: Option<PeriodId>,
    /// Only claims with this classification.
    pub classification: Option<Classification>,
    /// Only claims with this tag.
    pub tag: Option<Label>,
    /// Only affairs that carry this word.
    pub word: Option<Word>,
}

impl Filter {
    /// The affairs of `affairs` that pass, in the order given.
    fn affairs<'a>(&self, ledger: &'a Ledger, affairs: Vec<&'a Affair>) -> Vec<&'a Affair> {
        let held = self
            .period
            .map(|period| affair_ids(&held_affairs(ledger, period)));
        affairs
            .into_iter()
            .filter(|affair| admits(held.as_ref(), &affair.id()))
            .filter(|affair| {
                self.subject
                    .is_none_or(|subject| present_at(ledger, affair.id()).contains_key(&subject))
            })
            .filter(|affair| {
                self.word
                    .as_ref()
                    .is_none_or(|word| affair.words().contains(word))
            })
            .collect()
    }

    /// The claims of `claims` that pass, in the order given.
    fn claims<'a>(&self, ledger: &'a Ledger, claims: Vec<&'a Claim>) -> Vec<&'a Claim> {
        let about = self
            .subject
            .map(|subject| claim_ids(&claims_about(ledger, subject)));
        let classified = self
            .classification
            .as_ref()
            .map(|classification| claim_ids(&claims_classified(ledger, classification)));
        let tagged = self
            .tag
            .as_ref()
            .map(|tag| claim_ids(&claims_tagged(ledger, tag)));
        let held = self
            .period
            .map(|period| affair_ids(&held_affairs(ledger, period)));
        claims
            .into_iter()
            .filter(|claim| {
                admits(about.as_ref(), &claim.id())
                    && admits(classified.as_ref(), &claim.id())
                    && admits(tagged.as_ref(), &claim.id())
            })
            .filter(|claim| {
                held.as_ref().is_none_or(|held| {
                    claim
                        .held()
                        .ground_affairs()
                        .any(|affair| held.contains(&affair))
                })
            })
            .collect()
    }
}

/// Whether `id` passes a condition: no condition, or a set holding it.
fn admits<T: Ord>(allowed: Option<&BTreeSet<T>>, id: &T) -> bool {
    allowed.is_none_or(|allowed| allowed.contains(id))
}

fn affair_ids(affairs: &[&Affair]) -> BTreeSet<AffairId> {
    affairs.iter().map(|affair| affair.id()).collect()
}

fn claim_ids(claims: &[&Claim]) -> BTreeSet<ClaimId> {
    claims.iter().map(|claim| claim.id()).collect()
}

/// One version of a claim, and what it changed from the version before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimVersion<'a> {
    /// The version.
    pub claim: &'a Claim,
    /// What it changed from the version before
    /// ([`Claim::changes_from`]); empty for the first version.
    pub changed: BTreeSet<ChangeKind>,
}

/// Everything about one claim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimView<'a> {
    /// The latest version: what it holds and its state now.
    pub latest: &'a Claim,
    /// Every version in version order, the latest last, with what each
    /// changed.
    pub versions: Vec<ClaimVersion<'a>>,
    /// The replacements followed from it to what holds now
    /// ([`chain_from`]).
    pub chain: Chain<'a>,
    /// The claims retired into it ([`replaced_by_this`]).
    pub replaced: Vec<&'a Claim>,
    /// Who was present at the affairs it stands on ([`scene_of_grounds`]).
    pub scene: BTreeMap<SubjectId, Presence>,
}

/// Everything about one period.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeriodView<'a> {
    /// The latest version.
    pub latest: &'a Period,
    /// Every version in version order, the latest last.
    pub versions: Vec<&'a Period>,
    /// The latest version of the wider period it lies within, when that is
    /// in the ledger.
    pub wider: Option<&'a Period>,
    /// The latest versions of the periods that lie directly within it, by id.
    pub inner: Vec<&'a Period>,
    /// The affairs it holds by its own placements ([`held_affairs`]).
    pub held: Vec<&'a Affair>,
    /// The affairs it or any period within it holds
    /// ([`held_affairs_with_inner`]).
    pub held_with_inner: Vec<&'a Affair>,
    /// The days its affairs cover ([`span`]); `None` when it holds none.
    pub span: Option<Span>,
    /// The subjects attached to it and those its affairs are about
    /// ([`scene`]).
    pub scene: BTreeSet<SubjectId>,
    /// The affairs outside it that refer to an affair it holds
    /// ([`looked_back_by`]).
    pub looked_back_by: Vec<&'a Affair>,
}

/// Everything about one affair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AffairView<'a> {
    /// The affair.
    pub affair: &'a Affair,
    /// The latest versions of the periods it is placed in ([`periods_of`]).
    pub periods: Vec<&'a Period>,
    /// Who was present at it, directly or by hearsay ([`present_at`]).
    pub presence: BTreeMap<SubjectId, Presence>,
    /// The later affairs that refer back to it ([`referred_back_by`]).
    pub referred_back_by: Vec<&'a Affair>,
    /// The latest versions of the claims standing on it now
    /// ([`claims_standing_on`]).
    pub claims_standing_on: Vec<&'a Claim>,
}

/// Everything about one subject.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubjectView<'a> {
    /// The latest version.
    pub latest: &'a Subject,
    /// Every version in version order, the latest last.
    pub versions: Vec<&'a Subject>,
    /// The latest versions, in any state, of the claims about it
    /// ([`claims_about`]).
    pub claims_about: Vec<&'a Claim>,
}

/// A ledger as it was read, with the questions a reader asks of it.
#[derive(Debug, Clone)]
pub struct Book {
    reading: Reading,
}

/// Reads the whole ledger once.
///
/// # Errors
///
/// [`StoreError`] when the store cannot be used at all.
pub fn read_book<R: ReadBook>(source: &R) -> Result<Book, StoreError> {
    source.read().map(Book::new)
}

impl Book {
    /// Wraps a reading.
    #[must_use]
    pub fn new(reading: Reading) -> Book {
        Book { reading }
    }

    /// The ledger as values, for questions not asked here.
    #[must_use]
    pub fn ledger(&self) -> &Ledger {
        &self.reading.ledger
    }

    /// The items that could not be read; they are in no answer.
    #[must_use]
    pub fn unreadable(&self) -> &[Unreadable] {
        &self.reading.unreadable
    }

    /// The affairs that pass `filter`, in reading order.
    #[must_use]
    pub fn affairs(&self, filter: &Filter) -> Vec<&Affair> {
        let ledger = self.ledger();
        filter.affairs(ledger, ledger.affairs_in_reading_order())
    }

    /// The affairs that pass `filter` and that no version of any claim ever
    /// stood on, in reading order.
    #[must_use]
    pub fn never_stood_on(&self, filter: &Filter) -> Vec<&Affair> {
        let ledger = self.ledger();
        filter.affairs(ledger, never_stood_on(ledger))
    }

    /// The latest version of every claim that passes `filter`, in any state,
    /// by id.
    #[must_use]
    pub fn claims(&self, filter: &Filter) -> Vec<&Claim> {
        let ledger = self.ledger();
        filter.claims(ledger, ledger.latest_claims().collect())
    }

    /// The claims that hold now and pass `filter`, by id.
    #[must_use]
    pub fn claims_now(&self, filter: &Filter) -> Vec<&Claim> {
        let ledger = self.ledger();
        filter.claims(ledger, current_claims(ledger))
    }

    /// The retired claims that pass `filter`, latest versions, by id.
    #[must_use]
    pub fn retired_claims(&self, filter: &Filter) -> Vec<&Claim> {
        let ledger = self.ledger();
        filter.claims(ledger, retired_claims(ledger))
    }

    /// How many current claims carry each classification.
    #[must_use]
    pub fn count_by_classification(&self) -> BTreeMap<Classification, usize> {
        count_by_classification(self.ledger())
    }

    /// The periods open now, each with the wider periods it lies within.
    #[must_use]
    pub fn open_periods(&self) -> Vec<OpenPeriod<'_>> {
        open_periods(self.ledger())
    }

    /// The latest version of every period, by name (compared without case),
    /// then id.
    #[must_use]
    pub fn periods(&self) -> Vec<&Period> {
        let mut periods: Vec<&Period> = self.ledger().latest_periods().collect();
        periods.sort_by_cached_key(|period| (period.name().key(), period.id()));
        periods
    }

    /// The latest version of every subject, by name (compared without case),
    /// then id.
    #[must_use]
    pub fn subjects(&self) -> Vec<&Subject> {
        let mut subjects: Vec<&Subject> = self.ledger().latest_subjects().collect();
        subjects.sort_by_cached_key(|subject| (subject.name().key(), subject.id()));
        subjects
    }

    /// Everything about one claim; `None` when the ledger does not hold it.
    #[must_use]
    pub fn claim(&self, id: ClaimId) -> Option<ClaimView<'_>> {
        let ledger = self.ledger();
        let history = ledger.claim(id)?;
        Some(ClaimView {
            latest: history.latest(),
            versions: claim_versions(history),
            chain: chain_from(ledger, id)?,
            replaced: replaced_by_this(ledger, id),
            scene: scene_of_grounds(ledger, id),
        })
    }

    /// Everything about one period; `None` when the ledger does not hold it.
    #[must_use]
    pub fn period(&self, id: PeriodId) -> Option<PeriodView<'_>> {
        let ledger = self.ledger();
        let history = ledger.period(id)?;
        let latest = history.latest();
        Some(PeriodView {
            latest,
            versions: history.versions().collect(),
            wider: latest
                .within()
                .and_then(|wider| ledger.latest_period(wider)),
            inner: ledger
                .latest_periods()
                .filter(|period| period.within() == Some(id))
                .collect(),
            held: held_affairs(ledger, id),
            held_with_inner: held_affairs_with_inner(ledger, id),
            span: span(ledger, id),
            scene: scene(ledger, id),
            looked_back_by: looked_back_by(ledger, id),
        })
    }

    /// Everything about one affair; `None` when the ledger does not hold it.
    #[must_use]
    pub fn affair(&self, id: AffairId) -> Option<AffairView<'_>> {
        let ledger = self.ledger();
        let affair = ledger.affair(id)?;
        Some(AffairView {
            affair,
            periods: periods_of(ledger, id)
                .into_iter()
                .filter_map(|period| ledger.latest_period(period))
                .collect(),
            presence: present_at(ledger, id),
            referred_back_by: referred_back_by(ledger, id),
            claims_standing_on: claims_standing_on(ledger, id),
        })
    }

    /// Everything about one subject; `None` when the ledger does not hold it.
    #[must_use]
    pub fn subject(&self, id: SubjectId) -> Option<SubjectView<'_>> {
        let ledger = self.ledger();
        let history = ledger.subject(id)?;
        Some(SubjectView {
            latest: history.latest(),
            versions: history.versions().collect(),
            claims_about: claims_about(ledger, id),
        })
    }
}

/// Every version of a claim with what it changed from the one before.
fn claim_versions(history: &History<Claim>) -> Vec<ClaimVersion<'_>> {
    let mut before: Option<&Claim> = None;
    history
        .versions()
        .map(|claim| {
            let changed = before
                .map(|earlier| claim.changes_from(earlier))
                .unwrap_or_default();
            before = Some(claim);
            ClaimVersion { claim, changed }
        })
        .collect()
}
