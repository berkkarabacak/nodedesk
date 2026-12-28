//! A small file, such as the list of devices, that survives a sudden stop.

use serde::{de::DeserializeOwned, Serialize};
use std::fs::File;
use std::io::{Error, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// Holds a value and writes the whole file again after every change.
pub struct Store<T> {
    file: PathBuf,
    value: Mutex<T>,
    /// The file holds the present value.
    saved: AtomicBool,
    /// The file is there, but could not be read yet. Until something changes, it counts and not the value.
    unread: AtomicBool,
}

impl<T: Serialize + DeserializeOwned + Default> Store<T> {
    /// A file that is missing or damaged gives the default value.
    pub fn open(file: &Path) -> Self {
        let mut tries = 0;
        let found = loop {
            match load(file) {
                // Another program, such as a virus scanner, may hold the file for a moment.
                Err(_) if tries < 20 => {
                    tries += 1;
                    std::thread::sleep(Duration::from_millis(100));
                }
                other => break other,
            }
        };
        let unread = AtomicBool::new(found.is_err());
        let value = Mutex::new(found.unwrap_or_default());
        Self { file: file.to_path_buf(), value, saved: AtomicBool::new(true), unread }
    }

    pub fn read(&self) -> MutexGuard<'_, T> {
        self.value.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// False if the file could not be read so far, so that the value may be wrong. [`Store::settle`] tries again.
    pub fn is_read(&self) -> bool {
        !self.unread.load(Relaxed)
    }

    /// Takes a few milliseconds, because the change is on the disk when this returns.
    pub fn change<R>(&self, change: impl FnOnce(&mut T) -> R) -> R {
        let mut value = self.read();
        self.catch_up(&mut value);
        let result = change(&mut value);
        self.unread.store(false, Relaxed);
        self.write(&value);
        result
    }

    /// Tries again to save a change that could not be saved, for example
    /// because the disk was full. True if nothing is left to save.
    pub fn settle(&self) -> bool {
        let mut value = self.read();
        self.catch_up(&mut value);
        !self.unread.load(Relaxed) && (self.saved.load(Relaxed) || self.write(&value))
    }

    /// Reads the file now if that was not possible at the start.
    fn catch_up(&self, value: &mut T) {
        if self.unread.load(Relaxed) {
            if let Ok(found) = load(&self.file) {
                *value = found;
                self.unread.store(false, Relaxed);
            }
        }
    }

    fn write(&self, value: &T) -> bool {
        let fresh = self.file.with_extension("new");
        let done = serde_json::to_vec_pretty(value).map_err(Error::from).and_then(|bytes| {
            let mut file = File::create(&fresh)?;
            file.write_all(&bytes)?;
            // The new content must be on the disk before it takes the place of the old one.
            file.sync_all()?;
            drop(file);
            std::fs::rename(&fresh, &self.file)
        });
        if done.is_err() {
            std::fs::remove_file(&fresh).ok();
        }
        self.saved.store(done.is_ok(), Relaxed);
        done.is_ok()
    }
}

/// The default value if the file is missing or damaged.
fn load<T: DeserializeOwned + Default>(file: &Path) -> Result<T, Error> {
    match std::fs::read(file) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).unwrap_or_default()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(T::default()),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("nodedesk-store-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn a_change_is_there_after_a_restart_and_a_damaged_file_is_empty() {
        let folder = folder("restart");
        let file = folder.join("list.json");
        let store = Store::<Vec<u32>>::open(&file);
        assert!(store.read().is_empty());
        assert_eq!(store.change(|list| { list.push(7); list.len() }), 1);
        assert_eq!(*Store::<Vec<u32>>::open(&file).read(), [7]);
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1, "no second file may stay behind");
        std::fs::write(&file, b"[broken").unwrap();
        assert!(Store::<Vec<u32>>::open(&file).read().is_empty());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_change_that_cannot_be_saved_is_saved_later() {
        let folder = folder("later");
        let file = folder.join("list.json");
        // A folder with this name cannot be replaced by a file.
        std::fs::create_dir(&file).unwrap();
        let store = Store::<Vec<u32>>::open(&file);
        store.change(|list| list.push(7));
        assert!(!store.settle());
        std::fs::remove_dir(&file).unwrap();
        assert!(store.settle() && store.settle());
        assert_eq!(*Store::<Vec<u32>>::open(&file).read(), [7]);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
