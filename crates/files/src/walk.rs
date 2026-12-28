//! What a person chose, with everything that is in the folders.

use crate::Thing;
use nodedesk_wire::post::{Head, Why};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

/// Everything in a batch, in the order in which it is sent.
#[derive(Debug, Clone)]
pub struct Plan {}

/// One file or folder of a [`Plan`].
#[derive(Debug, Clone)]
pub struct Item {
    /// As it goes to the taker, with size and time from when the plan was made. `from` and `why` are left open.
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
pub fn walk(_things: Vec<Thing>, _stop: &AtomicBool) -> Result<Plan, Why> {
    Err(Why::Failed)
}

impl Plan {
    pub fn item(&self, _n: u32) -> Option<Item> {
        None
    }

    pub fn counts(&self) -> Counts {
        Counts::default()
    }

    /// A new plan with these files only and the folders around them, for trying again. It is counted from 0.
    pub fn only(&self, _files: &[u32]) -> Self {
        Self {}
    }

    pub fn save(&self, _to: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// `None` if it is not there or damaged.
    pub fn load(_from: &Path) -> Option<Self> {
        None
    }
}
