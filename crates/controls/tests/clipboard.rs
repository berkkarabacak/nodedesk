//! Copying and pasting between programs. Every check runs again in a process on a desktop of its own, which has
//! its own clipboard. So the clipboard of the person at this PC stays as it is.

#![cfg(windows)]

use nodedesk_controls::clipboard::{Copied, Watch};
use nodedesk_controls::pasted::{Fetch, Promise};
use nodedesk_wire::files::Target;
use nodedesk_wire::Entry;
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING, PWSTR};
use windows::Win32::Foundation::{HANDLE, HWND, POINTL};
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, TYMED_ISTREAM};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::{IDropTarget, OleGetClipboard, OleInitialize, ReleaseStgMedium, DROPEFFECT_COPY};
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::{BHID_SFUIObject, IShellItem, SHCreateItemFromParsingName, CFSTR_FILECONTENTS};
use windows::Win32::UI::WindowsAndMessaging::*;

const TEXT: u32 = 13;
const PATHS: u32 = 15;
const BITMAP: u32 = 8;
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

/// Another program may be using it for a moment. While Windows is locked, nobody can open it at all.
unsafe fn open(window: Option<HWND>) {
    let begun = Instant::now();
    while OpenClipboard(window).is_err() {
        assert!(begun.elapsed() < Duration::from_secs(20), "the clipboard stays closed. Is this PC locked?");
        std::thread::sleep(Duration::from_millis(1));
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
        open(Some(window));
        EmptyClipboard().unwrap();
        for (name, bytes) in formats {
            let format = match *name {
                "" => TEXT,
                "files" => PATHS,
                "bitmap" => BITMAP,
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
        open(None);
        let block = GetClipboardData(TEXT).ok().map(|block| windows::Win32::Foundation::HGLOBAL(block.0));
        let text = block.map(|block| windows::core::PCWSTR(GlobalLock(block).cast()).to_string().unwrap());
        CloseClipboard().unwrap();
        text
    }
}

/// The bytes that another program gets.
fn paste_as(name: &str) -> Option<Vec<u8>> {
    unsafe {
        let format = if name == "bitmap" { BITMAP } else { RegisterClipboardFormatW(&HSTRING::from(name)) };
        open(None);
        let block = GetClipboardData(format).ok().map(|block| windows::Win32::Foundation::HGLOBAL(block.0));
        let bytes = block.map(|block| std::slice::from_raw_parts(GlobalLock(block).cast::<u8>(), GlobalSize(block)).to_vec());
        CloseClipboard().unwrap();
        bytes
    }
}

/// Two pixels as Windows keeps them, red and blue.
fn red_blue() -> Vec<u8> {
    let head = [40u32, 2, 1, 24 << 16 | 1, 0, 8, 0, 0, 0, 0].iter().flat_map(|number| number.to_le_bytes());
    head.chain([0, 0, 255, 255, 0, 0, 0, 0]).collect()
}

/// The picture that the watch reports next.
fn picture(watch: &mut Watch) -> Vec<u8> {
    match change(watch, 5000) {
        Some(Copied::Picture(png)) => png,
        other => panic!("{other:?}"),
    }
}

/// Puts a picture there and waits for the answer.
fn show(watch: &mut Watch, png: &[u8]) -> bool {
    let (tell, told) = channel();
    let begun = Instant::now();
    watch.set_picture(png.into(), move |there| tell.send(there).unwrap());
    assert!(begun.elapsed() < Duration::from_millis(100), "it did not return at once");
    told.recv_timeout(Duration::from_secs(10)).unwrap()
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
        copy(&[("", text("while it is turned off"))]);
        watch.skip();
        assert_eq!(news(&mut watch, 200), None);
    });
}

#[test]
fn what_was_there_before_counts_for_a_fresh_one() {
    apart("what_was_there_before_counts_for_a_fresh_one", || {
        // Windows gives each test the same place while another program still holds it, with what was copied before.
        copy(&[]);
        let mut watch = Watch::fresh();
        assert_eq!(news(&mut watch, 200), None, "nothing was copied yet");
        copy(&[("", text("there before"))]);
        let mut watch = Watch::fresh();
        assert_eq!(news(&mut watch, 5000).as_deref(), Some("there before"));
        assert_eq!(news(&mut watch, 200), None, "only once");
        copy(&[("CanIncludeInClipboardHistory", Some(vec![0, 0, 0, 0])), ("", text("secret"))]);
        assert_eq!(news(&mut Watch::fresh(), 200), None, "private stays private");
        // While sharing is turned off.
        copy(&[("", text("before it was turned on"))]);
        let mut watch = Watch::fresh();
        watch.skip();
        assert_eq!(news(&mut watch, 200), None);
    });
}

