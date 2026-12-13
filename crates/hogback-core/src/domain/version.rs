//! The number of a version of an aggregate.
//!
//! A claim, a period and a subject change by adding a new version; the
//! earlier versions remain. Versions are numbered from 1, one more each time.
//!
//! ```text
//!  Version::FIRST (1) ──next()──> 2 ──next()──> 3 ...
//! ```
//!
//! # Invariants
//!
//! - A version is at least 1.
//!
//! # Errors
//!
//! - [`VersionError::Zero`]: 0 was given. Versions start at 1.
//! - [`VersionError::Overflow`]: the next version would not fit in a `u32`.
//!   The aggregate cannot take another version; write a new one instead.

use std::fmt;

use thiserror::Error;

/// Why a version number was refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum VersionError {
    /// 0 was given.
    #[error("version 0 does not exist: versions start at 1")]
    Zero,
    /// The next version would not fit.
    #[error("version {version} is the last one possible: write a new aggregate instead")]
    Overflow {
        /// The version that has no next.
        version: u32,
    },
}

/// The number of a version of an aggregate, from 1.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version(u32);

impl Version {
    /// The first version, 1.
    pub const FIRST: Version = Version(1);

    /// Checks a version number.
    ///
    /// # Errors
    ///
    /// [`VersionError::Zero`] for 0.
    pub const fn new(n: u32) -> Result<Version, VersionError> {
        if n == 0 {
            Err(VersionError::Zero)
        } else {
            Ok(Version(n))
        }
    }

    /// The number.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }

    /// The version after this one.
    ///
    /// # Errors
    ///
    /// [`VersionError::Overflow`] when this is `u32::MAX`.
    pub const fn next(self) -> Result<Version, VersionError> {
        match self.0.checked_add(1) {
            Some(n) => Ok(Version(n)),
            None => Err(VersionError::Overflow { version: self.0 }),
        }
    }

    /// Whether this version may be added after `latest`, the highest version
    /// kept (`None` when none is kept): version 1 when there is none, and the
    /// version after `latest` otherwise.
    #[must_use]
    pub fn follows(self, latest: Option<Version>) -> bool {
        match latest {
            None => self == Self::FIRST,
            Some(latest) => latest.next() == Ok(self),
        }
    }

    /// The first and the last number of the run strictly between `after`
    /// (before version 1 when `None`) and `before`; `None` when the run is
    /// empty.
    pub(crate) fn missing_between(
        after: Option<Version>,
        before: Version,
    ) -> Option<(Version, Version)> {
        let first = match after {
            None => 1,
            Some(after) => after.0.checked_add(1)?,
        };
        // A version is at least 1, so this does not wrap.
        let last = before.0 - 1;
        (first <= last).then_some((Version(first), Version(last)))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_at_one() {
        assert_eq!(Version::FIRST.get(), 1);
        assert_eq!(Version::new(0), Err(VersionError::Zero));
        assert_eq!(Version::new(1).unwrap(), Version::FIRST);
    }

    #[test]
    fn next_counts_up_and_refuses_overflow() {
        assert_eq!(Version::FIRST.next().unwrap().get(), 2);
        let last = Version::new(u32::MAX).unwrap();
        assert_eq!(
            last.next(),
            Err(VersionError::Overflow { version: u32::MAX })
        );
        assert!(Version::FIRST < Version::FIRST.next().unwrap());
        assert_eq!(Version::FIRST.to_string(), "1");
    }

    #[test]
    fn follows_is_one_after_the_latest() {
        let v = |n| Version::new(n).unwrap();
        assert!(Version::FIRST.follows(None));
        assert!(!v(2).follows(None));
        assert!(v(2).follows(Some(v(1))));
        assert!(!v(3).follows(Some(v(1))));
        assert!(!v(1).follows(Some(v(1))));
        assert!(!v(u32::MAX).follows(Some(v(u32::MAX))));
    }

    #[test]
    fn missing_between_names_the_run() {
        let v = |n| Version::new(n).unwrap();
        assert_eq!(Version::missing_between(None, v(1)), None);
        assert_eq!(Version::missing_between(None, v(3)), Some((v(1), v(2))));
        assert_eq!(Version::missing_between(Some(v(1)), v(2)), None);
        assert_eq!(
            Version::missing_between(Some(v(3)), v(6)),
            Some((v(4), v(5)))
        );
        assert_eq!(
            Version::missing_between(Some(v(u32::MAX)), v(u32::MAX)),
            None
        );
    }
}
