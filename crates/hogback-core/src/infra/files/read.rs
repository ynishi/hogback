//! Reading a whole ledger from its files. The read path and what counts as
//! unreadable are in the [module doc](super#reading-a-ledger).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::app::ports::{Reading, StoreError, Unreadable};
use crate::domain::{Affair, Claim, Ledger, Period, Placement, Subject};

use super::layout;
use super::mapper::{Record, Stored, decode};
use super::unavailable;

/// One entry of a directory that a reader looks at.
struct Entry {
    /// The name as shown in a location (lossy when it is not UTF-8).
    shown: String,
    /// The name, when it is UTF-8.
    name: Option<String>,
    path: PathBuf,
    is_dir: bool,
}

/// What a directory of the ledger turned out to be.
enum Listing {
    /// Not there: read as empty.
    Missing,
    /// Something other than a directory is there.
    NotADirectory,
    /// The entries not hidden, sorted by name.
    Entries(Vec<Entry>),
}

fn list(dir: &Path) -> io::Result<Listing> {
    match fs::metadata(dir) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Ok(Listing::NotADirectory),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Listing::Missing),
        Err(error) => return Err(error),
    }
    let mut entries = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let (shown, name) = match entry.file_name().into_string() {
            Ok(name) => (name.clone(), Some(name)),
            Err(raw) => (raw.to_string_lossy().into_owned(), None),
        };
        if layout::is_hidden(&shown) {
            continue;
        }
        let path = entry.path();
        let is_dir = path.is_dir();
        entries.push(Entry {
            shown,
            name,
            path,
            is_dir,
        });
    }
    entries.sort_by(|a, b| a.path.as_os_str().cmp(b.path.as_os_str()));
    Ok(Listing::Entries(entries))
}

/// The text of a file; `None` when it is not there (missing is not
/// unreadable).
fn read_text(path: &Path) -> Result<Option<String>, String> {
    match fs::read(path) {
        Ok(bytes) => String::from_utf8(bytes)
            .map(Some)
            .map_err(|error| format!("is not UTF-8 text ({error})")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("could not be read: {error}")),
    }
}

/// The entries of one of the five directories; `None` when there is nothing
/// to read there.
fn top_entries(
    root: &Path,
    dir_name: &str,
    unreadable: &mut Vec<Unreadable>,
) -> Result<Option<Vec<Entry>>, StoreError> {
    let dir = root.join(dir_name);
    match list(&dir).map_err(|error| unavailable("list", &dir, &error))? {
        Listing::Missing => Ok(None),
        Listing::NotADirectory => {
            unreadable.push(Unreadable {
                location: dir_name.to_owned(),
                reason: format!("is a file where the directory `{dir_name}` is expected"),
            });
            Ok(None)
        }
        Listing::Entries(entries) => Ok(Some(entries)),
    }
}

/// Reports what lies in the root besides the marker and the five directories.
fn stray_entries(root: &Path, unreadable: &mut Vec<Unreadable>) -> Result<(), StoreError> {
    let entries = match list(root).map_err(|error| unavailable("list", root, &error))? {
        Listing::Entries(entries) => entries,
        Listing::Missing | Listing::NotADirectory => {
            return Err(StoreError::Unavailable {
                detail: format!("{} is not a directory", root.display()),
            });
        }
    };
    for entry in entries {
        let known = entry.shown == layout::MARKER
            || entry.shown == layout::SCHEMA
            || layout::DIRECTORIES.contains(&entry.shown.as_str());
        if !known {
            unreadable.push(Unreadable {
                location: entry.shown,
                reason: "is not part of a ledger: a ledger holds `hogback.toml`, an optional \
                         `schema.toml`, and the directories affairs, placements, claims, \
                         periods and subjects"
                    .to_owned(),
            });
        }
    }
    Ok(())
}

fn read_records<R: Record>(
    root: &Path,
    unreadable: &mut Vec<Unreadable>,
) -> Result<Vec<R>, StoreError> {
    let Some(entries) = top_entries(root, R::DIR, unreadable)? else {
        return Ok(Vec::new());
    };
    let mut records = Vec::new();
    for entry in entries {
        match read_record::<R>(&entry) {
            Ok(Some(record)) => records.push(record),
            Ok(None) => {}
            Err(reason) => unreadable.push(Unreadable {
                location: layout::location(&[R::DIR, &entry.shown]),
                reason,
            }),
        }
    }
    Ok(records)
}

