//! The log file. Its lines never contain e-mail addresses, keys, text or the names of devices.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use time::OffsetDateTime;

/// A full file is kept once more under another name and then replaced.
const LIMIT: u64 = 1 << 20;

struct Log {
    path: PathBuf,
    file: File,
    size: u64,
    limit: u64,
}

static LOG: Mutex<Option<Log>> = Mutex::new(None);

impl Log {
    fn open(path: PathBuf, limit: u64) -> io::Result<Self> {
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        let size = file.metadata()?.len();
        Ok(Self { path, file, size, limit })
    }

    fn write(&mut self, line: &str) -> io::Result<()> {
        if self.size + line.len() as u64 > self.limit {
            std::fs::rename(&self.path, self.path.with_extension("old.log"))?;
            *self = Self::open(self.path.clone(), self.limit)?;
        }
        self.file.write_all(line.as_bytes())?;
        self.size += line.len() as u64;
        Ok(())
    }
}

pub fn open(folder: &Path) {
    let log = std::fs::create_dir_all(folder).and_then(|()| Log::open(folder.join("nodedesk.log"), LIMIT));
    *LOG.lock().unwrap_or_else(PoisonError::into_inner) = log.ok();
    std::panic::set_hook(Box::new(|panic| {
        // The message is left out because it may quote a text.
        let place = panic.location().map(|l| (Path::new(l.file()).file_name().unwrap_or_default(), l.line()));
        say(&format!("NodeDesk failed: {place:?}"));
    }));
}

/// Without a log file, for example on a full disk, NodeDesk goes on without one.
pub fn say(line: &str) {
    let now = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc());
    let (date, time) = (now.date(), now.time());
    let line = format!(
        "{date} {:02}:{:02}:{:02}  {}\r\n",
        time.hour(),
        time.minute(),
        time.second(),
        line.replace(['\r', '\n'], " ")
    );
    if let Some(log) = &mut *LOG.lock().unwrap_or_else(PoisonError::into_inner) {
        log.write(&line).ok();
    }
}

/// Everything that is still there, for a report. `about` stands above it.
pub fn report(folder: &Path, about: &str) -> String {
    let read = |name: &str| std::fs::read(folder.join(name)).map(|all| String::from_utf8_lossy(&all).into_owned()).unwrap_or_default();
    format!("{about}\r\n\r\n{}{}", read("nodedesk.old.log"), read("nodedesk.log"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_log_is_kept_once_and_then_replaced() {
        let folder = std::env::temp_dir().join(format!("nodedesk-log-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("nodedesk.log");
        let read = |name: &str| std::fs::read_to_string(folder.join(name)).unwrap();
        let mut log = Log::open(path.clone(), 11).unwrap();
        for line in ["first\n", "two\n", "third\n", "four\n", "fifth\n"] {
            log.write(line).unwrap();
        }
        assert_eq!((read("nodedesk.old.log").as_str(), read("nodedesk.log").as_str()), ("third\nfour\n", "fifth\n"));
        drop(log);
        // What is already there counts after a restart.
        Log::open(path, 11).unwrap().write("sixth\n").unwrap();
        assert_eq!((read("nodedesk.old.log").as_str(), read("nodedesk.log").as_str()), ("fifth\n", "sixth\n"));
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2);
        assert_eq!(report(&folder, "NodeDesk 1"), "NodeDesk 1\r\n\r\nfifth\nsixth\n");
        assert_eq!(report(&folder.join("nothing"), "NodeDesk 1"), "NodeDesk 1\r\n\r\n");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
