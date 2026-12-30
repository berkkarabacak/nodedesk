//! What a person chose, with everything that is in the folders.

use crate::names::Text;
use crate::Thing;
use nodedesk_wire::files::{clean, numbered};
use nodedesk_wire::post::{Head, Why, MAX_ITEMS, MAX_PARTS, MAX_PATH, MAX_SIZE};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::{self, File, Metadata};
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

/// Everything in a batch, in the order in which it is sent.
#[derive(Debug, Clone)]
pub struct Plan {
    entries: Vec<Entry>,
    links: u32,
    /// Only for a plan that cannot be saved. [`Entry::open`] is a place in here.
    open: Vec<Arc<File>>,
}

/// One line in the notes. Paths are put together only when somebody asks, because there can be very many.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    /// The folder around it.
    #[serde(rename = "in", default, skip_serializing_if = "Option::is_none")]
    parent: Option<u32>,
    /// As the taker hears it.
    name: String,
    /// Where it is: the whole path for what the person chose, else the name on this disk if it is another one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    at: Option<Text>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    folder: bool,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    time: u64,
    /// It is clear already that it cannot be sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    why: Option<Why>,
    #[serde(skip)]
    open: Option<usize>,
}

/// The first line in the notes.
#[derive(Serialize, Deserialize)]
struct Top {
    items: usize,
    links: u32,
}

/// One file or folder of a [`Plan`].
#[derive(Debug, Clone)]
pub struct Item {
    /// As it goes to the taker, with size and time from when the plan was made. `from` is left open. `why` is only
    /// there if it is clear already that the item cannot be sent, and [`Body::open`](crate::read::Body::open) says the
    /// same.
    pub head: Head,
    /// `None` for a folder.
    pub from: Option<Origin>,
}

/// Where the bytes of a file are.
#[derive(Debug, Clone)]
pub enum Origin {
    Disk(PathBuf),
    /// The person's other app opened it. A plan with such a file cannot be saved.
    Open(Arc<File>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Counts {
    pub files: u32,
    pub folders: u32,
    pub bytes: u64,
    /// So many links inside of folders were left out.
    pub links: u32,
}

/// Walks through everything until `stop` is true, and that is [`Why::Cancelled`]. The order is the same each time.
///
/// Fails only for the whole batch. A thing that is gone is an item all the same, and so is a folder that nobody may
/// look into. They fail when their turn comes, so that the person hears of it.
pub fn walk(things: Vec<Thing>, stop: &AtomicBool) -> Result<Plan, Why> {
    walk_beside(things, None, stop)
}

/// The same, but this folder stays behind when it is somewhere in there. A person can still choose it itself.
pub(crate) fn walk_beside(things: Vec<Thing>, own: Option<&Path>, stop: &AtomicBool) -> Result<Plan, Why> {
    let own = own.and_then(|own| fs::canonicalize(own).ok());
    let mut walk = Walk { plan: Plan { entries: vec![], links: 0, open: vec![] }, waiting: 0, own, stop };
    let mut names = Names::default();
    let mut left = things.len();
    for thing in things {
        left -= 1;
        walk.waiting = left;
        walk.room(1)?;
        match thing {
            Thing::At(path) => {
                // Without this, "." has no name.
                let path = std::path::absolute(&path).unwrap_or(path);
                let name = names.free(name_of(&path));
                // A link that the person chose is followed, one inside of a folder is not.
                let about = fs::metadata(&path).ok();
                let at = Some(Text::from(path.clone().into_os_string()));
                match about {
                    Some(about) if about.is_dir() => walk.folder(Entry::folder(None, name, at), &path)?,
                    about => walk.plan.entries.push(Entry::file(None, name, at, about.as_ref())),
                }
            }
            Thing::Open { name, size, file } => {
                let about = file.metadata().ok().filter(Metadata::is_file);
                let mut entry = Entry::file(None, names.free(clean(&name)), None, about.as_ref());
                if about.is_none() {
                    entry.size = size.min(MAX_SIZE);
                }
                entry.open = Some(walk.plan.open.len());
                walk.plan.open.push(Arc::new(file));
                walk.plan.entries.push(entry);
            }
        }
    }
    Ok(walk.plan)
}

struct Walk<'a> {
    plan: Plan,
    /// Known already, but not in the plan yet.
    waiting: usize,
    /// With its real name.
    own: Option<PathBuf>,
    stop: &'a AtomicBool,
}

impl Walk<'_> {
    fn room(&self, more: usize) -> Result<(), Why> {
        if self.stop.load(Relaxed) {
            return Err(Why::Cancelled);
        }
        if self.plan.entries.len() + self.waiting + more > MAX_ITEMS as usize { Err(Why::Many) } else { Ok(()) }
    }

