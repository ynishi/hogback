//! The mapper between the stored form ([`dto`](super::dto)) and the domain.
//!
//! ```text
//!  write:  domain value ──to_dto (never fails)──> DTO ──encode──> TOML text
//!  read:   TOML text ──decode──> DTO ──from_dto──> domain value
//!                       │                 └─ every string goes through the
//!                       │                    domain's checking constructor
//!                       └─ not TOML, an unknown key, a missing key: a reason
//! ```
//!
//! A failure on read is a reason: one line that says which field is wrong
//! and why, in the domain's words. The file is then unreadable and the rest of
//! the ledger is read.

use std::collections::BTreeSet;
use std::fmt::Display;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::app::ports::{RecordKind, Shelved};
use crate::domain::{
    Affair, AffairDraft, AffairId, Body, Claim, ClaimId, ClaimState, Classification, Ground, Held,
    Label, Name, OccurredOn, Period, PeriodId, PeriodState, Placement, PlacementId, Pointer,
    PointerKind, Position, Reason, Retirement, Source, Subject, SubjectId, Timestamp, Title,
    Version, Word, WordText,
};
use crate::infra::time_text;

use super::dto::{
    AffairDto, ClaimDto, PeriodDto, PlacementDto, PointerDto, SourceDto, SubjectDto, WordDto,
};
use super::layout;

/// A record kept one per file, `<dir>/<id>.toml`.
pub(crate) trait Record: Sized {
    /// The kind, for refusals.
    const KIND: RecordKind;
    /// The directory under the ledger root.
    const DIR: &'static str;
    /// The stored form.
    type Dto: Serialize + DeserializeOwned;
    /// The id, in its canonical text; also the stem of the file name.
    fn record_id(&self) -> String;
    /// The stored form of the record.
    fn to_dto(&self) -> Self::Dto;
    /// The record a stored form describes, or why there is none.
    fn from_dto(dto: Self::Dto) -> Result<Self, String>;
}

/// A versioned aggregate kept one version per file, `<dir>/<id>/<n>.toml`.
pub(crate) trait Stored: Shelved {
    /// The directory under the ledger root.
    const DIR: &'static str;
    /// The stored form.
    type Dto: Serialize + DeserializeOwned;
    /// The stored form of the version.
    fn to_dto(&self) -> Self::Dto;
    /// The version a stored form describes, or why there is none.
    fn from_dto(dto: Self::Dto) -> Result<Self, String>;
}

/// Writes a stored form as TOML text.
pub(crate) fn encode<D: Serialize>(dto: &D) -> Result<String, String> {
    toml::to_string_pretty(dto).map_err(|error| format!("could not be written as TOML: {error}"))
}

/// Reads a stored form from TOML text; the reason says what is wrong and on
/// which line.
pub(crate) fn decode<D: DeserializeOwned>(text: &str) -> Result<D, String> {
    toml::from_str(text).map_err(|error| describe(text, &error))
}

fn describe(text: &str, error: &toml::de::Error) -> String {
    if has_conflict_markers(text) {
        return "holds the markers of an unresolved merge conflict (`<<<<<<<`, `>>>>>>>`): \
                resolve the conflict and keep one side"
            .to_owned();
    }
    let message = error.message().trim().replace('\n', " ");
    match error.span().and_then(|span| text.get(..span.start)) {
        Some(before) => format!(
            "is not a valid file of its kind, at line {}: {message}",
            before.matches('\n').count() + 1
        ),
        None => format!("is not a valid file of its kind: {message}"),
    }
}

fn has_conflict_markers(text: &str) -> bool {
    text.lines()
        .any(|line| line.starts_with("<<<<<<<") || line.starts_with(">>>>>>>"))
}

/// A reason naming the field that was refused.
fn at_field(field: &str, error: impl Display) -> String {
    format!("`{field}`: {error}")
}

fn strings<T: Display>(set: &BTreeSet<T>) -> Vec<String> {
    set.iter().map(ToString::to_string).collect()
}

