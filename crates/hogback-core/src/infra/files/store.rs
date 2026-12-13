//! The ports of a store implemented on the files of a ledger. The write path
//! and the refusals are in the [module doc](super).

use std::fs;
use std::io;
use std::path::Path;

use crate::app::ports::{Journal, ReadBook, Reading, Shelf, StoreError};
use crate::domain::{
    Affair, Claim, ClaimId, Period, PeriodId, Placement, Subject, SubjectId, Version,
};

use super::bootstrap::FileLedger;
use super::layout;
use super::mapper::{Record, Stored, decode, encode};
use super::read::read_ledger;
use super::unavailable;
use super::write::write_new;

/// The highest version number stored in `dir`; 0 when there is none or the
/// directory is not there. Names that are not version numbers are not
/// counted (a reader reports them).
fn latest_in(dir: &Path) -> Result<u32, StoreError> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(unavailable("list", dir, &error)),
    };
    let mut latest = 0;
    for entry in entries {
        let entry = entry.map_err(|error| unavailable("list", dir, &error))?;
        if let Some(n) = entry.file_name().to_str().and_then(layout::version_of) {
            latest = latest.max(n);
        }
    }
    Ok(latest)
}

/// Why the latest stored version in `dir` cannot be read as a `T`; `None`
/// when it can.
fn unreadable_latest<T: Stored>(dir: &Path, latest: u32) -> Option<String> {
    let path = layout::version_path(dir, latest);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => return Some(format!("{}: {error}", path.display())),
    };
    decode::<T::Dto>(&text)
        .and_then(T::from_dto)
        .err()
        .map(|reason| format!("{}: {reason}", path.display()))
}

impl FileLedger {
    /// Makes `dir`, a directory below the ledger directory, when it is not
    /// there: version control drops a directory that is empty. The ledger
    /// directory itself is never made here: if its marker is gone, the
    /// directory was removed or moved after it was opened, and a write would
    /// make a directory that is not a ledger.
    fn make_dir(&self, dir: &Path) -> Result<(), StoreError> {
        let marker = self.root().join(layout::MARKER);
        if !marker.is_file() {
            return Err(StoreError::Unavailable {
                detail: format!(
                    "{} is no longer a ledger ({} is not there): nothing was written",
                    self.root().display(),
                    layout::MARKER
                ),
            });
        }
        fs::create_dir_all(dir).map_err(|error| unavailable("make the directory", dir, &error))
    }

    fn append<R: Record>(&self, record: &R) -> Result<(), StoreError> {
        let id = record.record_id();
        let dir = self.root().join(R::DIR);
        let path = dir.join(layout::file_name(&id));
        let text = encode(&record.to_dto()).map_err(|detail| StoreError::Unavailable {
            detail: format!("{}: {detail}", path.display()),
        })?;
        self.make_dir(&dir)?;
        match write_new(&path, &text) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                Err(StoreError::AlreadyThere { kind: R::KIND, id })
            }
            Err(error) => Err(unavailable("write", &path, &error)),
        }
    }

    fn add<T: Stored>(&self, next: &T) -> Result<(), StoreError> {
        let id = next.shelf_id().to_string();
        let dir = self.root().join(T::DIR).join(&id);
        let offered = next.version();
        let clash = |latest: u32| StoreError::VersionClash {
            kind: T::KIND,
            id: id.clone(),
            offered,
            // 0 stands for "no version file", which is not a version.
            latest: Version::new(latest).ok(),
        };
        let latest = latest_in(&dir)?;
        if latest.checked_add(1) != Some(offered.get()) {
            // A reader skips a version it cannot read, so its latest is the
            // one before, and the version it then offers is already there.
            // Reading again gives the same answer: say what is in the way.
            if latest >= offered.get()
                && let Some(reason) = unreadable_latest::<T>(&dir, latest)
            {
                return Err(StoreError::Unavailable {
                    detail: format!(
                        "version {latest} of the {} {id} is in the ledger and cannot be read \
                         ({reason}); `check` lists it. Repair or remove that file, then repeat \
                         the change",
                        T::KIND
                    ),
                });
            }
            return Err(clash(latest));
        }
        let path = layout::version_path(&dir, offered.get());
        let text = encode(&next.to_dto()).map_err(|detail| StoreError::Unavailable {
            detail: format!("{}: {detail}", path.display()),
        })?;
        self.make_dir(&dir)?;
        match write_new(&path, &text) {
            Ok(()) => Ok(()),
            // Another writer made this version after `latest_in` looked.
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                Err(clash(latest_in(&dir)?))
            }
            Err(error) => Err(unavailable("write", &path, &error)),
        }
    }

    fn latest<T: Stored>(&self, id: T::Id) -> Result<Option<Version>, StoreError> {
        let latest = latest_in(&self.root().join(T::DIR).join(id.to_string()))?;
        if latest == 0 {
            return Ok(None);
        }
        Version::new(latest)
            .map(Some)
            .map_err(|error| StoreError::Unavailable {
                detail: error.to_string(),
            })
    }
}

impl Journal for FileLedger {
    fn append_affair(&self, affair: &Affair) -> Result<(), StoreError> {
        self.append(affair)
    }

    fn append_placement(&self, placement: &Placement) -> Result<(), StoreError> {
        self.append(placement)
    }
}

impl Shelf<Claim> for FileLedger {
    fn add_version(&self, next: &Claim) -> Result<(), StoreError> {
        self.add(next)
    }

    fn latest_version(&self, id: ClaimId) -> Result<Option<Version>, StoreError> {
        self.latest::<Claim>(id)
    }
}

impl Shelf<Period> for FileLedger {
    fn add_version(&self, next: &Period) -> Result<(), StoreError> {
        self.add(next)
    }

    fn latest_version(&self, id: PeriodId) -> Result<Option<Version>, StoreError> {
        self.latest::<Period>(id)
    }
}

impl Shelf<Subject> for FileLedger {
    fn add_version(&self, next: &Subject) -> Result<(), StoreError> {
        self.add(next)
    }

    fn latest_version(&self, id: SubjectId) -> Result<Option<Version>, StoreError> {
        self.latest::<Subject>(id)
    }
}

impl ReadBook for FileLedger {
    fn read(&self) -> Result<Reading, StoreError> {
        read_ledger(self.root())
    }
}
