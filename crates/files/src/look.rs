//! The folders of this PC and of others, for the page that shows both beside each other. "Both sides in one window" in
//! docs/one-app.md has the rules. Nothing in here can write, delete or open anything.

use crate::names::is_path;
use crate::walk::{is_own, size_and_time};
use crate::{blocking, Files, Inner, Refused, Thing, With};
use nodedesk_link::{ConnectError, Gone, PostError, Reader, Session, Writer};
use nodedesk_wire::look::{Item, Look, No, MOST, MOST_BYTES};
use nodedesk_wire::post::MAX_ITEMS;
use nodedesk_wire::{frame, parse, End};
use serde::Serialize;
use std::cmp::Reverse;
use std::fs::{self, Metadata};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::time::{timeout, timeout_at, Instant};

/// A question may take so long to get through.
const GREETING: Duration = Duration::from_secs(10);
/// An answer may have to wait for a disk that sleeps.
const ANSWER: Duration = Duration::from_secs(20);
/// The PC ends a connection on which nobody asks anything for so long.
const QUIET: Duration = Duration::from_secs(60);
const CALL: Duration = Duration::from_secs(45);
/// The reason of an end can come a little later than the end of a stream.
const LAST_WORD: Duration = Duration::from_secs(3);

/// Where somebody can begin to look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Root {
    /// `desktop`, `documents`, `downloads`, `music`, `pictures`, `videos`, or a disk such as `C:`.
    pub name: String,
    pub path: PathBuf,
}

/// What is in a folder, for the page.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct Folder {
    pub items: Vec<Item>,
    pub more: bool,
}

/// Why nobody can see the folders of another PC now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blind {
    Away,
    NoInternet,
    /// Connections are turned off there.
    Off,
    /// NodeDesk there has no door for this.
    Older,
    /// It does not know this device.
    Removed,
    /// It has answered.
    No(No),
}

impl From<End> for Blind {
    fn from(end: End) -> Self {
        match end {
            End::Off => Self::Off,
            End::OldVersion => Self::Older,
            End::Removed => Self::Removed,
            End::Closed | End::Replaced | End::EndedThere | End::Closing => Self::Away,
        }
    }
}

/// An open connection to a PC.
pub(crate) struct Line {
    session: Session,
    out: Writer,
    inn: Reader,
    /// The number of the last question.
    last: u32,
}

impl Drop for Line {
    fn drop(&mut self) {
        self.session.end(End::Closed);
    }
}

impl Line {
    async fn ask(&mut self, question: impl FnOnce(u32) -> Look) -> Result<Look, Gone> {
        self.last = self.last.wrapping_add(1);
        let last = self.last;
        timeout(GREETING, self.out.send(&frame(&question(last)))).await.unwrap_or(Err(Gone))?;
        let until = Instant::now() + ANSWER;
        loop {
            let record = timeout_at(until, self.inn.next()).await.unwrap_or(Err(Gone))?;
            match parse(&record) {
                Some(answer @ (Look::Folder { n, .. } | Look::Coming { n } | Look::No { n, .. })) if n == last => return Ok(answer),
                _ => {}
            }
        }
    }

    async fn missed(&self) -> Blind {
        let end = timeout(LAST_WORD, self.session.ended()).await.ok().flatten();
        end.map_or(Blind::Away, Blind::from)
    }
}

impl Files {
    /// What is in this folder here. An empty path: where one can begin. Waits for the disk.
    pub fn own_folder(&self, path: &[String]) -> Result<Folder, No> {
        self.0.folder(path)
    }

    /// The things with these names in this folder here, to be sent. Waits for the disk.
    pub fn own_things(&self, path: &[String], names: &[String]) -> Result<Vec<PathBuf>, No> {
        self.0.things(path, names)
    }

    /// The same as [`Files::own_folder`] on another PC.
    pub async fn folder_of(&self, device: &str, path: Vec<String>) -> Result<Folder, Blind> {
        match self.0.ask(device, true, |n| Look::List { n, path: path.clone() }).await? {
            Look::Folder { items, more, .. } => Ok(Folder { items: items.into_iter().filter(|item| is_name(&item.name) || path.is_empty()).collect(), more }),
            Look::No { why, .. } => Err(Blind::No(why)),
            _ => Err(Blind::No(No::Failed)),
        }
    }

    /// Another PC sends these things to this device. They come like everything that somebody sends there.
    pub async fn fetch(&self, device: &str, path: Vec<String>, names: Vec<String>) -> Result<(), Blind> {
        match self.0.ask(device, false, |n| Look::Want { n, path, names }).await? {
            Look::Coming { .. } => Ok(()),
            Look::No { why, .. } => Err(Blind::No(why)),
            _ => Err(Blind::No(No::Failed)),
        }
    }

