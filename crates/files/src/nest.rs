//! What comes in from all devices: the notes about it, the unfinished files, and the free space.

use crate::basket::Basket;
use crate::check::{from_hex, hex, Value};
use crate::names::{Text, UNFINISHED};
use crate::Place;
use nodedesk_wire::files::numbered;
use nodedesk_wire::post::{is_batch, Miss, Offer, Why, BLOCK, MAX_ITEMS, MAX_MISSES, MAX_SIZE, MAX_WAITING};
use nodedesk_wire::store::Store;
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// Unfinished files and the numbers of finished batches stay so long.
const KEEP: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// The notes of an unfinished batch stay longer. The giver may have paused it, and what arrived must not come twice.
const KEEP_NOTES: Duration = Duration::from_secs(90 * 24 * 60 * 60);
/// So many finished batches are remembered.
const MOST_OVER: usize = 200;
/// This much of the disk always stays free.
const SPARE: u64 = 500 << 20;
/// With less than this, unfinished files go after a day.
const LITTLE: u64 = 5 << 30;
/// After a break the giver can be back before the older connection has let go of its basket.
const LET_GO: Duration = Duration::from_secs(20);
/// So long after the start, a batch that nobody finds can be one whose notes another program still holds.
const UNREAD: Duration = Duration::from_secs(60);
/// So many tenths of a second we wait for another program that holds the notes.
const PATIENCE: u32 = 20;
/// Other things with the name of our folder, before we give up.
const FOLDERS: u32 = 20;

/// There is one for the whole app. Every batch is known by the device and its number together.
pub struct Nest(Arc<Shared>);

pub(crate) struct Shared {
    /// For the notes.
    folder: PathBuf,
    pub place: Arc<dyn Place>,
    over: Store<Vec<Ended>>,
    /// Those that are not over.
    batches: Mutex<Vec<Batch>>,
    let_go: Condvar,
    opened: SystemTime,
    swept: AtomicBool,
}

struct Batch {
    /// Both are empty as long as nobody could read the notes, see [`Shared::catch_up`].
    device: String,
    batch: String,
    /// Our own number for it, which is also in the names of its files.
    id: String,
    /// There is a basket.
    run: Option<Arc<Run>>,
}

/// What others have to know about a basket.
#[derive(Default)]
pub(crate) struct Run {
    /// Nobody wants the batch any more.
    pub gone: AtomicBool,
    /// So many bytes are still to come.
    need: AtomicU64,
}

/// A batch that is over, for a giver that did not hear it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Ended {
    device: String,
    batch: String,
    id: String,
    /// In seconds since 1970.
    at: u64,
    done: u32,
    failed: Vec<Miss>,
    same: u32,
    cancelled: bool,
}

/// The answer to an offer that needs no stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// The whole batch is here already. Only the last word got lost.
    Over { done: u32, failed: Vec<Miss>, same: u32 },
    /// It does not fit, was cancelled here, or breaks a rule.
    Stop(Why),
    /// Another program holds the notes. The giver has to ask once more, and then nothing is lost.
    Later,
}

impl Nest {
    /// Deletes nothing: who is signed in may not be known yet.
    pub fn open(data: &Path, place: Arc<dyn Place>) -> Self {
        let folder = data.join("files");
        fs::create_dir_all(&folder).ok();
        let over: Store<Vec<Ended>> = Store::open(&folder.join("over.json"));
        let mut batches = vec![];
        for id in logs(&folder) {
            if over.read().iter().any(|ended| ended.id == id) {
                continue;
            }
            let (device, batch) = match first_line(&log(&folder, &id), PATIENCE) {
                Ok(Some(Line::Batch { device, batch, .. })) => (device, batch),
                Err(error) if error.kind() != io::ErrorKind::NotFound => Default::default(),
                _ => continue,
            };
            batches.push(Batch { device, batch, id, run: None });
        }
        Self(Arc::new(Shared {
            folder,
            place,
            over,
            batches: Mutex::new(batches),
            let_go: Condvar::new(),
            opened: SystemTime::now(),
            swept: AtomicBool::new(false),
        }))
    }