    /// The folder and everything in it. The depth has the limit of a path, so this may call itself.
    fn folder(&mut self, mut folder: Entry, path: &Path) -> Result<(), Why> {
        let (mut files, mut folders) = match self.list(path)? {
            Ok(found) => found,
            Err(_) => {
                // As a file it fails when it is opened, with the right reason.
                folder.folder = false;
                self.plan.entries.push(folder);
                return Ok(());
            }
        };
        let around = self.plan.path_of(&folder);
        let longest = files.iter().map(|(name, _)| name).chain(&folders).map(|name| name.to_string_lossy().len()).max();
        // The 8 are for a number behind a name.
        let length = |longest| around.iter().map(String::len).sum::<usize>() + longest + 8;
        if longest.is_some_and(|longest| around.len() >= MAX_PARTS || length(longest) > MAX_PATH) {
            // No head can say where these things are.
            folder.folder = false;
            folder.why = Some(Why::Long);
            self.plan.entries.push(folder);
            return Ok(());
        }
        files.sort_by(|a, b| a.0.cmp(&b.0));
        folders.sort();
        let here = Some(self.plan.entries.len() as u32);
        self.plan.entries.push(folder);
        let mut names = Names::default();
        let mut split = |real: OsString| match real.into_string() {
            Ok(name) => (names.free(name), None),
            Err(real) => (names.free(real.to_string_lossy().into_owned()), Some(Text::Raw(real))),
        };
        for (real, about) in files {
            let (name, at) = split(real);
            self.plan.entries.push(Entry { parent: here, name, at, ..about });
        }
        self.waiting += folders.len();
        for real in folders {
            self.waiting -= 1;
            let path = path.join(&real);
            let (name, at) = split(real);
            self.folder(Entry::folder(here, name, at), &path)?;
        }
        Ok(())
    }

    /// What is directly in this folder: files, then folders. The inner error is one of this folder only.
    #[expect(clippy::type_complexity, reason = "used once")]
    fn list(&mut self, path: &Path) -> Result<io::Result<(Vec<(OsString, Entry)>, Vec<OsString>)>, Why> {
        let (mut files, mut folders, mut links) = (vec![], vec![], 0);
        let entries = match fs::read_dir(path) {
            Ok(entries) => entries,
            Err(error) => return Ok(Err(error)),
        };
        for entry in entries {
            self.room(1 + files.len() + folders.len())?;
            // Half a folder would look like a whole one.
            let (entry, about) = match entry.and_then(|entry| entry.metadata().map(|about| (entry, about))) {
                Ok(found) => found,
                // Deleted in this moment.
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Ok(Err(error)),
            };
            // A link can lead anywhere and in circles. Files that only live in the cloud are no links.
            if about.is_symlink() {
                links += 1;
            } else if about.is_dir() {
                if !is_own(self.own.as_deref(), &entry.path()) {
                    folders.push(entry.file_name());
                }
            } else if about.is_file() && !of_the_system(&about) {
                files.push((entry.file_name(), Entry::file(None, String::new(), None, Some(&about))));
            }
        }
        self.plan.links += links;
        Ok(Ok((files, folders)))
    }
}

impl Entry {
    fn folder(parent: Option<u32>, name: String, at: Option<Text>) -> Self {
        Self { parent, name, at, folder: true, size: 0, time: 0, why: None, open: None }
    }

    fn file(parent: Option<u32>, name: String, at: Option<Text>, about: Option<&Metadata>) -> Self {
        let (size, time) = about.map_or((0, 0), size_and_time);
        Self { parent, name, at, folder: false, size, time, why: None, open: None }
    }
}

/// The time in milliseconds since 1970, 0 if nobody knows.
pub(crate) fn size_and_time(about: &Metadata) -> (u64, u64) {
    let time = about.modified().ok().and_then(|time| time.duration_since(UNIX_EPOCH).ok());
    let time = time.and_then(|time| u64::try_from(time.as_millis()).ok()).unwrap_or(0);
    (about.len().min(MAX_SIZE), time.min(MAX_SIZE))
}

/// `own` has its real name already.
pub(crate) fn is_own(own: Option<&Path>, path: &Path) -> bool {
    let Some(own) = own.filter(|own| own.file_name().is_some_and(|name| path.file_name().is_some_and(|other| name.eq_ignore_ascii_case(other)))) else {
        return false;
    };
    fs::canonicalize(path).is_ok_and(|path| path == own)
}

/// Such as `desktop.ini` and `Thumbs.db`: hidden, and Windows made it.
#[cfg(windows)]
fn of_the_system(about: &Metadata) -> bool {
    const HIDDEN_AND_SYSTEM: u32 = 2 | 4;
    std::os::windows::fs::MetadataExt::file_attributes(about) & HIDDEN_AND_SYSTEM == HIDDEN_AND_SYSTEM
}

#[cfg(not(windows))]
fn of_the_system(_: &Metadata) -> bool {
    false
}

/// For something that the person chose.
fn name_of(path: &Path) -> String {
    match path.file_name() {
        Some(name) => name.to_string_lossy().into_owned(),
        // A whole disk, such as "D:\".
        None => clean(path.to_string_lossy().trim_end_matches(['/', '\\', ':'])),
    }
}