fn parse_set<T: Ord, E: Display>(
    field: &str,
    texts: &[String],
    parse: impl Fn(&str) -> Result<T, E>,
) -> Result<BTreeSet<T>, String> {
    texts
        .iter()
        .map(|text| parse(text).map_err(|error| at_field(field, error)))
        .collect()
}

fn words_to_dto(words: &BTreeSet<Word>) -> Vec<WordDto> {
    words
        .iter()
        .map(|word| WordDto {
            kind: word.kind().as_str().to_owned(),
            text: word.text().as_str().to_owned(),
        })
        .collect()
}

fn words_from_dto(words: &[WordDto]) -> Result<BTreeSet<Word>, String> {
    words
        .iter()
        .map(|word| {
            let kind = Label::new(&word.kind).map_err(|error| at_field("words.kind", error))?;
            let text = WordText::new(&word.text).map_err(|error| at_field("words.text", error))?;
            Ok(Word::new(kind, text))
        })
        .collect()
}

fn pointer_from(field: &str, kind: &str, target: &str) -> Result<Pointer, String> {
    let kind = PointerKind::parse(kind).map_err(|error| at_field(field, error))?;
    Pointer::new(kind, target).map_err(|error| at_field(field, error))
}

fn sources_to_dto(sources: &BTreeSet<Source>) -> Vec<SourceDto> {
    sources
        .iter()
        .map(|source| SourceDto {
            kind: source.pointer().kind().as_str().to_owned(),
            target: source.pointer().target().to_owned(),
            position: source
                .position()
                .map(|position| position.as_str().to_owned()),
        })
        .collect()
}

fn sources_from_dto(sources: &[SourceDto]) -> Result<BTreeSet<Source>, String> {
    sources
        .iter()
        .map(|source| {
            let pointer = pointer_from("sources", &source.kind, &source.target)?;
            let position = source
                .position
                .as_deref()
                .map(Position::new)
                .transpose()
                .map_err(|error| at_field("sources.position", error))?;
            Ok(Source::new(pointer, position))
        })
        .collect()
}

fn time_from(field: &str, text: &str) -> Result<Timestamp, String> {
    time_text::parse(text).map_err(|error| at_field(field, error))
}

fn version_from(number: u32) -> Result<Version, String> {
    Version::new(number).map_err(|error| at_field("version", error))
}

/// The stored form of an affair.
pub(crate) fn affair_to_dto(affair: &Affair) -> AffairDto {
    AffairDto {
        id: affair.id().to_string(),
        at: time_text::format(affair.at()),
        on: affair.on().map(ToString::to_string),
        about: strings(affair.about()),
        refs: strings(affair.refs()),
        body: affair.body().as_str().to_owned(),
        words: words_to_dto(affair.words()),
        sources: sources_to_dto(affair.sources()),
    }
}

/// The affair a stored form describes.
pub(crate) fn affair_from_dto(dto: AffairDto) -> Result<Affair, String> {
    let draft = AffairDraft {
        id: AffairId::parse(&dto.id).map_err(|error| at_field("id", error))?,
        body: Body::new(&dto.body).map_err(|error| at_field("body", error))?,
        about: parse_set("about", &dto.about, SubjectId::parse)?,
        words: words_from_dto(&dto.words)?,
        refs: parse_set("refs", &dto.refs, AffairId::parse)?,
        at: time_from("at", &dto.at)?,
        on: dto
            .on
            .as_deref()
            .map(OccurredOn::parse)
            .transpose()
            .map_err(|error| at_field("on", error))?,
        sources: sources_from_dto(&dto.sources)?,
    };
    Affair::restore(draft).map_err(|error| error.to_string())
}

/// The stored form of a placement.
pub(crate) fn placement_to_dto(placement: &Placement) -> PlacementDto {
    PlacementDto {
        id: placement.id().to_string(),
        period: placement.period().to_string(),
        affair: placement.affair().to_string(),
        at: time_text::format(placement.at()),
    }
}

