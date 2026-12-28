//! One batch on its way into Downloads.

use crate::check::{hex, of, Check};
use crate::names::{is_path, place};
use crate::nest::{is_folder, number, reason, Arrived, Dir, Line, Notes, Run, Shared};
use crate::walk::size_and_time;
use nodedesk_wire::files::{clean, mark};
use nodedesk_wire::post::{Head, Miss, Part, Why, BLOCK, MAX_MISSES, MAX_SIZE};
use ring::digest::{digest, SHA256};
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Blocks are noted at most so often, because the disk has to write everything for it.
const NOTE: Duration = Duration::from_secs(2);
/// How often the free space is looked at while data comes: whichever is first.
const LOOK: Duration = Duration::from_secs(1);
const LOOK_BYTES: u64 = 64 << 20;
/// Whoever has so many things of the same name gets no other one.
const SAME: u32 = 1_000;
/// A file of this size is on the disk before it gets its name.
const LARGE: u64 = 1 << 20;
/// Every disk can read pieces that begin and end at a multiple of this.
const SECTOR: usize = 4_096;
/// A giver begins an item anew once. After more than this, the file fails.
const BEGINNINGS: u32 = 3;

/// An error ends only the item, except for two: after [`Why::Full`] the batch stops, but can go on later, and
/// [`Why::Failed`] for a head that breaks a rule of its form ends it. [`Basket::next`] tells them apart: the item is
/// settled if it has moved on. If the batch was cancelled or the device removed, everything is [`Why::Cancelled`].
///
/// Dropping it before [`Basket::over`] is a break. The notes are saved at once then, and the unfinished file stays.
pub struct Basket {
    shared: Arc<Shared>,
    run: Arc<Run>,
    id: String,
    /// `None` only while it is made.
    notes: Option<Notes>,
    /// Of the batch that is tried again.
    old: Option<Notes>,
    /// The giver was told that so much of the next item is here.
    told: Option<u64>,
    /// How often the next item began.
    begun: u32,
    /// The name of the folder for unfinished files.
    unfinished: Option<String>,
    writing: Option<Writing>,
}

/// The file that is coming.
struct Writing {
    file: File,
    dir: Option<u32>,
    name: String,
    size: u64,
    time: u64,
    here: u64,
    check: Check,
    /// So many blocks are in the notes, since then.
    noted: usize,
    noted_at: Instant,
    looked_at: Instant,
    since: u64,
}

/// A batch that is settled.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Landed {
    /// So many files are in their place, without folders.
    pub done: u32,
    pub failed: Vec<Miss>,
    /// So many files were read again and are the same, see [`Basket::read_again`].
    pub same: u32,
    /// The name of the first one that failed.
    pub first: Option<String>,
    /// What lies directly in Downloads now, to be marked in Explorer.
    pub paths: Vec<PathBuf>,
}

/// An item that is allowed to come: the folder around it, and its own name.
type Around = (Option<u32>, String);

impl Basket {
    pub(crate) fn new(shared: Arc<Shared>, run: Arc<Run>, id: String) -> Self {
        Self { shared, run, id, notes: None, old: None, told: None, begun: 0, unfinished: None, writing: None }
    }

    pub(crate) fn fill(&mut self, mut notes: Notes, old: Option<Notes>) -> Result<(), Why> {
        notes.compare()?;
        // Downloads was moved to another disk: the folders of before are not there.
        self.old = old.filter(|old| old.root == notes.root);
        self.told = notes.open.as_ref().map(|open| open.blocks.len() as u64 * BLOCK).filter(|bytes| *bytes > 0);
        self.notes = Some(notes);
        Ok(())
    }

    /// Whether the rest of the batch has room. If not, the unfinished file is deleted.
    pub(crate) fn fits(&mut self) -> Result<(), Why> {
        let told = self.told.unwrap_or(0);
        let rest = self.notes()?.bytes.saturating_sub(self.notes()?.settled).saturating_sub(told);
        self.look(rest).inspect_err(|_| self.throw_away())
    }

    /// For the answer to the offer: the next item, and what is here of it already.
    pub fn next(&self) -> (u32, Option<Part>) {
        let Some(notes) = &self.notes else { return (0, None) };
        let part = self.told.zip(notes.open.as_ref());
        (notes.next, part.map(|(bytes, open)| Part { bytes, check: of(&open.blocks) }))
    }

