//! What somebody chose on this PC, for the settings in the window. See "Choices" in docs/one-app.md.

use crate::files::{ask, Wish};
use crate::home::{name_of, Settings, View};
use crate::remote::{Answer, Remote};
use crate::{rightclick, together};
use crate::together::Mine;
use nodedesk_wire::Quality;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::File;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use tauri::async_runtime::spawn_blocking;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

const TITLE: &str = "Save received files in";
const UNSAVED: &str = "This could not be saved.";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Choices {
    /// Only its name. The window never gets a path.
    folder: Option<String>,
    tell: bool,
    lid_read: bool,
    hear_read: bool,
    quality: Quality,
    sound: bool,
    keys: bool,
    touchpad: bool,
    clipboard: bool,
    menu: bool,
    windows: bool,
    jumps: BTreeMap<String, String>,
    pcs: BTreeMap<String, View>,
    /// Whether this PC has the same settings as the others. `None` while nobody is signed in.
    together: Option<bool>,
    /// The shortcuts that the person has made on a phone.
    mine: Vec<Mine>,
}

/// So that nothing older takes the place of what the person changes at the same moment. Holds what the window heard last.
static TURN: Mutex<Option<Choices>> = Mutex::new(None);

impl From<Settings> for Choices {
    fn from(settings: Settings) -> Self {
        let Settings { folder, quiet, lid_read, hear_read, quality, silent, keeps_keys, touchpad, keeps_clipboard, no_menu, windows, jumps, pcs, .. } = settings;
        let folder = folder.as_deref().map(name_of);
        let (sound, keys, clipboard) = (!silent, !keeps_keys, !keeps_clipboard);
        Self { folder, tell: !quiet, lid_read, hear_read, quality, sound, keys, touchpad, clipboard, menu: !no_menu, windows, jumps, pcs, together: None, mine: vec![] }
    }
}

/// What is different now. The folder cannot be in it: only the person chooses that, in a window of Windows.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Patch {
    tell: Option<bool>,
    lid_read: Option<bool>,
    hear_read: Option<bool>,
    quality: Option<Quality>,
    sound: Option<bool>,
    keys: Option<bool>,
    touchpad: Option<bool>,
    clipboard: Option<bool>,
    menu: Option<bool>,
    windows: Option<bool>,
    /// `None` is one that is as at first again.
    jumps: BTreeMap<String, Option<String>>,
    pcs: BTreeMap<String, View>,
}

impl Patch {
    /// `known`: whether this is a device of the account. What is kept for others stays, they may come back.
    fn apply(self, settings: &mut Settings, known: impl Fn(&str) -> bool) {
        settings.quiet = self.tell.map_or(settings.quiet, |tell| !tell);
        settings.lid_read = self.lid_read.unwrap_or(settings.lid_read);
        settings.hear_read = self.hear_read.unwrap_or(settings.hear_read);
        settings.quality = self.quality.unwrap_or(settings.quality);
        settings.silent = self.sound.map_or(settings.silent, |sound| !sound);
        settings.keeps_keys = self.keys.map_or(settings.keeps_keys, |keys| !keys);
        settings.touchpad = self.touchpad.unwrap_or(settings.touchpad);
        settings.keeps_clipboard = self.clipboard.map_or(settings.keeps_clipboard, |shared| !shared);
        settings.no_menu = self.menu.map_or(settings.no_menu, |menu| !menu);
        settings.windows = self.windows.unwrap_or(settings.windows);
        for (to, keys) in self.jumps.into_iter().filter(|(to, _)| matches!(to.as_str(), "next" | "previous") || known(to)) {
            match keys {
                Some(keys) if together::are_keys(&keys) => _ = settings.jumps.insert(to, keys),
                Some(_) => {}
                None => _ = settings.jumps.remove(&to),
            }
        }
        settings.pcs.extend(self.pcs.into_iter().filter(|(id, _)| known(id)));
    }
}

fn change(app: &AppHandle, change: impl FnOnce(&mut Settings)) -> Answer {
    let mut turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let remote = app.state::<Remote>();
    let before = remote.home.settings();
    let saved = remote.home.change(change);
    if let Some(account) = remote.account() {
        account.keep(together::changed(&before, &remote.home.settings()));
    }
    // Until the next start it counts also if it could not be saved.
    say(app, &remote, &mut turn);
    saved.map_err(|_| UNSAVED.into())
}

