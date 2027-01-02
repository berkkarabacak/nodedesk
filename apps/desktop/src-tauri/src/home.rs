//! Where NodeDesk keeps its files, and what it remembers about itself.

use nodedesk_wire::files::clean;
use nodedesk_wire::Quality;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use tauri::{AppHandle, Manager};

/// A folder for trying NodeDesk out. Everything is kept there and nothing is
/// written to Windows, so that it runs next to the installed one.
pub fn test_folder() -> Option<PathBuf> {
    let folder = std::env::var_os("NODEDESK_HOME").filter(|folder| !folder.is_empty())?;
    std::path::absolute(folder).ok()
}

/// Version 1 kept its settings in the same file. What it wrote for parts that
/// are gone is ignored.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// What the person wants. `None` before the first start.
    pub start_with_windows: Option<bool>,
    /// The person was told that NodeDesk stays open without its window.
    pub knows_the_icon: bool,
    /// The person was told that files can be dropped on the picture of another PC.
    pub knows_dropping: bool,
    /// The PC that Windows Remote Desktop opened last, if the person wants it to be remembered.
    pub last_pc: Option<String>,
    /// The devices may give orders to the helper.
    pub helper: bool,
    /// The id of the AI model that works for it. `None` is the best one.
    pub helper_model: Option<String>,
    /// Where files from other devices go. `None` is Downloads.
    pub folder: Option<PathBuf>,
    /// Windows says nothing when files arrive.
    pub quiet: bool,
    /// The person closed the line about the lid.
    pub lid_read: bool,
    /// The person closed the line about the microphone for the phone.
    pub hear_read: bool,
    /// The part for programs that run as administrator was turned on by itself once, or the person has decided about it.
    pub admin_asked: bool,
    /// The same for the lock screen.
    pub guard_asked: bool,
    /// The same for a newer guard, which has the virtual screen.
    pub lit_asked: bool,
    /// The picture of a PC for which the person has not chosen one.
    #[serde(deserialize_with = "or_usual")]
    pub quality: Quality,
    /// Such a PC is not heard.
    pub silent: bool,
    /// The Windows key and Alt+Tab stay on this PC, also in full screen.
    pub keeps_keys: bool,
    /// Fingers on this screen move the pointer of the other PC, like on a touchpad.
    pub touchpad: bool,
    /// What is copied here stays here, and nothing that was copied on another device comes.
    pub keeps_clipboard: bool,
    /// The menu of files and folders in Windows has no entry for sending them.
    pub no_menu: bool,
    /// Picture and sound of each PC, by its id.
    #[serde(deserialize_with = "each")]
    pub pcs: BTreeMap<String, View>,
    /// Every PC opens in a window of its own and not as a tab.
    pub windows: bool,
    /// Where those windows were, by the ids of the PCs.
    #[serde(deserialize_with = "each")]
    pub places: BTreeMap<String, Place>,
    /// Keys that lead to another PC, if the person has changed them: by `next`, `previous` or the id of a PC.
    #[serde(deserialize_with = "each")]
    pub jumps: BTreeMap<String, String>,
    /// The same as `start_with_windows` in version 1.
    #[serde(skip_serializing)]
    start_on_boot: Option<bool>,
}

/// How the person wants to see another PC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct View {
    pub quality: Quality,
    pub sound: bool,
    /// The loudspeakers of that PC are off meanwhile.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub silent: bool,
}

/// Where a window is, in points of the screen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    /// Without its frame. Zero if that was never known.
    pub width: u32,
    pub height: u32,
    /// It fills the screen, and the rest is where it was before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub large: bool,
}

/// A newer version may have written something that this one does not know. That must not cost all other settings.
fn or_usual<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(from: D) -> Result<T, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(from)?).unwrap_or_default())
}

/// The same for each PC.
fn each<'de, D: Deserializer<'de>, T: DeserializeOwned>(from: D) -> Result<BTreeMap<String, T>, D::Error> {
    let Value::Object(all) = Value::deserialize(from)? else { return Ok(BTreeMap::new()) };
    Ok(all.into_iter().filter_map(|(id, one)| Some((id, serde_json::from_value(one).ok()?))).collect())
}

impl Settings {
    /// `None` if there is a file, but nobody can tell what is in it.
    fn read(file: &Path) -> Option<Self> {
        let bytes = match std::fs::read(file) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Some(Self::default()),
            bytes => bytes.ok()?,
        };
        let mut settings: Self = serde_json::from_slice(&bytes).ok()?;
        settings.start_with_windows = settings.start_with_windows.or(settings.start_on_boot.take());
        Some(settings)
    }
}

pub struct Home {
    /// The key, the list of devices and what the person chose.
    pub data: PathBuf,
    pub logs: PathBuf,
    pub test: bool,
    /// There are settings, but they could not be read.
    pub unsure: bool,
    file: PathBuf,
    settings: Mutex<Settings>,
}

