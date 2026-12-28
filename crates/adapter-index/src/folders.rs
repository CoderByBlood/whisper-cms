//! A folder of indexes, each in a numbered folder of its own, and which of them is the present one
//! (specs/040-blue-green-swaps research R3, data-model.md, *Index folder*). So a new index never touches what somebody
//! reads. Several processes may use the same folder.

use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use application::index::IndexError;

use crate::folder::{patiently, read};
use crate::layout::damaged;
use crate::rebuild::unwritable;
use crate::sitemap;
use crate::store::{IN_USE, SiteIndex, absent, private_folder};

/// The file that has the number of the present index.
const PRESENT: &str = "present";

/// What becomes [`PRESENT`] once it is whole.
const UNFINISHED: &str = "present.new";

/// The file whose lock whoever adds a folder, removes one, or says which is present holds for that moment.
const LOCK: &str = "folders.lock";

/// The indexes of one site.
#[derive(Clone, Debug)]
pub struct SiteIndexes {
    folder: PathBuf,
}

impl SiteIndexes {
    /// The indexes in `folder`. Does no I/O.
    #[must_use]
    pub const fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    /// The present index, or `None` if there is none. Its folder stays for as long as what is given here, or a clone of
    /// it, is there. Writes nothing.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`] if what says which one is present cannot be read, or names none that is there.
    pub fn present(&self) -> Result<Option<SiteIndex>, IndexError> {
        // Another process may say that another one is present, and remove this one, before it is held.
        std::iter::repeat_with(|| {
            let Some(number) = self.number()? else {
                return Ok(Some(None));
            };
            let folder = self.folder.join(number.to_string());
            let held = File::open(folder.join(IN_USE));
            let held = held.and_then(|file| file.lock_shared().map(|()| file));
            self.number().and_then(|now| {
                if now != Some(number) {
                    return Ok(None);
                }
                let index = held.map(|held| SiteIndex::held(folder, Arc::new(held)));
                index.map(|index| Some(Some(index))).map_err(damaged)
            })
        })
        .find_map(Result::transpose)
        .unwrap_or(Ok(None))
    }

    /// A new index beside the others, which is not the present one: a copy of `from` with its sitemap, or an empty one.
    /// Its folder stays as that of [`Self::present`] does. If there is an error, nothing is left that [`Self::tidy`] does not remove.
    ///
    /// # Errors
    ///
    /// [`IndexError::Unwritable`], and [`IndexError::InUse`] while somebody writes into `from`.
    pub fn beside(&self, from: Option<&SiteIndex>) -> Result<SiteIndex, IndexError> {
        let made = self.locked().and_then(|_lock| {
            self.last().and_then(|last| {
                let folder = self.folder.join(last.saturating_add(1).to_string());
                let held = private_folder(&folder).and_then(|()| File::create(folder.join(IN_USE)));
                let held = held.and_then(|held| held.lock_shared().map(|()| held));
                held.map(|held| SiteIndex::held(folder, Arc::new(held)))
            })
        });
        let index = made.map_err(unwritable(&self.folder))?;
        let copied = from.map_or(Ok(()), |from| {
            from.copy_to(&index).map(|()| sitemap::copy(from, &index))
        });
        copied.map(|()| index)
    }

    /// A new index beside the others that is to be brought to another commit than `former`: a copy of that, or an empty one
    /// if no copy can be made.
    ///
    /// # Errors
    ///
    /// [`IndexError::Unwritable`].
    pub fn following(&self, former: &SiteIndex) -> Result<SiteIndex, IndexError> {
        self.beside(Some(former)).or_else(|_| self.beside(None))
    }

    /// Makes `index`, which is one of these, the present one. However this ends, also with the computer, the former or
    /// `index` is it.
    ///
    /// # Errors
    ///
    /// [`IndexError::Unwritable`]; the former is the present one then.
    pub fn take(&self, index: &SiteIndex) -> Result<(), IndexError> {
        let number = index.folder().file_name().unwrap_or_default();
        let unfinished = self.folder.join(UNFINISHED);
        self.locked()
            .and_then(|_lock| {
                let written = File::create(&unfinished).and_then(|mut file| {
                    { file.write_all(number.as_encoded_bytes()) }.and_then(|()| file.sync_all())
                });
                let rename = || fs::rename(&unfinished, self.folder.join(PRESENT));
                written.and_then(|()| patiently(rename))
            })
            .map_err(unwritable(&self.folder))
    }

    /// Removes everything in the folder but the present index and those that somebody uses. What cannot be removed now,
    /// stays for the next time.
    ///
    /// # Errors
    ///
    /// [`IndexError::Unwritable`] if the folder cannot be used at all, and those of [`Self::present`].
    pub fn tidy(&self) -> Result<(), IndexError> {
        // Under the lock, the present one stays so.
        let locked = self.locked().and_then(|lock| {
            let entries = fs::read_dir(&self.folder);
            entries.map(|entries| (lock, entries))
        });
        let (_lock, entries) = locked.map_err(unwritable(&self.folder))?;
        let present = self.number()?.map(|number| number.to_string());
        let kept = [Some(PRESENT), Some(LOCK), present.as_deref()];
        for entry in entries.flatten() {
            let (name, path) = (entry.file_name(), entry.path());
            if !kept.contains(&name.to_str()) && !in_use(&path) {
                drop(fs::remove_dir_all(&path).or_else(|_| fs::remove_file(&path)));
            }
        }
        Ok(())
    }

    /// The number of the present index, if there is one.
    fn number(&self) -> Result<Option<u64>, IndexError> {
        match read(&self.folder.join(PRESENT)) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                text.parse().map(Some).map_err(damaged)
            }
            Err(error) if absent(&error) => Ok(None),
            Err(error) => Err(damaged(error)),
        }
    }

    /// The highest number that a folder has, or 0. The caller holds the lock.
    fn last(&self) -> io::Result<u64> {
        fs::read_dir(&self.folder).map(|entries| {
            let numbers = entries.flatten();
            let numbers = numbers.filter_map(|entry| numbered(&entry.file_name()));
            numbers.max().unwrap_or(0)
        })
    }

    /// The lock of the folder, which is made if it is not there. Waits for whoever has it, which is over soon.
    fn locked(&self) -> io::Result<File> {
        private_folder(&self.folder)
            .and_then(|()| File::create(self.folder.join(LOCK)))
            .and_then(|lock| lock.lock().map(|()| lock))
    }
}

/// The number that is the `name` of a folder.
fn numbered(name: &OsStr) -> Option<u64> {
    name.to_str().and_then(|name| name.parse().ok())
}

/// Whether somebody uses the index in `folder`. The caller holds the lock, so nobody begins to: only the present one is
/// given to others.
fn in_use(folder: &Path) -> bool {
    File::open(folder.join(IN_USE)).is_ok_and(|file| file.try_lock().is_err())
}