#[test]
fn what_may_not_have_arrived_counts_once_more() {
    apart("what_may_not_have_arrived_counts_once_more", || {
        let mut watch = Watch::new();
        watch.lost(Duration::from_secs(60));
        assert_eq!(news(&mut watch, 200), None, "nothing was found, so nothing is lost");
        copy(&[("", text("into a dead line"))]);
        assert_eq!(news(&mut watch, 5000).as_deref(), Some("into a dead line"));
        watch.lost(Duration::ZERO);
        assert_eq!(news(&mut watch, 200), None, "that was long ago");
        watch.lost(Duration::from_secs(60));
        assert_eq!(news(&mut watch, 5000).as_deref(), Some("into a dead line"));
        // What came from the other side is newer, and does not go back.
        put(&mut watch, "from there", "from there");
        assert_eq!(news(&mut watch, 200), None);
        watch.lost(Duration::from_secs(60));
        assert_eq!(news(&mut watch, 200), None);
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
fn a_copied_picture_goes_out_and_comes_in() {
    apart("a_copied_picture_goes_out_and_comes_in", || {
        let mut watch = Watch::new();
        // A program that only knows the oldest way.
        copy(&[("bitmap", Some(red_blue()))]);
        let png = picture(&mut watch);
        assert!(png.starts_with(b"\x89PNG"));
        // Text counts more than a picture of it.
        copy(&[("bitmap", Some(red_blue())), ("", text("red, blue"))]);
        assert_eq!(change(&mut watch, 5000), Some(Copied::Text("red, blue".into())));
        // On the other PC.
        assert!(show(&mut watch, &png));
        assert!(paste_as("bitmap").unwrap().starts_with(&red_blue()));
        let again = paste_as("PNG").unwrap();
        assert_eq!(paste(), None, "the text from before is gone");
        assert_eq!(change(&mut watch, 5000), Some(Copied::Other), "it does not go back");
        copy(&[("PNG", Some(again)), ("bitmap", Some(vec![1, 2, 3]))]);
        assert_eq!(picture(&mut watch), png);
        for damaged in [&[][..], &png[..png.len() - 1], b"\x89PNG\r\n\x1a\n"] {
            assert!(!show(&mut watch, damaged));
        }
        assert!(paste_as("PNG").is_some(), "what was there before stays");
        copy(&[("Clipboard Viewer Ignore", Some(vec![1])), ("bitmap", Some(red_blue()))]);
        assert_eq!(change(&mut watch, 5000), Some(Copied::Other));
    });
}

#[test]
fn a_picture_does_not_take_the_place_of_newer_text() {
    apart("a_picture_does_not_take_the_place_of_newer_text", || {
        let mut watch = Watch::new();
        copy(&[("bitmap", Some(red_blue()))]);
        let png = picture(&mut watch);
        let (tell, told) = channel();
        // While somebody else uses the clipboard, both wait.
        unsafe { OpenClipboard(None) }.unwrap();
        watch.set_picture(png, move |there| tell.send(there).unwrap());
        let writer = std::thread::spawn(move || (watch.set("newer").is_ok(), watch));
        std::thread::sleep(Duration::from_millis(100));
        unsafe { CloseClipboard() }.unwrap();
        assert!(!told.recv_timeout(Duration::from_secs(5)).unwrap());
        writer.join().unwrap();
        assert_eq!(paste().as_deref(), Some("newer"));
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

/// What another device has: a folder with a file in it that takes a while, an empty one, and one that breaks off.
fn from_elsewhere() -> (Vec<Entry>, Fetch) {
    let entry = |name: &str, size, folder| Entry { name: name.into(), size, folder };
    let files = vec![entry("Trip", 0, true), entry("Trip/Ünal 1.bin", 3_000_000, false), entry("empty.txt", 0, false)];
    let fetch = |file: u32, mut place: Box<dyn Target>| {
        std::thread::spawn(move || {
            assert_eq!(file, 1, "only this one has something in it");
            for part in content().chunks(200_000) {
                std::thread::sleep(Duration::from_millis(10));
                if place.write(part).is_err() {
                    return;
                }
            }
            place.finish().unwrap();
        });
    };
    (files, Box::new(fetch))
}

fn content() -> Vec<u8> {
    (0..3_000_000u32).map(|n| (n / 7) as u8).collect()
}

/// Lets Windows talk to this thread meanwhile.
fn pump(what: &str, is: impl Fn() -> bool) {
    let begun = Instant::now();
    while !is() {
        assert!(begun.elapsed() < Duration::from_secs(30), "never: {what}");
        unsafe {
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn windows_pastes_files_that_are_on_another_device() {
    apart("windows_pastes_files_that_are_on_another_device", || unsafe {
        OleInitialize(None).unwrap();
        let mut watch = Watch::new();
        let (files, fetch) = from_elsewhere();
        let promise = Promise::make(files, fetch).unwrap();
        assert_eq!(change(&mut watch, 5000), Some(Copied::Other), "it is not offered to anybody else");
        let place = std::env::temp_dir().join(format!("nodedesk-paste-{}", std::process::id()));
        std::fs::create_dir_all(&place).unwrap();
        // The same part of Windows that the Explorer uses for Ctrl+V.
        let folder: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(place.as_path()), None).unwrap();
        let door: IDropTarget = folder.BindToHandler(None, &BHID_SFUIObject).unwrap();
        let data = OleGetClipboard().unwrap();
        let (keys, at, mut effect) = (MODIFIERKEYS_FLAGS(0), POINTL::default(), DROPEFFECT_COPY);
        door.DragEnter(&data, keys, at, &mut effect).unwrap();
        assert_eq!(effect, DROPEFFECT_COPY, "the folder takes them");
        door.Drop(&data, keys, at, &mut effect).unwrap();
        let file = place.join("Trip/Ünal 1.bin");
        pump("the file is there", || std::fs::metadata(&file).is_ok_and(|about| about.len() == 3_000_000));
        pump("the empty file is there", || place.join("empty.txt").exists());
        pump("the file can be read", || std::fs::read(&file).is_ok_and(|bytes| bytes == content()));
        drop((data, door, folder));
        drop(promise);
        pump("the clipboard is empty again", || CountClipboardFormats() == 0);
        std::fs::remove_dir_all(&place).unwrap();
    });
}

#[test]
fn a_file_that_breaks_off_is_an_error_and_what_was_copied_later_stays() {
    apart("a_file_that_breaks_off_is_an_error_and_what_was_copied_later_stays", || unsafe {
        OleInitialize(None).unwrap();
        assert!(Promise::make(vec![], Box::new(|_, _| {})).is_none());
        let file = Entry { name: "a.bin".into(), size: 1000, folder: false };
        let half = |_, mut place: Box<dyn Target>| place.write(&[7; 600]).unwrap();
        let promise = Promise::make(vec![file], Box::new(half)).unwrap();
        let data = OleGetClipboard().unwrap();
        let kind = RegisterClipboardFormatW(CFSTR_FILECONTENTS) as u16;
        let asked = FORMATETC { cfFormat: kind, dwAspect: DVASPECT_CONTENT.0, tymed: TYMED_ISTREAM.0 as u32, ..Default::default() };
        let mut found = data.GetData(&asked).unwrap();
        let stream = (*found.u.pstm).clone().unwrap();
        let (mut part, mut read) = ([0u8; 500], 0);
        stream.Read(part.as_mut_ptr().cast(), 500, Some(&mut read)).unwrap();
        assert_eq!((read, part), (500, [7; 500]));
        assert!(stream.Read(part.as_mut_ptr().cast(), 500, Some(&mut read)).is_err(), "it would look complete");
        drop(stream);
        ReleaseStgMedium(&mut found);
        drop(data);
        copy(&[("", text("newer"))]);
        drop(promise);
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(paste().as_deref(), Some("newer"));
    });
}
