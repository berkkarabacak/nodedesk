//! A file on its way out.

use crate::walk::Item;
use nodedesk_wire::post::Why;

/// An open file. Keep it after a break: it knows the checksum of what it has read, so going on takes no time.
pub struct Body {}

/// The file was read to its end and is still the same as at the beginning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct End {
    pub check: String,
}

impl Body {
    /// The error is for the head of the item, and then nothing follows for it.
    pub fn open(_item: &Item) -> Result<Self, Why> {
        Err(Why::Failed)
    }

    /// Whether it can go on behind the first `from` bytes, because the taker has the same ones. Otherwise it begins
    /// anew. Reads these bytes again only if this `Body` has not read them before.
    pub fn go_on(&mut self, _from: u64, _check: &str) -> bool {
        false
    }

    /// Replaces what is in `into` with the next bytes, at most one piece of them. 0 at the end of the file.
    pub fn read(&mut self, _into: &mut Vec<u8>) -> Result<usize, Why> {
        Err(Why::Failed)
    }

    /// [`Why::Anew`] if the file was changed since it was opened. The second time in a row, the giver makes
    /// [`Why::Changed`] of it.
    pub fn close(self) -> Result<End, Why> {
        Err(Why::Failed)
    }
}
