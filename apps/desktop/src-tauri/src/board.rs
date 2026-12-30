//! What is on the clipboard that this PC shares with the PC of a tab, for somebody who wants to see it. It is only in
//! memory, until something newer is copied or the tab is closed, and the page gets it only when it asks.

use data_encoding::BASE64;
use nodedesk_controls::{clipboard, preview::preview};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// So many characters of a text are shown.
const LETTERS: usize = 2_000;
/// And so many files.
const FILES: usize = 20;
/// A picture is shown so large at most. The window for it is half as large, for screens with small pixels.
const SIZE: (u32, u32) = (760, 560);
/// The same for one of several files, and so many of them have one.
const SMALL: (u32, u32) = (240, 180);
const PREVIEWS: usize = 6;
/// Nobody waits longer for what the files are like. One on a server that is gone takes a long time.
const PATIENCE: Duration = Duration::from_millis(800);

#[derive(Debug, Clone, PartialEq)]
pub struct Board {
    /// Copied on this PC, and not on the other one.
    pub here: bool,
    pub what: What,
    /// Seconds since 1970.
    at: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    Text(String),
    /// As PNG.
    Picture(Arc<[u8]>),
    Files(Vec<Item>),
    /// It stays where it was copied, because it is too long.
    Long,
    /// It stays where it was copied, because a program said so or because NodeDesk does not know what it is.
    Kept,
}

/// A file or a folder.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Here(PathBuf),
    /// Without a size it is a folder.
    There { name: String, size: Option<u64> },
}

/// As the page gets it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Shown {
    here: bool,
    at: u64,
    #[serde(flatten)]
    what: Part,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Part {
    /// `letters`: so many are in the whole text.
    Text { text: String, letters: usize },
    /// A small one, as PNG in base64. Null if it cannot be shown. The size is that of the large one.
    Picture { png: Option<String>, width: u32, height: u32 },
    /// The first ones. `count`: of all.
    Files { files: Vec<Line>, count: usize },
    Long,
    Kept,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct Line {
    name: String,
    /// Null for a folder, and if nobody knows.
    size: Option<u64>,
    folder: bool,
    /// What is in it, as PNG in base64.
    png: Option<String>,
}

impl Item {
    /// `look`: there is time to ask about the file, and `open`: also to look into it.
    fn show(self, look: bool, open: bool) -> Line {
        match self {
            Item::There { name, size } => Line { name, size, folder: size.is_none(), png: None },
            Item::Here(path) => {
                let about = look.then(|| path.metadata().ok()).flatten();
                let name = path.file_name().map_or_else(|| path.to_string_lossy(), |name| name.to_string_lossy()).into_owned();
                Line {
                    name,
                    size: about.as_ref().filter(|about| about.is_file()).map(|about| about.len()),
                    folder: about.as_ref().is_some_and(|about| about.is_dir()),
                    png: about.filter(|_| open).and_then(|_| preview(&path, SMALL)).map(|png| BASE64.encode(&png)),
                }
            }
        }
    }
}

impl Board {
    pub fn new(here: bool, what: What) -> Self {
        Self { here, what, at: SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs()) }
    }

    /// A large picture takes a moment.
    pub fn show(self) -> Shown {
        let what = match self.what {
            What::Text(text) => {
                let end = text.char_indices().nth(LETTERS).map(|(at, _)| at);
                Part::Text { letters: text.chars().count(), text: text[..end.unwrap_or(text.len())].into() }
            }
            What::Picture(png) => {
                let (width, height) = clipboard::size(&png).unwrap_or_default();
                Part::Picture { png: clipboard::small(&png, SIZE).map(|png| BASE64.encode(&png)), width, height }
            }
            What::Files(items) => {
                let (count, begun) = (items.len(), Instant::now());
                let time = || begun.elapsed() < PATIENCE;
                let files = items.into_iter().take(FILES).enumerate().map(|(n, item)| item.show(time(), n < PREVIEWS)).collect();
                Part::Files { files, count }
            }
            What::Long => Part::Long,
            What::Kept => Part::Kept,
        };
        Shown { here: self.here, at: self.at, what }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn shown(here: bool, what: What) -> serde_json::Value {
        let mut shown = serde_json::to_value(Board::new(here, what).show()).unwrap();
        assert!(shown.as_object_mut().unwrap().remove("at").unwrap().as_u64().unwrap() > 1_700_000_000);
        shown
    }

    #[test]
    fn the_page_gets_a_little_of_what_is_long() {
        assert_eq!(shown(true, What::Text("Hello".into())), json!({ "here": true, "kind": "text", "text": "Hello", "letters": 5 }));
        let long = shown(false, What::Text("ü".repeat(LETTERS + 1)));
        assert_eq!((long["text"].as_str().unwrap().chars().count(), &long["letters"]), (LETTERS, &json!(LETTERS + 1)));
        let files = shown(false, What::Files((0..50).map(|n| Item::There { name: format!("{n}.txt"), size: Some(n) }).collect()));
        assert_eq!((files["files"].as_array().unwrap().len(), &files["count"]), (FILES, &json!(50)));
        assert_eq!(files["files"][3], json!({ "name": "3.txt", "size": 3, "folder": false, "png": null }));
        assert_eq!(shown(true, What::Kept), json!({ "here": true, "kind": "kept" }));
        assert_eq!(shown(true, What::Long), json!({ "here": true, "kind": "long" }));
        let broken = json!({ "here": false, "kind": "picture", "png": null, "width": 0, "height": 0 });
        assert_eq!(shown(false, What::Picture(Arc::from(&b"no picture"[..]))), broken);
    }

    #[test]
    fn files_of_this_pc_say_how_large_they_are() {
        let folder = std::env::temp_dir().join(format!("nodedesk-board-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("Trip")).unwrap();
        std::fs::write(folder.join("a.txt"), "Hello").unwrap();
        let files = ["Trip", "a.txt", "gone.txt"].map(|name| Item::Here(folder.join(name))).to_vec();
        let shown = shown(true, What::Files(files));
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(shown["files"], json!([
            { "name": "Trip", "size": null, "folder": true, "png": null },
            { "name": "a.txt", "size": 5, "folder": false, "png": null },
            { "name": "gone.txt", "size": null, "folder": false, "png": null },
        ]));
    }
}
