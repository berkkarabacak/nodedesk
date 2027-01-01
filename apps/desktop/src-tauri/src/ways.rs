//! The ways from a connection into the page that shows it. The page can change while the connection goes on: a tab
//! becomes a window of its own, or the other way round. See "Windows of their own" in docs/one-app.md.

use crate::handover::Handover;
use serde_json::{json, Value};
use std::sync::{Mutex, MutexGuard, PoisonError};
use tauri::ipc::{Channel, InvokeResponseBody};

type Events = Channel<InvokeResponseBody>;

/// Kinds of records for the page, see `media.ts`.
pub const PICTURE: u8 = 1;
pub const SOUND: u8 = 2;
pub const FORMAT: u8 = 3;
pub const RESTART: u8 = 4;

pub struct Page {
    pub events: Events,
    pub media: Handover,
}

enum Way {
    Open(Page),
    /// The old page has heard its last word, and the new one is not there yet. What it has to know waits here.
    Between(Vec<String>),
}

struct Now {
    way: Way,
    /// Sound can only be played by somebody who knows this. It comes once, before the first sound.
    format: Vec<u8>,
}

pub struct Ways(Mutex<Now>);

impl Ways {
    pub fn to(page: Page) -> Self {
        Self(Mutex::new(Now { way: Way::Open(page), format: vec![] }))
    }

    fn hold(&self) -> MutexGuard<'_, Now> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn event(&self, json: String) {
        match &mut self.hold().way {
            Way::Open(page) => say(page, json),
            Way::Between(waiting) if lasts(&json) => waiting.push(json),
            Way::Between(_) => {}
        }
    }

    /// False if no page got it.
    pub fn media(&self, kind: u8, record: &[u8]) -> bool {
        let mut now = self.hold();
        if kind == FORMAT {
            now.format = record.to_vec();
        }
        let Way::Open(page) = &now.way else { return false };
        page.media.send([&[kind], record].concat());
        true
    }

    /// The page hears that this was all. False if there is none any more.
    pub fn let_go(&self) -> bool {
        let mut now = self.hold();
        let Way::Open(page) = &now.way else { return false };
        say(page, json!({ "e": "out" }).to_string());
        now.way = Way::Between(vec![]);
        true
    }

    /// From now on this page shows it. It begins with what the one before knew, and with what has happened since.
    pub fn go_on(&self, page: Page, known: &Value) {
        let mut now = self.hold();
        say(&page, json!({ "e": "in", "known": known }).to_string());
        if let Way::Between(waiting) = &mut now.way {
            waiting.drain(..).for_each(|json| say(&page, json));
        }
        page.media.send(vec![RESTART]);
        if !now.format.is_empty() {
            page.media.send([&[FORMAT], &now.format[..]].concat());
        }
        now.way = Way::Open(page);
    }
}

fn say(page: &Page, json: String) {
    page.events.send(InvokeResponseBody::Json(json)).ok();
}

/// Whether somebody who comes later still has to hear it. The others come again and again.
fn lasts(json: &str) -> bool {
    let event: Value = serde_json::from_str(json).unwrap_or_default();
    event["e"] != "stats" && !matches!(event["message"]["t"].as_str(), Some("cursor" | "levels"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_does_not_come_again_waits_for_the_next_page() {
        assert!(!lasts(r#"{"e":"stats","ms":3}"#));
        assert!(!lasts(r#"{"e":"message","message":{"t":"cursor","x":1}}"#));
        assert!(lasts(r#"{"e":"message","message":{"t":"cursorShape"}}"#));
        assert!(lasts(r#"{"e":"link","state":"ended","why":"off"}"#));
    }
}
