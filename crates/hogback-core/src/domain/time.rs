//! The time a record was written, the day something happened, and the
//! reading order.
//!
//! Two facts about time are kept apart, as two types that cannot stand in for
//! each other:
//!
//! - [`Timestamp`]: when a record was written, to the millisecond, in UTC. It
//!   comes from outside as a value; the domain never reads a clock.
//! - [`OccurredOn`]: the day something happened, in the writer's words. A
//!   writer often knows it only roughly, so it takes these forms, a subset of
//!   EDTF:
//!
//! ```text
//!  2026            a year                    ┐
//!  2026-12         a year and month          │ each may end in `~`:
//!  2026-12-13      a day                     ┘ approximate (2026-12~)
//!  2026-11/2026-12-03   a span from one of those to another
//!
//!  earliest()  latest()      the first and last day the form can mean
//!  2026     -> 2026-01-01 .. 2026-12-31
//!  2026-02  -> 2026-02-01 .. 2026-02-28
//!  A/B      -> earliest(A) .. latest(B)
//! ```
//!
//! No rule here compares a time with the clock.
//!
//! # Reading order
//!
//! Affairs are read in the order of [`ReadingKey`], made by [`reading_key`]:
//!
//! ```text
//!  1. the earliest day the affair can mean (OccurredOn::earliest);
//!     an affair that says no day is ordered by the UTC day it was written
//!  2. then the time it was written (Timestamp)
//!  3. then the id value: an id made in a later millisecond sorts later;
//!     within one millisecond the order is fixed but arbitrary
//! ```
//!
//! The order is total and depends only on the records, so it is the same after
//! two copies of a ledger are brought together. Approximation does not move a
//! form: `2026-12~` sorts as `2026-12`, and a span sorts by its start.
//!
//! # Invariants
//!
//! - A [`Timestamp`] lies between the Unix epoch and the last millisecond of
//!   the year 9999, so its day is always a valid [`Day`].
//! - [`Year`], [`YearMonth`] and [`Day`] are valid Gregorian dates in the years
//!   1 to 9999.
//! - A span does not start after it ends: the first day its start can mean is
//!   not after the last day its end can mean.
//!
//! # Errors
//!
//! - [`TimeError::TimestampOutOfRange`]: milliseconds before the Unix epoch or
//!   after the year 9999. Pass a time between those.
//! - [`TimeError::YearOutOfRange`], [`TimeError::MonthOutOfRange`],
//!   [`TimeError::DayOutOfRange`]: no such date in the Gregorian calendar of
//!   the years 1 to 9999. Correct the date.
//! - [`TimeError::Malformed`]: the text is not one of the forms above. Write it
//!   as one of them.
//! - [`TimeError::SpanReversed`]: the start of a span is after its end. Swap
//!   them.

use std::fmt;

use thiserror::Error;

/// Why a time or a date was refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TimeError {
    /// The milliseconds lie before the Unix epoch or after the year 9999.
    #[error(
        "{millis} milliseconds is not a time of writing: pass a value from 0 (the Unix epoch) \
         to {max} (the end of the year 9999)",
        max = Timestamp::MAX_MILLIS
    )]
    TimestampOutOfRange {
        /// The milliseconds given.
        millis: i64,
    },
    /// The year is outside 1 to 9999.
    #[error("year {year} is out of range: write a year from 1 to 9999")]
    YearOutOfRange {
        /// The year given.
        year: i32,
    },
    /// The month is outside 1 to 12.
    #[error("month {month} of year {year} does not exist: write a month from 1 to 12")]
    MonthOutOfRange {
        /// The year given.
        year: i32,
        /// The month given.
        month: u8,
    },
    /// The day does not exist in that month.
    #[error("day {day} does not exist in {year:04}-{month:02}: correct the day of the month")]
    DayOutOfRange {
        /// The year given.
        year: i32,
        /// The month given.
        month: u8,
        /// The day given.
        day: u8,
    },
    /// The text is not one of the accepted forms of a day.
    #[error(
        "`{text}` is not a day in an accepted form: write `2026`, `2026-12` or `2026-12-13`, \
         optionally followed by `~`, or two of those joined by `/` for a span"
    )]
    Malformed {
        /// The text given.
        text: String,
    },
    /// The start of a span is after its end.
    #[error("the span {from}/{to} starts after it ends: put the earlier point first")]
    SpanReversed {
        /// The start given.
        from: Moment,
        /// The end given.
        to: Moment,
    },
}

const MILLIS_PER_DAY: i64 = 86_400_000;

