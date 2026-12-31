//! What the window asks for about files, see "Files" in docs/one-app.md.

use crate::remote::{Answer, Remote};
use crate::{log, post, window};
use nodedesk_viewer::Job;
use nodedesk_wire::files::{clean, Landing, Source, Target};
use nodedesk_wire::MAX_FILES;
use std::io::ErrorKind;
use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use tauri::async_runtime::spawn_blocking;
use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, Manager, State, WebviewWindow};
use windows::core::HSTRING;
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, FILEOPENDIALOGOPTIONS, FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM,
    FOS_NOCHANGEDIR, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_ALLOWMULTISELECT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR,
    OPENFILENAMEW,
};

const FOLDERS: &str = "Folders do not work yet. Pack them into a zip file first.";
const MANY: &str = "Only the first 500 files.";
const FAILED: &str = "That did not work. Try again in a moment.";
const NOT_SAVED: &str = "The picture was not saved. The disk may be full.";
/// How every PNG begins.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
/// Room for the names of all files that somebody can choose at once.
const ROOM: usize = 1 << 19;

fn closed(folder: &str) -> String {
    format!("The {folder} folder could not be opened.")
}

/// The title and the text of the message about files from this device.
pub fn arrival(names: &[String], device: &str, folder: &str) -> (String, String) {
    match names {
        [name] => (format!("{name} from {device}"), format!("It is in your {folder} folder.")),
        _ => (format!("{} files from {device}", names.len()), format!("They are in your {folder} folder.")),
    }
}

/// For the click on that message. Nobody waits for an answer there.
pub fn show_downloads(app: &AppHandle) {
    let app = app.clone();
    spawn_blocking(move || open_downloads(&app).ok());
}

/// May take a moment, for example when the folder is on another computer.
pub fn open_downloads(app: &AppHandle) -> Answer {
    let home = &app.state::<Remote>().home;
    let folder = home.downloads(app);
    // Nothing has arrived yet, or somebody deleted it.
    std::fs::create_dir_all(&folder).ok();
    let opened = as_folder(&folder).is_some_and(|folder| window::browse(&folder));
    if opened {
        return Ok(());
    }
    log::say("The folder for received files could not be opened");
    Err(closed(&home.downloads_name()))
}

/// With `\` at the end, Windows cannot take a program with the same name for it.
fn as_folder(path: &Path) -> Option<String> {
    path.is_dir().then(|| path.join("").to_str().map(String::from)).flatten()
}

/// The files among these, and what the person has to know about the rest.
fn choose(paths: &[PathBuf]) -> (Vec<Source>, Answer) {
    let (mut files, mut result) = (vec![], Ok(()));
    for path in paths {
        if files.len() == MAX_FILES {
            result = Err(MANY.into());
            break;
        }
        match Source::at(path) {
            Ok(source) => files.push(source),
            Err(error) => result = Err(sentence(path, error.kind())),
        }
    }
    (files, result)
}

fn sentence(path: &Path, error: ErrorKind) -> String {
    let name = clean(&path.file_name().unwrap_or_default().to_string_lossy());
    match error {
        ErrorKind::IsADirectory => FOLDERS.into(),
        ErrorKind::NotFound => format!("{name} is not there any more."),
        _ => format!("{name} could not be sent."),
    }
}

async fn give(remote: &Remote, tab: u32, paths: Vec<PathBuf>) -> Answer {
    let viewer = remote.viewer(tab)?;
    // A disk or another computer in the network may need a while.
    let chosen = spawn_blocking(move || choose(&paths)).await;
    let (files, result) = chosen.map_err(|error| error.to_string())?;
    viewer.give(files);
    result
}

#[tauri::command]
pub async fn computer_give(remote: State<'_, Remote>, tab: u32, paths: Vec<PathBuf>) -> Answer {
    give(&remote, tab, paths).await
}

#[tauri::command]
pub async fn computer_pick(remote: State<'_, Remote>, tab: u32, window: WebviewWindow) -> Answer {
    let owner = window.hwnd().map_err(|error| error.to_string())?.0 as isize;
    let picked = spawn_blocking(move || pick(owner)).await;
    give(&remote, tab, picked.map_err(|error| error.to_string())?).await
}

