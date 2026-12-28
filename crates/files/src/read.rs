//! A file on its way out.

use crate::check::{of, Check, Value};
use crate::walk::{size_and_time, Item, Origin};
use nodedesk_wire::post::{Why, BLOCK, MAX_PIECE};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// An open file. Keep it after a break: it knows the checksum of what it has read, so going on takes no time.
pub struct Body {
    file: Arc<File>,
    /// Where it is, if it is on the disk.
    path: Option<PathBuf>,
    size: u64,
    time: u64,
    /// Still what it was when the first bytes of it were sent, as far as anybody can know.
    same: bool,
    /// The next byte to be read.
    at: u64,
    check: Check,
    /// The values of the blocks that were read once, also of those behind `at`.
    known: Vec<Value>,
    /// It could not be opened again after a break.
    lost: Option<Why>,
}

/// The file was read to its end and is still the same as at the beginning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct End {
    pub check: String,
}

impl Body {
    /// The error is for the head of the item, and then nothing follows for it.
    pub fn open(item: &Item) -> Result<Self, Why> {
        if let Some(why) = item.head.why {
            return Err(why);
        }
        let planned = (item.head.size, item.head.time);
        let (file, path, now) = match item.from.as_ref().ok_or(Why::Failed)? {
            Origin::Disk(path) => {
                // A link that the person chose is followed. Inside of a folder it was none when the plan was made.
                if item.head.path.len() > 1 && fs::symlink_metadata(path)?.is_symlink() {
                    return Err(Why::Gone);
                }
                let (file, now) = open(path)?;
                (Arc::new(file), Some(path.clone()), now)
            }
            Origin::Open(file) => {
                let about = file.metadata()?;
                if about.is_file() {
                    (&**file).seek(SeekFrom::Start(0))?;
                    (file.clone(), None, size_and_time(&about))
                } else {
                    // Another app of the phone can hand over a pipe. It can be read only once.
                    (file.clone(), None, planned)
                }
            }
        };
        let (size, time) = now;
        Ok(Self { file, path, size, time, same: now == planned, at: 0, check: Check::new(), known: vec![], lost: None })
    }

    /// The size for the head. The file may have grown since the plan was made. Ask again after [`Body::go_on`].
    pub fn size(&self) -> u64 {
        self.size
    }

    /// The time for the head, as with [`Body::size`].
    pub fn time(&self) -> u64 {
        self.time
    }

    /// Whether it can go on behind the first `from` bytes, because the taker has the same ones. Otherwise it begins
    /// anew. Reads these bytes again only if this `Body` has not read them before.
    ///
    /// Has to be called after each break, also if the taker has nothing. Then `from` is 0. Reading hundreds of GB again
    /// takes minutes, so it ends early when `stop` says so, and the next call goes on there.
    pub fn go_on(&mut self, from: u64, check: &str, stop: impl Fn() -> bool) -> bool {
        self.lost = self.look_again().err();
        let same = self.lost.is_none()
            && self.same
            && from > 0
            && from.is_multiple_of(BLOCK)
            && from <= self.size
            && self.learn(from, stop).is_ok_and(|blocks| of(&blocks) == check && self.jump(from, blocks));
        if !same && self.lost.is_none() && !self.jump(0, vec![]) {
            self.lost = Some(Why::Failed);
        }
        same
    }

    /// Another program may have put a new file in its place, or changed it.
    fn look_again(&mut self) -> Result<(), Why> {
        let now = match &self.path {
            Some(path) => {
                let (file, now) = open(path)?;
                self.file = Arc::new(file);
                now
            }
            None => {
                let about = self.file.metadata()?;
                if !about.is_file() {
                    return if self.at == 0 { Ok(()) } else { Err(Why::Gone) };
                }
                size_and_time(&about)
            }
        };
        if now != (self.size, self.time) {
            (self.size, self.time) = now;
            self.same = false;
            self.known.clear();
        } else if !self.known.is_empty() {
            // It was read here, and nobody touched it since. What the plan says does not matter any more.
            self.same = true;
        }
        Ok(())
    }

    /// The values of the blocks up to `end`, from memory as far as they are there.
    fn learn(&mut self, end: u64, stop: impl Fn() -> bool) -> Result<Vec<Value>, Why> {
        let blocks = (end / BLOCK) as usize;
        if self.known.len() < blocks {
            let mut check = Check::after(std::mem::take(&mut self.known));
            let read = read_again(&self.file, end, &mut check, stop);
            self.known = check.blocks().to_vec();
            read?;
        }
        Ok(self.known.get(..blocks).ok_or(Why::Failed)?.to_vec())
    }

    fn jump(&mut self, to: u64, blocks: Vec<Value>) -> bool {
        let there = (&*self.file).seek(SeekFrom::Start(to)).is_ok() || (to == 0 && self.at == 0);
        self.at = to;
        self.check = Check::after(blocks);
        there
    }

    /// Replaces what is in `into` with the next bytes, at most one piece of them. 0 at the end of the file.
    /// [`Why::Anew`] if the file got shorter.
    pub fn read(&mut self, into: &mut Vec<u8>) -> Result<usize, Why> {
        into.clear();
        if let Some(why) = self.lost {
            return Err(why);
        }
        // Never more than the head has said, also if the file is growing.
        let most = (self.size - self.at).min(MAX_PIECE as u64);
        if most == 0 {
            return Ok(0);
        }
        into.reserve(most as usize);
        while (into.len() as u64) < most {
            let left = most - into.len() as u64;
            if (&*self.file).take(left).read_to_end(into)? == 0 {
                into.clear();
                return Err(Why::Anew);
            }
        }
        self.check.add(into);
        self.at += most;
        if let Some(new) = self.check.blocks().get(self.known.len()..) {
            self.known.extend_from_slice(new);
        }
        Ok(into.len())
    }

    /// [`Why::Anew`] if the file was changed since it was opened. The second time in a row, the giver makes
    /// [`Why::Changed`] of it.
    pub fn close(self) -> Result<End, Why> {
        if let Some(why) = self.lost {
            return Err(why);
        }
        let about = self.file.metadata()?;
        if self.at != self.size || (about.is_file() && size_and_time(&about) != (self.size, self.time)) {
            return Err(Why::Anew);
        }
        Ok(End { check: self.check.end() })
    }
}

/// Adds everything behind the blocks of `check` up to `end` to it.
fn read_again(mut file: &File, end: u64, check: &mut Check, stop: impl Fn() -> bool) -> Result<(), Why> {
    let begin = check.blocks().len() as u64 * BLOCK;
    file.seek(SeekFrom::Start(begin))?;
    let (mut left, mut piece) = (end.saturating_sub(begin), vec![0; MAX_PIECE]);
    while left > 0 {
        if stop() {
            return Err(Why::Cancelled);
        }
        let most = left.min(MAX_PIECE as u64) as usize;
        let read = file.read(piece.get_mut(..most).unwrap_or_default())?;
        if read == 0 {
            return Err(Why::Changed);
        }
        check.add(piece.get(..read).unwrap_or_default());
        left -= read as u64;
    }
    Ok(())
}

/// Only a real file. Opening something else can wait for ever.
fn open(path: &Path) -> Result<(File, (u64, u64)), Why> {
    let about = fs::metadata(path)?;
    if about.is_dir() {
        // It was put into the plan because nobody may look into it.
        return Err(fs::read_dir(path).err().map_or(Why::Changed, Why::from));
    }
    if !about.is_file() {
        return Err(Why::Failed);
    }
    let file = File::open(path)?;
    let now = size_and_time(&file.metadata()?);
    Ok((file, now))
}
