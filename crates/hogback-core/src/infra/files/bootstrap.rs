//! Making a ledger once and opening it again. The rules are in the
//! [module doc](super#making-and-opening-a-ledger).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use thiserror::Error;

use super::dto::MarkerDto;
use super::layout;
use super::mapper::{decode, encode};
use super::write::write_new;

/// Why a ledger could not be made or opened.
#[derive(Debug, Error)]
pub enum LedgerError {
    /// The directory has no `hogback.toml`, or is not there.
    #[error(
        "{} is not a ledger: it has no `hogback.toml`; pass the directory of a ledger, or make \
         one there first",
        .path.display()
    )]
    NotALedger {
        /// The directory given.
        path: PathBuf,
    },
    /// The directory already holds a ledger.
    #[error("{} is already a ledger: open it instead of making it again", .path.display())]
    AlreadyALedger {
        /// The directory given.
        path: PathBuf,
    },
    /// The directory holds files or directories that are not a ledger.
    #[error(
        "{} is not empty: a ledger is made only in an empty or new directory, so that it never \
         takes over files that are not its own; choose another directory",
        .path.display()
    )]
    NotEmpty {
        /// The directory given.
        path: PathBuf,
    },
    /// The path names something that is not a directory.
    #[error("{} is not a directory: a ledger is a directory", .path.display())]
    NotADirectory {
        /// The path given.
        path: PathBuf,
    },
    /// `hogback.toml` is there but cannot be understood.
    #[error(
        "{} cannot be read as the marker of a ledger: {reason}; it holds one line, `format = 1`",
        .path.display()
    )]
    UnreadableMarker {
        /// The marker file.
        path: PathBuf,
        /// What is wrong with it.
        reason: String,
    },
    /// The ledger was written in a format this version does not know.
    #[error(
        "{} is a ledger of format {found}, and this version reads format {known}: use a version \
         of hogback that reads format {found}",
        .path.display(),
        known = layout::FORMAT
    )]
    UnknownFormat {
        /// The directory given.
        path: PathBuf,
        /// The format it declares.
        found: i64,
    },
    /// The file system refused an operation.
    #[error("could not {action} {}: {source}", .path.display())]
    Io {
        /// What was being done.
        action: &'static str,
        /// The file or directory it was done to.
        path: PathBuf,
        /// What the file system said.
        #[source]
        source: io::Error,
    },
}

fn io_error(action: &'static str, path: &Path) -> impl FnOnce(io::Error) -> LedgerError {
    let path = path.to_path_buf();
    move |source| LedgerError::Io {
        action,
        path,
        source,
    }
}

/// A ledger kept as text files in one directory (format 1).
///
/// It implements [`Journal`](crate::app::ports::Journal),
/// [`Shelf`](crate::app::ports::Shelf) for claims, periods and subjects, and
/// [`ReadBook`](crate::app::ports::ReadBook). Made by [`FileLedger::create`]
/// or [`FileLedger::open`]; the layout is in the [module doc](super).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileLedger {
    root: PathBuf,
}

impl FileLedger {
    /// Makes a new ledger in `dir`, making the directory when it is not there.
    ///
    /// # Errors
    ///
    /// [`LedgerError::AlreadyALedger`] when `dir` holds `hogback.toml`,
    /// [`LedgerError::NotEmpty`] when it holds anything else,
    /// [`LedgerError::NotADirectory`] when it is a file, and
    /// [`LedgerError::Io`] when the file system refuses.
    pub fn create(dir: &Path) -> Result<FileLedger, LedgerError> {
        prepare_empty(dir)?;
        let marker = dir.join(layout::MARKER);
        let text = encode(&MarkerDto {
            format: layout::FORMAT,
        })
        .map_err(|reason| LedgerError::UnreadableMarker {
            path: marker.clone(),
            reason,
        })?;
        match write_new(&marker, &text) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                return Err(LedgerError::AlreadyALedger {
                    path: dir.to_path_buf(),
                });
            }
            Err(error) => return Err(io_error("write", &marker)(error)),
        }
        for name in layout::DIRECTORIES {
            let sub = dir.join(name);
            fs::create_dir_all(&sub).map_err(io_error("make the directory", &sub))?;
        }
        Ok(FileLedger {
            root: dir.to_path_buf(),
        })
    }

    /// Opens the ledger in `dir`.
    ///
    /// # Errors
    ///
    /// [`LedgerError::NotALedger`] when `dir` has no `hogback.toml` (or is not
    /// there), [`LedgerError::NotADirectory`] when it is a file,
    /// [`LedgerError::UnreadableMarker`] when the marker cannot be understood,
    /// [`LedgerError::UnknownFormat`] when it declares a format other than 1,
    /// and [`LedgerError::Io`] when the file system refuses.
    pub fn open(dir: &Path) -> Result<FileLedger, LedgerError> {
        match fs::metadata(dir) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => {
                return Err(LedgerError::NotADirectory {
                    path: dir.to_path_buf(),
                });
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(LedgerError::NotALedger {
                    path: dir.to_path_buf(),
                });
            }
            Err(error) => return Err(io_error("look at", dir)(error)),
        }
        let format = read_marker(dir)?;
        if format != layout::FORMAT {
            return Err(LedgerError::UnknownFormat {
                path: dir.to_path_buf(),
                found: format,
            });
        }
        Ok(FileLedger {
            root: dir.to_path_buf(),
        })
    }

    /// The directory of the ledger, as it was given.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }
}

/// Makes `dir` when it is not there; refuses it when it holds anything.
fn prepare_empty(dir: &Path) -> Result<(), LedgerError> {
    match fs::metadata(dir) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => {
            return Err(LedgerError::NotADirectory {
                path: dir.to_path_buf(),
            });
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return fs::create_dir_all(dir).map_err(io_error("make the directory", dir));
        }
        Err(error) => return Err(io_error("look at", dir)(error)),
    }
    if dir.join(layout::MARKER).exists() {
        return Err(LedgerError::AlreadyALedger {
            path: dir.to_path_buf(),
        });
    }
    let mut entries = fs::read_dir(dir).map_err(io_error("list", dir))?;
    match entries.next() {
        None => Ok(()),
        Some(Ok(_)) => Err(LedgerError::NotEmpty {
            path: dir.to_path_buf(),
        }),
        Some(Err(error)) => Err(io_error("list", dir)(error)),
    }
}

/// The format `dir/hogback.toml` declares.
fn read_marker(dir: &Path) -> Result<i64, LedgerError> {
    let marker = dir.join(layout::MARKER);
    let bytes = match fs::read(&marker) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(LedgerError::NotALedger {
                path: dir.to_path_buf(),
            });
        }
        Err(error) => return Err(io_error("read", &marker)(error)),
    };
    let unreadable = |reason: String| LedgerError::UnreadableMarker {
        path: marker.clone(),
        reason,
    };
    let text = String::from_utf8(bytes)
        .map_err(|error| unreadable(format!("it is not UTF-8 text ({error})")))?;
    let dto: MarkerDto = decode(&text).map_err(|reason| unreadable(format!("it {reason}")))?;
    Ok(dto.format)
}
