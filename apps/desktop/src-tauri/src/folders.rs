//! The folders of this PC and of another one beside each other. See "Both sides in one window" in docs/one-app.md.

use crate::post::{begin, refusal, target, MANY};
use crate::remote::{Answer, Remote};
use nodedesk_files::{Blind, Folder, Refused, Root};
use nodedesk_wire::look::No;
use std::path::PathBuf;
use std::ptr::null_mut;
use tauri::async_runtime::spawn_blocking;
use tauri::{AppHandle, Manager, State};
use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives};

/// What `GetDriveTypeW` says about disks that somebody can take out, those inside, and those in the network.
const DISKS: [u32; 3] = [2, 3, 4];
const REMOVABLE: u32 = 2;

/// Where somebody can begin to look on this PC. May wait for the disk.
pub fn roots(app: &AppHandle) -> Vec<Root> {
    let paths = app.path();
    let known = [
        ("desktop", paths.desktop_dir()), ("documents", paths.document_dir()), ("downloads", paths.download_dir()),
        ("pictures", paths.picture_dir()), ("music", paths.audio_dir()), ("videos", paths.video_dir()),
    ];
    let known = known.into_iter().filter_map(|(name, path)| Some(Root { name: name.into(), path: path.ok()? }));
    known.filter(|root| root.path.is_dir()).chain(disks()).collect()
}

fn disks() -> Vec<Root> {
    // SAFETY: it needs nothing.
    let there = unsafe { GetLogicalDrives() };
    let letters = ('A'..='Z').enumerate().filter(|(n, _)| there & (1 << n) != 0);
    let disks = letters.map(|(_, letter)| Root { name: format!("{letter}:"), path: PathBuf::from(format!("{letter}:\\")) });
    disks.filter(is_disk).collect()
}

/// There can be a letter without a disk, such as for a card reader. Those in the network are not asked, because that can
/// take very long.
fn is_disk(disk: &Root) -> bool {
    let name = crate::files::wide(&disk.path);
    // SAFETY: the name ends with a zero, and nobody wants the numbers.
    unsafe {
        let kind = GetDriveTypeW(name.as_ptr());
        DISKS.contains(&kind) && (kind != REMOVABLE || GetDiskFreeSpaceExW(name.as_ptr(), null_mut(), null_mut(), null_mut()) != 0)
    }
}

/// Why this folder of this PC cannot be seen.
fn unread(why: No) -> String {
    match why {
        No::Gone => "This folder is not there any more.",
        No::Denied => "NodeDesk has no access to this folder.",
        No::Many => MANY,
        No::Locked | No::Busy | No::Failed => "The folder could not be read. Try it again.",
    }
    .into()
}

/// The same for another PC.
fn blind(why: Blind, pc: &str) -> String {
    match why {
        Blind::Away => format!("{pc} does not answer. Check that it is on and has internet."),
        Blind::NoInternet => "This PC has no internet connection.".into(),
        Blind::Off => format!("Connections are turned off on {pc}. Turn them on in NodeDesk there."),
        Blind::Older => format!("NodeDesk on {pc} is older. It updates itself, and then you see its folders here."),
        Blind::Removed => format!("{pc} does not know this PC. Check that both are signed in with the same Google account."),
        Blind::No(No::Locked) => format!("{pc} is locked. Unlock it there to see its folders."),
        Blind::No(No::Busy) => refusal(Refused::Busy, "this PC"),
        Blind::No(why) => unread(why),
    }
}

/// What is in a folder of this PC, or of the device with this id. Without a path: where one can begin.
#[tauri::command]
pub async fn folders_list(remote: State<'_, Remote>, device: Option<String>, path: Vec<String>) -> Answer<Folder> {
    let files = remote.files()?.clone();
    let Some(device) = device else {
        let read = spawn_blocking(move || files.own_folder(&path)).await.map_err(|error| error.to_string())?;
        return read.map_err(unread);
    };
    let device = target(remote.devices(), &device)?;
    files.folder_of(&device.id, path).await.map_err(|why| blind(why, &device.name))
}

/// The other PC sends these things out of its folder to this one.
#[tauri::command]
pub async fn folders_get(remote: State<'_, Remote>, device: String, path: Vec<String>, names: Vec<String>) -> Answer {
    let files = remote.files()?.clone();
    let device = target(remote.devices(), &device)?;
    files.fetch(&device.id, path, names).await.map_err(|why| blind(why, &device.name))
}

/// This PC sends these things out of its folder to another one.
#[tauri::command]
pub async fn folders_send(remote: State<'_, Remote>, to: String, path: Vec<String>, names: Vec<String>) -> Answer {
    let files = remote.files()?.clone();
    let to = target(remote.devices(), &to)?;
    let things = spawn_blocking(move || files.own_things(&path, &names)).await.map_err(|error| error.to_string())?;
    begin(&remote, &to, things.map_err(unread)?).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reason_has_the_sentence_of_the_contract() {
        const CONTRACT: &str = include_str!("../../../../docs/one-app.md");
        for why in [No::Locked, No::Gone, No::Denied, No::Many, No::Busy, No::Failed] {
            let text = blind(Blind::No(why), "{pc}");
            assert!(CONTRACT.contains(&text.replace("waiting for this PC", "waiting for {pc}")), "{text}");
            assert!(CONTRACT.contains(&unread(why)), "{why:?}");
        }
        for why in [Blind::Away, Blind::NoInternet, Blind::Off, Blind::Older, Blind::Removed] {
            assert!(CONTRACT.contains(&blind(why, "{pc}")), "{why:?}");
        }
    }

    #[test]
    fn the_disk_with_windows_is_there() {
        let disks = disks();
        let system = std::env::var("SystemDrive").unwrap();
        assert!(disks.iter().any(|disk| disk.name == system && disk.path.join("Windows").is_dir()), "{disks:?}");
    }
}
