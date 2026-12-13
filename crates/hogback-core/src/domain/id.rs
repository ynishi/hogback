//! Identities of affairs, claims, periods, subjects and placements.
//!
//! Each kind of id is a type of its own, so an id of one kind cannot be passed
//! where another kind is expected. Every id holds a 128-bit value.
//!
//! The domain never makes an id: it is given one as a value. Ids are UUID v7
//! values made outside, and the domain checks only their form. A UUID v7
//! starts with the millisecond it was made and ends in random bits, so two
//! copies of a ledger that make ids independently do not collide. Ids compare
//! by their 128-bit value: an id made in a later millisecond sorts later, and
//! within one millisecond the order is fixed but arbitrary.
//!
//! An [`IdPrefix`] is the start of an id, as a person types it to name an item
//! without the whole id: it matches every id whose canonical text begins with
//! the same digits.
//!
//! ```text
//!  "0190f2a4-7b1c-7d3e-8f00-0123456789ab"
//!        │ parse                    ▲ Display
//!        ▼                          │
//!   AffairId / ClaimId / PeriodId / SubjectId / PlacementId   (u128 inside)
//!        ▲ from_u128                │ as_u128
//!        │                          ▼
//!                       u128
//! ```
//!
//! # Invariants
//!
//! - The text form of an id is the canonical one only: 32 lowercase
//!   hexadecimal digits in groups of 8-4-4-4-12, separated by `-`.
//!   [`Display`](std::fmt::Display) prints that form, and parsing what it prints
//!   gives the same id back.
//! - An [`IdPrefix`] has 8 to 32 lowercase hexadecimal digits. It may hold a
//!   `-` only where the canonical form has one (after the 8th, 12th, 16th and
//!   20th digit), and the hyphens are ignored when it is matched.
//!
//! # Errors
//!
//! - [`IdError::Malformed`]: the text is not in the canonical form. Write it as
//!   32 lowercase hexadecimal digits grouped 8-4-4-4-12 with `-` between the
//!   groups; uppercase digits and braces are refused.
//! - [`IdError::BadPrefix`]: the text is not the start of an id. Write at
//!   least 8 of its first lowercase hexadecimal digits, with `-` only where the
//!   id has one.

use std::fmt;

use thiserror::Error;

/// Why a text is not an id.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum IdError {
    /// The text is not the canonical 8-4-4-4-12 lowercase hexadecimal form.
    #[error(
        "`{text}` is not an id: write 32 lowercase hexadecimal digits grouped 8-4-4-4-12 \
         with `-` between the groups, such as `0190f2a4-7b1c-7d3e-8f00-0123456789ab`"
    )]
    Malformed {
        /// The text that was given.
        text: String,
    },
    /// The text is not the start of an id.
    #[error(
        "`{text}` is not the start of an id: write at least 8 of its first lowercase \
         hexadecimal digits, with `-` only where the id has one, such as `0190f2a4-7b1c`"
    )]
    BadPrefix {
        /// The text that was given.
        text: String,
    },
}

/// Positions of the hyphens in the canonical form.
const HYPHENS: [usize; 4] = [8, 13, 18, 23];

/// Length of the canonical form.
const CANONICAL_LEN: usize = 36;

fn parse_canonical(text: &str) -> Result<u128, IdError> {
    let malformed = || IdError::Malformed {
        text: text.to_owned(),
    };
    if text.len() != CANONICAL_LEN {
        return Err(malformed());
    }
    let mut value: u128 = 0;
    for (index, byte) in text.bytes().enumerate() {
        if HYPHENS.contains(&index) {
            if byte != b'-' {
                return Err(malformed());
            }
            continue;
        }
        let digit = match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            _ => return Err(malformed()),
        };
        value = (value << 4) | u128::from(digit);
    }
    Ok(value)
}

fn write_canonical(value: u128, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(
        f,
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        value >> 96,
        (value >> 80) & 0xffff,
        (value >> 64) & 0xffff,
        (value >> 48) & 0xffff,
        value & 0xffff_ffff_ffff
    )
}

/// The fewest digits an [`IdPrefix`] has.
const MIN_PREFIX_DIGITS: u32 = 8;

/// The digits of a whole id.
const ID_DIGITS: u32 = 32;

/// The counts of digits after which the canonical form has a `-`.
const HYPHEN_AFTER: [u32; 4] = [8, 12, 16, 20];

/// The start of an id: 8 to 32 of its first hexadecimal digits. It matches
/// the ids of any kind whose canonical text starts with the same digits.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct IdPrefix {
    /// The digits, as a number.
    value: u128,
    /// How many digits there are, 8 to 32.
    digits: u32,
}

impl IdPrefix {
    /// Reads the start of an id: 8 to 32 lowercase hexadecimal digits, with
    /// `-` allowed only where the canonical form has one.
    ///
    /// # Errors
    ///
    /// [`IdError::BadPrefix`] for any other text.
    pub fn parse(text: &str) -> Result<IdPrefix, IdError> {
        let bad = || IdError::BadPrefix {
            text: text.to_owned(),
        };
        let mut value: u128 = 0;
        let mut digits: u32 = 0;
        let mut after_hyphen = false;
        for byte in text.bytes() {
            if byte == b'-' {
                if after_hyphen || !HYPHEN_AFTER.contains(&digits) {
                    return Err(bad());
                }
                after_hyphen = true;
                continue;
            }
            let digit = match byte {
                b'0'..=b'9' => byte - b'0',
                b'a'..=b'f' => byte - b'a' + 10,
                _ => return Err(bad()),
            };
            if digits == ID_DIGITS {
                return Err(bad());
            }
            value = (value << 4) | u128::from(digit);
            digits += 1;
            after_hyphen = false;
        }
        if digits < MIN_PREFIX_DIGITS {
            return Err(bad());
        }
        Ok(IdPrefix { value, digits })
    }

