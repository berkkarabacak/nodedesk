//! What two devices say to each other when files have a connection of their own, without a screen. "The second door"
//! in docs/one-app.md has the rules.
//!
//! The one who sends is the giver, the other one the taker. The two-way stream carries [`Post`] messages, each
//! written by [`frame`](crate::frame), and the one who called speaks first. What somebody sent at once is a batch. For each
//! [`Post::Take`] the giver opens a one-way stream. Its first byte is [`FILES`](crate::FILES), its first record a
//! [`Start`]. Then come the items in the order of their numbers:
//! - a folder is only its [`Head`], and so is an item that cannot be opened;
//! - a file is its [`Head`], its bytes in some [`piece`]s, an empty piece, and a [`Tail`].

use serde::{Deserialize, Serialize};
use std::io::{Error, ErrorKind};

/// Raise this only when an old and a new version can no longer talk.
pub const VERSION: u32 = 1;
/// The largest record that is not a [`piece`] of a file.
pub const MAX_HEAD: usize = 64 << 10;
/// The largest [`piece`].
pub const MAX_PIECE: usize = 128 << 10;
/// So much of a file has a checksum of its own. After a break a file goes on at the end of such a block.
pub const BLOCK: u64 = 4 << 20;
/// Files and folders in a batch, together.
pub const MAX_ITEMS: u32 = 100_000;
/// Batches that wait for one device.
pub const MAX_WAITING: usize = 50;
/// The batch ends after so many items that did not work.
pub const MAX_MISSES: usize = 1_000;
/// A path has at most so many parts.
pub const MAX_PARTS: usize = 64;
/// The longest part of a path, in bytes.
pub const MAX_PART: usize = 1_024;
/// The longest path, in bytes, all parts together.
pub const MAX_PATH: usize = 8_192;
/// The largest number for a size that every program reads right.
pub const MAX_SIZE: u64 = 1 << 53;

/// `batch` is always a random number, written as 32 small hex letters. See [`is_batch`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Post {
    /// Always first, from the one who called.
    Hello {
        version: u32,
        /// Takes folders too, and not only files.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        folders: bool,
        /// Waits while the taker reads everything again, see [`Post::Reads`].
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        reads: bool,
    },
    /// The answer to [`Post::Hello`].
    Welcome {
        version: u32,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        folders: bool,
        /// So many batches wait here for the caller. Nobody says it yet.
        #[serde(default, skip_serializing_if = "crate::is_zero")]
        waiting: u32,
    },
    /// Taker: give me what waits for me. Nobody answers this yet.
    Fetch {
        /// And whatever comes later, so the connection stays.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        stay: bool,
    },
    /// Giver: I have this for you. After a break the same one comes again.
    Offer(Offer),
    /// Taker: go on with item `next`.
    Take {
        batch: String,
        next: u32,
        /// What is here of it already.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part: Option<Part>,
    },
    /// Taker: so much of the stream is written, heads and lengths too, but not its first byte. The giver waits for
    /// this. Everything before item `next` is settled.
    Got {
        batch: String,
        bytes: u64,
        /// How many milliseconds this answer waited at the taker, which says nothing about the network.
        #[serde(default)]
        held: u32,
        next: u32,
        /// Nobody looks at a screen there, so the files need not give way to pictures, see
        /// [`Window::alone`](crate::window::Window::alone).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        alone: bool,
    },
    /// Taker: this item does not work here. The others go on.
    Failed { batch: String, n: u32, why: Why },
    /// Taker: everything is here, and so many bytes of it were read again from the disk. Only for a giver that said
    /// `reads`. Counts as a sign of life.
    Reads { batch: String, bytes: u64 },
    /// Taker: the batch is settled. `done` files are in their place.
    Over {
        batch: String,
        done: u32,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        failed: Vec<Miss>,
        /// So many files were read again and are the same.
        #[serde(default, skip_serializing_if = "crate::is_zero")]
        same: u32,
    },
    /// Either side: this batch ends here.
    Stop { batch: String, why: Why },
    /// Sent by a newer version. Ignore it.
    #[serde(other)]
    Unknown,
}

/// What the giver has. Only for the page and for a first look at the free space: what counts is each [`Head`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    pub batch: String,
    pub files: u32,
    #[serde(default, skip_serializing_if = "crate::is_zero")]
    pub folders: u32,
    pub bytes: u64,
    /// An earlier batch of the same giver. These are files of it that failed, and they go into the same folders.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
}

/// The beginning of a file that is safe on the disk of the taker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    /// Whole [`BLOCK`]s.
    pub bytes: u64,
    pub check: String,
}

/// An item that did not arrive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Miss {
    pub n: u32,
    pub why: Why,
}