#[tauri::command]
pub fn computer_save(remote: State<'_, Remote>, tab: u32, offer: u32) -> Answer {
    remote.viewer(tab)?.save(offer);
    Ok(())
}

#[tauri::command]
pub fn computer_stop(remote: State<'_, Remote>, tab: u32, job: Job) -> Answer {
    remote.viewer(tab)?.stop(job);
    Ok(())
}

/// Saves a picture of the other screen where received files go. The picture is the body, as PNG. `tab` and `at`, the
/// time as it stands in the name of the file, are headers. Returns that name.
#[tauri::command]
pub async fn computer_picture(app: AppHandle, remote: State<'_, Remote>, request: Request<'_>) -> Answer<String> {
    let header = |name| request.headers().get(name).and_then(|value| value.to_str().ok()).ok_or(FAILED);
    let tab = header("tab")?.parse().map_err(|_| FAILED)?;
    let name = format!("{} {}.png", remote.name(tab)?, header("at")?);
    let InvokeBody::Raw(picture) = request.body() else { return Err(FAILED.into()) };
    let (folder, picture) = (remote.home.downloads(&app), picture.clone());
    let kept = spawn_blocking(move || keep(&folder, &name, &picture)).await;
    kept.map_err(|error| error.to_string())?.map_err(|error| {
        log::say(&format!("A picture of the other screen was not saved: {:?}", error.kind()));
        NOT_SAVED.into()
    })
}

/// Never takes the place of another file. Returns the name that it got.
fn keep(folder: &Path, name: &str, picture: &[u8]) -> std::io::Result<String> {
    if !picture.starts_with(PNG) {
        return Err(ErrorKind::InvalidData.into());
    }
    put(folder, name, picture)
}

fn put(folder: &Path, name: &str, bytes: &[u8]) -> std::io::Result<String> {
    let mut landing = Landing::begin(folder, name, bytes.len() as u64)?;
    landing.write(bytes)?;
    Box::new(landing).finish()
}

/// Saves what stands in the log where received files go, and shows it there. `at` is the time as it stands in the name
/// of the file. Returns that name. Nothing leaves this PC.
#[tauri::command]
pub async fn report_save(app: AppHandle, remote: State<'_, Remote>, at: String) -> Answer<String> {
    let (folder, logs, test) = (remote.home.downloads(&app), remote.home.logs.clone(), remote.home.test);
    let about = format!("NodeDesk {}, Windows {}", app.package_info().version, windows());
    let work = move || {
        let name = put(&folder, &format!("NodeDesk report {at}.txt"), log::report(&logs, &about).as_bytes())?;
        if !test {
            post::mark(&[folder.join(&name)]);
        }
        Ok(name)
    };
    spawn_blocking(work).await.map_err(|error| error.to_string())?.map_err(|error: std::io::Error| {
        log::say(&format!("The report was not saved: {:?}", error.kind()));
        "The report could not be saved. Check the folder for received files and try again.".into()
    })
}

/// The number that Microsoft gives every version of Windows.
fn windows() -> String {
    let about = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    about.and_then(|key| key.get_value("CurrentBuild")).unwrap_or_else(|_| "of an unknown version".into())
}

#[tauri::command]
pub async fn files_hint(remote: State<'_, Remote>) -> Answer<bool> {
    Ok(remote.home.first_hint())
}

/// Shows the window of Windows for choosing files. Returns nothing if the person closes it.
fn pick(owner: isize) -> Vec<PathBuf> {
    let title: Vec<u16> = "Send files\0".encode_utf16().collect();
    let mut names = vec![0u16; ROOM];
    // SAFETY: the texts live until the window is closed, and Windows gets the true length of `names`.
    let chosen = unsafe {
        let ready = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) >= 0;
        let mut wish: OPENFILENAMEW = std::mem::zeroed();
        wish.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        wish.hwndOwner = owner as _;
        wish.lpstrFile = names.as_mut_ptr();
        wish.nMaxFile = ROOM as u32;
        wish.lpstrTitle = title.as_ptr();
        wish.Flags = OFN_ALLOWMULTISELECT | OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR;
        let chosen = GetOpenFileNameW(&mut wish) != 0;
        if ready {
            CoUninitialize();
        }
        chosen
    };
    if chosen { paths(&names) } else { vec![] }
}