    /// Also for the head of a folder with a reason in it. Then everything in this folder fails for the same reason.
    pub fn folder(&mut self, head: &Head) -> Result<(), Why> {
        let (parent, name) = self.allow(head, true)?;
        // It may have begun as a file.
        self.throw_away();
        let key = key(&name);
        let known = self.known(parent, &key);
        let made = match head.why {
            Some(why) => Err(from_giver(why)),
            None => self.around(parent).and_then(|path| self.make(&path, &name, known.as_ref().map(|(_, here)| &**here))),
        };
        if made == Err(Why::Full) {
            return Err(self.fail(Why::Full, 0, &name));
        }
        let old = known.map(|(id, _)| id);
        let (here, why) = made.map_or_else(|why| (String::new(), Some(why)), |here| (here, None));
        let notes = self.notes()?;
        let id = notes.dirs.len() as u32;
        notes.write(Line::Dir { id, dir: Dir { parent, key, name: clean(&name), here, old, why } })?;
        self.settled();
        why.map_or(Ok(()), Err)
    }

    /// Begins a file, or goes on with it if the head says so. The same item once more begins anew. A head with a
    /// reason in it settles the item, and the reason comes back.
    pub fn file(&mut self, head: &Head) -> Result<(), Why> {
        let (dir, name) = self.allow(head, false)?;
        let told = self.told.take();
        if head.size > MAX_SIZE || head.from > head.size || (head.from > 0 && Some(head.from) != told) {
            return Err(Why::Failed);
        }
        self.writing = None;
        self.begun += 1;
        let begun = match head.why {
            Some(why) => Err(from_giver(why)),
            None if self.begun > BEGINNINGS => Err(Why::Changed),
            None => self.begin(head, dir, &name),
        };
        begun.map_err(|why| self.fail(why, head.size, &name))
    }

    fn begin(&mut self, head: &Head, dir: Option<u32>, name: &str) -> Result<(), Why> {
        // It is too late for this when everything has come.
        place(&self.around(dir)?, name, 1, false)?;
        if head.from == 0 {
            self.throw_away();
        }
        let notes = self.notes()?;
        let others = notes.bytes.saturating_sub(notes.settled).saturating_sub(head.size);
        self.look((head.size - head.from).saturating_add(others))?;
        let (file, check) = if head.from > 0 {
            let notes = self.notes()?;
            let part = notes.part().ok_or(Why::Failed)?;
            let blocks = notes.open.as_ref().map(|open| open.blocks.clone()).unwrap_or_default();
            // It was looked at when the giver was told, and nobody else knows its name.
            let mut file = File::options().write(true).open(part).map_err(reason)?;
            file.set_len(head.from).map_err(reason)?;
            file.seek(SeekFrom::End(0)).map_err(reason)?;
            (file, Check::after(blocks))
        } else {
            (self.create()?, Check::new())
        };
        let noted = check.blocks().len();
        let now = Instant::now();
        self.writing = Some(Writing {
            file,
            dir,
            name: name.into(),
            size: head.size,
            time: head.time,
            here: head.from,
            check,
            noted,
            noted_at: now,
            looked_at: now,
            since: 0,
        });
        Ok(())
    }

    /// A new unfinished file. It has another name each time, so that old notes never speak of a new file.
    fn create(&mut self) -> Result<File, Why> {
        let root = self.notes()?.root.clone();
        let mut tries = 0;
        loop {
            let at = match self.unfinished.take().filter(|at| is_folder(&root.join(at))) {
                Some(at) => at,
                None => self.shared.unfinished(&root)?,
            };
            let part = format!("{}-{}.part", self.id, number::<4>()?);
            self.notes()?.write(Line::File { at: at.clone(), part: part.clone() })?;
            let path = root.join(&at).join(part);
            match File::options().write(true).create_new(true).open(&path) {
                Ok(file) => {
                    mark(&path);
                    self.unfinished = Some(at);
                    return Ok(file);
                }
                // Another batch was just done and has deleted the empty folder.
                Err(error) if error.kind() == ErrorKind::NotFound && tries < 10 => tries += 1,
                Err(error) => return Err(reason(error)),
            }
        }
    }