/// Why an item or a whole batch did not arrive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Why {
    /// The person did not want it any more.
    Cancelled,
    /// The disk is full where it should go.
    Full,
    /// It is not there any more.
    Gone,
    /// It was changed on its way, more than once, or it is not what the giver read.
    Changed,
    /// Another program does not let it go.
    InUse,
    /// NodeDesk may not read or write it.
    Denied,
    /// The name is too long, together with the folders around it.
    Long,
    /// More than [`MAX_ITEMS`].
    Many,
    /// The other side takes no folders.
    Folders,
    /// It was changed on its way. The same item comes once more from its beginning.
    Anew,
    #[serde(other)]
    Failed,
}

impl From<Error> for Why {
    fn from(error: Error) -> Self {
        // Windows: another program has the file open, or a part of it.
        if cfg!(windows) && matches!(error.raw_os_error(), Some(32 | 33)) {
            return Self::InUse;
        }
        match error.kind() {
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => Self::Full,
            ErrorKind::NotFound => Self::Gone,
            ErrorKind::InvalidData => Self::Changed,
            ErrorKind::PermissionDenied => Self::Denied,
            ErrorKind::InvalidFilename => Self::Long,
            _ => Self::Failed,
        }
    }
}

/// The first record of a stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Start {
    pub batch: String,
}

/// Comes before each item. Nothing in it can be trusted.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Head {
    /// Counts files and folders together, from 0 and without gaps.
    pub n: u32,
    /// The folders around it, each of which came before, and its own name. A list of names and never a path.
    pub path: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub folder: bool,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub size: u64,
    /// The last change, in milliseconds since 1970. 0 if nobody knows.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub time: u64,
    /// The bytes begin here, because the taker has the ones before. Either 0 or what [`Part`] says.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub from: u64,
    /// It cannot be opened, and nothing follows for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<Why>,
}

/// Comes after the bytes of a file. One that says neither counts as [`Why::Failed`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tail {
    /// The checksum of the whole file, also of the part that the taker had already.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<Why>,
}

impl Tail {
    /// The checksum, or why the file is of no use. A reason wins.
    pub fn check(self) -> Result<String, Why> {
        match self {
            Self { why: Some(why), .. } => Err(why),
            Self { check, .. } => check.ok_or(Why::Failed),
        }
    }
}

/// Some bytes of a file as they go on the stream, length included. At most [`MAX_PIECE`]. An empty one ends the file.
pub fn piece(data: &[u8]) -> Vec<u8> {
    crate::record(&[], data)
}

/// Whether this can be the number of a batch. It comes from outside, and notes on the disk are found by it.
pub fn is_batch(batch: &str) -> bool {
    batch.len() == 32 && batch.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{frame, parse};

    #[test]
    fn a_batch_has_exactly_one_form() {
        assert!(is_batch("0123456789abcdef0123456789abcdef"));
        for wrong in ["", "0123456789abcdef", "0123456789ABCDEF0123456789ABCDEF", "../..", "0123456789abcdef0123456789abcde\u{e9}"] {
            assert!(!is_batch(wrong), "{wrong}");
        }
    }

    #[test]
    fn what_has_its_usual_value_is_left_out() {
        let text = |head: &Head| String::from_utf8(frame(head)[4..].to_vec()).unwrap();
        let empty = Head { n: 4, path: vec!["a".into()], ..Head::default() };
        assert_eq!(text(&empty), r#"{"n":4,"path":["a"]}"#);
        assert_eq!(parse(text(&empty).as_bytes()), Some(empty.clone()));
        let later = Head { size: 9 << 20, time: 5, from: 8 << 20, ..empty };
        assert_eq!(text(&later), r#"{"n":4,"path":["a"],"size":9437184,"time":5,"from":8388608}"#);
        assert_eq!(parse(text(&later).as_bytes()), Some(later));
    }

    #[test]
    fn a_tail_is_only_good_with_a_checksum_and_without_a_reason() {
        let read = |text: &str| parse::<Tail>(text.as_bytes()).unwrap().check();
        assert_eq!(read(r#"{"check":"ab"}"#), Ok("ab".into()));
        assert_eq!(read(r#"{"check":"ab","why":"anew"}"#), Err(Why::Anew));
        assert_eq!(read(r#"{"why":"tired"}"#), Err(Why::Failed));
        assert_eq!(read(r#"{"smell":"coffee"}"#), Err(Why::Failed));
    }

    #[test]
    fn errors_of_the_disk_have_a_reason() {
        let kinds = [
            (ErrorKind::StorageFull, Why::Full), (ErrorKind::NotFound, Why::Gone), (ErrorKind::InvalidData, Why::Changed),
            (ErrorKind::PermissionDenied, Why::Denied), (ErrorKind::InvalidFilename, Why::Long), (ErrorKind::Other, Why::Failed),
        ];
        for (kind, why) in kinds {
            assert_eq!(Why::from(Error::from(kind)), why);
        }
        #[cfg(windows)]
        for (number, why) in [(2, Why::Gone), (5, Why::Denied), (32, Why::InUse), (33, Why::InUse), (112, Why::Full), (206, Why::Long)] {
            assert_eq!(Why::from(Error::from_raw_os_error(number)), why, "error {number} of Windows");
        }
    }
}