impl Home {
    pub fn find(app: &AppHandle) -> Self {
        if let Some(folder) = test_folder() {
            return Self::open(&folder, folder.clone(), folder.clone(), true);
        }
        let found = |path: tauri::Result<PathBuf>| path.unwrap_or_else(|_| std::env::temp_dir().join("NodeDesk"));
        let paths = app.path();
        Self::open(
            &found(paths.app_config_dir()),
            found(paths.app_local_data_dir()),
            found(paths.app_log_dir()),
            false,
        )
    }

    fn open(config: &Path, data: PathBuf, logs: PathBuf, test: bool) -> Self {
        for folder in [config, &data] {
            std::fs::create_dir_all(folder).ok();
        }
        let file = config.join("settings.json");
        let settings = Settings::read(&file);
        Self { data, logs, test, unsure: settings.is_none(), settings: Mutex::new(settings.unwrap_or_default()), file }
    }

    /// Everything in one folder.
    #[cfg(test)]
    pub fn at(folder: &Path) -> Self {
        Self::open(folder, folder.into(), folder.into(), true)
    }

    /// Where the browser part of a new window keeps its files. The one of a closed window needs its folder
    /// until it has ended, on a busy PC for up to a minute, and a new one there would stay empty until then.
    pub fn free_folder(&self) -> PathBuf {
        let folders = [self.data.clone(), self.data.join("window 2"), self.data.join("window 3")];
        folders.iter().find(|folder| !in_use(folder)).unwrap_or(&self.data).clone()
    }

    /// Where files from other devices go.
    pub fn downloads(&self, app: &AppHandle) -> PathBuf {
        self.settings().folder.unwrap_or_else(|| self.usual_downloads(app))
    }

    /// The name of that folder, for a sentence.
    pub fn downloads_name(&self) -> String {
        self.settings().folder.as_deref().map_or("Downloads".into(), name_of)
    }

    /// The folder as long as the person has not chosen another one.
    pub fn usual_downloads(&self, app: &AppHandle) -> PathBuf {
        let own = self.data.join("downloads");
        if self.test {
            return own;
        }
        let paths = app.path();
        paths.download_dir().or_else(|_| paths.home_dir().map(|home| home.join("Downloads"))).unwrap_or(own)
    }

    /// Asked all the time, so it takes nothing with it.
    pub fn shares_clipboard(&self) -> bool {
        !self.settings.lock().unwrap_or_else(PoisonError::into_inner).keeps_clipboard
    }