    /// Finds the notes about this batch or begins new ones. Looks whether it fits beside everything else that is on
    /// its way. Only one basket of a batch at a time: if there is another one, this waits for it to be dropped.
    pub fn basket(&self, device: &str, offer: &Offer) -> Result<Basket, Reply> {
        let items = offer.files.checked_add(offer.folders).filter(|items| *items <= MAX_ITEMS);
        let items = items.ok_or(Reply::Stop(Why::Many))?;
        if !is_batch(&offer.batch) || offer.bytes > MAX_SIZE {
            return Err(Reply::Stop(Why::Failed));
        }
        let shared = &self.0;
        let run = Arc::new(Run::default());
        let (id, notes) = shared.begin(device, offer, &run)?;
        let known = notes.is_none();
        // From here on, dropping it lets go of the batch.
        let mut basket = Basket::new(shared.clone(), run, id.clone());
        let notes = match notes {
            Some(notes) => notes,
            None => match Notes::open(&log(&shared.folder, &id)).map_err(reason) {
                Ok(Some(notes)) => notes,
                Err(Why::InUse) => return Err(Reply::Later),
                // Damaged from the first line on, or somebody deleted it.
                _ => {
                    shared.remove(&id);
                    drop(basket);
                    return self.basket(device, offer);
                }
            },
        };
        if notes.items != items || notes.failed.len() >= MAX_MISSES {
            return Err(Reply::Stop(Why::Failed));
        }
        let after = offer.after.as_deref().filter(|after| *after != offer.batch);
        let old = after.and_then(|after| shared.notes_of(device, after));
        if let Err(why) = basket.fill(notes, old).and_then(|()| basket.fits()) {
            drop(basket);
            if !known {
                // Not one byte of it is here.
                shared.remove(&id);
            }
            return Err(Reply::Stop(why));
        }
        Ok(basket)
    }

    /// Either side wants the rest no more. Drop the basket first. Complete files stay, and the next offer of this
    /// batch gets [`Why::Cancelled`].
    pub fn cancel(&self, device: &str, batch: &str) {
        let shared = &self.0;
        // Nobody can fill our list with numbers that were never here.
        if let Some(id) = shared.find(device, batch) {
            shared.end(Ended { device: device.into(), batch: batch.into(), id: id.clone(), cancelled: true, ..Ended::default() });
            shared.remove(&id);
        }
    }

    /// The device was removed. `None`: this device was signed out, so everything goes.
    pub fn forget(&self, device: Option<&str>) {
        let shared = &self.0;
        shared.catch_up(&mut shared.batches());
        let theirs = |other: &str| device.is_none_or(|device| device == other);
        let ids: Vec<_> = shared.batches().iter().filter(|b| theirs(&b.device)).map(|b| b.id.clone()).collect();
        for id in ids {
            shared.remove(&id);
        }
        if device.is_none() || shared.over.read().iter().any(|ended| theirs(&ended.device)) {
            let mut gone = vec![];
            shared.over.change(|over| over.retain(|ended| {
                let stays = !theirs(&ended.device);
                if !stays {
                    gone.push(ended.id.clone());
                }
                stays
            }));
            for id in gone {
                fs::remove_file(log(&shared.folder, &id)).ok();
            }
        }
        shared.tidy(SystemTime::now());
    }

    /// Deletes what is too old. For the start, but only once it is known who is signed in, and then once a day.
    pub fn sweep(&self, now: SystemTime) {
        let shared = &self.0;
        let age = |then: SystemTime| age(now, then);
        shared.over.settle();
        let is_old = |ended: &Ended| {
            UNIX_EPOCH.checked_add(Duration::from_secs(ended.at)).is_some_and(|then| age(then) >= KEEP)
        };
        let old: Vec<_> = shared.over.read().iter().filter(|e| is_old(e)).map(|e| e.id.clone()).collect();
        if !old.is_empty() {
            shared.over.change(|over| over.retain(|ended| !old.contains(&ended.id)));
            for id in old {
                fs::remove_file(log(&shared.folder, &id)).ok();
            }
        }

        let mut idle: Vec<_> = shared
            .batches()
            .iter()
            .filter(|batch| batch.run.is_none())
            .map(|batch| (shared.touched(&batch.id), batch.id.clone()))
            .collect();
        idle.sort();
        let downloads = shared.place.downloads();
        let little = || {
            let free = downloads.as_deref().and_then(|folder| shared.place.free(folder));
            free.is_some_and(|free| free < LITTLE)
        };
        for (touched, id) in idle {
            if age(touched) >= KEEP_NOTES {
                shared.remove_idle(&id);
            } else if age(touched) >= KEEP || (age(touched) >= DAY && little()) {
                shared.remove_part(&id);
            }
        }
        shared.tidy(now);

        // What a crash left behind of the files that came through the connection of a screen. Later, or if it is
        // from after the start, it can be one that is on its way right now.
        if shared.swept.swap(true, SeqCst) {
            return;
        }
        for entry in downloads.iter().filter_map(|folder| fs::read_dir(folder).ok()).flatten().flatten() {
            let ours = entry.file_name().to_str().is_some_and(is_old_part);
            let Some(about) = entry.metadata().ok().filter(|about| ours && about.is_file()) else { continue };
            if about.modified().is_ok_and(|time| age(time) >= DAY && time < shared.opened) {
                fs::remove_file(entry.path()).ok();
            }
        }
    }
}