/// When a record was written: milliseconds since the Unix epoch, UTC.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(i64);

impl Timestamp {
    /// The last millisecond of the year 9999, the latest time accepted.
    pub const MAX_MILLIS: i64 = 253_402_300_799_999;

    /// The Unix epoch, the earliest time accepted.
    pub const EPOCH: Timestamp = Timestamp(0);

    /// The last millisecond of the year 9999, the latest time accepted.
    pub const MAX: Timestamp = Timestamp(Self::MAX_MILLIS);

    /// Checks milliseconds since the Unix epoch.
    ///
    /// # Errors
    ///
    /// [`TimeError::TimestampOutOfRange`] when `ms` is negative or after
    /// [`Timestamp::MAX_MILLIS`].
    pub fn from_millis(ms: i64) -> Result<Timestamp, TimeError> {
        if (0..=Self::MAX_MILLIS).contains(&ms) {
            Ok(Timestamp(ms))
        } else {
            Err(TimeError::TimestampOutOfRange { millis: ms })
        }
    }

    /// Milliseconds since the Unix epoch.
    #[must_use]
    pub const fn as_millis(self) -> i64 {
        self.0
    }

    /// The UTC calendar day this time falls on.
    #[must_use]
    pub fn day(self) -> Day {
        civil_from_days(self.0.div_euclid(MILLIS_PER_DAY))
    }
}

/// The civil date of a count of days since 1970-01-01 (proleptic Gregorian).
///
/// Only called with the days of a valid [`Timestamp`], so the year lies in
/// 1970..=9999 and every narrowing cast below keeps its value.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn civil_from_days(days: i64) -> Day {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    Day {
        year: year as i32,
        month: month as u8,
        day: day as u8,
    }
}

fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// A year of the Gregorian calendar, 1 to 9999.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Year(i32);

impl Year {
    /// Checks a year.
    ///
    /// # Errors
    ///
    /// [`TimeError::YearOutOfRange`] outside 1 to 9999.
    pub fn new(year: i32) -> Result<Year, TimeError> {
        if (1..=9999).contains(&year) {
            Ok(Year(year))
        } else {
            Err(TimeError::YearOutOfRange { year })
        }
    }

    /// The year.
    #[must_use]
    pub const fn get(self) -> i32 {
        self.0
    }

    fn earliest(self) -> Day {
        Day {
            year: self.0,
            month: 1,
            day: 1,
        }
    }

    fn latest(self) -> Day {
        Day {
            year: self.0,
            month: 12,
            day: 31,
        }
    }
}

impl fmt::Display for Year {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}", self.0)
    }
}

/// A month of a year.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct YearMonth {
    year: i32,
    month: u8,
}

impl YearMonth {
    /// Checks a year and a month.
    ///
    /// # Errors
    ///
    /// [`TimeError::YearOutOfRange`] or [`TimeError::MonthOutOfRange`].
    pub fn new(year: i32, month: u8) -> Result<YearMonth, TimeError> {
        Year::new(year)?;
        if (1..=12).contains(&month) {
            Ok(YearMonth { year, month })
        } else {
            Err(TimeError::MonthOutOfRange { year, month })
        }
    }

    /// The year.
    #[must_use]
    pub const fn year(self) -> i32 {
        self.year
    }

    /// The month, 1 to 12.
    #[must_use]
    pub const fn month(self) -> u8 {
        self.month
    }

    fn earliest(self) -> Day {
        Day {
            year: self.year,
            month: self.month,
            day: 1,
        }
    }

    fn latest(self) -> Day {
        Day {
            year: self.year,
            month: self.month,
            day: days_in_month(self.year, self.month),
        }
    }
}

impl fmt::Display for YearMonth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}", self.year, self.month)
    }
}

/// A valid date of the Gregorian calendar. Ordered by date.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day {
    year: i32,
    month: u8,
    day: u8,
}

impl Day {
    /// Checks a date.
    ///
    /// # Errors
    ///
    /// [`TimeError::YearOutOfRange`], [`TimeError::MonthOutOfRange`] or
    /// [`TimeError::DayOutOfRange`].
    pub fn new(year: i32, month: u8, day: u8) -> Result<Day, TimeError> {
        YearMonth::new(year, month)?;
        if (1..=days_in_month(year, month)).contains(&day) {
            Ok(Day { year, month, day })
        } else {
            Err(TimeError::DayOutOfRange { year, month, day })
        }
    }

    /// The year.
    #[must_use]
    pub const fn year(self) -> i32 {
        self.year
    }

    /// The month, 1 to 12.
    #[must_use]
    pub const fn month(self) -> u8 {
        self.month
    }

