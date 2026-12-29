//! What is on the clipboard that this PC shares with the PC of a tab, for somebody who wants to see it. It is only in
//! memory, until something newer is copied or the tab is closed, and the page gets it only when it asks.

use data_encoding::BASE64;
use nodedesk_controls::clipboard;
use serde::Serialize;
use std::sync::Arc;

/// So many characters of a text are shown.
const LETTERS: usize = 2_000;
/// And so many names of files.
const NAMES: usize = 20;
/// A picture is shown so large at most. The window for it is half as large, for screens with small pixels.
const SIZE: (u32, u32) = (640, 360);

#[derive(Debug, Clone, PartialEq)]
pub struct Board {
    /// Copied on this PC, and not on the other one.
    pub here: bool,
    pub what: What,
}

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    Text(String),
    /// As PNG.
    Picture(Arc<[u8]>),
    /// Their names.
    Files(Vec<String>),
    /// It stays where it was copied, because it is too long.
    Long,
    /// It stays where it was copied, because a program said so or because NodeDesk does not know what it is.
    Kept,
}

/// As the page gets it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Shown {
    here: bool,
    #[serde(flatten)]
    what: Part,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Part {
    /// `more`: this is only the beginning.
    Text { text: String, more: bool },
    /// A small one, as PNG in base64. Null if it cannot be shown.
    Picture { png: Option<String> },
    Files { names: Vec<String>, count: usize },
    Long,
    Kept,
}

impl Board {
    /// A large picture takes a moment.
    pub fn show(self) -> Shown {
        let what = match self.what {
            What::Text(text) => {
                let end = text.char_indices().nth(LETTERS).map(|(at, _)| at);
                Part::Text { more: end.is_some(), text: text[..end.unwrap_or(text.len())].into() }
            }
            What::Picture(png) => Part::Picture { png: clipboard::small(&png, SIZE).map(|png| BASE64.encode(&png)) },
            What::Files(mut names) => {
                let count = names.len();
                names.truncate(NAMES);
                Part::Files { names, count }
            }
            What::Long => Part::Long,
            What::Kept => Part::Kept,
        };
        Shown { here: self.here, what }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn shown(here: bool, what: What) -> serde_json::Value {
        serde_json::to_value(Board { here, what }.show()).unwrap()
    }

    #[test]
    fn the_page_gets_a_little_of_what_is_long() {
        assert_eq!(shown(true, What::Text("Hello".into())), json!({ "here": true, "kind": "text", "text": "Hello", "more": false }));
        let long = shown(false, What::Text("ü".repeat(LETTERS + 1)));
        assert_eq!((long["text"].as_str().unwrap().chars().count(), &long["more"]), (LETTERS, &json!(true)));
        let files = shown(true, What::Files((0..50).map(|n| format!("{n}.txt")).collect()));
        assert_eq!((files["names"].as_array().unwrap().len(), &files["count"]), (NAMES, &json!(50)));
        assert_eq!(shown(true, What::Kept), json!({ "here": true, "kind": "kept" }));
        assert_eq!(shown(true, What::Long), json!({ "here": true, "kind": "long" }));
        assert_eq!(shown(false, What::Picture(Arc::from(&b"no picture"[..]))), json!({ "here": false, "kind": "picture", "png": null }));
    }
}