impl Shared {
    fn batches(&self) -> MutexGuard<'_, Vec<Batch>> {
        self.batches.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Reads the notes that another program held at the start.
    fn catch_up(&self, batches: &mut Vec<Batch>) {
        let unread: Vec<_> = batches.iter().filter(|b| b.batch.is_empty()).map(|b| b.id.clone()).collect();
        for id in unread {
            let Ok(Some(Line::Batch { device, batch, .. })) = first_line(&log(&self.folder, &id), 0) else { continue };
            if batches.iter().any(|b| b.device == device && b.batch == batch) {
                // It was begun anew meanwhile.
                batches.retain(|b| b.id != id);
                self.delete(&id);
            } else if let Some(unread) = batches.iter_mut().find(|b| b.id == id) {
                (unread.device, unread.batch) = (device, batch);
            }
        }
    }

    fn find(&self, device: &str, batch: &str) -> Option<String> {
        let mut batches = self.batches();
        self.catch_up(&mut batches);
        batches.iter().find(|b| b.device == device && b.batch == batch).map(|b| b.id.clone())
    }

    /// Takes the place of the one basket of this batch. With new notes if there are none.
    fn begin(&self, device: &str, offer: &Offer, run: &Arc<Run>) -> Result<(String, Option<Notes>), Reply> {
        let until = Instant::now() + LET_GO;
        let mut batches = self.batches();
        self.catch_up(&mut batches);
        loop {
            if let Some(ended) = self.over.read().iter().find(|e| e.device == device && e.batch == offer.batch) {
                return Err(match ended.cancelled {
                    true => Reply::Stop(Why::Cancelled),
                    false => Reply::Over { done: ended.done, failed: ended.failed.clone(), same: ended.same },
                });
            }
            match batches.iter_mut().find(|b| b.device == device && b.batch == offer.batch) {
                None => break,
                Some(batch) if batch.run.is_none() => {
                    batch.run = Some(run.clone());
                    return Ok((batch.id.clone(), None));
                }
                Some(_) => {}
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Reply::Stop(Why::InUse));
            }
            batches = self.let_go.wait_timeout(batches, left).unwrap_or_else(PoisonError::into_inner).0;
        }
        if batches.iter().any(|b| b.batch.is_empty()) && self.opened.elapsed().is_ok_and(|time| time < UNREAD) {
            return Err(Reply::Later);
        }
        let root = self.place.downloads().ok_or(Reply::Stop(Why::Failed))?;
        // A giver never has more than this, so the oldest is one that it has forgotten.
        let mut theirs: Vec<_> = batches
            .iter()
            .filter(|b| b.device == device && b.run.is_none())
            .map(|b| (self.touched(&b.id), b.id.clone()))
            .collect();
        if theirs.len() >= MAX_WAITING {
            theirs.sort();
            for (_, id) in theirs.iter().take(theirs.len() + 1 - MAX_WAITING) {
                batches.retain(|batch| batch.id != *id);
                self.delete(id);
            }
        }
        let id = number::<16>().map_err(Reply::Stop)?;
        // While nobody else can look: whoever forgets this device right now has to find these notes.
        let notes = Notes::begin(&log(&self.folder, &id), Line::Batch {
            batch: offer.batch.clone(),
            device: device.into(),
            root: root.into_os_string().into(),
            items: offer.files + offer.folders,
            bytes: offer.bytes,
        });
        let notes = notes.map_err(|error| {
            fs::remove_file(log(&self.folder, &id)).ok();
            Reply::Stop(reason(error))
        })?;
        batches.push(Batch {
            device: device.into(),
            batch: offer.batch.clone(),
            id: id.clone(),
            run: Some(run.clone()),
        });
        Ok((id, Some(notes)))
    }

    /// The notes of an earlier batch, for its folders.
    fn notes_of(&self, device: &str, batch: &str) -> Option<Notes> {
        let over = self.over.read().iter().find(|e| e.device == device && e.batch == batch).map(|e| e.id.clone());
        Notes::load(&log(&self.folder, &over.or_else(|| self.find(device, batch))?))
    }

    /// Whether this batch still fits, beside what all others need.
    pub fn fits(&self, run: &Arc<Run>, root: &Path, need: u64) -> bool {
        let batches = self.batches();
        let others = batches.iter().filter_map(|batch| batch.run.as_ref()).filter(|other| !Arc::ptr_eq(other, run));
        let all = others.fold(need.saturating_add(SPARE), |sum, other| sum.saturating_add(other.need.load(SeqCst)));
        let fits = self.place.free(root).is_none_or(|free| free >= all);
        run.need.store(if fits { need } else { 0 }, SeqCst);
        fits
    }

    /// The basket is not there any more.
    pub fn let_go(&self, run: &Arc<Run>) {
        for batch in self.batches().iter_mut() {
            if batch.run.as_ref().is_some_and(|other| Arc::ptr_eq(other, run)) {
                batch.run = None;
            }
        }
        self.let_go.notify_all();
    }

    /// Everything of this batch is settled. Its notes stay, for the folders in it.
    pub fn finished(&self, id: &str, done: u32, failed: Vec<Miss>, same: u32) {
        let mut batches = self.batches();
        let Some(at) = batches.iter().position(|batch| batch.id == id) else { return };
        let Batch { device, batch, id, .. } = batches.swap_remove(at);
        self.end(Ended { device, batch, id, done, failed, same, ..Ended::default() });
        self.let_go.notify_all();
    }

    fn end(&self, ended: Ended) {
        let at = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        let gone: Vec<_> = self.over.change(|over| {
            over.push(Ended { at, ..ended });
            let more = over.len().saturating_sub(MOST_OVER);
            over.drain(..more).collect()
        });
        for ended in gone {
            fs::remove_file(log(&self.folder, &ended.id)).ok();
        }
    }

    /// Nobody wants this batch any more. A basket of it hears of it with its next step, and deletes its file.
    fn remove(&self, id: &str) {
        let mut batches = self.batches();
        if let Some(at) = batches.iter().position(|batch| batch.id == id) {
            if let Some(run) = batches.swap_remove(at).run {
                run.gone.store(true, SeqCst);
            }
        }
        self.delete(id);
        self.let_go.notify_all();
    }

    fn remove_idle(&self, id: &str) {
        let mut batches = self.batches();
        if let Some(at) = batches.iter().position(|batch| batch.id == id && batch.run.is_none()) {
            batches.swap_remove(at);
            self.delete(id);
        }
    }

    /// Only the unfinished file, which has to begin anew then.
    fn remove_part(&self, id: &str) {
        let batches = self.batches();
        if batches.iter().any(|batch| batch.id == id && batch.run.is_none()) {
            self.delete_part(id);
        }
    }

    /// The unfinished file and the notes.
    fn delete(&self, id: &str) {
        self.delete_part(id);
        fs::remove_file(log(&self.folder, id)).ok();
    }

    fn delete_part(&self, id: &str) {
        if let Some(part) = Notes::load(&log(&self.folder, id)).and_then(|notes| notes.part()) {
            fs::remove_file(part).ok();
        }
        // The notes may be damaged, or another program holds them.
        for (part, _) in self.parts().filter(|(_, other)| other == id) {
            fs::remove_file(part).ok();
        }
    }

    /// The folders for unfinished files.
    fn folders(&self) -> impl Iterator<Item = PathBuf> {
        let root = self.place.downloads();
        let folders = root.into_iter().flat_map(|root| (1..=FOLDERS).map(move |n| root.join(numbered(UNFINISHED, n))));
        folders.filter(|folder| is_folder(folder))
    }

    /// The unfinished files in Downloads, each with the number of its batch.
    fn parts(&self) -> impl Iterator<Item = (PathBuf, String)> {
        let entries = self.folders().filter_map(|folder| fs::read_dir(folder).ok()).flatten().flatten();
        entries.filter_map(|entry| Some((entry.path(), id_of(entry.file_name().to_str()?)?.to_string())))
    }

    /// When something was last written for this batch.
    fn touched(&self, id: &str) -> SystemTime {
        // A break always leaves something in the notes or not one new byte, so nobody has to look for the file.
        fs::metadata(log(&self.folder, id)).and_then(|about| about.modified()).unwrap_or(UNIX_EPOCH)
    }

    /// Deletes notes and unfinished files that belong to nothing, and the folder for them if it is empty.
    pub fn tidy(&self, now: SystemTime) {
        let batches = self.batches();
        let known = |id: &str| batches.iter().any(|batch| batch.id == id);
        let ours = logs(&self.folder);
        for id in &ours {
            // As long as the list of finished ones cannot be read, nobody knows.
            if self.over.is_read() && !known(id) && !self.over.read().iter().any(|ended| ended.id == *id) {
                self.delete(id);
            }
        }
        for (part, id) in self.parts().filter(|(_, id)| !known(id)) {
            // Another PC can save into the same folder, and then it is on its way there. No PC keeps one for longer.
            let touched = fs::symlink_metadata(&part).and_then(|about| about.modified());
            if ours.contains(&id) || touched.is_ok_and(|touched| age(now, touched) >= KEEP) {
                fs::remove_file(part).ok();
            }
        }
        for folder in self.folders() {
            // Works only if nothing is in it.
            fs::remove_dir(folder).ok();
        }
    }

    /// The name of the folder for unfinished files, and it is there. A folder of the person stays alone.
    pub fn unfinished(&self, root: &Path) -> Result<String, Why> {
        for number in 1..=FOLDERS {
            let name = numbered(UNFINISHED, number);
            let folder = root.join(&name);
            match fs::create_dir(&folder) {
                Ok(()) => self.place.hide(&folder),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    let ours = |entry: io::Result<fs::DirEntry>| {
                        entry.is_ok_and(|entry| entry.file_name().to_str().and_then(id_of).is_some())
                    };
                    if !is_folder(&folder) || !fs::read_dir(&folder).is_ok_and(|mut all| all.all(ours)) {
                        continue;
                    }
                }
                Err(error) => return Err(reason(error)),
            }
            return Ok(name);
        }
        Err(Why::Failed)
    }
}

