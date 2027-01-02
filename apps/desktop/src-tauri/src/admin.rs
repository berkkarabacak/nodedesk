//! Lets the devices use programs that run as administrator on this PC. See `crates/admin`.
//!
//! This and the lock screen, see `guard.rs`, are on by themselves, because people want to use a PC as if they sat in front of it. Windows has to approve that once.
//! Where it does that without a question, it happens at the start. Otherwise the window does it when somebody has it in
//! front, so that nobody gets a question out of nowhere. Whoever says no, or turns it off, is never asked again.

use crate::{guard, log};
use crate::remote::{Answer, Remote};
use nodedesk_admin::{approval, Approval, Trouble};
use std::path::PathBuf;
use tauri::async_runtime::spawn_blocking;
use tauri::{AppHandle, Manager, State};

/// Whether somebody has turned it on.
#[tauri::command]
pub async fn admin_status() -> bool {
    nodedesk_admin::is_on()
}

/// The window is in front, and nobody has decided yet: now is the moment for the question of Windows. It says
/// so only once: `both` parts, the `lock` screen alone, because somebody has decided about this one, or a new part for
/// the lock screen, which makes the picture quick with the `lid` closed.
#[tauri::command]
pub async fn admin_first(remote: State<'_, Remote>) -> Answer<Option<&'static str>> {
    let what = match () {
        () if undecided(&remote) => "both",
        () if guard::undecided(&remote) => "lock",
        () if guard::lacks_screen(&remote) => "lid",
        () => return Ok(None),
    };
    // Somebody far away would only see that the picture stops.
    let now = remote.guests().is_empty() && approval() == Approval::Asks;
    Ok((now && decided(&remote) && guard::decided(&remote)).then_some(what))
}

/// After [`admin_first`]: turns on what it said, with one approval.
#[tauri::command]
pub async fn admin_all(remote: State<'_, Remote>, both: bool) -> Answer {
    guard::change(&remote, if both { "all" } else { "on" }).await
}

/// Windows asks the person at this PC first, so this can take a while. Counts from the next connection on.
#[tauri::command]
pub async fn admin_change(remote: State<'_, Remote>, on: bool) -> Answer {
    decided(&remote);
    change(on).await
}

/// At the start, where Windows has no question about it.
pub async fn by_itself(app: &AppHandle) {
    let remote = app.state::<Remote>();
    if undecided(&remote) && approval() == Approval::Silent && decided(&remote) {
        change(true).await.ok();
    }
    if guard::undecided(&remote) && approval() == Approval::Silent && guard::decided(&remote) {
        guard::change(&remote, "on").await.ok();
    }
}

fn undecided(remote: &Remote) -> bool {
    let there = program().is_some_and(|program| program.is_file());
    !remote.home.test && there && !remote.home.settings().admin_asked && !nodedesk_admin::is_on()
}

/// False if that could not be saved. Then it must not happen by itself, because it would happen again at each start.
fn decided(remote: &Remote) -> bool {
    remote.home.change(|settings| settings.admin_asked = true).is_ok()
}

fn program() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.with_file_name("payload").join("nodedesk-admin.exe"))
}

async fn change(on: bool) -> Answer {
    let done = spawn_blocking(move || nodedesk_admin::change(&program().ok_or(Trouble::Other)?, on));
    let done = done.await.unwrap_or(Err(Trouble::Other));
    log::say(&match done {
        Ok(()) => format!("Programs that run as administrator: turned {}", if on { "on" } else { "off" }),
        Err(trouble) => format!("Programs that run as administrator: not changed, {trouble:?}"),
    });
    done.map_err(|trouble| sentence(trouble).into())
}

pub fn sentence(trouble: Trouble) -> &'static str {
    match trouble {
        Trouble::Refused => "Windows did not get your approval, so nothing has changed.",
        Trouble::Account => "This only works in a Windows account that is an administrator itself.",
        Trouble::Other => "This did not work. Restart this PC and try again.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_trouble_is_a_finished_sentence() {
        for text in [Trouble::Refused, Trouble::Account, Trouble::Other].map(sentence) {
            assert!(text.ends_with('.') && text.starts_with(char::is_uppercase), "{text}");
        }
    }
}
