//! What waits to be sent, for each device in its order, and when to try again. It is kept in `files/out.json`, and the
//! [`Plan`](crate::walk::Plan) of each batch in a file beside it.

use crate::With;
use serde::Serialize;

/// A batch that is not over, in either direction.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: String,
    /// This device is the one that sends.
    pub out: bool,
    pub with: With,
    pub state: Stage,
    /// Only for [`Stage::Waiting`]. `None` there: another batch is before it.
    pub why: Option<Wait>,
    /// The one file or folder that is sent. `None` if there are several.
    pub name: Option<String>,
    /// Without folders.
    pub files: u32,
    /// The present one, counted from 1. 0 before the first.
    pub nth: u32,
    pub bytes: u64,
    pub size: u64,
    /// The seconds that it still needs. `None` for the first 3 seconds and while nothing moves.
    pub left: Option<u64>,
    /// No forwarding server in between. `None` without a connection.
    pub direct: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    Waiting,
    /// Walks through the folders.
    Looking,
    /// Reads again what the other side has already, after a restart.
    Checking,
    Moving,
}

/// What a batch waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Wait {
    Away,
    /// This device has no internet connection.
    NoInternet,
    /// Connections are turned off there.
    Off,
    /// NodeDesk there is older and has no door for files.
    Older,
}