/// A clock that was put back makes nothing old.
fn age(now: SystemTime, then: SystemTime) -> Duration {
    now.duration_since(then).unwrap_or_default()
}

/// A real folder and no link to one.
pub(crate) fn is_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|about| about.is_dir())
}

pub(crate) fn reason(error: io::Error) -> Why {
    // Windows has a second number for a full disk that Rust does not know.
    if cfg!(windows) && error.raw_os_error() == Some(39) { Why::Full } else { error.into() }
}

/// A random number with so many bytes.
pub(crate) fn number<const BYTES: usize>() -> Result<String, Why> {
    let mut bytes = [0; BYTES];
    SystemRandom::new().fill(&mut bytes).map_err(|_| Why::Failed)?;
    Ok(hex(&bytes))
}

fn log(folder: &Path, id: &str) -> PathBuf {
    folder.join(format!("in-{id}.log"))
}

/// Our own numbers of all notes in the folder.
fn logs(folder: &Path) -> Vec<String> {
    let names = fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|entry| entry.file_name().into_string().ok());
    names.filter_map(|name| Some(name.strip_prefix("in-")?.strip_suffix(".log")?.to_string())).filter(|id| is_batch(id)).collect()
}

/// The number of the batch in the name of an unfinished file: `<number>-<8 letters>.part`.
fn id_of(name: &str) -> Option<&str> {
    let (id, rest) = name.strip_suffix(".part")?.split_once('-')?;
    (is_batch(id) && rest.len() == 8 && is_hex(rest)).then_some(id)
}

