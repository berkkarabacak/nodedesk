//! Sending with a right-click on files and folders. See "Sending with a right-click" in docs/one-app.md.
//!
//! Windows starts NodeDesk once for each thing that is marked. Every start leaves its order in a folder and rings. The
//! NodeDesk that runs waits until no more come and sends them together.

use crate::remote::Remote;
use crate::{autostart, home, log, post};
use nodedesk_account::Device;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fs;
use std::io::{ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::ptr::null;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Manager};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject, INFINITE};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

const SEND: &str = "--send";
/// For files, folders and any mix of them.
const MENUS: &str = r"Software\Classes\AllFilesystemObjects\shell";
const ENTRY: &str = "NodeDesk";
/// Windows shows no more in such a menu.
const MOST: usize = 16;
/// So many of the devices that are connected now stand directly in the menu as well.
const DIRECT: usize = 3;
/// So long after the last start another one may belong to the same click.
const TOGETHER: Duration = Duration::from_millis(800);
/// Nobody expects an order any more that was left this long ago, for example because NodeDesk did not start.
const OLD: Duration = Duration::from_secs(600);

/// The id and the name of a device that takes files.
type Taker = (String, String);

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Order {
    /// The id of a device.
    to: String,
    paths: Vec<PathBuf>,
}

/// What this start of NodeDesk is for, if somebody clicked on the entry in that menu.
pub fn order(words: impl IntoIterator<Item = OsString>) -> Option<Order> {
    let mut words = words.into_iter().skip(1);
    if words.next()? != SEND {
        return None;
    }
    let to = words.next()?.into_string().ok()?;
    Some(Order { to, paths: words.filter_map(whole).collect() })
}

fn whole(path: OsString) -> Option<PathBuf> {
    // The end of "C:\" reads like a quotation mark that belongs to the path.
    let path = match path.to_str().and_then(|path| path.strip_suffix('"')) {
        Some(disk) => format!("{disk}\\").into(),
        None => path,
    };
    std::path::absolute(path).ok()
}

/// Where the orders lie until the NodeDesk that runs takes them.
fn place() -> Option<PathBuf> {
    let folder = home::test_folder().or_else(|| Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(crate::NAME)));
    Some(folder?.join("send"))
}

/// Leaves the order for the NodeDesk that runs. If there is none, it is this one.
pub fn leave(order: &Order) -> bool {
    let left = place().is_some_and(|place| leave_at(&place, order).is_ok());
    if !left {
        log::say("Files from the menu of Windows could not be passed on");
    }
    left
}

fn leave_at(place: &Path, order: &Order) -> Result<()> {
    fs::create_dir_all(place)?;
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let half = place.join(format!("{now:020}-{}.tmp", std::process::id()));
    fs::write(&half, serde_json::to_vec(order)?)?;
    // Nobody may read half of it.
    fs::rename(&half, half.with_extension("json"))?;
    Bell::at(place).ring();
    Ok(())
}

/// Everything that lies there, for each device in one piece and in the order in which it came.
fn take(place: &Path) -> Vec<Order> {
    let mut files: Vec<_> = fs::read_dir(place).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
    files.sort();
    let mut orders: Vec<Order> = vec![];
    for file in files {
        let age = fs::metadata(&file).and_then(|about| about.modified()).ok().and_then(|then| then.elapsed().ok());
        let old = age.is_some_and(|age| age > OLD);
        let read = file.extension().is_some_and(|kind| kind == "json").then(|| fs::read(&file).ok()).flatten();
        if read.is_none() && !old {
            // It is just being written.
            continue;
        }
        // One that stayed would be sent again and again.
        if fs::remove_file(&file).is_err() || old {
            continue;
        }
        let Some(order) = read.and_then(|bytes| serde_json::from_slice::<Order>(&bytes).ok()) else { continue };
        match orders.iter_mut().find(|other| other.to == order.to) {
            Some(other) => other.paths.extend(order.paths),
            None => orders.push(order),
        }
    }
    orders
}