    /// Never writes more than the head has said.
    pub fn write(&mut self, data: &[u8]) -> Result<(), Why> {
        self.alive()?;
        let writing = self.writing.as_mut().ok_or(Why::Failed)?;
        let length = data.len() as u64;
        let left = writing.size - writing.here;
        let written = if length > left {
            Err(Why::Changed)
        } else {
            writing.since += length;
            let look = writing.since >= LOOK_BYTES || writing.looked_at.elapsed() >= LOOK;
            if look {
                (writing.since, writing.looked_at) = (length, Instant::now());
                let size = writing.size;
                let notes = self.notes()?;
                let others = notes.bytes.saturating_sub(notes.settled).saturating_sub(size);
                self.look(left.saturating_add(others))
            } else {
                Ok(())
            }
        };
        let written = written.and_then(|()| {
            let writing = self.writing.as_mut().ok_or(Why::Failed)?;
            writing.file.write_all(data).map_err(reason)?;
            writing.here += length;
            writing.check.add(data);
            let new = writing.check.blocks().len() > writing.noted;
            if new && writing.noted_at.elapsed() >= NOTE { self.note() } else { Ok(()) }
        });
        written.map_err(|why| self.fail_writing(why))
    }

    /// Notes the blocks that are not in the notes yet, after they are on the disk.
    fn note(&mut self) -> Result<(), Why> {
        let (Some(writing), Some(notes)) = (&mut self.writing, &mut self.notes) else { return Ok(()) };
        writing.noted_at = Instant::now();
        let new = writing.check.blocks().get(writing.noted..).unwrap_or_default();
        if new.is_empty() {
            return Ok(());
        }
        writing.file.sync_data().map_err(reason)?;
        notes.write(Line::Blocks { after: writing.noted, values: new.iter().map(|value| hex(value)).collect() })?;
        writing.noted = writing.check.blocks().len();
        notes.sync()
    }

    /// The file is complete and gets its name, if it has this checksum.
    pub fn end(&mut self, check: &str) -> Result<(), Why> {
        self.alive()?;
        let writing = self.writing.take().ok_or(Why::Failed)?;
        let (size, name) = (writing.size, writing.name.clone());
        self.land(writing, check).map_err(|why| self.fail(why, size, &name))?;
        self.settled();
        Ok(())
    }

    fn land(&mut self, writing: Writing, check: &str) -> Result<(), Why> {
        let Writing { file, dir, name, size, time, here, check: ours, .. } = writing;
        if here != size || ours.end() != check {
            return Err(Why::Changed);
        }
        let check = check.to_string();
        // What lies directly in Downloads is on top there with the time of its arrival.
        let time = UNIX_EPOCH.checked_add(Duration::from_millis(time)).filter(|_| time > 0 && dir.is_some());
        if let Some(time) = time {
            file.set_modified(time).ok();
        }
        if size >= LARGE {
            file.sync_all().map_err(reason)?;
        }
        let (_, time) = size_and_time(&file.metadata().map_err(reason)?);
        drop(file);
        // The file may have been on its way for hours.
        let folder = self.around(dir)?;
        let notes = self.notes()?;
        let part = notes.part().ok_or(Why::Failed)?;
        for number in 1..=SAME {
            let path = place(&folder, &name, number, false)?;
            if path.symlink_metadata().is_ok() {
                continue;
            }
            // An empty file of our own holds the name, so that moving over it cannot hit the file of somebody else.
            match File::options().write(true).create_new(true).open(&path) {
                Ok(_) => {}
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(reason(error)),
            }
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let before = notes.end();
            let moved = notes.write(Line::Done { name, dir, size, check: check.clone(), time }).and_then(|()| {
                rename(&part, &path).inspect_err(|_| notes.take_back(before))
            });
            if moved.is_err() {
                fs::remove_file(&path).ok();
            }
            return moved;
        }
        Err(Why::Failed)
    }

    /// This item does not come. Deletes what is here of it. Only for a file: a folder that does not come needs its
    /// head, see [`Basket::folder`]. Does nothing if it is not the turn of this item.
    pub fn miss(&mut self, n: u32, why: Why) {
        let turn = self.notes.as_ref().is_some_and(|notes| n == notes.next && n < notes.items);
        if !turn || self.alive().is_err() || self.is_full_of_misses() {
            return;
        }
        let (size, name) = match self.writing.take() {
            Some(writing) => (writing.size, writing.name),
            None => (0, String::new()),
        };
        self.fail(from_giver(why), size, &name);
    }

