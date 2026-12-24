//! Copying and pasting between programs. Every check runs again in a process on a desktop of its own, which has
//! its own clipboard. So the clipboard of the person at this PC stays as it is.

#![cfg(windows)]

use nodedesk_controls::clipboard::{Copied, Watch};
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING, PWSTR};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const TEXT: u32 = 13;
const PATHS: u32 = 15;
const ALL: u32 = 0x000f_ffff;

fn name(object: HANDLE) -> String {
    let mut name = [0u16; 128];
    unsafe { GetUserObjectInformationW(object, UOI_NAME, Some(name.as_mut_ptr().cast()), 256, None) }.unwrap();
    String::from_utf16_lossy(&name).trim_end_matches('\0').into()
}

/// Runs this check in a process on another desktop. There, runs `check`.
fn apart(test: &str, check: impl FnOnce()) {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    unsafe {
        if name(HANDLE(GetThreadDesktop(GetCurrentThreadId()).unwrap().0)) == "NodeDeskTest" {
            return check();
        }
        let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        let usual = GetProcessWindowStation().unwrap();
        let station = CreateWindowStationW(None, 0, ALL & 0x000f_037f, None).unwrap();
        SetProcessWindowStation(station).unwrap();
        let desktop = CreateDesktopW(w!("NodeDeskTest"), None, None, DESKTOP_CONTROL_FLAGS(0), ALL & 0x000f_01ff, None);
        SetProcessWindowStation(usual).unwrap();
        let desktop = desktop.unwrap();
        let wide = |text: String| text.encode_utf16().chain([0]).collect::<Vec<_>>();
        let mut place = wide(format!("{}\\NodeDeskTest", name(HANDLE(station.0))));
        let program = std::env::current_exe().unwrap();
        let mut command = wide(format!("\"{}\" --exact {test} --nocapture", program.display()));
        let start = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            lpDesktop: PWSTR(place.as_mut_ptr()),
            ..Default::default()
        };
        let mut process = PROCESS_INFORMATION::default();
        let line = Some(PWSTR(command.as_mut_ptr()));
        CreateProcessW(None, line, None, None, true, PROCESS_CREATION_FLAGS(0), None, None, &start, &mut process)
            .unwrap();
        WaitForSingleObject(process.hProcess, 60_000);
        let mut code = 0;
        GetExitCodeProcess(process.hProcess, &mut code).unwrap();
        CloseDesktop(desktop).unwrap();
        CloseWindowStation(station).unwrap();
        assert_eq!(code, 0, "the check failed on its own desktop");
    }
}

/// Another program that copies something: names of formats with their bytes. `None` promises the bytes for later.
fn copy(formats: &[(&str, Option<Vec<u8>>)]) {
    unsafe {
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            None,
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            None,
            None,
        )
        .unwrap();
        while OpenClipboard(Some(window)).is_err() {
            std::thread::sleep(Duration::from_millis(1));
        }
        EmptyClipboard().unwrap();
        for (name, bytes) in formats {
            let format = match *name {
                "" => TEXT,
                "files" => PATHS,
                name => RegisterClipboardFormatW(&HSTRING::from(name)),
            };
            let block = bytes.as_ref().map(|bytes| {
                let block = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).unwrap();
                GlobalLock(block).cast::<u8>().copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
                GlobalUnlock(block).ok();
                HANDLE(block.0)
            });
            SetClipboardData(format, block).ok();
        }
        CloseClipboard().unwrap();
        if formats.iter().all(|(_, bytes)| bytes.is_some()) {
            DestroyWindow(window).unwrap();
        }
    }
}

fn text(text: &str) -> Option<Vec<u8>> {
    Some(text.encode_utf16().chain([0]).flat_map(u16::to_ne_bytes).collect())
}

fn paste() -> Option<String> {
    unsafe {
        while OpenClipboard(None).is_err() {
            std::thread::sleep(Duration::from_millis(1));
        }
        let block = GetClipboardData(TEXT).ok().map(|block| windows::Win32::Foundation::HGLOBAL(block.0));
        let text = block.map(|block| windows::core::PCWSTR(GlobalLock(block).cast()).to_string().unwrap());
        CloseClipboard().unwrap();
        text
    }
}