fn now(remote: &Remote) -> Choices {
    let account = remote.account();
    let mine = together::mine(account.and_then(|account| account.settings()).as_ref());
    Choices { together: account.and_then(together::on), mine, ..Choices::from(remote.home.settings()) }
}

/// Tells the window if anything is different.
fn say(app: &AppHandle, remote: &Remote, told: &mut Option<Choices>) {
    let now = now(remote);
    if told.as_ref() != Some(&now) {
        app.emit("choices-changed", &now).ok();
        *told = Some(now);
    }
}

/// Something about the account is different. Perhaps another PC of the person has changed a setting.
pub fn look(app: &AppHandle) {
    let mut turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let remote = app.state::<Remote>();
    if let Some((account, all)) = remote.account().and_then(|account| Some((account, account.settings()?))) {
        let before = remote.home.settings();
        let mut after = before.clone();
        together::take(&mut after, &all);
        if after != before {
            remote.home.change(|settings| together::take(settings, &all)).ok();
        }
        account.keep(together::missing(&after, &all));
    }
    say(app, &remote, &mut turn);
}

/// The person wants the same settings on all PCs, or others on this one.
#[tauri::command]
pub async fn choices_together(app: AppHandle, remote: State<'_, Remote>, on: bool) -> Answer {
    if let Some(account) = remote.account() {
        account.share(on);
    }
    look(&app);
    Ok(())
}

#[tauri::command]
pub async fn choices_status(remote: State<'_, Remote>) -> Answer<Choices> {
    Ok(now(&remote))
}

#[tauri::command]
pub async fn choices_change(app: AppHandle, remote: State<'_, Remote>, patch: Patch) -> Answer {
    let devices = remote.devices();
    let changed = change(&app, |settings| patch.apply(settings, |id| devices.iter().any(|device| device.id == id)));
    rightclick::refresh(&app);
    changed
}

#[tauri::command]
pub async fn choices_folder(app: AppHandle, remote: State<'_, Remote>, window: WebviewWindow) -> Answer {
    // The person closed the window for choosing.
    let Some(folder) = ask(&window, TITLE, Wish::Folder).await?.pop() else { return Ok(()) };
    let usual = remote.home.usual_downloads(&app);
    // A disk or another computer in the network may need a while.
    let looked = spawn_blocking(move || (folder.to_str().is_some() && takes_files(&folder), same(&folder, &usual), folder));
    let (good, usual, folder) = looked.await.map_err(|error| error.to_string())?;
    if !good {
        return Err(refused(&name_of(&folder)));
    }
    change(&app, |settings| settings.folder = (!usual).then_some(folder))
}

fn refused(folder: &str) -> String {
    format!("NodeDesk may not save files in {folder}. Choose another folder.")
}

/// Better now than when files are on their way and nobody sits here.
fn takes_files(folder: &Path) -> bool {
    let trial = folder.join(format!("NodeDesk {}.tmp", std::process::id()));
    let made = File::options().write(true).create_new(true).open(&trial).is_ok();
    if made {
        std::fs::remove_file(&trial).ok();
    }
    made
}