    pub fn settings(&self) -> Settings {
        self.settings.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// True only the first time, also after a restart.
    pub fn first_hint(&self) -> bool {
        if self.settings().knows_dropping {
            return false;
        }
        let mut first = false;
        self.change(|settings| first = !std::mem::replace(&mut settings.knows_dropping, true)).ok();
        first
    }

    /// After an error the change only holds until the next start.
    pub fn change(&self, change: impl FnOnce(&mut Settings)) -> std::io::Result<()> {
        let mut settings = self.settings.lock().unwrap_or_else(PoisonError::into_inner);
        change(&mut settings);
        replace(&self.file, &serde_json::to_vec_pretty(&*settings)?)
            .inspect_err(|error| crate::log::say(&format!("The settings could not be saved: {error}")))
    }
}

/// The name of a folder for people. A whole disk has only its letter.
pub fn name_of(folder: &Path) -> String {
    match folder.file_name() {
        Some(name) => clean(&name.to_string_lossy()),
        None => folder.to_string_lossy().trim_end_matches('\\').rsplit('\\').next().unwrap_or_default().into(),
    }
}

/// The browser part keeps this file open for as long as it runs.
fn in_use(folder: &Path) -> bool {
    let lock = folder.join("EBWebView").join("lockfile");
    std::fs::remove_file(&lock).is_err() && lock.exists()
}

/// Writes a file in one step, so that a sudden stop never leaves half of it.
pub fn replace(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let fresh = file.with_extension("new");
    let done = File::create(&fresh)
        // The new content must be on the disk before it takes the place of the old one.
        .and_then(|mut new| new.write_all(bytes).and_then(|()| new.sync_all()))
        .and_then(|()| std::fs::rename(&fresh, file));
    if done.is_err() {
        std::fs::remove_file(&fresh).ok();
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_window_does_not_wait_until_the_closed_one_has_ended() {
        use std::os::windows::fs::OpenOptionsExt;
        let folder = std::env::temp_dir().join(format!("nodedesk-window-{}", std::process::id()));
        let home = Home::at(&folder);
        let begin = || {
            let own = home.free_folder();
            std::fs::create_dir_all(own.join("EBWebView")).unwrap();
            let lock = own.join("EBWebView").join("lockfile");
            // Others may read it, and nobody can delete it.
            (own, std::fs::File::options().write(true).create_new(true).share_mode(1).open(lock).unwrap())
        };
        let (first, second, third) = (begin(), begin(), begin());
        assert_eq!([&first.0, &second.0, &third.0], [&folder, &folder.join("window 2"), &folder.join("window 3")]);
        assert_eq!(home.free_folder(), folder, "it waits after all");
        // The file is still there after a sudden end of the PC.
        drop(second);
        let again = begin();
        assert_eq!(again.0, folder.join("window 2"));
        drop((first, third, again));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn settings_survive_a_restart_and_those_of_version_1_are_understood() {
        let folder = std::env::temp_dir().join(format!("nodedesk-home-{}", std::process::id()));
        let open = || Home::at(&folder);
        assert_eq!(open().settings(), Settings::default());
        open().change(|s| s.knows_the_icon = true).unwrap();
        assert!(open().settings().knows_the_icon);

        let old = r#"{"personalHost":"","personalDevices":[],"mode":"both","startOnBoot":false,"autoHeadless":false,
            "codec":"auto","bitrateMbps":40,"fps":60,"resolution":"auto","hdr":false,"onboarded":true,
            "manualHosts":[{"name":"Box","address":"10.0.0.2","mac":null}]}"#;
        std::fs::write(folder.join("settings.json"), old).unwrap();
        assert_eq!(open().settings().start_with_windows, Some(false));
        open().change(|s| s.start_with_windows = Some(true)).unwrap();
        assert_eq!(open().settings().start_with_windows, Some(true));
        let written = std::fs::read_to_string(folder.join("settings.json")).unwrap();
        assert!(!written.contains("startOnBoot") && !written.contains("codec"), "{written}");

        std::fs::write(folder.join("settings.json"), b"{broken").unwrap();
        assert_eq!(open().settings(), Settings::default());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn what_a_newer_version_wrote_for_a_pc_does_not_cost_the_rest() {
        let folder = std::env::temp_dir().join(format!("nodedesk-newer-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let read = |pcs: &str| {
            let text = format!(r#"{{"knowsTheIcon":true,"folder":"D:\\\\Films","quiet":true,"lidRead":true,"quality":"cinema","touchpad":true,"pcs":{pcs}}}"#);
            std::fs::write(folder.join("settings.json"), text).unwrap();
            let home = Home::at(&folder);
            assert!(!home.unsure, "{pcs}");
            let settings = home.settings();
            assert!(settings.knows_the_icon && settings.quiet && settings.lid_read && settings.touchpad);
            assert_eq!(settings.quality, Quality::Auto);
            assert_eq!(settings.folder, Some(r"D:\Films".into()));
            settings.pcs
        };
        let pcs = read(r#"{"a":{"quality":"cinema","sound":true},"b":{"quality":"saver","sound":false,"more":1},"c":7}"#);
        assert_eq!(pcs, [("b".into(), View { quality: Quality::Saver, sound: false, silent: false })].into());
        assert!(read("[]").is_empty() && read("null").is_empty());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_folder_has_a_name_for_people() {
        let names = [(r"C:\Users\a\Pictures", "Pictures"), (r"D:\", "D:"), (r"\\server\films\", "films"), (r"C:\a\Işık\", "Işık")];
        for (path, name) in names {
            assert_eq!(name_of(Path::new(path)), name, "{path}");
        }
        let home = Home::at(&std::env::temp_dir().join(format!("nodedesk-name-{}", std::process::id())));
        assert_eq!(home.downloads_name(), "Downloads");
        home.change(|settings| settings.folder = Some(r"D:\Films".into())).unwrap();
        assert_eq!(home.downloads_name(), "Films");
        std::fs::remove_dir_all(&home.data).unwrap();
    }

    #[test]
    fn the_hint_about_dropping_comes_once() {
        let folder = std::env::temp_dir().join(format!("nodedesk-hint-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        // From a version that did not have the hint.
        std::fs::write(folder.join("settings.json"), r#"{"knowsTheIcon":true}"#).unwrap();
        let home = Home::at(&folder);
        assert_eq!([home.first_hint(), home.first_hint()], [true, false]);
        let next = Home::at(&folder);
        assert!(!next.first_hint() && next.settings().knows_the_icon);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn settings_that_cannot_be_saved_or_read_are_noticed() {
        let folder = std::env::temp_dir().join(format!("nodedesk-unsure-{}", std::process::id()));
        let open = || Home::at(&folder);
        let home = open();
        assert!(!home.unsure, "the first start");
        home.change(|s| s.start_with_windows = Some(true)).unwrap();
        // A folder in the place of the new file is like a full disk.
        std::fs::create_dir(folder.join("settings.new")).unwrap();
        assert!(home.change(|s| s.start_with_windows = Some(false)).is_err());
        assert_eq!(home.settings().start_with_windows, Some(false));
        assert_eq!((open().unsure, open().settings().start_with_windows), (false, Some(true)));
        for damaged in ["", "{broken"] {
            std::fs::write(folder.join("settings.json"), damaged).unwrap();
            assert!(open().unsure, "{damaged:?}");
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
