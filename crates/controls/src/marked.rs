//! What somebody has marked in the window of the Explorer that is in front, or on the desktop. Only looks, and never
//! opens or changes anything.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::time::Duration;
use windows::core::{w, Interface, Result, BOOL};
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IDispatch, IServiceProvider, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
    COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{
    IFolderView, IShellBrowser, IShellItemArray, IShellWindows, SID_STopLevelBrowser, ShellWindows, SIGDN_FILESYSPATH, SVGIO_SELECTION, SWC_DESKTOP,
    SWFO_NEEDDISPATCH,
};
use windows::Win32::UI::WindowsAndMessaging::{EnumChildWindows, FindWindowExW, GetAncestor, GetClassNameW, GetForegroundWindow, GA_ROOT};

/// The Explorer answers at once, unless it hangs.
const PATIENCE: Duration = Duration::from_secs(5);
/// The desktop itself. After a change of the background the second one can lie in front.
const DESKTOP: [&str; 2] = ["Progman", "WorkerW"];

/// The files and folders, in the order of the window. Empty if nothing is marked, or if another program is in front.
/// Things that are no files, such as those in the recycle bin, are left out. Can take a moment.
pub fn marked() -> Vec<PathBuf> {
    // SAFETY: only asks for a number.
    in_window(unsafe { GetForegroundWindow() })
}

fn in_window(front: HWND) -> Vec<PathBuf> {
    let (say, hear) = channel();
    let front = front.0 as isize;
    let look = move || {
        // SAFETY: what was begun on this thread ends on it, after everything that needs it.
        let found = unsafe {
            let begun = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok();
            let found = find(HWND(front as *mut _));
            if begun {
                CoUninitialize();
            }
            found
        };
        say.send(found.unwrap_or_default()).ok();
    };
    // A thread of its own, so that nobody waits longer when the Explorer hangs.
    if std::thread::Builder::new().name("marked".into()).spawn(look).is_err() {
        return vec![];
    }
    hear.recv_timeout(PATIENCE).unwrap_or_default()
}

/// # Safety
/// COM is there on this thread.
unsafe fn find(front: HWND) -> Result<Vec<PathBuf>> {
    let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
    if DESKTOP.contains(&class(front).as_str()) {
        let mut window = 0;
        let nothing = VARIANT::default();
        return chosen(&browser(&windows.FindWindowSW(&nothing, &nothing, SWC_DESKTOP, &mut window, SWFO_NEEDDISPATCH)?)?);
    }
    // Since Windows 11 one window can have several tabs, and the one that is seen is the first of them.
    let tab = FindWindowExW(Some(front), None, w!("ShellTabWindowClass"), None).ok();
    for n in 0..windows.Count()? {
        // One that is being closed.
        let Ok(browser) = windows.Item(&VARIANT::from(n)).and_then(|one| browser(&one)) else { continue };
        let Ok(window) = browser.GetWindow() else { continue };
        if tab.map_or_else(|| GetAncestor(window, GA_ROOT) == front, |tab| tab == window || is_in(tab, window)) {
            return chosen(&browser);
        }
    }
    Ok(vec![])
}

unsafe fn browser(window: &IDispatch) -> Result<IShellBrowser> {
    window.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)
}

unsafe fn chosen(browser: &IShellBrowser) -> Result<Vec<PathBuf>> {
    let view: IFolderView = browser.QueryActiveShellView()?.cast()?;
    // Windows says that there are none by a failure.
    let Ok(items) = view.Items::<IShellItemArray>(SVGIO_SELECTION) else { return Ok(vec![]) };
    let mut paths = vec![];
    for n in 0..items.GetCount()? {
        let Ok(name) = items.GetItemAt(n).and_then(|item| item.GetDisplayName(SIGDN_FILESYSPATH)) else { continue };
        paths.push(PathBuf::from(OsString::from_wide(name.as_wide())));
        CoTaskMemFree(Some(name.0.cast()));
    }
    Ok(paths)
}

/// Whether `window` lies somewhere in `outer`.
unsafe fn is_in(outer: HWND, window: HWND) -> bool {
    unsafe extern "system" fn same(one: HWND, wanted: LPARAM) -> BOOL {
        let wanted = &mut *(wanted.0 as *mut (HWND, bool));
        wanted.1 |= one == wanted.0;
        BOOL::from(!wanted.1)
    }
    let mut wanted = (window, false);
    _ = EnumChildWindows(Some(outer), Some(same), LPARAM(&raw mut wanted as isize));
    wanted.1
}

unsafe fn class(window: HWND) -> String {
    let mut name = [0u16; 64];
    let long = GetClassNameW(window, &mut name);
    String::from_utf16_lossy(&name[..usize::try_from(long).unwrap_or(0)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::time::Instant;
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_CLOSE};

    #[test]
    fn another_window_has_nothing_marked() {
        assert_eq!(in_window(HWND::default()), Vec::<PathBuf>::new());
    }

    /// Opens a window of the Explorer for a moment, so somebody has to want it.
    #[test]
    #[ignore = "opens a window on the desktop"]
    fn a_file_that_is_marked_is_found() {
        let name = format!("nodedesk-marked-{}", std::process::id());
        let folder = std::env::temp_dir().join(&name);
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("Größe 1.txt");
        std::fs::write(&file, "1").unwrap();
        // The Explorer has rules of its own for quotes. It passes this on to the one that runs, and ends at once.
        std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", file.display())).status().unwrap();
        let begun = Instant::now();
        let (mut window, mut found) = (None, vec![]);
        while found.is_empty() && begun.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(200));
            // The name of the window begins with the one of the folder, and the end depends on the language.
            window = unsafe { ours(&name) };
            found = window.map(in_window).unwrap_or_default();
        }
        if let Some(window) = window {
            unsafe { PostMessageW(Some(window), WM_CLOSE, Default::default(), Default::default()) }.unwrap();
        }
        std::thread::sleep(Duration::from_secs(1));
        std::fs::remove_dir_all(&folder).ok();
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].file_name(), file.file_name());
    }

    /// Reads what is marked on the desktop of this PC, but not what it is called.
    #[test]
    #[ignore = "needs a desktop"]
    fn the_desktop_can_be_asked() {
        let found = unsafe {
            _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
            find(FindWindowW(w!("Progman"), None).unwrap())
        };
        assert!(found.is_ok(), "{:?}", found.err());
    }

    unsafe fn ours(name: &str) -> Option<HWND> {
        use windows::Win32::UI::WindowsAndMessaging::GetWindowTextW;
        let mut last = FindWindowW(w!("CabinetWClass"), None).ok()?;
        loop {
            let mut text = [0u16; 256];
            let long = GetWindowTextW(last, &mut text) as usize;
            if String::from_utf16_lossy(&text[..long]).starts_with(name) {
                return Some(last);
            }
            last = FindWindowExW(None, Some(last), w!("CabinetWClass"), None).ok()?;
        }
    }
}