/// Two things in one folder may not have the same name, or the taker could not tell whose files are whose.
#[derive(Default)]
struct Names(HashMap<String, u32>);

impl Names {
    fn free(&mut self, name: String) -> String {
        let Some(last) = self.0.get(&name).copied() else {
            self.0.insert(name.clone(), 1);
            return name;
        };
        let (mut number, mut other) = (last, name.clone());
        while self.0.contains_key(&other) {
            number += 1;
            other = numbered(&name, number);
        }
        self.0.insert(name, number);
        self.0.insert(other.clone(), 1);
        other
    }
}

impl Plan {
    pub fn item(&self, n: u32) -> Option<Item> {
        let entry = self.entries.get(n as usize)?;
        let &Entry { folder, size, time, why, .. } = entry;
        let head = Head { n, path: self.path_of(entry), folder, size, time, from: 0, why };
        let from = match entry.open {
            _ if folder => None,
            Some(open) => Some(Origin::Open(self.open.get(open)?.clone())),
            None => Some(Origin::Disk(self.place_of(entry))),
        };
        Some(Item { head, from })
    }

    pub fn counts(&self) -> Counts {
        let folders = self.entries.iter().filter(|entry| entry.folder).count() as u32;
        let bytes = self.entries.iter().fold(0u64, |sum, entry| sum.saturating_add(entry.size)).min(MAX_SIZE);
        Counts { files: self.entries.len() as u32 - folders, folders, bytes, links: self.links }
    }

    /// The entry and all folders around it, the entry first.
    fn up<'a>(&'a self, entry: &'a Entry) -> impl Iterator<Item = &'a Entry> {
        std::iter::successors(Some(entry), |entry| self.entries.get(entry.parent? as usize))
    }

    fn path_of(&self, entry: &Entry) -> Vec<String> {
        let mut path: Vec<_> = self.up(entry).map(|entry| entry.name.clone()).collect();
        path.reverse();
        path
    }

    fn place_of(&self, entry: &Entry) -> PathBuf {
        let parts: Vec<_> = self.up(entry).collect();
        parts.iter().rev().map(|part| part.at.as_ref().map_or(part.name.as_ref(), AsRef::as_ref)).collect()
    }

    /// A new plan with these files only and the folders around them, for trying again. It is counted from 0.
    pub fn only(&self, files: &[u32]) -> Self {
        let mut keep = vec![false; self.entries.len()];
        for n in files {
            let mut next = Some(*n);
            while let Some(n) = next {
                match keep.get_mut(n as usize) {
                    Some(kept) if !*kept => *kept = true,
                    _ => break,
                }
                next = self.entries.get(n as usize).and_then(|entry| entry.parent);
            }
        }
        let mut new = vec![None; self.entries.len()];
        let mut entries: Vec<Entry> = vec![];
        for ((entry, kept), new_n) in self.entries.iter().zip(keep).zip(0..) {
            if kept {
                let parent = entry.parent.and_then(|parent| new.get(parent as usize).copied().flatten());
                if let Some(place) = new.get_mut(new_n as usize) {
                    *place = Some(entries.len() as u32);
                }
                entries.push(Entry { parent, ..entry.clone() });
            }
        }
        // The links were counted the first time.
        Self { entries, links: 0, open: self.open.clone() }
    }

    pub fn save(&self, to: &Path) -> io::Result<()> {
        if !self.open.is_empty() {
            return Err(io::ErrorKind::Unsupported.into());
        }
        // Half a list must never have the name of a whole one.
        let fresh = to.with_extension("new");
        let done = (|| {
            let mut file = BufWriter::new(File::create(&fresh)?);
            serde_json::to_writer(&mut file, &Top { items: self.entries.len(), links: self.links })?;
            for entry in &self.entries {
                file.write_all(b"\n")?;
                serde_json::to_writer(&mut file, entry)?;
            }
            file.into_inner().map_err(io::IntoInnerError::into_error)?.sync_all()?;
            fs::rename(&fresh, to)
        })();
        if done.is_err() {
            fs::remove_file(&fresh).ok();
        }
        done
    }

    /// `None` if it is not there or damaged.
    pub fn load(from: &Path) -> Option<Self> {
        let mut lines = BufReader::new(File::open(from).ok()?).lines();
        let top: Top = serde_json::from_str(&lines.next()?.ok()?).ok()?;
        let mut plan = Self { entries: vec![], links: top.links, open: vec![] };
        for line in lines {
            let entry: Entry = serde_json::from_str(&line.ok()?).ok()?;
            let around = match entry.parent {
                Some(parent) => plan.entries.get(parent as usize)?.folder,
                None => entry.at.is_some(),
            };
            if !around || plan.entries.len() >= MAX_ITEMS as usize {
                return None;
            }
            plan.entries.push(entry);
        }
        (plan.entries.len() == top.items).then_some(plan)
    }
}