/// `NodeDesk <hex>-<hex>.part`, see `Landing` in `crates/wire`.
fn is_old_part(name: &str) -> bool {
    let parts = name.strip_prefix("NodeDesk ").and_then(|name| name.strip_suffix(".part")?.split_once('-'));
    parts.is_some_and(|(time, number)| is_hex(time) && is_hex(number))
}

fn is_hex(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// One line of the notes. They are only added. What a line says about the disk is true before it is written, except
/// for [`Line::Done`].
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub(crate) enum Line {
    /// Always the first.
    Batch { batch: String, device: String, root: Text, items: u32, bytes: u64 },
    /// The next item is a folder, or an earlier one got another place.
    Dir { id: u32, dir: Dir },
    /// The next item is a file. `part` is the name of the unfinished one and `at` the folder of it.
    File { at: String, part: String },
    /// These blocks are on the disk, behind the first `after` ones.
    Blocks { after: usize, values: Vec<String> },
    /// The file gets this name in the next moment. If the unfinished file is still there, it did not.
    Done {
        name: String,
        dir: Option<u32>,
        size: u64,
        /// Its checksum and its last change, to find it again. Older versions did not write them.
        #[serde(default)]
        check: String,
        #[serde(default)]
        time: u64,
    },
    /// It did not.
    Undo,
    /// The next item does not come. `name` only for the first one.
    Miss { why: Why, size: u64, name: Option<String> },
    /// Everything is here and is read again: these blocks of this file, behind the first `after` ones, and the files
    /// before it. `same` of those are the same.
    Again { file: usize, same: u32, after: usize, values: Vec<String> },
    /// This file is not the same any more and is deleted.
    Bad { file: usize },
}

/// A folder of the batch.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Dir {
    /// The folder around it.
    #[serde(rename = "in", default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<u32>,
    /// What the giver calls it. Not the name itself, because that can be very long.
    pub key: String,
    /// The name that it should have, and the one that it got.
    pub name: String,
    pub here: String,
    /// The same folder in the earlier batch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old: Option<u32>,
    /// It is not there, and so nothing in it can come.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<Why>,
}

