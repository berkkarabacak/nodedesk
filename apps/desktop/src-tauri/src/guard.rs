//! Lets the devices see and use the lock screen of this PC, and the sign-in screen after a restart. See `crates/guard`.
//!
//! Turning it on takes an approval of Windows. From then on NodeDesk leaves with the guard what it needs to be this PC
//! while nobody is signed in to Windows: at each start, before NodeDesk itself goes online, and whenever it changes.

use crate::home::Home;
use crate::remote::{hold, Answer, Remote};
use crate::{admin, log, signin};
use nodedesk_admin::Trouble;
use nodedesk_controls::desk::lid_closed;
use nodedesk_night::glass::{self, knows, program};
use nodedesk_night::talk::{hear, Answer as Said, Hello, Keep};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::time::Duration;
use tauri::async_runtime::spawn_blocking;
use tauri::{AppHandle, Manager, State};

/// After a change others usually follow at once, such as the list after signing in.
const PAUSE: Duration = Duration::from_secs(2);

const AGAIN: Duration = Duration::from_secs(30);

/// Tells the guard what it needs.
#[derive(Default)]
pub struct Guard {
    /// The key of this PC, as soon as it is known.
    key: Mutex<Option<[u8; 32]>>,
    /// What it has already.
    last: Mutex<Option<Keep>>,
    wake: Mutex<Option<Sender<()>>>,
}

impl Guard {
    /// Waits until the guard is not online any more, because there may be only one with this key.
    pub fn begin(&self, home: &Home, key: [u8; 32]) {
        *hold(&self.key) = Some(key);
        for _ in 0..3 {
            if self.tell(home) {
                return;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
        // Somebody is signed in to Windows, so the guard goes offline by itself. NodeDesk must not wait for ever.
    }

    /// Something may have changed. Returns at once.
    pub fn changed(&self) {
        if let Some(wake) = &*hold(&self.wake) {
            wake.send(()).ok();
        }
    }

    /// False if the guard has to hear it again later. An older one understands it too.
    fn tell(&self, home: &Home) -> bool {
        let Some(key) = *hold(&self.key) else { return true };
        // The guard of this PC belongs to the real NodeDesk and not to one that is being tested.
        if home.test || !knows() {
            return true;
        }
        let mut last = hold(&self.last);
        let Some(keep) = signin::keep(home, key) else { return false };
        if last.as_ref() == Some(&keep) {
            return true;
        }
        let done = leave(&keep);
        match &done {
            Ok(()) => *last = Some(keep),
            Err(why) => log::say(&format!("The part for the lock screen did not take what it needs: {why}")),
        }
        done.is_ok()
    }
}

fn leave(keep: &Keep) -> Result<(), String> {
    let mut way = glass::reach(&Hello::Keep(Box::new(keep.clone()))).ok_or("it does not answer")?;
    match hear(&mut way) {
        Ok(Said::Done) => Ok(()),
        Ok(Said::Failed(why)) => Err(why),
        Ok(_) => Err("it said something else".into()),
        Err(error) => Err(error.kind().to_string()),
    }
}

impl Guard {
    /// Another guard is there, which knows nothing yet.
    fn anew(&self) {
        *hold(&self.last) = None;
        self.changed();
    }
}

/// Follows every change from now on.
pub fn start(app: &AppHandle) {
    let (wake, woken) = channel();
    *hold(&app.state::<Remote>().guard.wake) = Some(wake);
    let app = app.clone();
    std::thread::Builder::new().name("guard".into()).spawn(move || follow(&app, &woken)).ok();
}

fn follow(app: &AppHandle, woken: &Receiver<()>) {
    let mut done = true;
    loop {
        // After a failure also without a change: a sign-out must reach the guard.
        match woken.recv_timeout(if done { Duration::MAX } else { AGAIN }) {
            Err(RecvTimeoutError::Disconnected) => return,
            _ => std::thread::sleep(PAUSE),
        }
        while woken.try_recv().is_ok() {}
        let remote = app.state::<Remote>();
        done = remote.guard.tell(&remote.home);
    }
}

/// Whether devices reach the lock screen of this PC.
#[tauri::command]
pub async fn guard_status() -> bool {
    glass::is_on()
}

/// Windows asks the person at this PC first, so this can take a while. Counts from the next connection on.
#[tauri::command]
pub async fn guard_change(remote: State<'_, Remote>, on: bool) -> Answer {
    decided(&remote);
    change(&remote, if on { "on" } else { "off" }).await
}

/// Nobody has decided about it yet, and it can be turned on.
pub fn undecided(remote: &Remote) -> bool {
    let there = own().is_some_and(|program| program.is_file());
    !remote.home.test && there && !remote.home.settings().guard_asked && !knows()
}

/// The guard of this laptop is from before the virtual screen. Without that the picture is slow with the lid closed.
pub fn lacks_screen(remote: &Remote) -> bool {
    !remote.home.test && !remote.home.settings().lit_asked && glass::lacks_screen() && lid_closed().is_some()
}

/// False if that could not be saved, see `admin.rs`.
pub fn decided(remote: &Remote) -> bool {
    remote.home.change(|settings| (settings.guard_asked, settings.lit_asked) = (true, true)).is_ok()
}

/// A new version may bring a new guard. Where Windows has no question about it, it is replaced at once. Elsewhere the
/// old one stays as long as both understand each other.
pub async fn renew(remote: &Remote) {
    let other = || Some(std::fs::read(own()?).ok()? != std::fs::read(program()?).ok()?);
    let silent = nodedesk_admin::approval() == nodedesk_admin::Approval::Silent;
    // A trial must not replace the one of the person, which would end their connection.
    if !remote.home.test && knows() && silent && spawn_blocking(other).await.is_ok_and(|other| other == Some(true)) {
        change(remote, "on").await.ok();
    }
}

fn own() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.with_file_name("payload").join("nodedesk-guard.exe"))
}

/// `how` is the word for `nodedesk-guard.exe`.
pub async fn change(remote: &Remote, how: &'static str) -> Answer {
    let done = spawn_blocking(move || {
        let person = nodedesk_admin::person().ok_or(Trouble::Other)?;
        nodedesk_admin::run(&own().ok_or(Trouble::Other)?, &format!("{how} {person}"))
    });
    let done = done.await.unwrap_or(Err(Trouble::Other));
    log::say(&match done {
        Ok(()) => format!("The lock screen for other devices: done, {how}"),
        Err(trouble) => format!("The lock screen for other devices: not changed, {trouble:?}"),
    });
    remote.guard.anew();
    done.map_err(|trouble| admin::sentence(trouble).into())
}