    /// The day of the month, from 1.
    #[must_use]
    pub const fn day(self) -> u8 {
        self.day
    }
}

impl fmt::Display for Day {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// How precisely a [`Moment`] is known.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Precision {
    /// Only the year.
    Year(Year),
    /// The year and the month.
    YearMonth(YearMonth),
    /// The day.
    Day(Day),
}

impl Precision {
    fn earliest(self) -> Day {
        match self {
            Self::Year(year) => year.earliest(),
            Self::YearMonth(month) => month.earliest(),
            Self::Day(day) => day,
        }
    }

    fn latest(self) -> Day {
        match self {
            Self::Year(year) => year.latest(),
            Self::YearMonth(month) => month.latest(),
            Self::Day(day) => day,
        }
    }
}

impl fmt::Display for Precision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Year(year) => write!(f, "{year}"),
            Self::YearMonth(month) => write!(f, "{month}"),
            Self::Day(day) => write!(f, "{day}"),
        }
    }
}

/// One point of an [`OccurredOn`]: a year, a month or a day, maybe
/// approximate.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Moment {
    precision: Precision,
    approximate: bool,
}

impl Moment {
    /// Makes a point; `approximate` marks it as "around then".
    #[must_use]
    pub const fn new(precision: Precision, approximate: bool) -> Moment {
        Moment {
            precision,
            approximate,
        }
    }

    /// How precisely the point is known.
    #[must_use]
    pub const fn precision(self) -> Precision {
        self.precision
    }

    /// Whether the point is approximate.
    #[must_use]
    pub const fn is_approximate(self) -> bool {
        self.approximate
    }

    /// The first day the point can mean.
    #[must_use]
    pub fn earliest(self) -> Day {
        self.precision.earliest()
    }

    /// The last day the point can mean.
    #[must_use]
    pub fn latest(self) -> Day {
        self.precision.latest()
    }
}

impl fmt::Display for Moment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.precision)?;
        if self.approximate {
            f.write_str("~")?;
        }
        Ok(())
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
enum Form {
    At(Moment),
    Span { from: Moment, to: Moment },
}

/// The day something happened, in the writer's words: one [`Moment`], or a
/// span from one to another. The forms are listed in the
/// [module doc](crate::domain::time).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct OccurredOn(Form);

impl OccurredOn {
    /// A single point.
    #[must_use]
    pub const fn at(moment: Moment) -> OccurredOn {
        OccurredOn(Form::At(moment))
    }

    /// A span from `from` to `to`.
    ///
    /// # Errors
    ///
    /// [`TimeError::SpanReversed`] when the first day `from` can mean is after
    /// the last day `to` can mean.
    pub fn span(from: Moment, to: Moment) -> Result<OccurredOn, TimeError> {
        if from.earliest() > to.latest() {
            return Err(TimeError::SpanReversed { from, to });
        }
        Ok(OccurredOn(Form::Span { from, to }))
    }

    /// Reads the notation of the [module doc](crate::domain::time), such as
    /// `2026-12~` or `2026-11/2026-12-03`. Surrounding whitespace is ignored.
    ///
    /// # Errors
    ///
    /// [`TimeError::Malformed`] for a text in no accepted form, a date error
    /// for a date that does not exist, or [`TimeError::SpanReversed`].
    pub fn parse(text: &str) -> Result<OccurredOn, TimeError> {
        let whole = text.trim();
        match whole.split_once('/') {
            None => parse_moment(whole, whole).map(OccurredOn::at),
            Some((from, to)) => {
                OccurredOn::span(parse_moment(from, whole)?, parse_moment(to, whole)?)
            }
        }
    }

    /// The point, or the start of the span.
    #[must_use]
    pub const fn start(&self) -> Moment {
        match self.0 {
            Form::At(moment) | Form::Span { from: moment, .. } => moment,
        }
    }

    /// The end of the span; `None` for a single point.
    #[must_use]
    pub const fn end(&self) -> Option<Moment> {
        match self.0 {
            Form::At(_) => None,
            Form::Span { to, .. } => Some(to),
        }
    }

    /// The first day the form can mean.
    #[must_use]
    pub fn earliest(&self) -> Day {
        self.start().earliest()
    }

    /// The last day the form can mean.
    #[must_use]
    pub fn latest(&self) -> Day {
        match self.end() {
            Some(to) => to.latest(),
            None => self.start().latest(),
        }
    }
}

impl fmt::Display for OccurredOn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Form::At(moment) => write!(f, "{moment}"),
            Form::Span { from, to } => write!(f, "{from}/{to}"),
        }
    }
}

