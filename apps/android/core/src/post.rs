//! Files on their way to PCs and from them without a screen, see "The second door" in docs/one-app.md. `crates/files` does the
//! work, and this is what it needs of a phone: a way to the pages, and somebody who says that a PC is there again.

use crate::app::hold;
use crate::events::{is_account, is_end, is_link};
use nodedesk_files::{Files, Past, Place};
use nodedesk_viewer::Stage;
use nodedesk_wire::files::Target;
use nodedesk_wire::{Picture, SoundFormat, SoundPacket};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

pub struct Desk {
    stage: Arc<dyn Stage>,
    /// Where files land. `None`: this version of Android does not let the app save any.
    downloads: Option<PathBuf>,
    /// It needs this desk to begin, so it comes later.
    files: OnceLock<Files>,
    /// What the pages heard last. Held while they are told, so that nothing old comes after something new.
    told: Mutex<String>,
    /// The PCs that could be reached when the list was new last time.
    there: Mutex<Vec<String>>,
    /// A PC is on the screen, or is about to be.
    looks: AtomicBool,
}

impl Desk {
    pub fn new(stage: Arc<dyn Stage>, downloads: Option<PathBuf>) -> Self {
        Self { stage, downloads, files: OnceLock::new(), told: Mutex::default(), there: Mutex::default(), looks: AtomicBool::new(false) }
    }

    pub fn open(&self, files: Files) {
        self.files.set(files).ok();
        self.tell();
    }

    /// The event `post`, unless the pages know all of it.
    fn tell(&self) {
        let Some(files) = self.files.get() else { return };
        let mut told = hold(&self.told);
        let Ok(now) = serde_json::to_string(&files.now()) else { return };
        if *told != now {
            self.stage.event(format!(r#"{{"e":"post",{}"#, now.trim_start_matches('{')));
            *told = now;
        }
    }

    /// The list of the devices is new. A PC may be there again, or have another name.
    fn look(&self, account: &str) {
        let there = reachable(account);
        let before = std::mem::replace(&mut *hold(&self.there), there.clone());
        if let Some(files) = self.files.get() {
            there.iter().filter(|id| !before.contains(id)).for_each(|id| files.there(Some(id)));
        }
        self.tell();
    }
}

/// The ids of the PCs that say yes in an event `account`.
fn reachable(account: &str) -> Vec<String> {
    let account: Value = serde_json::from_str(account).unwrap_or_default();
    let devices = account["devices"].as_array().into_iter().flatten();
    devices.filter(|device| device["here"] == "yes").filter_map(|device| device["id"].as_str().map(String::from)).collect()
}

/// The free bytes of the disk with this folder.
#[cfg(target_os = "android")]
fn free(folder: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let folder = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
    // SAFETY: numbers only, and all of them may be 0.
    let mut about: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: the name ends with a zero, and `about` lives longer than the call.
    let done = unsafe { libc::statvfs(folder.as_ptr(), &raw mut about) } == 0;
    done.then(|| (about.f_bavail as u64).saturating_mul(about.f_frsize as u64))
}

/// Only tests run anywhere else.
#[cfg(not(target_os = "android"))]
fn free(_: &Path) -> Option<u64> {
    Some(1 << 40)
}

impl Place for Desk {
    fn downloads(&self) -> Option<PathBuf> {
        // Somebody may have deleted it.
        self.downloads.clone().filter(|folder| std::fs::create_dir_all(folder).is_ok())
    }
    fn free(&self, folder: &Path) -> Option<u64> {
        free(folder)
    }
    /// Android has nothing for this. The folder is there only while something is on its way.
    fn hide(&self, _: &Path) {}
    /// The app keeps the phone awake by itself, see `Carrier` in Carrier.kt.
    fn busy(&self, _: bool) {}
    fn alone(&self) -> bool {
        !self.looks.load(Relaxed)
    }
    fn changed(&self) {
        self.tell();
    }
    /// The pages find it in the list of what is over.
    fn over(&self, _: &Past) {}
}

impl Stage for Desk {
    fn event(&self, json: String) {
        let account = is_account(&json).then(|| json.clone());
        if is_link(&json) {
            self.looks.store(!is_end(&json), Relaxed);
        }
        // The PC on the screen is there, so what waits for it need not wait any longer.
        if is_link(&json) && json.contains(r#""state":"connected""#) {
            if let Some(files) = self.files.get() {
                files.there(None);
            }
        }
        self.stage.event(json);
        if let Some(account) = account {
            self.look(&account);
        }
    }
    fn restart(&self) {
        self.stage.restart();
    }
    fn picture(&self, picture: Picture) {
        self.stage.picture(picture);
    }
    fn sound_format(&self, format: SoundFormat) {
        self.stage.sound_format(format);
    }
    fn sound(&self, packet: SoundPacket) {
        self.stage.sound(packet);
    }
    fn save(&self, name: &str, size: u64) -> std::io::Result<Box<dyn Target>> {
        self.stage.save(name, size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pcs_that_answer_yes_are_there() {
        let account = r#"{"e":"account","devices":[{"id":"a","here":"yes"},{"id":"b","here":"off"},{"id":"c","here":null},
            {"id":"d","here":null,"last":{"here":"yes","at":5}},{"here":"yes"}]}"#;
        assert_eq!(reachable(account), ["a"]);
        for nothing in ["", "[]", r#"{"e":"account"}"#, r#"{"devices":7}"#] {
            assert!(reachable(nothing).is_empty(), "{nothing}");
        }
    }
}
