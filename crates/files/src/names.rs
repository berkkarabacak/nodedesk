//! Where something may land. Nothing from outside is ever used as a path: each part is cleaned alone.

use nodedesk_wire::files::{clean, numbered};
use nodedesk_wire::post::{Why, MAX_PART, MAX_PARTS, MAX_PATH};
use serde::{Deserialize, Serialize};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// The longest path of a file that Explorer has no trouble with, counted as Windows counts.
pub const LONGEST_FILE: usize = 259;
/// The same for a folder.
pub const LONGEST_FOLDER: usize = 247;
/// The folder in Downloads for files that are not complete. Nothing from outside gets this name.
pub(crate) const UNFINISHED: &str = "NodeDesk unfinished";

/// The place for something called `name` directly in `folder`, with " (2)" and so on for a higher `number`. `name` may
/// be anything. Looks at no disk. [`Why::Long`] if the path gets too long.
pub fn place(folder: &Path, name: &str, number: u32, is_folder: bool) -> Result<PathBuf, Why> {
    let mut name = clean(name);
    if name.get(..UNFINISHED.len()).is_some_and(|start| start.eq_ignore_ascii_case(UNFINISHED)) {
        name.insert(0, '_');
    }
    // The end of "Version 1.2" is no file type.
    let name = if is_folder && number > 1 { format!("{name} ({number})") } else { numbered(&name, number) };
    let path = folder.join(name);
    // Rust makes longer ones without a word.
    let longest = if is_folder { LONGEST_FOLDER } else { LONGEST_FILE };
    if units(path.as_os_str()) > longest { Err(Why::Long) } else { Ok(path) }
}

/// Whether a list of names from outside has the form that it must have. What the names are does not matter here.
pub(crate) fn is_path(path: &[String]) -> bool {
    (1..=MAX_PARTS).contains(&path.len())
        && path.iter().all(|part| part.len() <= MAX_PART)
        && path.iter().map(String::len).sum::<usize>() <= MAX_PATH
}

#[cfg(windows)]
fn units(path: &OsStr) -> usize {
    std::os::windows::ffi::OsStrExt::encode_wide(path).count()
}

#[cfg(not(windows))]
fn units(path: &OsStr) -> usize {
    path.to_string_lossy().encode_utf16().count()
}

/// A name or a path in our own notes. The disk may have some that are no proper text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum Text {
    Proper(String),
    Raw(OsString),
}

impl From<OsString> for Text {
    fn from(text: OsString) -> Self {
        text.into_string().map_or_else(Self::Raw, Self::Proper)
    }
}

impl AsRef<OsStr> for Text {
    fn as_ref(&self) -> &OsStr {
        match self {
            Self::Proper(text) => text.as_ref(),
            Self::Raw(text) => text,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_may_be_as_long_as_explorer_likes_it() {
        let folder = PathBuf::from(format!("C:\\{}", "d".repeat(150)));
        let room = |longest| longest - 154;
        for (is_folder, longest) in [(false, LONGEST_FILE), (true, LONGEST_FOLDER)] {
            // Two bytes each, but one unit.
            let name = |units| "ä".repeat(units);
            assert_eq!(units(place(&folder, &"a".repeat(room(longest)), 1, is_folder).unwrap().as_os_str()), longest);
            assert!(place(&folder, &name(80), 1, is_folder).is_ok());
            assert_eq!(place(&folder, &"a".repeat(room(longest) + 1), 1, is_folder), Err(Why::Long));
            assert_eq!(place(&folder, &"a".repeat(room(longest)), 2, is_folder), Err(Why::Long));
        }
    }

    #[test]
    fn numbers_stand_before_a_file_type_and_behind_a_folder() {
        let folder = Path::new("d");
        assert_eq!(place(folder, "Version 1.2", 2, false), Ok(folder.join("Version 1 (2).2")));
        assert_eq!(place(folder, "Version 1.2", 2, true), Ok(folder.join("Version 1.2 (2)")));
    }

    #[test]
    fn nothing_from_outside_gets_the_name_of_the_folder_for_unfinished_files() {
        for name in ["NodeDesk unfinished", "nodedesk UNFINISHED (2)", "x/NodeDesk unfinished. "] {
            let place = place(Path::new("d"), name, 1, true).unwrap();
            assert!(place.file_name().unwrap().to_str().unwrap().starts_with('_'), "{place:?}");
        }
    }

    #[test]
    fn a_path_has_limits() {
        let parts = |count: usize, length: usize| vec!["x".repeat(length); count];
        assert!(is_path(&parts(1, 0)) && is_path(&parts(MAX_PARTS, 128)) && is_path(&parts(8, MAX_PART)));
        assert!(!is_path(&[]) && !is_path(&parts(MAX_PARTS + 1, 1)));
        assert!(!is_path(&parts(1, MAX_PART + 1)) && !is_path(&parts(MAX_PARTS, 129)));
    }

    #[cfg(windows)]
    #[test]
    fn a_name_that_is_no_proper_text_survives_the_notes() {
        use std::os::windows::ffi::OsStringExt;
        for name in [OsString::from("Ünï.txt"), OsString::from_wide(&[0x61, 0xd800, 0x62])] {
            let text = Text::from(name.clone());
            let back: Text = serde_json::from_str(&serde_json::to_string(&text).unwrap()).unwrap();
            assert_eq!(back.as_ref() as &OsStr, name);
        }
    }
}
