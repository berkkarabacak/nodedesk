//! The virtual microphone of this PC, for the person who sits here. Devices ask for it over their connection. See
//! `crates/controls/src/cable.rs`.

use crate::log;
use crate::remote::Answer;
use nodedesk_controls::{cable, voice};
use nodedesk_wire::Cable;
use std::path::PathBuf;
use tauri::async_runtime::spawn_blocking;

/// The other programs of NodeDesk lie here.
pub fn tools() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.with_file_name("payload"))
}

/// `there`, `possible` or `none`.
#[tauri::command]
pub async fn cable_status() -> &'static str {
    let looked = spawn_blocking(|| {
        let possible = || tools().is_some_and(|tools| cable::possible(&tools.join("nodedesk-admin.exe")));
        if voice::available() { "there" } else if possible() { "possible" } else { "none" }
    });
    looked.await.unwrap_or("none")
}

/// Windows asks the person at this PC first, so this can take a while.
#[tauri::command]
pub async fn cable_set_up() -> Answer {
    let done = spawn_blocking(|| match tools() {
        Some(tools) => cable::set_up(&tools.join("nodedesk-admin.exe")),
        None => (Cable::Failed, "its files are not there"),
    });
    let (state, why) = done.await.unwrap_or((Cable::Failed, "it crashed"));
    log::say(&format!("The virtual microphone: {why}"));
    sentence(state).map_or(Ok(()), |sentence| Err(sentence.into()))
}

fn sentence(state: Cable) -> Option<&'static str> {
    Some(match state {
        Cable::Ready | Cable::Working => return None,
        Cable::Restart => "It is there after the next restart of this PC.",
        Cable::Refused => "Windows did not get your approval, so nothing has changed.",
        Cable::Failed => "This did not work. Restart this PC and try again.",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_trouble_is_a_finished_sentence() {
        for text in [Cable::Restart, Cable::Refused, Cable::Failed].map(|state| sentence(state).unwrap()) {
            assert!(text.ends_with('.') && text.starts_with(char::is_uppercase), "{text}");
        }
        assert_eq!(sentence(Cable::Ready), None);
    }
}
