//! Looks at the lock screen and clicks there, for whoever is at the other end.

use crate::state::{self, State};
use crate::talk::{hear, say, say_picture, Answer, Ask};
use nodedesk_controls::controls::Controls;
use nodedesk_controls::cursor::Watch;
use nodedesk_screen::{Checks, Screen, ScreenError};
use std::io::{self, Read, Write};
use std::time::Duration;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::System::SystemServices::MAXIMUM_ALLOWED;

/// Nobody has to wait longer for an answer.
const LONGEST: u64 = 1000;

/// The desktop that this thread works on. It is another one each time Windows changes between them.
#[derive(Default)]
pub struct Place(Option<HDESK>);

impl Place {
    /// Goes to the desktop that is shown now. False if that is not possible, or if it is one that the rule forbids:
    /// somebody may have unlocked the PC a moment ago. What this thread does from then on gets to no other desktop.
    fn follow(&mut self, rule: Rule) -> bool {
        self.go() && rule()
    }

    fn go(&mut self) -> bool {
        // SAFETY: the desktop before is closed only after this thread has left it.
        unsafe {
            let access = DESKTOP_ACCESS_FLAGS(MAXIMUM_ALLOWED);
            let Ok(now) = OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, access) else { return false };
            if SetThreadDesktop(now).is_err() {
                // A thread with a window cannot move. If it is there already, that does not matter.
                let _ = CloseDesktop(now);
                return self.0.is_some();
            }
            if let Some(before) = self.0.replace(now) {
                let _ = CloseDesktop(before);
            }
            true
        }
    }
}

/// Whether the eye may be open now.
pub type Rule = fn() -> bool;

/// The usual rule: the PC is locked, or nobody is signed in. A permission question in front of an open desktop is
/// neither.
pub fn night() -> bool {
    covered() && state::own().is_some_and(|own| matches!(state::of(own), Some(State::Locked | State::Nobody)))
}

/// The same with the permission questions of Windows, for a person whose devices have the rights of an administrator
/// anyway.
pub fn covered() -> bool {
    state::own().is_some() && state::own() == state::console() && shown().is_some_and(|name| name == "Winlogon")
}

/// The name of the desktop that is shown now. Windows has one of its own for the lock screen and its questions, where
/// no other program gets.
fn shown() -> Option<String> {
    let mut name = [0u16; 64];
    // SAFETY: the desktop is closed once, and the size says how much may be written.
    unsafe {
        let desk = OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS).ok()?;
        let asked = GetUserObjectInformationW(HANDLE(desk.0), UOI_NAME, Some(name.as_mut_ptr().cast()), size_of_val(&name) as u32, None);
        let _ = CloseDesktop(desk);
        asked.ok()?;
    }
    Some(String::from_utf16_lossy(name.split(|unit| *unit == 0).next()?))
}

/// Answers until the other side is gone or the rule says no. Everything stays on this thread.
pub fn serve(way: &mut (impl Read + Write), rule: Rule) -> io::Result<()> {
    let mut place = Place::default();
    let mut screen: Option<Screen> = None;
    let mut hands: Option<(Controls, Watch)> = None;
    loop {
        let ask: Ask = hear(way)?;
        // First of all and before each answer, so that nothing of an open desktop gets out.
        if !rule() {
            drop(screen);
            say(way, &Answer::Shut)?;
            return Ok(());
        }
        let usual = match ask {
            Ask::Next(wait) => {
                let Some(open) = &mut screen else { return Err(io::ErrorKind::InvalidInput.into()) };
                let next = open.next(Duration::from_millis(wait.min(LONGEST)));
                // The PC may have been unlocked while this waited.
                let next = if rule() { next } else { Err(ScreenError::Locked) };
                match next {
                    Ok(Some(picture)) => {
                        say_picture(way, &picture)?;
                        continue;
                    }
                    Ok(None) => Answer::Same,
                    Err(error) => error.into(),
                }
            }
            Ask::Displays => Answer::Displays(nodedesk_screen::displays()),
            Ask::Open { display, limit, fps, bitrate } => {
                screen = None;
                if !place.follow(rule) {
                    Answer::Off
                } else {
                    let checks = Checks { plain: true, ..Checks::default() };
                    match Screen::open_checked(display, limit, fps, bitrate, checks) {
                        Ok(open) => {
                            let (size, steps, about) = (open.size(), open.steps(), open.describe());
                            screen = Some(open);
                            Answer::Opened { size, steps, about }
                        }
                        Err(error) => error.into(),
                    }
                }
            }
            Ask::Show(display) => {
                if place.follow(rule) {
                    let (controls, watch) = hands.get_or_insert_with(|| (Controls::new(display), Watch::new(display)));
                    controls.show(display);
                    watch.show(display);
                    Answer::Done
                } else {
                    Answer::Off
                }
            }
            other => {
                if let Some(screen) = &mut screen {
                    match other {
                        Ask::Within(limit) => {
                            let size = screen.size_within(limit);
                            say(way, &Answer::Size(size))?;
                            continue;
                        }
                        Ask::Refresh(key) => screen.refresh(key),
                        Ask::Push => screen.push(),
                        Ask::Bitrate(rate) => screen.set_bitrate(rate),
                        Ask::Fps(fps) => screen.set_fps(fps),
                        _ => return Err(io::ErrorKind::InvalidInput.into()),
                    }
                    Answer::Done
                } else if let Some((controls, watch)) = &mut hands {
                    // Windows may have gone from the lock picture to the field for the password.
                    if !place.follow(rule) {
                        say(way, &Answer::Shut)?;
                        return Ok(());
                    }
                    match other {
                        Ask::Input(input) => controls.apply(&input),
                        Ask::Write(text) => controls.write(&text, &|| true),
                        Ask::Release => controls.release(),
                        Ask::Look => {
                            say(way, &Answer::News(watch.look()))?;
                            continue;
                        }
                        _ => return Err(io::ErrorKind::InvalidInput.into()),
                    }
                    Answer::Done
                } else {
                    return Err(io::ErrorKind::InvalidInput.into());
                }
            }
        };
        say(way, &usual)?;
    }
}
