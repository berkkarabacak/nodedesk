//! Gives this PC a virtual microphone, see [`nodedesk_admin::cable`]. Windows asks the person at the PC first.

use crate::voice::{available, Windows, ROLES};
use nodedesk_admin::{cable, set_up_cable, Trouble};
use nodedesk_wire::Cable;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::{eCapture, eRender};

/// Windows needs some seconds until programs see new devices. After this it wants a restart.
const PATIENCE: Duration = Duration::from_secs(15);
/// So long after that, Windows may still make the new devices the usual ones.
const SETTLES: Duration = Duration::from_secs(3);

/// Only one at a time. Somebody else may want the same meanwhile.
static TURN: Mutex<()> = Mutex::new(());

/// Whether [`set_up`] is worth a try. `program` is `nodedesk-admin.exe` with the files of the cable beside it.
pub fn possible(program: &Path) -> bool {
    cable::there(program) && !available()
}

/// Waits until it is there, which can take minutes. Returns also why not, for the log. The person at this PC keeps the
/// loudspeaker and the microphone that programs use.
pub fn set_up(program: &Path) -> (Cable, &'static str) {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    if available() {
        return (Cable::Ready, "it was there already");
    }
    let before = usual();
    match set_up_cable(program) {
        Ok(()) => {}
        Err(Trouble::Refused) => return (Cable::Refused, "nobody approved it"),
        Err(Trouble::Account) => return (Cable::Failed, "there were no rights for it"),
        Err(Trouble::Other) => return (Cable::Failed, "its setup did not work"),
    }
    let begun = Instant::now();
    while !available() {
        if begun.elapsed() > PATIENCE {
            return (Cable::Restart, "Windows needs a restart");
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    let there = Instant::now();
    while there.elapsed() < SETTLES {
        std::thread::sleep(Duration::from_millis(500));
        bring_back(&before);
    }
    (Cable::Ready, "it is there")
}

/// What programs play on and listen to, for each of [`ROLES`].
type Usual = [[Option<String>; 3]; 2];

fn usual() -> Usual {
    let Ok(windows) = Windows::start() else { return Usual::default() };
    [eRender, eCapture].map(|flow| ROLES.map(|role| windows.usual(flow, role)))
}

fn bring_back(before: &Usual) {
    let Ok(windows) = Windows::start() else { return };
    for (flow, before) in [eRender, eCapture].into_iter().zip(before) {
        for (role, before) in ROLES.into_iter().zip(before) {
            let Some(before) = before else { continue };
            if windows.usual(flow, role).as_ref() != Some(before) && windows.has(flow, before) {
                windows.choose(before, role).ok();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_offered_without_the_files() {
        assert!(!possible(Path::new("nowhere/nodedesk-admin.exe")));
    }

    #[test]
    fn what_programs_use_stays_as_it_is() {
        let before = usual();
        bring_back(&before);
        assert_eq!(usual(), before);
    }
}
