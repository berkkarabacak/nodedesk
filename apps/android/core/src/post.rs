//! Files on their way to PCs and from them without a screen, see "The second door" in docs/one-app.md. `crates/files` does the
//! work, and this is what it needs of a phone: a way to the pages, and somebody who says that a PC is there again.

use crate::app::hold;
use crate::events::{is_account, is_end, is_link, of};
use nodedesk_files::{Files, Past, Place};
use nodedesk_viewer::Stage;
use nodedesk_wire::files::Target;
use nodedesk_wire::{Picture, SoundFormat, SoundPacket};
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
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
    /// The PCs with a connection, or with one that is about to be made, and the one that the person looks at.
    links: Mutex<(HashSet<String>, Option<String>)>,
}

impl Desk {
    pub fn new(stage: Arc<dyn Stage>, downloads: Option<PathBuf>) -> Self {
        Self { stage, downloads, files: OnceLock::new(), told: Mutex::default(), there: Mutex::default(), links: Mutex::default() }
    }

    pub fn open(&self, files: Files) {
        self.files.set(files).ok();
        self.tell();
    }

    /// The person looks at this PC now, or at none.
    pub fn turn(&self, pc: Option<String>) {
        hold(&self.links).1 = pc;
    }

    /// What shows this PC also tells the files about it.
    pub fn shown(self: &Arc<Self>, pc: &str, stage: Arc<dyn Stage>) -> Shown {
        Shown { desk: self.clone(), pc: pc.into(), stage }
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
        let (links, front) = &*hold(&self.links);
        !front.as_ref().is_some_and(|pc| links.contains(pc))
    }
    fn changed(&self) {
        self.tell();
    }
    /// The pages find it in the list of what is over.
    fn over(&self, _: &Past) {}
}

/// The first viewer has the list and never shows a PC.
impl Stage for Desk {
    fn event(&self, json: String) {
        let account = is_account(&json).then(|| json.clone());
        self.stage.event(json);
        if let Some(account) = account {
            self.look(&account);
        }
    }
    fn restart(&self) {}
    fn picture(&self, _: Picture) {}
    fn sound_format(&self, _: SoundFormat) {}
    fn sound(&self, _: SoundPacket) {}
    fn save(&self, _: &str, _: u64) -> std::io::Result<Box<dyn Target>> {
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

/// One of the PCs that are open. Its events say which one it is.
pub struct Shown {
    desk: Arc<Desk>,
    pc: String,
    stage: Arc<dyn Stage>,
}

impl Stage for Shown {
    fn event(&self, json: String) {
        if is_link(&json) {
            let links = &mut hold(&self.desk.links).0;
            if is_end(&json) { links.remove(&self.pc) } else { links.insert(self.pc.clone()) };
        }
        // This PC is there, so what waits for it need not wait any longer.
        if is_link(&json) && json.contains(r#""state":"connected""#) {
            if let Some(files) = self.desk.files.get() {
                files.there(None);
            }
        }
        self.stage.event(of(&self.pc, &json));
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
    fn takes_copied(&self) -> bool {
        self.stage.takes_copied()
    }
    fn copied(&self, png: Vec<u8>) -> bool {
        self.stage.copied(png)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Remembers what it was told, and takes copied pictures only while `takes` is set.
    #[derive(Default)]
    struct Paper {
        said: Mutex<Vec<String>>,
        takes: std::sync::atomic::AtomicBool,
    }

    impl Stage for Paper {
        fn event(&self, json: String) {
            hold(&self.said).push(json);
        }
        fn restart(&self) {}
        fn picture(&self, _: Picture) {}
        fn sound_format(&self, _: SoundFormat) {}
        fn sound(&self, _: SoundPacket) {}
        fn save(&self, _: &str, _: u64) -> std::io::Result<Box<dyn Target>> {
            Err(std::io::ErrorKind::Unsupported.into())
        }
        fn takes_copied(&self) -> bool {
            self.takes.load(std::sync::atomic::Ordering::Relaxed)
        }
        fn copied(&self, png: Vec<u8>) -> bool {
            hold(&self.said).push(format!("copied {png:?}"));
            true
        }
    }

    #[test]
    fn an_open_pc_passes_everything_on_and_says_which_one_it_is() {
        let paper = Arc::new(Paper::default());
        let desk = Arc::new(Desk::new(paper.clone(), None));
        let shown = desk.shown("b", paper.clone());
        assert!(!shown.takes_copied());
        paper.takes.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(shown.takes_copied(), "or a picture that is copied there never gets here");
        assert!(shown.copied(vec![7]));
        desk.turn(Some("b".into()));
        assert!(desk.alone(), "nothing is connected yet");
        shown.event(r#"{"e":"link","state":"connected"}"#.into());
        assert!(!desk.alone());
        desk.turn(Some("a".into()));
        assert!(desk.alone(), "the person looks at another one");
        assert_eq!(*hold(&paper.said), ["copied [7]", r#"{"e":"link","state":"connected","pc":"b"}"#]);
    }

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