/// The placement a stored form describes.
pub(crate) fn placement_from_dto(dto: PlacementDto) -> Result<Placement, String> {
    Ok(Placement::new(
        PlacementId::parse(&dto.id).map_err(|error| at_field("id", error))?,
        PeriodId::parse(&dto.period).map_err(|error| at_field("period", error))?,
        AffairId::parse(&dto.affair).map_err(|error| at_field("affair", error))?,
        time_from("at", &dto.at)?,
    ))
}

/// The stored form of a version of a claim.
pub(crate) fn claim_to_dto(claim: &Claim) -> ClaimDto {
    let held = claim.held();
    let (state, into, reason) = match claim.state() {
        ClaimState::Current => ("current", None, None),
        ClaimState::Retired(retirement) => (
            "retired",
            Retirement::into(retirement).map(|id| id.to_string()),
            Some(retirement.reason().as_str().to_owned()),
        ),
    };
    let mut grounds = Vec::new();
    let mut pointers = Vec::new();
    for ground in held.grounds() {
        match ground {
            Ground::Affair(affair) => grounds.push(affair.to_string()),
            Ground::Pointer(pointer) => pointers.push(PointerDto {
                kind: pointer.kind().as_str().to_owned(),
                target: pointer.target().to_owned(),
            }),
        }
    }
    ClaimDto {
        id: claim.id().to_string(),
        version: claim.version().get(),
        at: time_text::format(claim.at()),
        state: state.to_owned(),
        into,
        reason,
        title: held.title().map(|title| title.as_str().to_owned()),
        about: strings(held.about()),
        classifications: strings(held.classifications()),
        tags: strings(claim.tags()),
        grounds,
        body: held.body().as_str().to_owned(),
        pointers,
    }
}

fn classification_from(text: &str) -> Result<Classification, String> {
    let (name, value) = text
        .split_once('=')
        .ok_or_else(|| format!("`{text}` is not written `name=value`"))?;
    let name = Label::new(name).map_err(|error| error.to_string())?;
    let value = Label::new(value).map_err(|error| error.to_string())?;
    Ok(Classification::new(name, value))
}

/// Why a current claim with a reason or a replacement is refused.
const CURRENT_WITH_RETIREMENT: &str =
    "a current claim has no `reason` and no `into`: remove them, or write `state = \"retired\"`";

/// Why a retired claim without a reason is refused.
const RETIRED_WITHOUT_REASON: &str = "a retired claim needs a `reason`: say why it was retired";

fn claim_state_from(dto: &ClaimDto) -> Result<ClaimState, String> {
    match (dto.state.as_str(), dto.reason.as_deref()) {
        ("current", None) if dto.into.is_none() => Ok(ClaimState::Current),
        ("current", _) => Err(CURRENT_WITH_RETIREMENT.to_owned()),
        ("retired", Some(reason)) => {
            let reason = Reason::new(reason).map_err(|error| at_field("reason", error))?;
            let into = dto
                .into
                .as_deref()
                .map(ClaimId::parse)
                .transpose()
                .map_err(|error| at_field("into", error))?;
            Ok(ClaimState::Retired(Retirement::new(reason, into)))
        }
        ("retired", None) => Err(RETIRED_WITHOUT_REASON.to_owned()),
        (other, _) => Err(format!(
            "`state` is `{other}`: write `current` or `retired`"
        )),
    }
}

fn held_from(dto: &ClaimDto) -> Result<Held, String> {
    let mut grounds = parse_set("grounds", &dto.grounds, |text| {
        AffairId::parse(text).map(Ground::Affair)
    })?;
    for pointer in &dto.pointers {
        let pointer = pointer_from("pointers", &pointer.kind, &pointer.target)?;
        grounds.insert(Ground::Pointer(pointer));
    }
    Held::new(
        parse_set("classifications", &dto.classifications, classification_from)?,
        parse_set("about", &dto.about, SubjectId::parse)?,
        dto.title
            .as_deref()
            .map(Title::new)
            .transpose()
            .map_err(|error| at_field("title", error))?,
        Body::new(&dto.body).map_err(|error| at_field("body", error))?,
        grounds,
    )
    .map_err(|error| error.to_string())
}

