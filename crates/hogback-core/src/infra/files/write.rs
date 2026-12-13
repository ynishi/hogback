//! Writing a file once: never half written under its final name, never over
//! a file that is there. Why it is done this way is in the
//! [module doc](super#writing-a-file).

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Tells apart the temporary files of one process.
static TEMPORARIES: AtomicU64 = AtomicU64::new(0);

/// Writes `text` to `path` only if nothing is there.
///
/// Returns an error of kind [`io::ErrorKind::AlreadyExists`] exactly when a
/// file was already at `path`; that file is left as it was. Any other error
/// means the write could not be made, and nothing is at `path` because of it.
pub(crate) fn write_new(path: &Path, text: &str) -> io::Result<()> {
    let temporary = temporary_beside(path)?;
    let linked = write_all(&temporary, text).and_then(|()| fs::hard_link(&temporary, path));
    let removed = fs::remove_file(temporary);
    match (linked, removed) {
        // A temporary file left behind starts with `.`, and readers skip it.
        (Ok(()), _) => Ok(()),
        (Err(error), _) => Err(error),
    }
}

/// A fresh name in the directory of `path`: `.<file name>.<process>.<n>.tmp`.
fn temporary_beside(path: &Path) -> io::Result<PathBuf> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} names no file in a directory", path.display()),
        ));
    };
    let n = TEMPORARIES.fetch_add(1, Ordering::Relaxed);
    let mut temporary = OsString::from(".");
    temporary.push(name);
    temporary.push(format!(".{}.{n}.tmp", std::process::id()));
    Ok(dir.join(temporary))
}

fn write_all(path: &Path, text: &str) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_once_and_never_over() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("1.toml");
        write_new(&path, "first").unwrap();
        let second = write_new(&path, "second").unwrap_err();
        assert_eq!(second.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(path).unwrap(), "first");
        let names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, vec![OsString::from("1.toml")]);
    }

    #[test]
    fn a_missing_directory_is_an_error_and_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("absent").join("1.toml");
        let error = write_new(&path, "text").unwrap_err();
        assert_ne!(error.kind(), io::ErrorKind::AlreadyExists);
        assert!(!path.exists());
    }
}
