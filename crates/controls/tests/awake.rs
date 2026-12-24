//! Keeps this PC awake for a moment. Changes nothing for good:
//!
//!     cargo test --test awake -- --ignored --nocapture --test-threads=1

#![cfg(windows)]

use nodedesk_controls::awake::Awake;
use nodedesk_controls::desk;
use std::time::{Duration, Instant};
use windows::core::BOOL;
use windows::Win32::System::Power::*;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Whether anything on this PC asks for the system and for the display right now.
fn asked() -> (bool, bool) {
    let mut state = 0u32;
    let result = unsafe { CallNtPowerInformation(SystemExecutionState, None, 0, Some((&raw mut state).cast()), 4) };
    assert!(result.is_ok(), "{result:?}");
    (state & ES_SYSTEM_REQUIRED.0 != 0, state & ES_DISPLAY_REQUIRED.0 != 0)
}

fn screen_saver() -> bool {
    let mut running = BOOL(0);
    unsafe {
        SystemParametersInfoW(SPI_GETSCREENSAVERRUNNING, 0, Some((&raw mut running).cast()), Default::default())
            .unwrap()
    };
    running.as_bool()
}

#[test]
#[ignore = "keeps this PC awake for a moment and ends its screen saver"]
fn the_pc_stays_awake_only_as_long_as_asked() {
    println!(
        "plugged in {}, lid closed {:?}, lid sleeps {}, locked {}",
        desk::plugged_in(),
        desk::lid_closed(),
        desk::lid_sleeps(),
        desk::locked()
    );
    let others = asked();
    println!("asked for by others: {others:?}");
    let awake = Awake::new();
    // The answers about lid and power come on another thread.
    std::thread::sleep(Duration::from_millis(100));
    awake.set(true, false);
    println!("wanted: {:?}", asked());
    if desk::plugged_in() {
        assert!(asked().0);
        assert!(asked().1 || desk::lid_closed() != Some(true));
    }
    awake.set(true, true);
    println!("somebody is connected: {:?}", asked());
    assert_eq!(asked(), (true, true));
    awake.set(false, false);
    println!("not wanted any more: {:?}", asked());
    assert_eq!(asked(), others);
    awake.set(false, true);
    assert_eq!(asked(), (true, true));
    drop(awake);
    println!("dropped: {:?}", asked());
    assert_eq!(asked(), others);
}

#[test]
#[ignore = "ends the screen saver of this PC"]
fn a_screen_saver_ends_when_somebody_connects() {
    if !screen_saver() {
        println!("no screen saver is running, so there is nothing to end");
        return;
    }
    assert!(!desk::locked(), "a screen saver without a password does not lock the PC");
    let awake = Awake::new();
    let begun = Instant::now();
    awake.set(false, true);
    while screen_saver() {
        assert!(begun.elapsed() < Duration::from_secs(6), "it is still running");
        std::thread::sleep(Duration::from_millis(5));
    }
    println!("it ended after {:?}", begun.elapsed());
}

#[test]
#[ignore = "takes as long as the screen saver of this PC waits, and nobody may touch the PC meanwhile"]
fn no_screen_saver_starts_while_somebody_watches() {
    let mut patience = 0u32;
    unsafe {
        SystemParametersInfoW(SPI_GETSCREENSAVETIMEOUT, 0, Some((&raw mut patience).cast()), Default::default())
            .unwrap()
    };
    let awake = Awake::new();
    awake.set(false, true);
    let begun = Instant::now();
    let mut longest = 0;
    while begun.elapsed().as_secs() < u64::from(patience) + 60 {
        std::thread::sleep(Duration::from_secs(1));
        longest = longest.max(untouched());
        assert!(!screen_saver(), "it started after {longest} s without input");
    }
    println!("the screen saver waits {patience} s; nobody touched the PC for {longest} s, and none started");
    assert!(longest > patience, "somebody touched the PC, so this says nothing");
}

/// Seconds since the last input.
fn untouched() -> u32 {
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, ..Default::default() };
    unsafe { GetLastInputInfo(&mut last) }.unwrap();
    unsafe { GetTickCount() }.wrapping_sub(last.dwTime) / 1000
}
