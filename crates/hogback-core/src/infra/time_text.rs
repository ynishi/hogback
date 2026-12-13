//! The time of writing as text: RFC 3339 in UTC, to the millisecond.
//!
//! A [`Timestamp`] is stored as `2026-12-13T04:05:06.789Z`. The text is made
//! and read by arithmetic on the proleptic Gregorian calendar, with no time
//! library, so its form cannot drift with a dependency.
//!
//! ```text
//!  write:  Timestamp ──format──> "2026-12-13T04:05:06.789Z"   (always 24 characters)
//!  read:   "2026-12-13T04:05:06.789Z" ──parse──> Timestamp
//!          "2026-12-13T04:05:06Z"     ──parse──> Timestamp     (milliseconds 0)
//! ```
//!
//! # Invariants
//!
//! - [`format()`] always writes the milliseconds and the `Z`, so the same time
//!   always gives the same text, and `parse(&format(ts)) == Ok(ts)`.
//! - [`parse()`] accepts UTC only, written `Z`: an offset such as `+09:00`, a
//!   lowercase `z` or `t`, a space in place of `T`, a leap second (`:60`) and
//!   fractions of other than three digits are refused, so one time has one
//!   accepted text besides the form without milliseconds.
//!
//! # Errors
//!
//! - [`TimeTextError::Malformed`]: the text is not in the form above. Write it
//!   as `YYYY-MM-DDTHH:MM:SS.mmmZ`.
//! - [`TimeTextError::OutOfRange`]: the text is well formed but names a date
//!   that does not exist, or a time before the Unix epoch or after the year
//!   9999. Correct the date.

use thiserror::Error;

use crate::domain::{Day, TimeError, Timestamp};

/// Why a text is not a time of writing.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TimeTextError {
    /// The text is not `YYYY-MM-DDTHH:MM:SS.mmmZ` (the milliseconds may be left
    /// out).
    #[error(
        "`{text}` is not a time of writing: write it in UTC as `YYYY-MM-DDTHH:MM:SS.mmmZ`, \
         such as `2026-12-13T04:05:06.789Z`"
    )]
    Malformed {
        /// The text given.
        text: String,
    },
    /// The text is well formed, but the date does not exist or the time lies
    /// outside the range a [`Timestamp`] takes.
    #[error("`{text}` is not a time of writing: {source}")]
    OutOfRange {
        /// The text given.
        text: String,
        /// What the domain refused.
        #[source]
        source: TimeError,
    },
}

const MILLIS_PER_SECOND: i64 = 1_000;
const MILLIS_PER_MINUTE: i64 = 60 * MILLIS_PER_SECOND;
const MILLIS_PER_HOUR: i64 = 60 * MILLIS_PER_MINUTE;
const MILLIS_PER_DAY: i64 = 24 * MILLIS_PER_HOUR;

/// Writes `ts` as RFC 3339 UTC text with milliseconds, such as
/// `2026-12-13T04:05:06.789Z`.
#[must_use]
pub fn format(ts: Timestamp) -> String {
    let within_day = ts.as_millis().rem_euclid(MILLIS_PER_DAY);
    let hours = within_day / MILLIS_PER_HOUR;
    let minutes = within_day % MILLIS_PER_HOUR / MILLIS_PER_MINUTE;
    let seconds = within_day % MILLIS_PER_MINUTE / MILLIS_PER_SECOND;
    let millis = within_day % MILLIS_PER_SECOND;
    format!(
        "{}T{hours:02}:{minutes:02}:{seconds:02}.{millis:03}Z",
        ts.day()
    )
}

/// Reads RFC 3339 UTC text, `YYYY-MM-DDTHH:MM:SS.mmmZ` or
/// `YYYY-MM-DDTHH:MM:SSZ`.
///
/// # Errors
///
/// [`TimeTextError::Malformed`] for any other form, and
/// [`TimeTextError::OutOfRange`] for a date that does not exist or a time a
/// [`Timestamp`] does not take.
pub fn parse(text: &str) -> Result<Timestamp, TimeTextError> {
    let fields = Fields::read(text).ok_or_else(|| TimeTextError::Malformed {
        text: text.to_owned(),
    })?;
    let out_of_range = |source: TimeError| TimeTextError::OutOfRange {
        text: text.to_owned(),
        source,
    };
    let day = Day::new(fields.year, fields.month, fields.day).map_err(out_of_range)?;
    let millis = days_from_civil(day) * MILLIS_PER_DAY
        + fields.hour * MILLIS_PER_HOUR
        + fields.minute * MILLIS_PER_MINUTE
        + fields.second * MILLIS_PER_SECOND
        + fields.milli;
    Timestamp::from_millis(millis).map_err(out_of_range)
}

/// The numbers of a well-formed text, before the calendar is consulted.
struct Fields {
    year: i32,
    month: u8,
    day: u8,
    hour: i64,
    minute: i64,
    second: i64,
    milli: i64,
}

