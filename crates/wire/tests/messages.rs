//! `messages.json` holds an example of everything that the two sides and the app say to each other. All who read or
//! write these messages are checked with it: this crate here, `crates/viewer` for its events, and both halves of the phone.
//!
//! A line is never deleted or changed: the old ones prove that older versions still fit. A new message or field gets a
//! new line. What the fields mean:
//!
//! - `to`: who gets it. `host` and `viewer` are messages, `app` is an event of the viewer library. `files` is what both
//!   sides say on a connection for files, and `folders` the same for looking into folders.
//! - `since`: the first version that writes it like this. `a newer version` was made up, and then `reads` is what is
//!   understood of it. That is `null` if the whole message has to be ignored.

use nodedesk_wire::{look::Look, parse, post::Post, ToHost, ToViewer};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{from_str, to_value, Value};
use std::collections::BTreeSet;

const NEWER: &str = "a newer version";

fn examples() -> Vec<Value> {
    from_str(include_str!("messages.json")).unwrap()
}

/// What this version understands, written again.
fn again<T: DeserializeOwned + Serialize>(json: &Value) -> Value {
    let read: T = parse(json.to_string().as_bytes()).unwrap_or_else(|| panic!("cannot be read: {json}"));
    to_value(read).unwrap()
}

#[test]
fn every_message_is_read_and_written_as_before() {
    for line in examples() {
        let (json, since) = (&line["json"], line["since"].as_str().unwrap());
        let written = match line["to"].as_str().unwrap() {
            "host" => again::<ToHost>(json),
            "viewer" => again::<ToViewer>(json),
            "files" => again::<Post>(json),
            "folders" => again::<Look>(json),
            "app" => continue,
            to => panic!("nobody has the name {to}"),
        };
        match line.get("reads") {
            None => assert_eq!(written, *json, "since {since}"),
            Some(Value::Null) => assert_eq!(written["t"], "unknown", "{json}"),
            Some(reads) => assert_eq!(written, *reads, "{json}"),
        }
        assert_eq!(line.get("reads").is_some(), since == NEWER, "{line}");
    }
}

#[test]
fn what_an_event_brings_along_is_a_message() {
    for line in examples().iter().filter(|line| line["to"] == "app" && line["json"]["e"] == "message") {
        let message = &line["json"]["message"];
        assert_eq!(again::<ToViewer>(message), *message);
    }
}

/// The compiler asks for a new message here, and then for its name in the test below.
fn known(message: &ToHost) -> bool {
    use ToHost::*;
    match message {
        Hello { .. } | Ack { .. } | NeedKey | Size { .. } | Display { .. } | Pause { .. } | Sound { .. } => true,
        Quality { .. } | Input { .. } | Clipboard { .. } | Fetch { .. } | File { .. } | Helper { .. } => true,
        Fields { .. } | Quiet { .. } | Dark { .. } | Fit { .. } | Paste { .. } | Check { .. } | Choose { .. } | Chime => true,
        Ground { .. } | Cable | Film { .. } | Direct => true,
        Unknown => false,
    }
}

fn known_to_viewer(message: &ToViewer) -> bool {
    use ToViewer::*;
    match message {
        Welcome { .. } | Picture { .. } | Displays { .. } | Screen { .. } | Admin { .. } | Cursor { .. } => true,
        CursorShape { .. } | Clipboard { .. } | Files { .. } | File { .. } | Helper { .. } | HelperLine { .. } => true,
        Microphone { .. } | Dark { .. } | Fit { .. } | Field { .. } | Share { .. } | Paste { .. } | Alive => true,
        Devices { .. } | Levels { .. } | Ground { .. } | Cable { .. } | Speech { .. } | Film { .. } | Direct => true,
        Unknown => false,
    }
}

fn known_to_files(message: &Post) -> bool {
    use Post::*;
    match message {
        Hello { .. } | Welcome { .. } | Fetch { .. } | Offer(_) | Take { .. } | Got { .. } => true,
        Failed { .. } | Reads { .. } | Over { .. } | Stop { .. } => true,
        Unknown => false,
    }
}

fn known_to_folders(message: &Look) -> bool {
    use Look::*;
    match message {
        List { .. } | Want { .. } | Marked { .. } | Folder { .. } | Coming { .. } | No { .. } => true,
        Unknown => false,
    }
}

#[test]
fn there_is_an_example_for_every_message() {
    let examples = examples();
    let names = |to: &str, known: &dyn Fn(&Value) -> bool| -> BTreeSet<String> {
        let mine = examples.iter().filter(|line| line["to"] == to).map(|line| &line["json"]);
        mine.filter(|json| known(json)).map(|json| json["t"].as_str().unwrap().to_string()).collect()
    };
    let host = names("host", &|json| known(&parse(json.to_string().as_bytes()).unwrap()));
    let all = "ack cable check chime choose clipboard dark direct display fetch fields file film fit ground hello helper input needKey paste pause quality quiet size sound";
    assert_eq!(host.into_iter().collect::<Vec<_>>().join(" "), all);
    let viewer = names("viewer", &|json| known_to_viewer(&parse(json.to_string().as_bytes()).unwrap()));
    let all = "admin alive cable clipboard cursor cursorShape dark devices direct displays field file files film fit ground helper helperLine levels microphone paste \
               picture screen share speech welcome";
    assert_eq!(viewer.into_iter().collect::<Vec<_>>().join(" "), all);
    let files = names("files", &|json| known_to_files(&parse(json.to_string().as_bytes()).unwrap()));
    let all = "failed fetch got hello offer over reads stop take welcome";
    assert_eq!(files.into_iter().collect::<Vec<_>>().join(" "), all);
    let folders = names("folders", &|json| known_to_folders(&parse(json.to_string().as_bytes()).unwrap()));
    assert_eq!(folders.into_iter().collect::<Vec<_>>().join(" "), "coming folder list marked no want");
}
