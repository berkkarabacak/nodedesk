//! Both sides together on the usual desktop, with a door of their own.
#![cfg(windows)]

use nodedesk_night::eye;
use nodedesk_night::glass::{displays, knock, Glass, Hands};
use nodedesk_night::talk::{door, hear, Hello};
use nodedesk_screen::ScreenError;
use nodedesk_wire::h264::is_key;
use std::fs::File;
use std::os::windows::io::FromRawHandle;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::thread;
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
use windows::Win32::System::Pipes::*;

/// Somebody waits behind a new door. What it says first is left out here.
fn meet(name: &str, rule: eye::Rule) -> File {
    let path = door(&format!(".test.{name}.{}", std::process::id()));
    let text = HSTRING::from(path.as_path());
    // SAFETY: the handle belongs to the file from then on.
    let mut there = unsafe {
        let pipe = CreateNamedPipeW(&text, PIPE_ACCESS_DUPLEX, PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, 1, 65_536, 65_536, 0, None);
        assert!(!pipe.is_invalid());
        File::from_raw_handle(pipe.0)
    };
    let here = knock(&path).unwrap();
    thread::spawn(move || eye::serve(&mut there, rule));
    here
}

#[test]
fn a_lock_screen_that_is_gone_shows_nothing() {
    fn never() -> bool {
        false
    }
    assert_eq!(displays(meet("no-list", never)), vec![]);
    let screen = Glass::open(meet("no-screen", never), 1, (1280, 720), 30, 4_000_000);
    assert_eq!(screen.err(), Some(ScreenError::Changed));
    assert!(Hands::open(meet("no-hands", never), 1).is_none());
}

#[test]
fn outside_of_tests_an_open_desktop_is_never_shown() {
    // While a test runs, somebody is signed in. If the screen is locked at the moment, this says nothing.
    use nodedesk_night::state::{of, own, State};
    if of(own().unwrap()) == Some(State::Open) {
        assert!(!eye::night() && !eye::covered());
    }
}

#[test]
#[ignore = "needs a screen that is not locked"]
fn pictures_come_until_somebody_unlocks_the_pc() {
    static LOCKED: AtomicBool = AtomicBool::new(true);
    fn rule() -> bool {
        LOCKED.load(SeqCst)
    }
    let all = displays(meet("list", rule));
    assert_eq!(all, nodedesk_screen::displays());
    let mut screen = Glass::open(meet("screen", rule), all[0].id, (1280, 720), 30, 4_000_000).unwrap();
    println!("{}: {}", screen.describe(), screen.steps());
    assert_eq!(screen.size_within((1280, 720)), screen.size());
    assert!(screen.size_within((640, 360)).0 <= 640);
    let first = screen.next(Duration::from_secs(1)).unwrap().unwrap();
    assert!(first.key && is_key(&first.data));
    screen.refresh(true);
    let begun = Instant::now();
    let again = loop {
        if let Some(picture) = screen.next(Duration::from_millis(200)).unwrap() {
            break picture;
        }
        assert!(begun.elapsed() < Duration::from_secs(5));
    };
    assert!(again.at > first.at);
    let mut hands = Hands::open(meet("hands", rule), all[0].id).unwrap();
    assert!(hands.look().is_some() && hands.release());
    LOCKED.store(false, SeqCst);
    assert_eq!(screen.next(Duration::from_secs(1)), Err(ScreenError::Changed));
    assert!(!hands.release() && hands.look().is_none());
}

#[test]
fn the_first_word_says_what_it_is_for() {
    let text = serde_json::to_vec(&Hello::Eye).unwrap();
    let way = [&(text.len() as u32).to_le_bytes()[..], &text].concat();
    assert_eq!(hear::<Hello>(&mut &way[..]).unwrap(), Hello::Eye);
}
