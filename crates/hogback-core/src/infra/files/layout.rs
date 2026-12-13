//! Names of the files and directories of a ledger (format 1). The layout and
//! the reasons for it are in the [module doc](super).

use std::path::{Path, PathBuf};

/// The file that marks a directory as a ledger.
pub(crate) const MARKER: &str = "hogback.toml";

/// The file that holds the schema of a ledger, when it has one.
pub(crate) const SCHEMA: &str = "schema.toml";

/// The format this version writes and reads.
pub(crate) const FORMAT: i64 = 1;

/// The directory of affairs.
pub(crate) const AFFAIRS: &str = "affairs";
/// The directory of placements.
pub(crate) const PLACEMENTS: &str = "placements";
/// The directory of claims.
pub(crate) const CLAIMS: &str = "claims";
/// The directory of periods.
pub(crate) const PERIODS: &str = "periods";
/// The directory of subjects.
pub(crate) const SUBJECTS: &str = "subjects";

/// Every directory of a ledger, in the order they are made and read.
pub(crate) const DIRECTORIES: [&str; 5] = [AFFAIRS, PLACEMENTS, CLAIMS, PERIODS, SUBJECTS];

/// The extension of every stored file.
const EXTENSION: &str = ".toml";

/// Whether a name is skipped by every reader: temporary files and anything
/// else whose name starts with `.`.
pub(crate) fn is_hidden(name: &str) -> bool {
    name.starts_with('.')
}

/// The file name of a record or a version named `stem`.
pub(crate) fn file_name(stem: &str) -> String {
    format!("{stem}{EXTENSION}")
}

/// The stem of a stored file's name; `None` when it does not end in `.toml`
/// or nothing is left.
pub(crate) fn stem(name: &str) -> Option<&str> {
    name.strip_suffix(EXTENSION).filter(|stem| !stem.is_empty())
}

/// The version number a file name stands for: a positive integer written
/// without leading zeros, then `.toml`. `None` for any other name.
pub(crate) fn version_of(name: &str) -> Option<u32> {
    let digits = stem(name)?;
    if digits.starts_with('0') || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.bytes().try_fold(0_u32, |acc, b| {
        acc.checked_mul(10)?.checked_add(u32::from(b - b'0'))
    })
}

/// The file of version `n` of the aggregate kept in `dir`.
pub(crate) fn version_path(dir: &Path, n: u32) -> PathBuf {
    dir.join(file_name(&n.to_string()))
}

/// A location relative to the ledger root, with `/` between the parts.
pub(crate) fn location(parts: &[&str]) -> String {
    parts.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_names() {
        assert_eq!(version_of("1.toml"), Some(1));
        assert_eq!(version_of("42.toml"), Some(42));
        assert_eq!(version_of("4294967295.toml"), Some(u32::MAX));
        for name in [
            "0.toml",
            "01.toml",
            "-1.toml",
            "+1.toml",
            "1.TOML",
            "1",
            ".toml",
            "a.toml",
            "4294967296.toml",
            "1.toml.bak",
        ] {
            assert_eq!(version_of(name), None, "{name}");
        }
    }

    #[test]
    fn hidden_names() {
        assert!(is_hidden(".1.toml.4711.0.tmp"));
        assert!(!is_hidden("1.toml"));
    }
}