impl Fields {
    /// Reads the fields; `None` when the text is not in the accepted form or a
    /// clock field is out of its range.
    fn read(text: &str) -> Option<Fields> {
        let (head, milli) = match text.len() {
            20 => (text.strip_suffix('Z')?, 0),
            24 => {
                let rest = text.strip_suffix('Z')?;
                let (head, fraction) = rest.split_at_checked(19)?;
                (head, i64::from(digits(fraction.strip_prefix('.')?, 3)?))
            }
            _ => return None,
        };
        let separators = [(4, b'-'), (7, b'-'), (10, b'T'), (13, b':'), (16, b':')];
        let bytes = head.as_bytes();
        if bytes.len() != 19
            || separators
                .iter()
                .any(|&(at, expected)| bytes.get(at) != Some(&expected))
        {
            return None;
        }
        let fields = Fields {
            year: i32::from(digits(head.get(0..4)?, 4)?),
            month: two_digits(head.get(5..7)?)?,
            day: two_digits(head.get(8..10)?)?,
            hour: i64::from(two_digits(head.get(11..13)?)?),
            minute: i64::from(two_digits(head.get(14..16)?)?),
            second: i64::from(two_digits(head.get(17..19)?)?),
            milli,
        };
        (fields.hour < 24 && fields.minute < 60 && fields.second < 60).then_some(fields)
    }
}

/// Reads exactly `len` ASCII digits, `len` at most 4.
fn digits(piece: &str, len: usize) -> Option<u16> {
    if len > 4 || piece.len() != len || !piece.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(
        piece
            .bytes()
            .fold(0_u16, |acc, b| acc * 10 + u16::from(b - b'0')),
    )
}

/// Reads exactly two ASCII digits.
fn two_digits(piece: &str) -> Option<u8> {
    match piece.as_bytes() {
        [tens, ones] if tens.is_ascii_digit() && ones.is_ascii_digit() => {
            Some((tens - b'0') * 10 + (ones - b'0'))
        }
        _ => None,
    }
}

/// Days from 1970-01-01 to `day` (negative before it), proleptic Gregorian.
fn days_from_civil(day: Day) -> i64 {
    let month = i64::from(day.month());
    let year = i64::from(day.year()) - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let shifted_month = (month + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5 + i64::from(day.day()) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(ms: i64) -> Timestamp {
        Timestamp::from_millis(ms).unwrap()
    }

    #[test]
    fn formats_with_milliseconds_and_z() {
        assert_eq!(format(ts(0)), "1970-01-01T00:00:00.000Z");
        assert_eq!(
            format(ts(1_797_120_000_000 + 4 * 3_600_000 + 5 * 60_000 + 6_789)),
            "2026-12-13T04:05:06.789Z"
        );
        assert_eq!(
            format(ts(Timestamp::MAX_MILLIS)),
            "9999-12-31T23:59:59.999Z"
        );
    }

    #[test]
    fn parses_what_it_formats() {
        for ms in [
            0,
            1,
            999,
            86_399_999,
            86_400_000,
            951_782_400_000,
            1_797_120_000_000,
            1_797_134_706_789,
            Timestamp::MAX_MILLIS,
        ] {
            assert_eq!(parse(&format(ts(ms))), Ok(ts(ms)), "{ms}");
        }
    }

    #[test]
    fn milliseconds_may_be_left_out() {
        assert_eq!(parse("2026-12-13T00:00:00Z"), Ok(ts(1_797_120_000_000)));
        assert_eq!(parse("2000-02-29T00:00:00Z"), Ok(ts(951_782_400_000)));
    }

    #[test]
    fn other_forms_are_malformed() {
        for text in [
            "",
            "2026-12-13",
            "2026-12-13T04:05:06.789",
            "2026-12-13T04:05:06.789+00:00",
            "2026-12-13T04:05:06.789z",
            "2026-12-13t04:05:06.789Z",
            "2026-12-13 04:05:06.789Z",
            "2026-12-13T04:05:06.78Z",
            "2026-12-13T04:05:06.7890Z",
            "2026-12-13T04:05:60.000Z",
            "2026-12-13T24:00:00.000Z",
            "2026-12-13T04:60:00.000Z",
            "2026-1-13T04:05:06.789ZZ",
            "+026-12-13T04:05:06.789Z",
            "2026-12-13T04:05:06,789Z",
        ] {
            assert!(
                matches!(parse(text), Err(TimeTextError::Malformed { .. })),
                "{text}"
            );
        }
    }

    #[test]
    fn impossible_dates_and_times_out_of_range_are_refused() {
        for text in [
            "2026-02-30T00:00:00.000Z",
            "2026-13-01T00:00:00.000Z",
            "1969-12-31T23:59:59.999Z",
            "0000-01-01T00:00:00.000Z",
        ] {
            assert!(
                matches!(parse(text), Err(TimeTextError::OutOfRange { .. })),
                "{text}"
            );
        }
    }
}