/// The unfinished file.
#[derive(Debug, Clone)]
pub(crate) struct Open {
    pub at: String,
    pub part: String,
    pub blocks: Vec<Value>,
}

/// A file that has its name.
#[derive(Debug, Clone)]
pub(crate) struct Arrived {
    pub n: u32,
    pub name: String,
    pub dir: Option<u32>,
    pub size: u64,
    /// Empty if nobody wrote it down.
    pub check: String,
    pub time: u64,
}

/// How far the batch was read again.
#[derive(Debug, Clone, Default)]
pub(crate) struct Again {
    /// The place in [`Notes::arrived`]. Everything before it is settled.
    pub file: usize,
    pub same: u32,
    /// Of this file, as they are on the disk now.
    pub blocks: Vec<Value>,
}

/// What the notes say about a batch.
pub(crate) struct Notes {
    log: File,
    /// Where the next line goes.
    end: u64,
    pub root: PathBuf,
    pub items: u32,
    pub bytes: u64,
    pub next: u32,
    pub dirs: Vec<Dir>,
    keys: HashMap<(Option<u32>, String), u32>,
    pub open: Option<Open>,
    /// The file before the next item.
    last: Option<(Open, String, Option<u32>, u64)>,
    pub done: u32,
    /// The size of everything before the next item.
    pub settled: u64,
    pub failed: Vec<Miss>,
    pub first: Option<String>,
    /// The files that are directly in Downloads.
    pub top: Vec<String>,
    pub arrived: Vec<Arrived>,
    pub again: Again,
}

impl Notes {
    fn new(log: File, first: Line) -> Option<Self> {
        let Line::Batch { root, items, bytes, .. } = first else { return None };
        Some(Self {
            log,
            end: 0,
            root: PathBuf::from(root.as_ref()),
            items,
            bytes,
            next: 0,
            dirs: vec![],
            keys: HashMap::new(),
            open: None,
            last: None,
            done: 0,
            settled: 0,
            failed: vec![],
            first: None,
            top: vec![],
            arrived: vec![],
            again: Again::default(),
        })
    }