/// A path as Windows wants it, with a zero at the end.
pub fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// What the window of Windows lets the person choose. It cannot offer files and folders at the same time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Wish {
    Files,
    Folders,
    /// Only one.
    Folder,
}

/// Asks the person in the window of Windows, over this one. Nothing if they close it. It stays open as long as they like.
pub async fn ask(window: &WebviewWindow, title: &str, wish: Wish) -> Answer<Vec<PathBuf>> {
    let owner = window.hwnd().map_err(|error| error.to_string())?.0 as isize;
    let title = title.to_string();
    let chosen = spawn_blocking(move || choose_in(owner, &title, wish)).await.map_err(|error| error.to_string())?;
    chosen.map_err(|error| {
        log::say(&format!("Files: Windows could not show its window: {:#x}", error.code().0));
        FAILED.into()
    })
}

fn choose_in(owner: isize, title: &str, wish: Wish) -> windows::core::Result<Vec<PathBuf>> {
    // SAFETY: what this thread begins it also ends, after the window is gone.
    let begun = unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) } >= 0;
    let chosen = dialog(title, wish).and_then(|dialog| {
        // SAFETY: Windows checks whether the window of NodeDesk is still there.
        unsafe { dialog.Show(Some(HWND(owner as _)))? };
        chosen(&dialog)
    });
    if begun {
        // SAFETY: see above.
        unsafe { CoUninitialize() };
    }
    match chosen {
        Err(error) if error.code() == ERROR_CANCELLED.to_hresult() => Ok(vec![]),
        chosen => chosen,
    }
}

fn dialog(title: &str, wish: Wish) -> windows::core::Result<IFileOpenDialog> {
    // SAFETY: the calls only take values, and the title lives longer than them.
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | options(wish))?;
        dialog.SetTitle(&HSTRING::from(title))?;
        Ok(dialog)
    }
}

fn options(wish: Wish) -> FILEOPENDIALOGOPTIONS {
    let usual = FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR;
    usual
        | match wish {
            Wish::Files => FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST,
            Wish::Folders => FOS_ALLOWMULTISELECT | FOS_PICKFOLDERS,
            Wish::Folder => FOS_PICKFOLDERS,
        }
}

fn chosen(dialog: &IFileOpenDialog) -> windows::core::Result<Vec<PathBuf>> {
    let mut paths = vec![];
    // SAFETY: Windows makes each name for us, so it is let go here after it was copied.
    unsafe {
        let items = dialog.GetResults()?;
        for n in 0..items.GetCount()? {
            let name = items.GetItemAt(n)?.GetDisplayName(SIGDN_FILESYSPATH)?;
            paths.push(PathBuf::from(OsString::from_wide(name.as_wide())));
            CoTaskMemFree(Some(name.0 as _));
        }
    }
    Ok(paths)
}