    /// Whether the id with this 128-bit value starts with the prefix.
    #[must_use]
    pub const fn matches(&self, value: u128) -> bool {
        value >> (4 * (ID_DIGITS - self.digits)) == self.value
    }
}

macro_rules! id_type {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(u128);

        impl $name {
            /// Makes the id from its 128-bit value.
            #[must_use]
            pub const fn from_u128(value: u128) -> Self {
                Self(value)
            }

            /// The 128-bit value of the id.
            #[must_use]
            pub const fn as_u128(self) -> u128 {
                self.0
            }

            /// Reads an id from its canonical text form: 32 lowercase
            /// hexadecimal digits grouped 8-4-4-4-12 with `-` between them.
            ///
            /// # Errors
            ///
            /// [`IdError::Malformed`] when the text is not in that form.
            pub fn parse(text: &str) -> Result<Self, IdError> {
                parse_canonical(text).map(Self)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write_canonical(self.0, f)
            }
        }
    };
}

id_type!(
    /// The identity of an [`Affair`](super::Affair).
    AffairId
);
id_type!(
    /// The identity of a [`Claim`](super::Claim), shared by all its versions.
    ClaimId
);
id_type!(
    /// The identity of a [`Period`](super::Period), shared by all its versions.
    PeriodId
);
id_type!(
    /// The identity of a [`Subject`](super::Subject), shared by all its versions.
    SubjectId
);
id_type!(
    /// The identity of a [`Placement`](super::Placement).
    PlacementId
);

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "0190f2a4-7b1c-7d3e-8f00-0123456789ab";

    #[test]
    fn parse_and_display_round_trip() {
        let id = AffairId::parse(TEXT).unwrap();
        assert_eq!(id.to_string(), TEXT);
        assert_eq!(id.as_u128(), 0x0190_f2a4_7b1c_7d3e_8f00_0123_4567_89ab);
    }

    #[test]
    fn from_u128_round_trips() {
        let id = ClaimId::from_u128(42);
        assert_eq!(id.as_u128(), 42);
        assert_eq!(id.to_string(), "00000000-0000-0000-0000-00000000002a");
        assert_eq!(ClaimId::parse(&id.to_string()).unwrap(), id);
    }

    #[test]
    fn max_value_round_trips() {
        let id = SubjectId::from_u128(u128::MAX);
        assert_eq!(id.to_string(), "ffffffff-ffff-ffff-ffff-ffffffffffff");
        assert_eq!(SubjectId::parse(&id.to_string()).unwrap(), id);
    }

    #[test]
    fn uppercase_is_refused() {
        let upper = TEXT.to_uppercase();
        assert_eq!(
            PeriodId::parse(&upper),
            Err(IdError::Malformed {
                text: upper.clone()
            })
        );
    }

    #[test]
    fn wrong_length_is_refused() {
        assert!(PlacementId::parse("").is_err());
        assert!(PlacementId::parse(&TEXT[..35]).is_err());
        assert!(PlacementId::parse(&format!("{TEXT}0")).is_err());
    }

    #[test]
    fn misplaced_hyphen_is_refused() {
        assert!(AffairId::parse("0190f2a47-b1c-7d3e-8f00-0123456789ab").is_err());
        assert!(AffairId::parse("0190f2a4x7b1c-7d3e-8f00-0123456789ab").is_err());
    }

    #[test]
    fn non_hex_digit_is_refused() {
        assert!(AffairId::parse("0190f2a4-7b1c-7d3e-8f00-0123456789ag").is_err());
        assert!(AffairId::parse("{190f2a4-7b1c-7d3e-8f00-0123456789a}").is_err());
    }

    #[test]
    fn order_is_by_value() {
        assert!(AffairId::from_u128(1) < AffairId::from_u128(2));
        let low = AffairId::parse("00000000-0000-0000-0000-0000000000ff").unwrap();
        let high = AffairId::parse("00000000-0000-0000-0000-000000000100").unwrap();
        assert!(low < high);
    }

    #[test]
    fn a_prefix_matches_the_ids_that_start_with_it() {
        let id = AffairId::parse(TEXT).unwrap().as_u128();
        for text in [
            "0190f2a4",
            "0190f2a4-7b1c",
            "0190f2a47b1c",
            "0190f2a4-7b1c-7d3e-8f00-0123",
            "0190f2a4-7b1c-7d3e-8f00-0123456789ab",
            "0190f2a47b1c7d3e8f000123456789ab",
        ] {
            assert!(IdPrefix::parse(text).unwrap().matches(id), "{text}");
        }
        assert!(!IdPrefix::parse("0190f2a5").unwrap().matches(id));
        assert!(!IdPrefix::parse("0190f2a4-7b1d").unwrap().matches(id));
    }

    #[test]
    fn a_prefix_is_checked() {
        for text in [
            "",
            "0190f2a",
            "0190F2A4",
            "-0190f2a4",
            "0190-f2a4",
            "0190f2a4--7b1c",
            "0190f2a4-7b1c-7d3e-8f00-0123456789abc",
            "0190f2a4 7b1c",
            "g190f2a4",
        ] {
            assert_eq!(
                IdPrefix::parse(text),
                Err(IdError::BadPrefix {
                    text: text.to_owned()
                }),
                "{text}"
            );
        }
    }
}