/// The version of a claim a stored form describes.
pub(crate) fn claim_from_dto(dto: ClaimDto) -> Result<Claim, String> {
    Claim::restore(
        ClaimId::parse(&dto.id).map_err(|error| at_field("id", error))?,
        version_from(dto.version)?,
        time_from("at", &dto.at)?,
        held_from(&dto)?,
        parse_set("tags", &dto.tags, Label::new)?,
        claim_state_from(&dto)?,
    )
    .map_err(|error| error.to_string())
}

/// The stored form of a version of a period.
pub(crate) fn period_to_dto(period: &Period) -> PeriodDto {
    PeriodDto {
        id: period.id().to_string(),
        version: period.version().get(),
        name: period.name().as_str().to_owned(),
        state: period.state().as_str().to_owned(),
        within: period.within().map(|id| id.to_string()),
        subjects: strings(period.subjects()),
        words: words_to_dto(period.words()),
    }
}

/// The version of a period a stored form describes.
pub(crate) fn period_from_dto(dto: PeriodDto) -> Result<Period, String> {
    Period::restore(
        PeriodId::parse(&dto.id).map_err(|error| at_field("id", error))?,
        version_from(dto.version)?,
        Name::new(&dto.name).map_err(|error| at_field("name", error))?,
        PeriodState::parse(&dto.state).map_err(|error| at_field("state", error))?,
        parse_set("subjects", &dto.subjects, SubjectId::parse)?,
        words_from_dto(&dto.words)?,
        dto.within
            .as_deref()
            .map(PeriodId::parse)
            .transpose()
            .map_err(|error| at_field("within", error))?,
    )
    .map_err(|error| error.to_string())
}

/// The stored form of a version of a subject.
pub(crate) fn subject_to_dto(subject: &Subject) -> SubjectDto {
    SubjectDto {
        id: subject.id().to_string(),
        version: subject.version().get(),
        name: subject.name().as_str().to_owned(),
        other_names: strings(subject.other_names()),
        marks: strings(subject.marks()),
    }
}

/// The version of a subject a stored form describes.
pub(crate) fn subject_from_dto(dto: SubjectDto) -> Result<Subject, String> {
    Subject::restore(
        SubjectId::parse(&dto.id).map_err(|error| at_field("id", error))?,
        version_from(dto.version)?,
        Name::new(&dto.name).map_err(|error| at_field("name", error))?,
        parse_set("other_names", &dto.other_names, Name::new)?,
        parse_set("marks", &dto.marks, Label::new)?,
    )
    .map_err(|error| error.to_string())
}

impl Record for Affair {
    const KIND: RecordKind = RecordKind::Affair;
    const DIR: &'static str = layout::AFFAIRS;
    type Dto = AffairDto;

    fn record_id(&self) -> String {
        self.id().to_string()
    }

    fn to_dto(&self) -> AffairDto {
        affair_to_dto(self)
    }

    fn from_dto(dto: AffairDto) -> Result<Affair, String> {
        affair_from_dto(dto)
    }
}

impl Record for Placement {
    const KIND: RecordKind = RecordKind::Placement;
    const DIR: &'static str = layout::PLACEMENTS;
    type Dto = PlacementDto;

    fn record_id(&self) -> String {
        self.id().to_string()
    }

    fn to_dto(&self) -> PlacementDto {
        placement_to_dto(self)
    }

    fn from_dto(dto: PlacementDto) -> Result<Placement, String> {
        placement_from_dto(dto)
    }
}

impl Stored for Claim {
    const DIR: &'static str = layout::CLAIMS;
    type Dto = ClaimDto;

    fn to_dto(&self) -> ClaimDto {
        claim_to_dto(self)
    }

    fn from_dto(dto: ClaimDto) -> Result<Claim, String> {
        claim_from_dto(dto)
    }
}

impl Stored for Period {
    const DIR: &'static str = layout::PERIODS;
    type Dto = PeriodDto;

    fn to_dto(&self) -> PeriodDto {
        period_to_dto(self)
    }

    fn from_dto(dto: PeriodDto) -> Result<Period, String> {
        period_from_dto(dto)
    }
}