/// Windows writes the whole path of a single file. Of several, it writes the folder first and then the names.
fn paths(names: &[u16]) -> Vec<PathBuf> {
    let mut parts = names.split(|&unit| unit == 0).take_while(|part| !part.is_empty()).map(String::from_utf16_lossy);
    let Some(first) = parts.next().map(PathBuf::from) else { return vec![] };
    let files: Vec<_> = parts.map(|name| first.join(name)).collect();
    if files.is_empty() { vec![first] } else { files }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_person_chose_is_understood() {
        let chosen = |text: &str| paths(&text.encode_utf16().chain([0; 9]).collect::<Vec<_>>());
        assert_eq!(chosen("C:\\a\\b.txt"), [PathBuf::from("C:\\a\\b.txt")]);
        assert_eq!(chosen("C:\\a\0b.txt\0Işık.txt"), [PathBuf::from("C:\\a\\b.txt"), PathBuf::from("C:\\a\\Işık.txt")]);
        assert_eq!(chosen("D:\\\0b\0c"), [PathBuf::from("D:\\b"), PathBuf::from("D:\\c")]);
        assert!(chosen("").is_empty());
    }

    /// The window itself is nothing for a test.
    #[test]
    fn windows_offers_several_files_or_folders_or_one_folder() {
        // SAFETY: what this thread begins it also ends.
        unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) };
        for wish in [Wish::Files, Wish::Folders, Wish::Folder] {
            let dialog = dialog("Send folders to Işık", wish).unwrap();
            // SAFETY: it only answers with a number.
            let options = unsafe { dialog.GetOptions() }.unwrap();
            assert!(options.contains(FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR));
            assert_eq!(options.contains(FOS_ALLOWMULTISELECT), wish != Wish::Folder);
            assert_eq!(options.contains(FOS_PICKFOLDERS), wish != Wish::Files);
            assert!(chosen(&dialog).is_err(), "nobody has chosen anything");
        }
        // SAFETY: see above.
        unsafe { CoUninitialize() };
    }

    #[test]
    fn files_are_sent_and_the_person_hears_about_the_rest() {
        let folder = std::env::temp_dir().join(format!("nodedesk-choose-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("a.txt"), "a").unwrap();
        let (files, result) = choose(&[folder.join("a.txt"), folder.clone()]);
        assert_eq!((files.len(), files[0].name.as_str(), files[0].size), (1, "a.txt", 1));
        assert_eq!(result, Err(FOLDERS.into()));
        assert_eq!(choose(&[folder.join("b.txt")]).1, Err("b.txt is not there any more.".into()));
        let many = vec![folder.join("a.txt"); MAX_FILES + 1];
        let (files, result) = choose(&many);
        assert_eq!((files.len(), result), (MAX_FILES, Err(MANY.into())));
        assert_eq!(choose(&many[1..]).1, Ok(()));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_picture_never_takes_the_place_of_another_and_is_a_picture() {
        let folder = std::env::temp_dir().join(format!("nodedesk-picture-{}", std::process::id()));
        let picture = [PNG, b"rest"].concat();
        assert_eq!(keep(&folder, "Işık 2026-12-29 03.10.00.png", &picture).unwrap(), "Işık 2026-12-29 03.10.00.png");
        assert_eq!(keep(&folder, "Işık 2026-12-29 03.10.00.png", &picture).unwrap(), "Işık 2026-12-29 03.10.00 (2).png");
        assert_eq!(std::fs::read(folder.join("Işık 2026-12-29 03.10.00 (2).png")).unwrap(), picture);
        // The name of a PC may be anything.
        assert_eq!(keep(&folder, "..\\a: b?.png", &picture).unwrap(), "a_ b_.png");
        assert!(keep(&folder, "a.exe", b"MZ").is_err());
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 3, "nothing is left of what did not work");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn only_a_real_folder_is_opened() {
        let folder = std::env::temp_dir().join(format!("nodedesk-open-{}", std::process::id()));
        assert_eq!(as_folder(&folder), None);
        std::fs::create_dir_all(&folder).unwrap();
        assert_eq!(as_folder(&folder), Some(format!("{}\\", folder.display())));
        std::fs::write(folder.join("a.exe"), "").unwrap();
        assert_eq!(as_folder(&folder.join("a.exe")), None);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_sentences_are_those_of_the_contract() {
        let contract = include_str!("../../../../docs/one-app.md");
        let line = |names: &[&str]| {
            let names: Vec<_> = names.iter().map(|name| name.to_string()).collect();
            let (title, text) = arrival(&names, "{device}", "Downloads");
            format!("{title}. {text}")
        };
        assert!(contract.contains(&line(&["{name}"])));
        assert!(contract.contains(&line(&["a", "b"]).replace('2', "{count}")));
        assert!(contract.contains(FOLDERS) && contract.contains(MANY) && contract.contains(&closed("Downloads")));
        assert_eq!(MANY, format!("Only the first {MAX_FILES} files."));
    }
}