/// Rings in every NodeDesk of this person that uses the same folder.
struct Bell(HANDLE);

// SAFETY: Windows lets any thread use the handle of an event.
unsafe impl Send for Bell {}

impl Bell {
    fn at(place: &Path) -> Self {
        // A backslash has a meaning of its own in such a name.
        let name: Vec<u16> = place.to_string_lossy().to_lowercase().replace('\\', "/").encode_utf16().collect();
        let name: Vec<u16> = name[name.len().saturating_sub(200)..].iter().copied().chain([0]).collect();
        // SAFETY: the name ends with a zero.
        Self(unsafe { CreateEventW(null(), 0, 0, name.as_ptr()) })
    }

    fn ring(&self) {
        // SAFETY: this owns the handle.
        unsafe { SetEvent(self.0) };
    }

    /// False if nobody rang in that time, or if it does not work.
    fn wait(&self, milliseconds: u32) -> bool {
        // SAFETY: this owns the handle.
        unsafe { WaitForSingleObject(self.0, milliseconds) == WAIT_OBJECT_0 }
    }
}

impl Drop for Bell {
    fn drop(&mut self) {
        // SAFETY: this owns the handle, and nobody uses it any more.
        unsafe { CloseHandle(self.0) };
    }
}

fn answer(place: &Path, send: impl Fn(Order)) {
    // It has to be there before somebody looks: whoever comes later rings.
    let bell = Bell::at(place);
    loop {
        while bell.wait(TOGETHER.as_millis() as u32) {}
        take(place).into_iter().for_each(&send);
        if !bell.wait(INFINITE) {
            return;
        }
    }
}

/// From now on, what somebody chose in the menu of Windows is sent. Files can be sent already.
pub fn start(app: &AppHandle) {
    refresh(app);
    let (app, Some(place)) = (app.clone(), place()) else { return };
    let waiting = move || answer(&place, |Order { to, paths }| post::hand(&app, &to, paths));
    std::thread::Builder::new().name("right-click".into()).spawn(waiting).ok();
}

/// Puts the other PCs into the menu of Windows, or takes the entry away.
pub fn refresh(app: &AppHandle) {
    /// What is there. `None` before the first time, because another version may have left something.
    static THERE: Mutex<Option<[Vec<Taker>; 2]>> = Mutex::new(None);
    let remote = app.state::<Remote>();
    if !autostart::real(&remote.home) {
        return;
    }
    let pcs = if remote.home.settings().no_menu { vec![] } else { takers(remote.devices()) };
    let now = [direct(&pcs, &remote.guests()), pcs];
    let mut there = THERE.lock().unwrap_or_else(PoisonError::into_inner);
    if there.as_ref() == Some(&now) {
        return;
    }
    let user = RegKey::predef(HKEY_CURRENT_USER);
    match std::env::current_exe().and_then(|exe| write(&user, ENTRY, &exe, &now[1], &now[0])) {
        Ok(()) => *there = Some(now),
        Err(error) => log::say(&format!("The entry in the menu of files could not be written: {error}")),
    }
}

/// Each device that takes files.
fn takers(devices: Vec<Device>) -> Vec<Taker> {
    let mut pcs: Vec<_> = devices
        .into_iter()
        // The id becomes a part of a command.
        .filter(|device| matches!(device.platform.as_str(), "windows" | "android") && device.id.bytes().all(|byte| byte.is_ascii_alphanumeric()))
        .map(|device| (device.id, device.name))
        .collect();
    pcs.sort_by_key(|(id, name)| (name.to_lowercase(), id.clone()));
    pcs.truncate(MOST);
    pcs
}

/// Those that are connected to this PC. With only one device in the menu, that one stands there directly anyway.
fn direct(pcs: &[Taker], guests: &[String]) -> Vec<Taker> {
    let here = pcs.iter().filter(|(id, _)| pcs.len() > 1 && guests.contains(id));
    here.take(DIRECT).cloned().collect()
}