impl Stored for Subject {
    const DIR: &'static str = layout::SUBJECTS;
    type Dto = SubjectDto;

    fn to_dto(&self) -> SubjectDto {
        subject_to_dto(self)
    }

    fn from_dto(dto: SubjectDto) -> Result<Subject, String> {
        subject_from_dto(dto)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::test_fixtures as fx;

    fn through_text<D: Serialize + DeserializeOwned>(dto: &D) -> D {
        decode(&encode(dto).unwrap()).unwrap()
    }

    #[test]
    fn affairs_round_trip() {
        for affair in fx::sample().affairs {
            let dto = affair_to_dto(&affair);
            assert_eq!(affair_from_dto(through_text(&dto)).unwrap(), affair);
        }
    }

    #[test]
    fn placements_round_trip() {
        for placement in fx::sample().placements {
            let dto = placement_to_dto(&placement);
            assert_eq!(placement_from_dto(through_text(&dto)).unwrap(), placement);
        }
    }

    #[test]
    fn claims_round_trip_current_and_retired() {
        let claims = fx::sample().claims;
        assert!(claims.iter().any(|claim| claim.state().is_current()));
        assert!(claims.iter().any(|claim| !claim.state().is_current()));
        for claim in claims {
            let dto = claim_to_dto(&claim);
            assert_eq!(claim_from_dto(through_text(&dto)).unwrap(), claim);
        }
    }

    #[test]
    fn periods_round_trip() {
        for period in fx::sample().periods {
            let dto = period_to_dto(&period);
            assert_eq!(period_from_dto(through_text(&dto)).unwrap(), period);
        }
    }

    #[test]
    fn subjects_round_trip() {
        for subject in fx::sample().subjects {
            let dto = subject_to_dto(&subject);
            assert_eq!(subject_from_dto(through_text(&dto)).unwrap(), subject);
        }
    }

    #[test]
    fn the_same_value_gives_the_same_text() {
        let first = encode(&claim_to_dto(&fx::claim_two_retired())).unwrap();
        let second = encode(&claim_to_dto(&fx::claim_two_retired())).unwrap();
        assert_eq!(first, second);
    }

    #[test]
    fn a_claim_state_must_be_consistent() {
        let current = claim_to_dto(&fx::sample().claims[0]);
        let mut with_reason = current.clone();
        with_reason.reason = Some("why".to_owned());
        assert!(
            claim_from_dto(with_reason)
                .unwrap_err()
                .contains("current claim")
        );
        let mut retired_without_reason = current.clone();
        retired_without_reason.state = "retired".to_owned();
        assert!(
            claim_from_dto(retired_without_reason)
                .unwrap_err()
                .contains("reason")
        );
        let mut unknown = current;
        unknown.state = "gone".to_owned();
        assert!(claim_from_dto(unknown).unwrap_err().contains("`state`"));
    }

    #[test]
    fn a_refused_string_names_its_field() {
        let mut dto = affair_to_dto(&fx::sample().affairs[0]);
        dto.about = vec!["not-an-id".to_owned()];
        assert!(affair_from_dto(dto).unwrap_err().starts_with("`about`"));
        let mut dto = subject_to_dto(&fx::sample().subjects[0]);
        dto.version = 0;
        assert!(subject_from_dto(dto).unwrap_err().starts_with("`version`"));
        let mut dto = placement_to_dto(&fx::sample().placements[0]);
        dto.at = "yesterday".to_owned();
        assert!(placement_from_dto(dto).unwrap_err().starts_with("`at`"));
    }

    #[test]
    fn unknown_keys_and_conflict_markers_are_reasons() {
        let text = encode(&subject_to_dto(&fx::sample().subjects[0])).unwrap();
        let extra = format!("{text}colour = \"red\"\n");
        assert!(decode::<SubjectDto>(&extra).unwrap_err().contains("colour"));
        let conflicted = format!("<<<<<<< ours\n{text}=======\n{text}>>>>>>> theirs\n");
        assert!(
            decode::<SubjectDto>(&conflicted)
                .unwrap_err()
                .contains("conflict")
        );
    }
}