    /// Everything is settled. The notes stay for 7 days, so that nothing arrives twice. Before that, it is a break.
    pub fn over(mut self) -> Landed {
        let Some(notes) = &self.notes else { return Landed::default() };
        let folders = notes.dirs.iter().filter(|dir| dir.parent.is_none() && dir.why.is_none()).map(|dir| &dir.here);
        let landed = Landed {
            done: notes.done,
            failed: notes.failed.clone(),
            same: notes.again.same,
            first: notes.first.clone(),
            paths: folders.chain(&notes.top).map(|name| notes.root.join(name)).collect(),
        };
        if notes.next >= notes.items && self.alive().is_ok() {
            self.throw_away();
            self.notes = None;
            self.shared.finished(&self.id, landed.done, landed.failed.clone(), landed.same);
            self.shared.tidy(SystemTime::now());
        }
        landed
    }

    /// Reads every file that has arrived once more, from the disk itself, and compares it with its checksum. One that is
    /// not the same is deleted and fails. One that somebody has changed, moved or deleted meanwhile is left alone.
    /// `told` hears how many bytes were read, at least once for each block. [`Why::Cancelled`] if `stop` says so. The
    /// next time, it goes on there.
    pub fn read_again(&mut self, stop: impl Fn() -> bool, mut told: impl FnMut(u64)) -> Result<(), Why> {
        let mut buffer = vec![0; BLOCK as usize + SECTOR];
        let at = self.notes()?.again.file;
        let mut before = self.notes()?.arrived.iter().take(at).map(|file| file.size).sum::<u64>();
        for at in at.. {
            self.alive()?;
            let notes = self.notes()?;
            let Some(file) = notes.arrived.get(at).cloned() else { return Ok(()) };
            let path = notes.path(file.dir).join(&file.name);
            let found = self.look_at(at, &file, &path, &mut buffer, &stop, &mut |bytes| told(before + bytes))?;
            before = before.saturating_add(file.size);
            told(before);
            let notes = self.notes()?;
            if found == Found::Bad {
                if notes.failed.len() >= MAX_MISSES {
                    return Err(Why::Failed);
                }
                // The files before it may not be in the notes yet.
                notes.write(Line::Again { file: at, same: notes.again.same, after: 0, values: vec![] })?;
                notes.write(Line::Bad { file: at })?;
                fs::remove_file(&path).ok();
            } else {
                let same = notes.again.same + u32::from(found == Found::Same);
                // Small files go together, because each line has to be written.
                notes.again = crate::nest::Again { file: at + 1, same, blocks: vec![] };
                if file.size >= LARGE || at % 256 == 255 {
                    notes.write(Line::Again { file: at + 1, same, after: 0, values: vec![] })?;
                }
            }
        }
        Ok(())
    }

    fn look_at(
        &mut self, at: usize, file: &Arrived, path: &Path, buffer: &mut [u8], stop: &impl Fn() -> bool,
        told: &mut impl FnMut(u64),
    ) -> Result<Found, Why> {
        let untouched = || {
            fs::symlink_metadata(path).is_ok_and(|now| now.is_file() && size_and_time(&now) == (file.size, file.time))
        };
        if file.check.is_empty() || !untouched() {
            return Ok(Found::Strange);
        }
        let Some(mut open) = from_the_disk(path) else { return Ok(Found::Strange) };
        let blocks = self.notes()?.again.blocks.clone();
        let mut here = blocks.len() as u64 * BLOCK;
        let (mut check, mut noted, mut noted_at) = (Check::after(blocks), here / BLOCK, Instant::now());
        // A file on a disk that is read past the memory of Windows has to be read into a place that suits the disk.
        let begin = buffer.as_ptr().align_offset(SECTOR);
        let block = buffer.get_mut(begin..begin + BLOCK as usize).ok_or(Why::Failed)?;
        let mut whole = open.seek(SeekFrom::Start(here)).is_ok();
        while whole && here < file.size {
            if stop() || self.alive().is_err() {
                self.note_again(at, noted, &check)?;
                return Err(Why::Cancelled);
            }
            let read = fill(&mut open, block);
            whole = read > 0;
            here += read as u64;
            check.add(block.get(..read).unwrap_or_default());
            told(here.min(file.size));
            if noted_at.elapsed() >= NOTE {
                self.note_again(at, noted, &check)?;
                (noted, noted_at) = (check.blocks().len() as u64, Instant::now());
            }
        }
        Ok(match here == file.size && check.end() == file.check {
            true => Found::Same,
            // Somebody may have changed it in this moment.
            false if untouched() => Found::Bad,
            false => Found::Strange,
        })
    }