/// How a name looks the same in a menu. Windows would underline the letter after a single `&`.
fn plain(name: &str) -> String {
    name.replace('&', "&&").chars().filter(|sign| !sign.is_control()).collect()
}

/// `direct`: these also get a line of their own. The installer knows the names of all these entries, to remove them.
fn write(user: &RegKey, entry: &str, exe: &Path, pcs: &[Taker], direct: &[Taker]) -> Result<()> {
    let path = format!(r"{MENUS}\{entry}");
    for path in (1..=DIRECT).map(|nth| format!("{path} {nth}")).chain([path.clone()]) {
        match user.delete_subkey_all(path) {
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    let exe = exe.display();
    let command = |key: &RegKey, id: &str| -> Result<()> {
        // For up to 100 things at a time. Otherwise the entry is gone with more than 15.
        key.set_value("MultiSelectModel", &"Player")?;
        key.create_subkey("command")?.0.set_value("", &format!("\"{exe}\" {SEND} {id} \"%1\""))
    };
    let line = |path: &str| -> Result<RegKey> {
        let (key, _) = user.create_subkey(path)?;
        key.set_value("Icon", &format!("\"{exe}\",0"))?;
        // A double click on a file that no program knows would do what stands here.
        key.set_value("NeverDefault", &"")?;
        Ok(key)
    };
    let only = |path: &str, (id, name): &Taker| -> Result<()> {
        let key = line(path)?;
        key.set_value("MUIVerb", &format!("Send to {} with NodeDesk", plain(name)))?;
        command(&key, id)
    };
    match pcs {
        [] => return Ok(()),
        [one] => return only(&path, one),
        _ => {}
    }
    for (nth, one) in direct.iter().take(DIRECT).enumerate() {
        only(&format!("{path} {}", nth + 1), one)?;
    }
    let key = line(&path)?;
    key.set_value("MUIVerb", &"Send with NodeDesk")?;
    key.set_value("MultiSelectModel", &"Player")?;
    key.set_value("SubCommands", &"")?;
    for (nth, (id, name)) in pcs.iter().enumerate() {
        let (line, _) = key.create_subkey(format!(r"shell\{nth:02}"))?;
        // A name that begins with @ would mean something else to Windows.
        line.set_value("MUIVerb", &format!("To {}", plain(name)))?;
        command(&line, id)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use windows::core::{Interface, HSTRING};
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{
        BHID_SFUIObject, IContextMenu, IContextMenu2, IShellItem, SHCreateItemFromParsingName, CMF_NORMAL,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreatePopupMenu, DestroyMenu, GetMenuItemCount, GetMenuStringW, GetSubMenu, HMENU, MF_BYPOSITION, WM_INITMENUPOPUP,
    };

    const CONTRACT: &str = include_str!("../../../../docs/one-app.md");

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("nodedesk-click-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn words(words: &[&str]) -> Option<Order> {
        order(words.iter().map(OsString::from))
    }

    #[test]
    fn a_start_for_sending_is_known_by_its_words() {
        assert_eq!(words(&["nodedesk.exe"]), None);
        assert_eq!(words(&["nodedesk.exe", "--background"]), None);
        assert_eq!(words(&["nodedesk.exe", "--send"]), None);
        let paths = vec![PathBuf::from(r"C:\a b\Ünal.txt"), PathBuf::from("D:\\")];
        assert_eq!(words(&["x", "--send", "ab1", r"C:\a b\Ünal.txt", "D:\""]), Some(Order { to: "ab1".into(), paths }));
    }

    #[test]
    fn everything_from_one_click_is_sent_together() {
        let place = folder("together").join("send");
        let (tell, told) = channel();
        let leave = |to: &str, path: &str| leave_at(&place, &Order { to: to.into(), paths: vec![path.into()] }).unwrap();
        // This one was left before NodeDesk ran.
        leave("a", r"C:\0");
        let here = place.clone();
        std::thread::spawn(move || answer(&here, |order| tell.send((order.to, order.paths.len())).unwrap()));
        assert_eq!(told.recv_timeout(Duration::from_secs(10)).unwrap(), ("a".into(), 1));
        for nth in 1..=5 {
            leave("a", &format!(r"C:\{nth}"));
            std::thread::sleep(Duration::from_millis(100));
        }
        leave("b", r"C:\6");
        assert_eq!(told.recv_timeout(Duration::from_secs(10)).unwrap(), ("a".into(), 5));
        assert_eq!(told.recv_timeout(Duration::from_secs(10)).unwrap(), ("b".into(), 1));
        assert_eq!(fs::read_dir(&place).unwrap().count(), 0, "nothing is sent twice");
    }

    #[test]
    fn what_nobody_can_read_or_wants_any_more_is_thrown_away() {
        let place = folder("old");
        let order = |to: &str| serde_json::to_vec(&Order { to: to.into(), paths: vec![r"C:\a".into()] }).unwrap();
        for (name, bytes) in [("1.json", order("a")), ("2.json", b"{".to_vec()), ("3.json", order("b")), ("4.tmp", vec![])] {
            fs::write(place.join(name), bytes).unwrap();
        }
        let long_ago = SystemTime::now() - OLD - Duration::from_secs(1);
        fs::File::options().write(true).open(place.join("3.json")).unwrap().set_modified(long_ago).unwrap();
        assert_eq!(take(&place), [Order { to: "a".into(), paths: vec![r"C:\a".into()] }]);
        let left: Vec<_> = fs::read_dir(&place).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(left, ["4.tmp"], "somebody is still writing it");
        fs::remove_dir_all(&place).unwrap();
    }

    fn lines(menu: HMENU) -> Vec<String> {
        // SAFETY: the menu is there, and the text fits.
        unsafe {
            (0..GetMenuItemCount(Some(menu)))
                .map(|nth| {
                    let mut text = [0; 200];
                    let length = GetMenuStringW(menu, nth as u32, Some(&mut text), MF_BYPOSITION);
                    String::from_utf16_lossy(&text[..length as usize])
                })
                .collect()
        }
    }

    /// The menu that Windows shows for it, and the menu behind the line with this text.
    fn menu_of(path: &Path, line: &str) -> (Vec<String>, Vec<Vec<String>>) {
        // SAFETY: everything is used on this thread only.
        unsafe {
            _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None).unwrap();
            let shell: IContextMenu = item.BindToHandler(None, &BHID_SFUIObject).unwrap();
            let menu = CreatePopupMenu().unwrap();
            shell.QueryContextMenu(menu, 0, 1, 0x7fff, CMF_NORMAL).unwrap();
            let all = lines(menu);
            // The NodeDesk that is installed here may have one with the same words.
            let same = all.iter().enumerate().filter(|(_, text)| *text == line).map(|(nth, _)| nth as i32);
            let below = same.map(|nth| (nth, GetSubMenu(menu, nth))).filter(|(_, below)| !below.is_invalid()).map(|(nth, below)| {
                let (which, nth) = (WPARAM(below.0 as usize), LPARAM(nth as isize));
                shell.cast::<IContextMenu2>().unwrap().HandleMenuMsg(WM_INITMENUPOPUP, which, nth).ok();
                lines(below)
            });
            let below = below.collect();
            DestroyMenu(menu).unwrap();
            (all, below)
        }
    }

    #[test]
    fn windows_shows_the_other_pcs_for_files_and_folders() {
        let place = folder("menu");
        let file = place.join("a file that no program knows.nodedesk-test");
        fs::write(&file, "a").unwrap();
        let user = RegKey::predef(HKEY_CURRENT_USER);
        let entry = format!("nodedesk-test-{}", std::process::id());
        // Also when something here fails, or it would stay in the menu of whoever works on NodeDesk.
        struct Gone(String);
        impl Drop for Gone {
            fn drop(&mut self) {
                RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(&self.0).ok();
            }
        }
        let _gone = [String::new(), " 1".into(), " 2".into(), " 3".into()].map(|nth: String| Gone(format!(r"{MENUS}\{entry}{nth}")));
        let exe = Path::new(r"C:\Program Files\NodeDesk\nodedesk.exe");
        let pc = |id: &str, name: &str| (id.to_string(), name.to_string());

        write(&user, &entry, exe, &[pc("a1", "{pc}")], &[]).unwrap();
        let line = "Send to {pc} with NodeDesk";
        assert!(CONTRACT.contains(line));
        for path in [&file, &place] {
            assert!(menu_of(path, line).0.contains(&line.into()), "{path:?}");
        }
        let command = format!(r"{MENUS}\{entry}\command");
        let command: String = user.open_subkey(command).unwrap().get_value("").unwrap();
        assert_eq!(command, r#""C:\Program Files\NodeDesk\nodedesk.exe" --send a1 "%1""#);

        write(&user, &entry, exe, &[pc("a1", "Tom & Ann"), pc("b2", "@home")], &[]).unwrap();
        let (all, below) = menu_of(&file, "Send with NodeDesk");
        assert!(!all.contains(&line.into()), "the old line is gone");
        let ours = ["To Tom && Ann", "To @home"];
        assert!(below.iter().any(|one| *one == ours), "{below:?}");
        assert!(CONTRACT.contains("Send with NodeDesk") && CONTRACT.contains("To {pc}"));

        write(&user, &entry, exe, &[pc("a1", "Tom & Ann"), pc("b2", "@home")], &[pc("b2", "@home")]).unwrap();
        let (all, below) = menu_of(&file, "Send with NodeDesk");
        assert!(all.contains(&"Send to @home with NodeDesk".into()), "whoever is connected needs no second menu: {all:?}");
        assert!(below.iter().any(|one| *one == ours), "and stays in it: {below:?}");
        let command: String = user.open_subkey(format!(r"{MENUS}\{entry} 1\command")).unwrap().get_value("").unwrap();
        assert!(command.contains(" --send b2 "), "{command}");

        write(&user, &entry, exe, &[], &[]).unwrap();
        assert!(!menu_of(&file, "Send with NodeDesk").1.iter().any(|one| *one == ours));
        for nth in ["", " 1"] {
            assert!(user.open_subkey(format!(r"{MENUS}\{entry}{nth}")).is_err(), "nothing stays");
        }
        let hooks = include_str!("../../../../installer/windows/hooks.nsh");
        for nth in (1..=DIRECT).map(|nth| format!(" {nth}")).chain([String::new()]) {
            assert!(hooks.contains(&format!("DeleteRegKey HKCU \"{MENUS}\\{ENTRY}{nth}\"")), "the installer leaves{nth}");
        }
        fs::remove_dir_all(&place).unwrap();
    }

    #[test]
    fn only_those_that_are_connected_stand_there_directly() {
        let pc = |id: &str| (id.to_string(), format!("PC {id}"));
        let guests = |all: &str| all.chars().map(String::from).collect::<Vec<_>>();
        let all: Vec<_> = ["a", "b", "c", "d", "e"].map(pc).into();
        assert_eq!(direct(&all, &[]), []);
        assert_eq!(direct(&all, &guests("xb")), [pc("b")], "one that takes no files is not there");
        assert_eq!(direct(&all, &guests("edba")), [pc("a"), pc("b"), pc("d")]);
        assert_eq!(direct(&all[..1], &guests("a")), [], "it is the only one");
    }

    #[test]
    fn pcs_and_phones_are_in_the_menu() {
        let device = |id: &str, name: &str, platform: &str| Device {
            id: id.into(), name: name.into(), platform: platform.into(), used: None,
        };
        let all = vec![device("3", "work", "windows"), device("1", "Phone", "android"), device("2", "Home", "windows"), device("4 & 5", "x", "windows"), device("6", "Glasses", "moon")];
        assert_eq!(takers(all), [("2".into(), "Home".into()), ("1".into(), "Phone".into()), ("3".into(), "work".into())]);
    }
}
