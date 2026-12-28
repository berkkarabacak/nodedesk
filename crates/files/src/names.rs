//! Where something may land. Nothing from outside is ever used as a path: each part is cleaned alone.

use nodedesk_wire::post::Why;
use std::path::{Path, PathBuf};

/// The longest path of a file that Explorer has no trouble with, counted as Windows counts.
pub const LONGEST_FILE: usize = 259;
/// The same for a folder.
pub const LONGEST_FOLDER: usize = 247;

/// The place for something called `name` directly in `folder`, with " (2)" and so on for a higher `number`. `name` may
/// be anything. Looks at no disk. [`Why::Long`] if the path gets too long.
pub fn place(_folder: &Path, _name: &str, _number: u32, _is_folder: bool) -> Result<PathBuf, Why> {
    Err(Why::Failed)
}
