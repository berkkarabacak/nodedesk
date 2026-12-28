//! What was sent and received, for the page and for the message of Windows. The last 30 are in `files/past.json`.

use crate::With;
use nodedesk_wire::post::Why;
use serde::{Deserialize, Serialize};

/// A batch that is over.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Past {
    pub id: String,
    /// This device was the one that sent.
    pub out: bool,
    pub with: With,
    /// When it ended, in seconds since 1970.
    pub at: u64,
    pub state: Outcome,
    /// For [`Outcome::Cancelled`]: `None` if it was cancelled here, [`Why::Cancelled`] if on the other side.
    pub why: Option<Reason>,
    /// The one file or folder that was sent. `None` if there were several.
    pub name: Option<String>,
    /// Without folders.
    pub files: u32,
    pub size: u64,
    /// So many files did not arrive.
    pub failed: u32,
    /// The first of them.
    pub first: Option<First>,
    /// So many links to other folders were left out.
    pub left: u32,
    /// [`Files::again`](crate::Files::again) can do something.
    pub again: bool,
    /// [`Files::arrived`](crate::Files::arrived) has something.
    pub open: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    /// Also if some of the files did not arrive.
    Done,
    Failed,
    Cancelled,
}

/// A file that did not arrive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct First {
    pub name: String,
    pub why: Why,
}

/// One word on the page, whichever of the two it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Reason {
    // Has to be the first: `Why` takes every word.
    Batch(Over),
    Item(Why),
}

/// Why a whole batch is over. Only this device knows about these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Over {
    /// The other device does not know this one, or it is not in the account any more.
    Removed,
    /// The other device was not there for 7 days.
    Late,
    /// The app was closed, and with it the files that Android had opened for it.
    Closed,
}