    fn begin(path: &Path, first: Line) -> io::Result<Self> {
        let mut log = File::options().write(true).create_new(true).open(path)?;
        let end = add(&mut log, 0, &first)?;
        Ok(Self { end, ..Self::new(log, first).ok_or(io::ErrorKind::InvalidInput)? })
    }

    /// `None` if the first line is damaged. The error says that nobody can open the file.
    fn open(path: &Path) -> io::Result<Option<Self>> {
        Ok(Self::read(patiently(path, true, PATIENCE)?))
    }

    /// The same for a moment in which nobody can wait.
    pub fn load(path: &Path) -> Option<Self> {
        Self::read(patiently(path, true, 0).ok()?)
    }

    /// Everything before the first damaged line. `None` if that is the first one. Changes nothing.
    fn read(log: File) -> Option<Self> {
        let mut lines = BufReader::new(log.try_clone().ok()?);
        let mut text = vec![];
        let mut next = || {
            text.clear();
            let length = lines.read_until(b'\n', &mut text).ok()?;
            // Without its end, a line was not written completely.
            Some((serde_json::from_slice(text.strip_suffix(b"\n")?).ok()?, length as u64))
        };
        let (first, mut end) = next()?;
        let mut notes = Self::new(log, first)?;
        while let Some((line, length)) = next() {
            if notes.apply(line).is_none() {
                break;
            }
            end += length;
        }
        notes.end = end;
        Some(notes)
    }

    pub fn write(&mut self, line: Line) -> Result<(), Why> {
        self.end = add(&mut self.log, self.end, &line).map_err(reason)?;
        self.apply(line).ok_or(Why::Failed)
    }

    /// Takes back a [`Line::Done`] that did not come true. `end` was the end before it. Cutting it off needs no room on
    /// a full disk, and if even that does not work, the next line cannot be written either.
    pub fn take_back(&mut self, end: u64) {
        self.apply(Line::Undo);
        self.end = end;
        self.log.set_len(end).ok();
    }

    pub fn end(&self) -> u64 {
        self.end
    }

    pub fn sync(&self) -> Result<(), Why> {
        self.log.sync_data().map_err(reason)
    }

    /// `None` if the line does not fit to what was before.
    fn apply(&mut self, line: Line) -> Option<()> {
        match line {
            Line::Batch { .. } => return None,
            Line::Dir { id, dir } => {
                if dir.parent.is_some_and(|parent| parent >= id) {
                    return None;
                }
                if let Some(old) = self.dirs.get_mut(id as usize) {
                    *old = dir;
                } else if id as usize == self.dirs.len() {
                    if let Some(why) = dir.why {
                        self.failed.push(Miss { n: self.next, why });
                        self.first.get_or_insert_with(|| dir.name.clone());
                    }
                    // If a giver has two with one name, what follows belongs to the later one.
                    self.keys.insert((dir.parent, dir.key.clone()), id);
                    self.dirs.push(dir);
                    self.settle(0);
                } else {
                    return None;
                }
            }
            Line::File { at, part } => self.open = Some(Open { at, part, blocks: vec![] }),
            Line::Blocks { after, values } => {
                let open = self.open.as_mut()?;
                if after > open.blocks.len() {
                    return None;
                }
                let values: Option<Vec<_>> = values.iter().map(|value| from_hex(value)).collect();
                open.blocks.truncate(after);
                open.blocks.extend(values?);
            }
            Line::Done { name, dir, size, check, time } => {
                let open = self.open.take()?;
                self.arrived.push(Arrived { n: self.next, name: name.clone(), dir, size, check, time });
                if dir.is_none() {
                    self.top.push(name.clone());
                }
                self.done += 1;
                self.settle(size);
                self.last = Some((open, name, dir, size));
            }
            Line::Undo => {
                let (open, _, dir, size) = self.last.take()?;
                self.open = Some(open);
                self.arrived.pop();
                if dir.is_none() {
                    self.top.pop();
                }
                self.done -= 1;
                self.next -= 1;
                self.settled = self.settled.saturating_sub(size);
            }
            Line::Miss { why, size, name } => {
                self.failed.push(Miss { n: self.next, why });
                self.first = self.first.take().or(name);
                self.settle(size);
            }
            Line::Again { file, same, after, values } => {
                if file > self.arrived.len() {
                    return None;
                }
                if file != self.again.file {
                    self.again.blocks.clear();
                }
                if after > self.again.blocks.len() {
                    return None;
                }
                let values: Option<Vec<_>> = values.iter().map(|value| from_hex(value)).collect();
                self.again.blocks.truncate(after);
                self.again.blocks.extend(values?);
                (self.again.file, self.again.same) = (file, same);
            }
            Line::Bad { file } => {
                let bad = self.arrived.get(file)?;
                self.failed.push(Miss { n: bad.n, why: Why::Changed });
                self.first.get_or_insert_with(|| bad.name.clone());
                if bad.dir.is_none() {
                    self.top.retain(|name| *name != bad.name);
                }
                self.done = self.done.saturating_sub(1);
                self.again = Again { file: file + 1, same: self.again.same, blocks: vec![] };
            }
        }
        Some(())
    }