/// The value of one ASCII digit.
fn digit(byte: u8) -> Option<u8> {
    if byte.is_ascii_digit() {
        Some(byte - b'0')
    } else {
        None
    }
}

/// Reads a year: exactly four ASCII digits.
fn year_digits(piece: &str) -> Option<i32> {
    if piece.len() != 4 {
        return None;
    }
    // At most 9999, so it fits.
    piece
        .bytes()
        .try_fold(0_i32, |value, byte| Some(value * 10 + i32::from(digit(byte)?)))
}

/// Reads a month or a day: exactly two ASCII digits.
fn two_digits(piece: &str) -> Option<u8> {
    if piece.len() != 2 {
        return None;
    }
    // At most 99, so it fits.
    piece
        .bytes()
        .try_fold(0_u8, |value, byte| Some(value * 10 + digit(byte)?))
}

fn parse_moment(part: &str, whole: &str) -> Result<Moment, TimeError> {
    let malformed = || TimeError::Malformed {
        text: whole.to_owned(),
    };
    let (date, approximate) = match part.strip_suffix('~') {
        Some(rest) => (rest, true),
        None => (part, false),
    };
    let mut pieces = date.split('-');
    let year = pieces
        .next()
        .and_then(year_digits)
        .ok_or_else(malformed)?;
    let part_of_date = |piece: Option<&str>| match piece {
        None => Ok(None),
        Some(piece) => two_digits(piece).map(Some).ok_or_else(malformed),
    };
    let month = part_of_date(pieces.next())?;
    let day = part_of_date(pieces.next())?;
    if pieces.next().is_some() {
        return Err(malformed());
    }
    let precision = match (month, day) {
        (Some(month), Some(day)) => Precision::Day(Day::new(year, month, day)?),
        (Some(month), None) => Precision::YearMonth(YearMonth::new(year, month)?),
        (None, _) => Precision::Year(Year::new(year)?),
    };
    Ok(Moment::new(precision, approximate))
}

/// The position of an affair in the reading order. Compares by day, then by
/// time of writing, then by id value (see the
/// [module doc](crate::domain::time#reading-order)).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ReadingKey {
    day: Day,
    at: Timestamp,
    id: u128,
}

impl ReadingKey {
    /// The day the key orders by first.
    #[must_use]
    pub const fn day(self) -> Day {
        self.day
    }
}