    /// Another PC sends what somebody has marked there to this device.
    pub async fn fetch_marked(&self, device: &str) -> Result<(), Blind> {
        match self.0.ask(device, false, |n| Look::Marked { n }).await? {
            Look::Coming { .. } => Ok(()),
            Look::No { why, .. } => Err(Blind::No(why)),
            _ => Err(Blind::No(No::Failed)),
        }
    }

    /// A device that the door of this PC has let in for looking into its folders. Returns at once.
    pub fn looks(&self, session: Session, out: Writer, inn: Reader) {
        let files = self.clone();
        if *files.0.closing.borrow() {
            return session.end(End::Closing);
        }
        let Some(device) = files.0.account.devices().into_iter().find(|device| device.id == session.id()) else {
            return session.end(End::Removed);
        };
        let with = With::from(device);
        let guest = files.0.guest(&with.id, &session);
        self.0.runtime.spawn(async move {
            files.0.say("Files: a device looks into the folders");
            files.show(&with, out, inn).await;
            // Letting go of a connection does not end it, because the host has a copy.
            session.end(End::Closed);
            drop(guest);
        });
    }

    async fn show(&self, with: &With, mut out: Writer, mut inn: Reader) {
        while let Ok(Ok(record)) = timeout(QUIET, inn.next()).await {
            let there = self.0.clone();
            let answer = match parse(&record) {
                Some(Look::List { n, path }) => match blocking(move || there.shown(&path)).await.unwrap_or(Err(No::Failed)) {
                    Ok(Folder { items, more }) => Look::Folder { n, items, more },
                    Err(why) => Look::No { n, why },
                },
                Some(Look::Want { n, path, names }) => self.answer(with, n, move || there.things(&path, &names)).await,
                Some(Look::Marked { n }) => self.answer(with, n, move || there.marked()).await,
                _ => continue,
            };
            if !matches!(timeout(ANSWER, out.send(&frame(&answer))).await, Ok(Ok(()))) {
                return;
            }
        }
    }

    /// Sends what `find` finds. It may wait for the disk.
    async fn answer(&self, with: &With, n: u32, find: impl FnOnce() -> Result<Vec<PathBuf>, No> + Send + 'static) -> Look {
        let there = self.0.clone();
        let found = blocking(move || if there.place.locked() { Err(No::Locked) } else { find() }).await;
        match found.unwrap_or(Err(No::Failed)).and_then(|paths| self.give(with, paths)) {
            Ok(()) => Look::Coming { n },
            Err(why) => Look::No { n, why },
        }
    }

    fn give(&self, with: &With, paths: Vec<PathBuf>) -> Result<(), No> {
        self.0.say(&format!("Files: a device wants {} of them", paths.len()));
        self.send(&with.id, paths.into_iter().map(Thing::At).collect()).map(drop).map_err(|refused| match refused {
            Refused::Many => No::Many,
            Refused::Busy => No::Busy,
            Refused::Unknown => No::Failed,
        })
    }
}

impl Inner {
    /// Asks a PC something. `twice`: it does no harm if the PC hears it a second time.
    async fn ask(self: &Arc<Self>, device: &str, twice: bool, question: impl FnOnce(u32) -> Look + Clone) -> Result<Look, Blind> {
        let place = crate::hold(&self.looks).entry(device.into()).or_default().clone();
        let mut place = place.lock().await;
        // One question at a time. The PC may have ended a connection on which nobody asked anything.
        if let Some(mut line) = place.take().filter(|line| !line.session.over()) {
            match line.ask(question.clone()).await {
                Ok(answer) => {
                    *place = Some(line);
                    return Ok(answer);
                }
                Err(Gone) if !twice => return Err(line.missed().await),
                Err(Gone) => {}
            }
        }
        let (session, out, inn) = timeout(CALL, self.link.look(device)).await.map_err(|_| Blind::Away)?.map_err(|error| match error {
            PostError::Older => Blind::Older,
            PostError::Shut | PostError::Other(ConnectError::Unreachable) => Blind::Away,
            PostError::Other(ConnectError::NoInternet) => Blind::NoInternet,
            PostError::Other(ConnectError::Refused(end)) => end.into(),
        })?;
        let mut line = Line { session, out, inn, last: 0 };
        match line.ask(question).await {
            Ok(answer) => {
                *place = Some(line);
                Ok(answer)
            }
            Err(Gone) => Err(line.missed().await),
        }
    }

    /// For others.
    fn shown(&self, path: &[String]) -> Result<Folder, No> {
        if self.place.locked() { Err(No::Locked) } else { self.folder(path) }
    }