    fn settle(&mut self, size: u64) {
        self.next += 1;
        self.settled = self.settled.saturating_add(size);
        self.open = None;
        self.last = None;
    }

    pub fn dir(&self, id: u32) -> Option<&Dir> {
        self.dirs.get(id as usize)
    }

    pub fn find(&self, parent: Option<u32>, key: String) -> Option<u32> {
        self.keys.get(&(parent, key)).copied()
    }

    /// Where the unfinished file is.
    pub fn part(&self) -> Option<PathBuf> {
        self.open.as_ref().map(|open| self.root.join(&open.at).join(&open.part))
    }

    /// The folder with this number, without a look at the disk.
    pub fn path(&self, mut id: Option<u32>) -> PathBuf {
        let mut names = vec![];
        while let Some(dir) = id.and_then(|id| self.dir(id)) {
            names.push(&dir.here);
            id = dir.parent;
        }
        let mut path = self.root.clone();
        path.extend(names.into_iter().rev());
        path
    }

    /// Compares the notes with the disk, for the time after a crash.
    pub fn compare(&mut self) -> Result<(), Why> {
        let last = self.last.as_ref();
        let last = last.map(|(open, name, dir, _)| (self.root.join(&open.at).join(&open.part), self.path(*dir).join(name)));
        if let Some((_, held)) = last.filter(|(part, _)| is_file(part)) {
            // It ended before the file got its name. What holds the name is empty and ours.
            self.write(Line::Undo)?;
            if fs::symlink_metadata(&held).is_ok_and(|about| about.is_file() && about.len() == 0) {
                fs::remove_file(held).ok();
            }
        }
        let part = self.part();
        let there = part.filter(|part| part.parent().is_some_and(is_folder) && is_file(part));
        let length = there.and_then(|part| fs::metadata(part).ok()).map_or(0, |about| about.len());
        if let Some(open) = &mut self.open {
            open.blocks.truncate((length / BLOCK) as usize);
        }
        Ok(())
    }
}

fn is_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|about| about.is_file())
}

/// Writes a line in place of everything behind `end`, and returns the new end.
fn add(log: &mut File, end: u64, line: &Line) -> io::Result<u64> {
    let mut text = serde_json::to_vec(line)?;
    text.push(b'\n');
    // Half a line may be there, from a crash or from a disk that was full.
    if log.metadata()?.len() != end {
        log.set_len(end)?;
    }
    log.seek(SeekFrom::Start(end))?;
    log.write_all(&text)?;
    Ok(end + text.len() as u64)
}

/// `None` if it is damaged.
fn first_line(path: &Path, patience: u32) -> io::Result<Option<Line>> {
    let mut text = vec![];
    BufReader::new(patiently(path, false, patience)?).read_until(b'\n', &mut text)?;
    Ok(text.strip_suffix(b"\n").and_then(|text| serde_json::from_slice(text).ok()))
}

/// Opens notes. Another program, such as a virus scanner, may hold them for a moment.
fn patiently(path: &Path, write: bool, patience: u32) -> io::Result<File> {
    let mut tries = 0;
    loop {
        match File::options().read(true).write(write).open(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound && tries < patience => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(100));
            }
            other => return other,
        }
    }
}