/// The reading-order key of a record: the earliest day of `on` (or, when it is
/// absent, the UTC day of `at`), then `at`, then `id_value`.
#[must_use]
pub fn reading_key(on: Option<&OccurredOn>, at: Timestamp, id_value: u128) -> ReadingKey {
    let day = on.map_or_else(|| at.day(), OccurredOn::earliest);
    ReadingKey {
        day,
        at,
        id: id_value,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(year: i32, month: u8, d: u8) -> Day {
        Day::new(year, month, d).unwrap()
    }

    #[test]
    fn timestamp_range() {
        assert_eq!(Timestamp::from_millis(0).unwrap().as_millis(), 0);
        assert!(Timestamp::from_millis(Timestamp::MAX_MILLIS).is_ok());
        assert_eq!(
            Timestamp::from_millis(-1),
            Err(TimeError::TimestampOutOfRange { millis: -1 })
        );
        assert!(Timestamp::from_millis(Timestamp::MAX_MILLIS + 1).is_err());
        assert_eq!(Timestamp::EPOCH, Timestamp::from_millis(0).unwrap());
        assert_eq!(
            Timestamp::MAX,
            Timestamp::from_millis(Timestamp::MAX_MILLIS).unwrap()
        );
    }

    #[test]
    fn timestamp_day_is_utc_civil_date() {
        assert_eq!(Timestamp::from_millis(0).unwrap().day(), day(1970, 1, 1));
        let december = Timestamp::from_millis(1_797_120_000_000).unwrap();
        assert_eq!(december.day(), day(2026, 12, 13));
        let before = Timestamp::from_millis(1_797_120_000_000 - 1).unwrap();
        assert_eq!(before.day(), day(2026, 12, 12));
        let leap = Timestamp::from_millis(951_782_400_000).unwrap();
        assert_eq!(leap.day(), day(2000, 2, 29));
        let last = Timestamp::from_millis(Timestamp::MAX_MILLIS).unwrap();
        assert_eq!(last.day(), day(9999, 12, 31));
    }

    #[test]
    fn calendar_checks() {
        assert!(Day::new(2024, 2, 29).is_ok());
        assert_eq!(
            Day::new(2026, 2, 29),
            Err(TimeError::DayOutOfRange {
                year: 2026,
                month: 2,
                day: 29
            })
        );
        assert!(Day::new(1900, 2, 29).is_err());
        assert!(Day::new(2000, 2, 29).is_ok());
        assert!(Day::new(2026, 4, 31).is_err());
        assert!(Day::new(2026, 1, 0).is_err());
        assert_eq!(
            YearMonth::new(2026, 13),
            Err(TimeError::MonthOutOfRange {
                year: 2026,
                month: 13
            })
        );
        assert_eq!(Year::new(0), Err(TimeError::YearOutOfRange { year: 0 }));
        assert!(Year::new(10_000).is_err());
        assert_eq!(Year::new(9999).unwrap().get(), 9999);
        let d = day(2026, 12, 13);
        assert_eq!((d.year(), d.month(), d.day()), (2026, 12, 13));
    }

    #[test]
    fn parse_and_display_round_trip() {
        for text in [
            "2026",
            "2026-12",
            "2026-12-13",
            "2026~",
            "2026-12~",
            "2026-12-13~",
            "2026-11/2026-12-03",
            "2025~/2026-02",
            "0001-01-01",
        ] {
            assert_eq!(OccurredOn::parse(text).unwrap().to_string(), text, "{text}");
        }
    }

    #[test]
    fn parse_refuses_other_forms() {
        for text in [
            "",
            "26",
            "2026-1",
            "2026-12-1",
            "2026/12/13",
            "2026-12-13-01",
            "~2026",
            "2026~~",
            "2026-12-13T10:00",
            "a/b",
            "2026/",
            "/2026",
            "+2026",
            "2026-",
        ] {
            assert!(
                matches!(OccurredOn::parse(text), Err(TimeError::Malformed { .. })),
                "{text}"
            );
        }
    }

    #[test]
    fn parse_refuses_impossible_dates() {
        assert!(matches!(
            OccurredOn::parse("2026-02-30"),
            Err(TimeError::DayOutOfRange { .. })
        ));
        assert!(matches!(
            OccurredOn::parse("2026-00"),
            Err(TimeError::MonthOutOfRange { .. })
        ));
        assert!(matches!(
            OccurredOn::parse("0000"),
            Err(TimeError::YearOutOfRange { .. })
        ));
    }

    #[test]
    fn span_must_not_start_after_it_ends() {
        assert!(matches!(
            OccurredOn::parse("2026-12-05/2026-12-03"),
            Err(TimeError::SpanReversed { .. })
        ));
        assert!(OccurredOn::parse("2026-12/2026-12-03").is_ok());
        assert!(OccurredOn::parse("2026/2026").is_ok());
    }

    #[test]
    fn earliest_and_latest() {
        let year = OccurredOn::parse("2026").unwrap();
        assert_eq!(year.earliest(), day(2026, 1, 1));
        assert_eq!(year.latest(), day(2026, 12, 31));
        let february = OccurredOn::parse("2024-02~").unwrap();
        assert_eq!(february.earliest(), day(2024, 2, 1));
        assert_eq!(february.latest(), day(2024, 2, 29));
        assert!(february.start().is_approximate());
        assert_eq!(february.end(), None);
        let span = OccurredOn::parse("2026-11/2026-12-03").unwrap();
        assert_eq!(span.earliest(), day(2026, 11, 1));
        assert_eq!(span.latest(), day(2026, 12, 3));
        assert!(span.end().is_some());
    }

    #[test]
    fn reading_order() {
        let early = Timestamp::from_millis(1_000).unwrap();
        let late = Timestamp::from_millis(2_000).unwrap();
        let on = OccurredOn::parse("1969").unwrap();
        // A said day earlier than the day of writing comes first, whatever
        // the time of writing.
        assert!(reading_key(Some(&on), late, 9) < reading_key(None, early, 1));
        let later = OccurredOn::parse("2020").unwrap();
        assert!(reading_key(None, late, 9) < reading_key(Some(&later), early, 1));
        // With no day, the day of writing counts; then the time; then the id.
        assert!(reading_key(None, early, 9) < reading_key(None, late, 1));
        assert!(reading_key(None, early, 1) < reading_key(None, early, 2));
        // An approximate form sorts as the exact one.
        let rough = OccurredOn::parse("1969~").unwrap();
        assert_eq!(
            reading_key(Some(&rough), early, 1),
            reading_key(Some(&on), early, 1)
        );
        assert_eq!(reading_key(None, early, 1).day(), day(1970, 1, 1));
    }
}