fn same(one: &Path, other: &Path) -> bool {
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.into());
    one == other || real(one) == real(other)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::Home;
    use serde_json::json;
    use std::path::PathBuf;

    const CONTRACT: &str = include_str!("../../../../docs/one-app.md");

    fn patch(json: serde_json::Value) -> Patch {
        serde_json::from_value(json).unwrap()
    }

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("nodedesk-choice-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn the_window_gets_names_and_never_a_path() {
        let start = serde_json::to_value(Choices::from(Settings::default())).unwrap();
        assert_eq!(start, json!({
            "folder": null, "tell": true, "lidRead": false, "hearRead": false, "quality": "auto", "sound": true, "keys": true, "touchpad": false,
            "clipboard": true, "menu": true, "windows": false, "jumps": {}, "pcs": {}, "together": null, "mine": [],
        }));
        let view = View { quality: Quality::Sharp, sound: false, silent: true };
        let mut settings = Settings::default();
        settings.windows = true;
        settings.folder = Some(r"C:\Users\somebody\Pictures".into());
        (settings.quiet, settings.lid_read, settings.hear_read, settings.keeps_clipboard, settings.no_menu) = (true, true, true, true, true);
        (settings.quality, settings.silent, settings.keeps_keys, settings.touchpad) = (Quality::Saver, true, true, true);
        settings.pcs.insert("a".into(), view);
        let chosen = serde_json::to_value(Choices::from(settings)).unwrap();
        let pcs = json!({ "a": { "quality": "sharp", "sound": false, "silent": true } });
        assert_eq!(chosen, json!({
            "folder": "Pictures", "tell": false, "lidRead": true, "hearRead": true, "quality": "saver", "sound": false, "keys": false, "touchpad": true,
            "clipboard": false, "menu": false, "windows": true, "jumps": {}, "pcs": pcs, "together": null, "mine": [],
        }));
    }

    #[test]
    fn only_what_is_in_a_change_changes_and_it_survives_a_restart() {
        let at = folder("kept");
        let known = |id: &str| id != "stranger";
        let change = |json| Home::at(&at).change(|settings| patch(json).apply(settings, known)).unwrap();
        let now = || Home::at(&at).settings();
        change(json!({ "tell": false }));
        assert_eq!((now().quiet, now().lid_read), (true, false));
        change(json!({ "lidRead": true }));
        assert_eq!((now().quiet, now().lid_read), (true, true));
        change(json!({ "pcs": { "a": { "quality": "saver", "sound": false }, "b": { "quality": "sharp", "sound": true } } }));
        change(json!({ "pcs": { "a": { "quality": "auto", "sound": true }, "stranger": { "quality": "auto", "sound": true } } }));
        let view = |quality, sound| View { quality, sound, silent: false };
        let both = [("a".into(), view(Quality::Auto, true)), ("b".into(), view(Quality::Sharp, true))];
        assert_eq!(now().pcs, both.into());
        change(json!({ "quality": "sharp", "sound": false }));
        change(json!({ "keys": false }));
        change(json!({ "touchpad": true, "sound": true }));
        change(json!({ "clipboard": false }));
        assert!(now().keeps_clipboard);
        change(json!({ "clipboard": true, "lidRead": true }));
        assert!(!now().keeps_clipboard);
        change(json!({ "menu": false }));
        assert!(now().no_menu);
        change(json!({ "menu": true, "windows": true }));
        assert!(now().windows);
        assert!(!now().no_menu);
        assert_eq!((now().quality, now().silent, now().keeps_keys, now().touchpad), (Quality::Sharp, false, true, true));
        change(json!({ "jumps": { "next": "Ctrl+Alt+N", "a": "", "b": "x y", "stranger": "Ctrl+Alt+1" } }));
        assert_eq!(now().jumps, [("next".into(), "Ctrl+Alt+N".into()), ("a".into(), String::new())].into());
        change(json!({ "jumps": { "next": null } }));
        assert_eq!(now().jumps, [("a".into(), String::new())].into());
        change(json!({ "tell": true }));
        assert_eq!((now().quiet, now().lid_read, now().pcs.len()), (false, true, 2));
        std::fs::remove_dir_all(&at).unwrap();
    }

    #[test]
    fn a_page_cannot_choose_the_folder() {
        let mut settings = Settings::default();
        patch(json!({ "folder": r"C:\Windows" })).apply(&mut settings, |_| true);
        assert_eq!(settings, Settings::default());
        assert!(serde_json::from_value::<Patch>(json!({ "pcs": { "a": { "quality": "best", "sound": true } } })).is_err());
    }

    #[test]
    fn a_folder_has_to_take_files() {
        let at = folder("takes");
        assert!(takes_files(&at));
        assert_eq!(std::fs::read_dir(&at).unwrap().count(), 0, "nothing is left behind");
        assert!(!takes_files(&at.join("missing")));
        assert!(same(&at, &at.join(".")) && same(&at, &PathBuf::from(at.to_str().unwrap().to_uppercase())));
        assert!(!same(&at, &std::env::temp_dir()));
        std::fs::remove_dir_all(&at).unwrap();
    }

    #[test]
    fn the_sentences_are_those_of_the_contract() {
        assert!(CONTRACT.contains(&refused("{folder}")) && CONTRACT.contains(TITLE) && CONTRACT.contains(UNSAVED));
    }
}