    fn folder(&self, path: &[String]) -> Result<Folder, No> {
        if path.is_empty() {
            let items = self.place.roots().into_iter().map(|root| Item { name: root.name, folder: true, ..Item::default() });
            return Ok(Folder { items: items.collect(), more: false });
        }
        let at = self.find(path)?;
        let own = self.place.own().and_then(|own| fs::canonicalize(own).ok());
        let (mut items, mut more) = (vec![], false);
        for entry in fs::read_dir(&at).map_err(no)? {
            let entry = entry.map_err(no)?;
            // Deleted in this moment.
            let Ok(about) = entry.metadata() else { continue };
            // Nobody could ask for a name that is no proper text.
            let Ok(name) = entry.file_name().into_string() else { continue };
            let folder = about.is_dir();
            if about.is_symlink() || !(folder || about.is_file()) || is_hidden(&about) || !is_name(&name) {
                continue;
            }
            if folder && is_own(own.as_deref(), &entry.path()) {
                continue;
            }
            if items.len() >= MAX_ITEMS as usize {
                more = true;
                break;
            }
            let (size, time) = size_and_time(&about);
            items.push(Item { name, folder, size: if folder { 0 } else { size }, time });
        }
        items.sort_by_cached_key(|item| (Reverse(item.folder), item.name.to_lowercase()));
        let mut bytes = 0;
        let fits = items.iter().take(MOST).take_while(|item| {
            bytes += item.name.len();
            bytes <= MOST_BYTES
        });
        let count = fits.count();
        more |= count < items.len();
        items.truncate(count);
        Ok(Folder { items, more })
    }

    fn things(&self, path: &[String], names: &[String]) -> Result<Vec<PathBuf>, No> {
        // Nobody sends all disks at once.
        if path.is_empty() || names.is_empty() {
            return Err(No::Gone);
        }
        if names.len() > MAX_ITEMS as usize {
            return Err(No::Many);
        }
        let at = self.find(path)?;
        names.iter().map(|name| self.step(&at, name).map(|(path, _)| path)).collect()
    }

    /// What somebody has marked on this PC. They see it there, so it may be hidden, but nothing of NodeDesk goes along.
    fn marked(&self) -> Result<Vec<PathBuf>, No> {
        let own = self.place.own().and_then(|own| fs::canonicalize(own).ok());
        // A whole disk has no name.
        let mut paths: Vec<_> = self.place.marked().into_iter().filter(|path| path.is_absolute() && path.file_name().is_some()).collect();
        paths.retain(|path| {
            let there = fs::symlink_metadata(path).is_ok_and(|about| !about.is_symlink());
            there && own.as_ref().is_none_or(|own| fs::canonicalize(path).is_ok_and(|path| !path.starts_with(own)))
        });
        match paths.len() {
            0 => Err(No::Gone),
            many if many > MAX_ITEMS as usize => Err(No::Many),
            _ => Ok(paths),
        }
    }

    /// The folder with this path.
    fn find(&self, path: &[String]) -> Result<PathBuf, No> {
        let (first, rest) = path.split_first().filter(|_| is_path(path)).ok_or(No::Gone)?;
        let root = self.place.roots().into_iter().find(|root| root.name == *first).ok_or(No::Gone)?;
        let mut at = root.path;
        for name in rest {
            let (next, about) = self.step(&at, name)?;
            if !about.is_dir() {
                return Err(No::Gone);
            }
            at = next;
        }
        Ok(at)
    }

    /// One thing in this folder, if others may see it.
    fn step(&self, folder: &Path, name: &str) -> Result<(PathBuf, Metadata), No> {
        if !is_name(name) {
            return Err(No::Gone);
        }
        let path = folder.join(name);
        let about = fs::symlink_metadata(&path).map_err(no)?;
        // Windows knows a folder by several names, so only the real ones can be compared.
        let own = || Some(fs::canonicalize(self.place.own()?).ok()? == fs::canonicalize(&path).ok()?);
        if about.is_symlink() || is_hidden(&about) || about.is_dir() && own() == Some(true) { Err(No::Gone) } else { Ok((path, about)) }
    }
}

/// The name of one thing, that leads nowhere else.
fn is_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains(|c: char| matches!(c, '/' | '\\' | ':') || c.is_control())
        // Windows would leave these out and find something else.
        && !name.ends_with(['.', ' '])
}

fn no(error: std::io::Error) -> No {
    match error.kind() {
        ErrorKind::NotFound | ErrorKind::NotADirectory => No::Gone,
        ErrorKind::PermissionDenied => No::Denied,
        _ => No::Failed,
    }
}

/// The Explorer shows folders of the system that are not hidden, such as the one for sounds.
#[cfg(windows)]
fn is_hidden(about: &Metadata) -> bool {
    const HIDDEN: u32 = 2;
    std::os::windows::fs::MetadataExt::file_attributes(about) & HIDDEN != 0
}

#[cfg(not(windows))]
fn is_hidden(_: &Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_leads_nowhere_else() {
        for good in ["a", "Größe 1.txt", ".gitignore", "a..b", "NUL.txt"] {
            assert!(is_name(good), "{good}");
        }
        for bad in ["", ".", "..", "../a", "a\\b", "C:", "a.txt:hidden", "a\nb", "\0", "a.", "a ", "..."] {
            assert!(!is_name(bad), "{bad:?}");
        }
    }
}