    fn note_again(&mut self, file: usize, noted: u64, check: &Check) -> Result<(), Why> {
        let notes = self.notes()?;
        let values = check.blocks().get(noted as usize..).unwrap_or_default().iter().map(|value| hex(value)).collect();
        notes.write(Line::Again { file, same: notes.again.same, after: noted as usize, values })
    }

    fn notes(&mut self) -> Result<&mut Notes, Why> {
        self.notes.as_mut().ok_or(Why::Failed)
    }

    fn alive(&self) -> Result<(), Why> {
        if self.run.gone.load(SeqCst) { Err(Why::Cancelled) } else { Ok(()) }
    }

    fn is_full_of_misses(&self) -> bool {
        self.notes.as_ref().is_none_or(|notes| notes.failed.len() >= MAX_MISSES)
    }

    /// Whether the head has the form that it must have.
    fn allow(&self, head: &Head, folder: bool) -> Result<Around, Why> {
        self.alive()?;
        let notes = self.notes.as_ref().ok_or(Why::Failed)?;
        let turn = head.n == notes.next && head.n < notes.items && head.folder == folder;
        if !turn || self.is_full_of_misses() || !is_path(&head.path) {
            return Err(Why::Failed);
        }
        let (name, folders) = head.path.split_last().ok_or(Why::Failed)?;
        let mut parent = None;
        for folder in folders {
            // It has to have come before.
            parent = Some(notes.find(parent, key(folder)).ok_or(Why::Failed)?);
        }
        Ok((parent, name.clone()))
    }

    /// The same folder in the batch that is tried again, with its name there.
    fn known(&self, parent: Option<u32>, key: &str) -> Option<(u32, String)> {
        let (old, notes) = (self.old.as_ref()?, self.notes.as_ref()?);
        let around = match parent {
            Some(parent) => Some(notes.dir(parent)?.old?),
            None => None,
        };
        let id = old.find(around, key.into())?;
        old.dir(id).filter(|dir| dir.why.is_none()).map(|dir| (id, dir.here.clone()))
    }

    /// The path of a folder of this batch. Looks at every folder on the way, because a link further up would lead
    /// all the rest away. What is not there any more is made anew.
    fn around(&mut self, dir: Option<u32>) -> Result<PathBuf, Why> {
        let notes = self.notes.as_ref().ok_or(Why::Failed)?;
        let mut path = notes.root.clone();
        let mut way = vec![];
        let mut next = dir;
        while let Some(id) = next {
            let dir = notes.dir(id).ok_or(Why::Failed)?;
            if let Some(why) = dir.why {
                return Err(why);
            }
            way.push(id);
            next = dir.parent;
        }
        fs::create_dir_all(&path).map_err(reason)?;
        while let Some(id) = way.pop() {
            let dir = self.notes()?.dir(id).ok_or(Why::Failed)?.clone();
            let there = path.join(&dir.here);
            match fs::symlink_metadata(&there) {
                Ok(about) if about.is_dir() => path = there,
                Err(error) if error.kind() != ErrorKind::NotFound => return Err(reason(error)),
                found => {
                    let same = found.is_err().then_some(&*dir.here);
                    let here = self.new_folder(&path, &dir.name, same)?;
                    path.push(&here);
                    if here != dir.here {
                        self.notes()?.write(Line::Dir { id, dir: Dir { here, old: None, ..dir } })?;
                    }
                }
            }
        }
        Ok(path)
    }

    /// A folder in `around`. `known` is one of the batch that is tried again.
    fn make(&self, around: &Path, name: &str, known: Option<&str>) -> Result<String, Why> {
        match known {
            Some(here) if is_folder(&around.join(here)) => Ok(here.into()),
            _ => self.new_folder(around, name, known),
        }
    }

