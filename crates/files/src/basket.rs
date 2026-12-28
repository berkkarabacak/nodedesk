//! One batch on its way into Downloads.

use nodedesk_wire::post::{Head, Miss, Part, Why};
use std::path::PathBuf;

/// An error ends only the item, except for two: after [`Why::Full`] the batch stops, but can go on later, and
/// [`Why::Failed`] for a head that breaks a rule of its form ends it. [`Basket::next`] tells them apart: the item is
/// settled if it has moved on.
///
/// Dropping it before [`Basket::over`] is a break. The notes are saved at once then, and the unfinished file stays.
pub struct Basket {}

/// A batch that is settled.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Landed {
    /// So many files are in their place, without folders.
    pub done: u32,
    pub failed: Vec<Miss>,
    /// The name of the first one that failed.
    pub first: Option<String>,
    /// What lies directly in Downloads now, to be marked in Explorer.
    pub paths: Vec<PathBuf>,
}

impl Basket {
    /// For the answer to the offer: the next item, and what is here of it already.
    pub fn next(&self) -> (u32, Option<Part>) {
        (0, None)
    }

    pub fn folder(&mut self, _head: &Head) -> Result<(), Why> {
        Err(Why::Failed)
    }

    /// Begins a file, or goes on with it if the head says so. The same item once more begins anew.
    pub fn file(&mut self, _head: &Head) -> Result<(), Why> {
        Err(Why::Failed)
    }

    /// Never writes more than the head has said.
    pub fn write(&mut self, _data: &[u8]) -> Result<(), Why> {
        Err(Why::Failed)
    }

    /// The file is complete and gets its name, if it has this checksum.
    pub fn end(&mut self, _check: &str) -> Result<(), Why> {
        Err(Why::Failed)
    }

    /// This item does not come. Deletes what is here of it.
    pub fn miss(&mut self, _n: u32, _why: Why) {}

    /// Everything is settled. The notes stay for 7 days, so that nothing arrives twice.
    pub fn over(self) -> Landed {
        Landed::default()
    }
}
