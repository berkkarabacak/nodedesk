//! Which devices used this PC, and when. The list is only on this PC, and signing out empties it.

use crate::home::replace;
use crate::log;
use crate::remote::{Answer, Remote, SHORT_BREAK};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, State};

/// The oldest lines go when there are more.
const MOST: usize = 100;
const UNSAVED: &str = "This could not be saved. Check that the disk is not full.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Visit {
    id: String,
    /// As it was called then.
    name: String,
    /// Seconds since 1970.
    from: u64,
    /// `None` while the device is here, and after a sudden end of this PC.
    until: Option<u64>,
    /// Never true in the file, because nobody is here when NodeDesk starts.
    #[serde(skip_deserializing)]
    here: bool,
}

/// The newest one comes first.
pub struct Book {
    file: PathBuf,
    all: Mutex<Vec<Visit>>,
}

impl Book {
    pub fn open(folder: &Path) -> Self {
        let file = folder.join("visits.json");
        // What cannot be read is no reason to do without a list from now on.
        let all = std::fs::read(&file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        Self { file, all: Mutex::new(all) }
    }

    fn all(&self) -> MutexGuard<'_, Vec<Visit>> {
        self.all.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn list(&self) -> Vec<Visit> {
        self.all().clone()
    }

    /// These devices are here now. True if the list is another one after that.
    pub fn note(&self, connected: &[String], name: impl Fn(&str) -> String, now: u64) -> bool {
        let mut all = self.all();
        let before = all.clone();
        for visit in all.iter_mut().filter(|visit| visit.here && !connected.contains(&visit.id)) {
            (visit.here, visit.until) = (false, Some(now));
        }
        for id in connected {
            match all.iter_mut().find(|visit| visit.id == *id) {
                Some(visit) if visit.here => {}
                // It was gone only for a moment.
                Some(visit) if visit.until.is_some_and(|until| now.saturating_sub(until) < SHORT_BREAK.as_secs()) => {
                    (visit.here, visit.until) = (true, None);
                }
                _ => all.insert(0, Visit { id: id.clone(), name: name(id), from: now, until: None, here: true }),
            }
        }
        all.truncate(MOST);
        if *all == before {
            return false;
        }
        // It is in the window all the same.
        if let Err(error) = self.save(&all) {
            log::say(&format!("The list of past connections could not be saved: {}", error.kind()));
        }
        true
    }

    /// Those that are here stay in the list.
    fn clear(&self) -> std::io::Result<()> {
        let mut all = self.all();
        let left: Vec<_> = all.iter().filter(|visit| visit.here).cloned().collect();
        self.save(&left)?;
        *all = left;
        Ok(())
    }

    /// This PC is signed out. False if there was nothing to forget.
    pub fn forget(&self) -> bool {
        let mut all = self.all();
        let some = !all.is_empty();
        all.clear();
        // Also one that nobody could read.
        std::fs::remove_file(&self.file).is_ok() || some
    }

    fn save(&self, all: &[Visit]) -> std::io::Result<()> {
        replace(&self.file, &serde_json::to_vec(all)?)
    }
}

/// Seconds since 1970.
pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs())
}

/// Shows the list as it is now.
pub fn show(app: &AppHandle, book: &Book) {
    app.emit("visits-changed", book.list()).ok();
}

#[tauri::command]
pub async fn visits_status(remote: State<'_, Remote>) -> Answer<Vec<Visit>> {
    Ok(remote.visits.list())
}

#[tauri::command]
pub async fn visits_clear(app: AppHandle, remote: State<'_, Remote>) -> Answer {
    remote.visits.clear().map_err(|_| UNSAVED)?;
    show(&app, &remote.visits);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book(name: &str) -> (PathBuf, impl Fn() -> Book) {
        let folder = std::env::temp_dir().join(format!("nodedesk-visits-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        (folder.clone(), move || Book::open(&folder))
    }

    /// Notes these devices, each one letter long.
    fn note(book: &Book, connected: &str, now: u64) -> bool {
        let connected: Vec<_> = connected.chars().map(String::from).collect();
        book.note(&connected, |id| format!("Device {id}"), now)
    }

    fn lines(book: &Book) -> Vec<(String, u64, Option<u64>, bool)> {
        book.list().into_iter().map(|Visit { name, from, until, here, .. }| (name, from, until, here)).collect()
    }

    #[test]
    fn a_visit_has_a_beginning_and_an_end_and_a_short_break_is_none() {
        let (folder, open) = book("times");
        let book = open();
        assert!(!note(&book, "", 90), "nothing happened");
        assert!(note(&book, "a", 100) && !note(&book, "a", 150));
        assert!(note(&book, "ab", 200));
        assert!(note(&book, "b", 300));
        assert_eq!(lines(&book), [("Device b".into(), 200, None, true), ("Device a".into(), 100, Some(300), false)]);
        note(&book, "ab", 359);
        assert_eq!(lines(&book)[1], ("Device a".into(), 100, None, true));
        note(&book, "", 400);
        note(&book, "a", 460);
        assert_eq!(lines(&book)[0], ("Device a".into(), 460, None, true), "a minute is a new visit");
        // The clock was put back.
        note(&book, "", 500);
        note(&book, "a", 20);
        assert_eq!(lines(&book).len(), 3);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn it_survives_a_restart_and_a_sudden_end() {
        let (folder, open) = book("restart");
        let first = open();
        note(&first, "a", 100);
        note(&first, "b", 200);
        // Nobody knows when the second one left.
        let again = open();
        assert_eq!(lines(&again), [("Device b".into(), 200, None, false), ("Device a".into(), 100, Some(200), false)]);
        note(&again, "b", 210);
        assert_eq!(lines(&again).len(), 3);
        std::fs::write(folder.join("visits.json"), b"[{broken").unwrap();
        let broken = open();
        assert!(lines(&broken).is_empty() && note(&broken, "a", 300));
        assert_eq!(lines(&open()).len(), 1);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn it_does_not_grow_forever_and_can_be_emptied() {
        let (folder, open) = book("most");
        let book = open();
        for n in 0..150 {
            note(&book, "a", n * 1000);
            note(&book, "", n * 1000 + 10);
        }
        assert_eq!(lines(&book).len(), MOST);
        assert_eq!((lines(&book)[0].1, lines(&open())[MOST - 1].1), (149_000, 50_000));
        note(&book, "b", 1_000_000);
        book.clear().unwrap();
        assert_eq!(lines(&book), [("Device b".into(), 1_000_000, None, true)], "it is still here");
        assert!(book.forget() && !book.forget());
        assert!(lines(&open()).is_empty() && !folder.join("visits.json").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