fn read_record<R: Record>(entry: &Entry) -> Result<Option<R>, String> {
    if entry.is_dir {
        return Err(format!(
            "is a directory where the file of one {} is expected",
            R::KIND
        ));
    }
    let stem = entry
        .name
        .as_deref()
        .and_then(layout::stem)
        .ok_or_else(|| format!("is not named `<{} id>.toml`", R::KIND))?;
    let Some(text) = read_text(&entry.path)? else {
        return Ok(None);
    };
    let record = R::from_dto(decode(&text)?)?;
    let id = record.record_id();
    if id != stem {
        return Err(format!(
            "holds the {} {id}, but its name says {stem}: a file is named by the id it holds",
            R::KIND
        ));
    }
    Ok(Some(record))
}

fn read_shelf<T: Stored>(
    root: &Path,
    unreadable: &mut Vec<Unreadable>,
) -> Result<Vec<T>, StoreError> {
    let Some(entries) = top_entries(root, T::DIR, unreadable)? else {
        return Ok(Vec::new());
    };
    let mut versions = Vec::new();
    for entry in entries {
        let location = layout::location(&[T::DIR, &entry.shown]);
        if entry.is_dir {
            read_aggregate::<T>(&entry, &location, &mut versions, unreadable);
        } else {
            unreadable.push(Unreadable {
                location,
                reason: format!(
                    "is a file where the directory of one {} is expected (`{}/<id>/<n>.toml`)",
                    T::KIND,
                    T::DIR
                ),
            });
        }
    }
    Ok(versions)
}

fn read_aggregate<T: Stored>(
    dir: &Entry,
    location: &str,
    versions: &mut Vec<T>,
    unreadable: &mut Vec<Unreadable>,
) {
    let files = match list(&dir.path) {
        Ok(Listing::Entries(files)) => files,
        Ok(Listing::Missing | Listing::NotADirectory) => return,
        Err(error) => {
            unreadable.push(Unreadable {
                location: location.to_owned(),
                reason: format!("could not be listed: {error}"),
            });
            return;
        }
    };
    for file in files {
        match read_version::<T>(&dir.shown, &file) {
            Ok(Some(version)) => versions.push(version),
            Ok(None) => {}
            Err(reason) => unreadable.push(Unreadable {
                location: layout::location(&[location, &file.shown]),
                reason,
            }),
        }
    }
}

/// Reads one version file of the aggregate whose directory is named
/// `dir_name` (as shown; a name that is not UTF-8 never matches an id).
fn read_version<T: Stored>(dir_name: &str, file: &Entry) -> Result<Option<T>, String> {
    if file.is_dir {
        return Err("is a directory where a version file `<n>.toml` is expected".to_owned());
    }
    let n = file
        .name
        .as_deref()
        .and_then(layout::version_of)
        .ok_or_else(|| {
            "is not named `<n>.toml` with n a version number from 1, without leading zeros"
                .to_owned()
        })?;
    let Some(text) = read_text(&file.path)? else {
        return Ok(None);
    };
    let version = T::from_dto(decode(&text)?)?;
    let id = version.shelf_id().to_string();
    let number = version.version().get();
    if id != dir_name || number != n {
        return Err(format!(
            "holds version {number} of the {} {id}, but its place says version {n} of \
             {dir_name}: a version is kept at `<id>/<n>.toml`",
            T::KIND
        ));
    }
    Ok(Some(version))
}

/// Reads every record and every version under `root`, listing what cannot be
/// read, then assembles the ledger.
pub(crate) fn read_ledger(root: &Path) -> Result<Reading, StoreError> {
    let mut unreadable = Vec::new();
    stray_entries(root, &mut unreadable)?;
    let affairs = read_records::<Affair>(root, &mut unreadable)?;
    let placements = read_records::<Placement>(root, &mut unreadable)?;
    let claims = read_shelf::<Claim>(root, &mut unreadable)?;
    let periods = read_shelf::<Period>(root, &mut unreadable)?;
    let subjects = read_shelf::<Subject>(root, &mut unreadable)?;
    unreadable.sort();
    Ok(Reading {
        ledger: Ledger::assemble(affairs, placements, claims, periods, subjects),
        unreadable,
    })
}