/// Puts text there. On a busy PC it may arrive after `set` stopped waiting for it.
fn put(watch: &mut Watch, text: &str, arrives: &str) {
    let begun = Instant::now();
    let result = watch.set(text);
    println!("set returned {result:?} after {:?}", begun.elapsed());
    while paste().as_deref() != Some(arrives) {
        assert!(begun.elapsed() < Duration::from_secs(5), "the text did not arrive");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// What the Explorer writes when somebody copies files.
fn files(paths: &[&str]) -> Option<Vec<u8>> {
    let mut bytes = [20u32, 0, 0, 0, 1].map(u32::to_ne_bytes).concat();
    for path in paths {
        bytes.extend(text(path).unwrap());
    }
    bytes.extend([0, 0]);
    Some(bytes)
}

/// The text that the watch reports within this time.
fn news(watch: &mut Watch, within: u64) -> Option<String> {
    let begun = Instant::now();
    loop {
        let left = Duration::from_millis(within).checked_sub(begun.elapsed())?;
        if let Copied::Text(text) = change(watch, left.as_millis() as u64)? {
            return Some(text);
        }
    }
}

/// The first thing that the watch reports within this time.
fn change(watch: &mut Watch, within: u64) -> Option<Copied> {
    let begun = Instant::now();
    while begun.elapsed() < Duration::from_millis(within) {
        let asked = Instant::now();
        let copied = watch.changed();
        assert!(asked.elapsed() < Duration::from_millis(500), "took {:?}", asked.elapsed());
        if copied.is_some() {
            println!("noticed after {:?}", begun.elapsed());
            return copied;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    None
}

#[test]
fn copied_text_is_noticed_once() {
    apart("copied_text_is_noticed_once", || {
        copy(&[("", text("there before"))]);
        let mut watch = Watch::new();
        assert_eq!(news(&mut watch, 200), None);
        copy(&[("", text("Işık\r\nağaç 漢字 👋"))]);
        assert_eq!(news(&mut watch, 5000).as_deref(), Some("Işık\nağaç 漢字 👋"));
        assert_eq!(news(&mut watch, 200), None);
        // A picture is not text, and nothing is not text either.
        copy(&[("A picture", Some(vec![1, 2, 3]))]);
        copy(&[("", text(""))]);
        assert_eq!(news(&mut watch, 200), None);
        copy(&[("", text("again"))]);
        assert_eq!(news(&mut watch, 5000).as_deref(), Some("again"));
    });
}

#[test]
fn copied_files_are_noticed_unless_they_are_private() {
    apart("copied_files_are_noticed_unless_they_are_private", || {
        let mut watch = Watch::new();
        let paths = ["C:\\a b.txt", "C:\\Işık"];
        // Some programs add the names as text.
        copy(&[("files", files(&paths)), ("", text("a b.txt"))]);
        assert_eq!(change(&mut watch, 5000), Some(Copied::Files(paths.map(PathBuf::from).into())));
        copy(&[("Clipboard Viewer Ignore", Some(vec![1])), ("files", files(&paths))]);
        assert_eq!(change(&mut watch, 5000), Some(Copied::Other));
        copy(&[("files", files(&[]))]);
        assert_eq!(change(&mut watch, 5000), Some(Copied::Other));
        copy(&[("", text("text"))]);
        assert_eq!(change(&mut watch, 5000), Some(Copied::Text("text".into())));
    });
}

#[test]
fn private_text_is_never_read() {
    apart("private_text_is_never_read", || {
        let mut watch = Watch::new();
        let (no, yes) = (Some(vec![0, 0, 0, 0]), Some(vec![1, 0, 0, 0]));
        for (mark, value) in [
            ("ExcludeClipboardContentFromMonitorProcessing", yes.clone()),
            ("Clipboard Viewer Ignore", yes.clone()),
            ("CanIncludeInClipboardHistory", no.clone()),
            ("CanUploadToCloudClipboard", no),
        ] {
            copy(&[(mark, value), ("", text("secret"))]);
            assert_eq!(news(&mut watch, 200), None, "{mark}");
        }
        copy(&[("CanIncludeInClipboardHistory", yes), ("", text("not secret"))]);
        assert_eq!(news(&mut watch, 5000).as_deref(), Some("not secret"));
    });
}

#[test]
fn text_from_the_viewer_arrives_and_does_not_come_back() {
    apart("text_from_the_viewer_arrives_and_does_not_come_back", || {
        let mut watch = Watch::default();
        put(&mut watch, "first\nsecond\r\n漢字 👋\0", "first\r\nsecond\r\n漢字 👋");
        assert_eq!(news(&mut watch, 200), None);
        copy(&[("", text("from here"))]);
        assert_eq!(news(&mut watch, 5000).as_deref(), Some("from here"));
        let long = "ğ".repeat(200_000);
        put(&mut watch, &long, &long);
        put(&mut watch, "", "");
        assert_eq!(news(&mut watch, 200), None);
    });
}

#[test]
fn a_program_that_holds_the_clipboard_does_not_stop_anything() {
    apart("a_program_that_holds_the_clipboard_does_not_stop_anything", || {
        let mut watch = Watch::new();
        copy(&[("", text("held"))]);
        let (tell, told) = channel();
        let holder = std::thread::spawn(move || unsafe {
            // Without a window Windows guards it less well.
            OpenClipboard(None).unwrap();
            tell.send(()).unwrap();
            std::thread::sleep(Duration::from_millis(1500));
            CloseClipboard().unwrap();
        });
        told.recv().unwrap();
        let begun = Instant::now();
        assert!(watch.set("no room").is_err());
        println!("gave up after {:?}", begun.elapsed());
        assert!(begun.elapsed() < Duration::from_millis(500));
        assert_eq!(news(&mut watch, 5000).as_deref(), Some("held"));
        holder.join().unwrap();
    });
}

#[test]
fn text_waits_for_a_program_that_uses_the_clipboard_for_a_moment() {
    apart("text_waits_for_a_program_that_uses_the_clipboard_for_a_moment", || {
        let (tell, told) = channel();
        let holder = std::thread::spawn(move || unsafe {
            OpenClipboard(None).unwrap();
            tell.send(()).unwrap();
            std::thread::sleep(Duration::from_millis(100));
            CloseClipboard().unwrap();
        });
        told.recv().unwrap();
        put(&mut Watch::new(), "after a moment", "after a moment");
        holder.join().unwrap();
    });
}

#[test]
fn a_program_that_hangs_does_not_stop_anything() {
    apart("a_program_that_hangs_does_not_stop_anything", || {
        let mut watch = Watch::new();
        let (tell, told) = channel();
        // It promises a text and then does not react for a while.
        std::thread::spawn(move || {
            copy(&[("", None)]);
            tell.send(()).unwrap();
            std::thread::sleep(Duration::from_secs(3));
        });
        told.recv().unwrap();
        assert_eq!(news(&mut watch, 1000), None);
        let begun = Instant::now();
        assert!(watch.set("no answer").is_err());
        println!("gave up after {:?}", begun.elapsed());
        assert!(begun.elapsed() < Duration::from_millis(500));
        std::thread::sleep(Duration::from_secs(3));
        assert_eq!(news(&mut watch, 200), None);
        put(&mut watch, "works again", "works again");
    });
}
