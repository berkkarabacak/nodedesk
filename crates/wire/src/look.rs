//! What a device asks to see the folders of a PC, and what the PC answers. "Both sides in one window" in docs/one-app.md
//! has the rules. The files themselves never come this way, see [`post`](crate::post).

use serde::{Deserialize, Serialize};

/// So many things of a folder are shown at most.
pub const MOST: usize = 5_000;
/// All names together have at most so many bytes, so that every answer fits into one message.
pub const MOST_BYTES: usize = 1 << 20;

/// `n` is the number of a question, and the answer has the same.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Look {
    /// Caller: what is in this folder? Without a path: where can I begin?
    List {
        n: u32,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        path: Vec<String>,
    },
    /// Caller: send me these things out of this folder.
    Want { n: u32, path: Vec<String>, names: Vec<String> },
    /// Caller: send me what somebody has marked in the window in front or on the desktop. Only a PC that says `marked` in
    /// [`Welcome`](crate::ToViewer::Welcome) knows this.
    Marked { n: u32 },
    /// PC: that is in it.
    Folder {
        n: u32,
        items: Vec<Item>,
        /// Some are missing here.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        more: bool,
    },
    /// PC: they are on their way, as if somebody had sent them there.
    Coming { n: u32 },
    No { n: u32, why: No },
    /// Sent by a newer version. Ignore it.
    #[serde(other)]
    Unknown,
}

/// A file or a folder.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub name: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub folder: bool,
    #[serde(default)]
    pub size: u64,
    /// The last change, in milliseconds since 1970. 0 if nobody knows.
    #[serde(default)]
    pub time: u64,
}

/// Why there is no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum No {
    /// The PC is locked, and its screen shows nothing then either.
    Locked,
    /// It is not there, or it is nothing that is shown. After [`Look::Marked`]: nothing is marked.
    Gone,
    Denied,
    /// These are too many at once.
    Many,
    /// Too much waits for this device already.
    Busy,
    #[serde(other)]
    Failed,
}