    /// Never one that is there already. `first` is the name to try first.
    fn new_folder(&self, around: &Path, name: &str, first: Option<&str>) -> Result<String, Why> {
        let first = first.map(|name| Ok(around.join(name)));
        for path in first.into_iter().chain((1..=SAME).map(|number| place(around, name, number, true))) {
            let path = path?;
            match fs::create_dir(&path) {
                Ok(()) => return Ok(path.file_name().unwrap_or_default().to_string_lossy().into_owned()),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(reason(error)),
            }
        }
        Err(Why::Failed)
    }

    /// Whether so many bytes have room.
    fn look(&mut self, need: u64) -> Result<(), Why> {
        let root = &self.notes.as_ref().ok_or(Why::Failed)?.root;
        if self.shared.fits(&self.run, root, need) { Ok(()) } else { Err(Why::Full) }
    }

    fn fail_writing(&mut self, why: Why) -> Why {
        match self.writing.take() {
            Some(writing) => self.fail(why, writing.size, &writing.name),
            None => why,
        }
    }

    /// Deletes what is here of the item. It is settled then, except if the disk is full.
    fn fail(&mut self, why: Why, size: u64, name: &str) -> Why {
        self.writing = None;
        self.throw_away();
        if why == Why::Full {
            return why;
        }
        let Ok(notes) = self.notes() else { return why };
        let name = notes.first.is_none().then(|| clean(name));
        if notes.write(Line::Miss { why, size, name }).is_ok() {
            self.settled();
        }
        why
    }

    fn settled(&mut self) {
        self.told = None;
        self.begun = 0;
    }

    /// Deletes the unfinished file.
    fn throw_away(&mut self) {
        self.told = None;
        self.writing = None;
        if let Some(notes) = &mut self.notes {
            if let Some(part) = notes.part() {
                fs::remove_file(part).ok();
            }
            // Without the file, the notes about it say nothing.
            if let Some(open) = &mut notes.open {
                open.blocks.clear();
            }
        }
    }
}

impl Drop for Basket {
    fn drop(&mut self) {
        if self.alive().is_ok() {
            self.note().ok();
        } else {
            self.throw_away();
        }
        self.writing = None;
        // Closes them before somebody else can open them.
        self.notes = None;
        self.shared.let_go(&self.run);
    }
}

/// What became of a file until it was read again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Found {
    Same,
    Bad,
    /// Somebody else has done something with it, or it cannot be opened now. It arrived well, and that has to do.
    Strange,
}

/// Opens a file so that its bytes come from the disk and not from the memory of Windows, where they still are.
fn from_the_disk(path: &Path) -> Option<File> {
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::custom_flags(&mut options, 0x2000_0000); // FILE_FLAG_NO_BUFFERING
    // A virus scanner may hold a new file for a moment. Not every disk can do without the memory.
    let mut tries = 0;
    loop {
        match options.open(path).map_err(reason) {
            Err(Why::InUse | Why::Denied) if tries < 40 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            Ok(file) => return Some(file),
            Err(_) => return File::open(path).ok(),
        }
    }
}

/// Reads until the block is full or the file is over. An error counts as the end.
fn fill(file: &mut File, block: &mut [u8]) -> usize {
    let mut filled = 0_usize;
    // After a piece that ends in the middle of a sector comes nothing more.
    while filled.is_multiple_of(SECTOR) {
        match block.get_mut(filled..).filter(|rest| !rest.is_empty()).map(|rest| file.read(rest)) {
            Some(Ok(read)) if read > 0 => filled += read,
            _ => break,
        }
    }
    filled
}

/// What the giver calls a folder, with a length that does not depend on the giver.
fn key(name: &str) -> String {
    // Half of it is enough to tell 100,000 of them apart.
    hex(digest(&SHA256, name.as_bytes()).as_ref().split_at(16).0)
}

/// Some reasons end a whole batch, and only this side can know them.
fn from_giver(why: Why) -> Why {
    match why {
        Why::Full | Why::Cancelled | Why::Many | Why::Folders | Why::Anew => Why::Failed,
        why => why,
    }
}

/// A virus scanner may hold a new file for a moment.
fn rename(from: &Path, to: &Path) -> Result<(), Why> {
    let mut tries = 0;
    loop {
        match fs::rename(from, to).map_err(reason) {
            Err(Why::InUse | Why::Denied) if tries < 40 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            other => return other,
        }
    }
}
