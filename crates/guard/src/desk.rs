//! This PC while nobody is signed in to Windows: a picture, a pointer and a keyboard. No files, no clipboard, no sound
//! and no helper, because there is nobody whom they belong to.

use crate::screen::Need;
use crate::{child, door};
use nodedesk_controls::awake::Awake;
use nodedesk_host::desk::{Desk, Hands, Screen, Sound, Voice};
use nodedesk_night::glass::{self, Glass, Way};
use nodedesk_night::lit::SIZE;
use nodedesk_night::state::console;
use nodedesk_screen::{Part, ScreenError, Still};
use nodedesk_wire::files::Target;
use nodedesk_wire::{Display, Input, ToViewer};
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

pub struct Entrance {
    awake: Awake,
    /// With the lid closed Windows may have no screen for the sign-in.
    lit: Mutex<Option<Need>>,
}

/// So long Windows may need until a new screen is part of the desktop.
const ARRIVAL: Duration = Duration::from_secs(4);

impl Entrance {
    pub fn new() -> Self {
        Self { awake: Awake::new(), lit: Mutex::default() }
    }
}

/// To a child that looks at the sign-in screen. The services have no screen.
fn eye() -> Option<Way> {
    let (here, there) = door::pair().ok()?;
    let session = console()?;
    thread::spawn(move || child::start(there, session, false));
    Some(here)
}

impl Desk for Entrance {
    fn displays(&self) -> Vec<Display> {
        eye().map(glass::displays).unwrap_or_default()
    }

    fn light(&self) {
        let mut lit = self.lit.lock().unwrap_or_else(PoisonError::into_inner);
        if lit.is_some() || !self.displays().is_empty() {
            return;
        }
        *lit = Need::new(SIZE).ok();
        let begun = Instant::now();
        while lit.is_some() && self.displays().is_empty() && begun.elapsed() < ARRIVAL {
            thread::sleep(Duration::from_millis(200));
        }
    }

    fn screen(&self, display: u32, limit: (u32, u32), fps: u32, rate: u32) -> Result<Box<dyn Screen>, ScreenError> {
        let way = eye().ok_or(ScreenError::Off)?;
        Ok(Box::new(Glass::open(way, display, limit, fps, rate)?))
    }

    fn still(&self, _: u32, _: Option<Part>) -> Result<Still, ScreenError> {
        Err(ScreenError::Locked)
    }

    fn hands(&self, display: u32) -> Box<dyn Hands> {
        Box::new(Fingers { display, there: None, tried: None, person: true })
    }

    fn sound(&self) -> Result<Box<dyn Sound>, String> {
        Err("nobody is signed in".into())
    }

    fn microphone(&self) -> bool {
        false
    }

    fn voice(&self, _: u32) -> Result<Box<dyn Voice>, String> {
        Err("nobody is signed in".into())
    }

    fn locked(&self) -> bool {
        true
    }

    fn hidden(&self) -> bool {
        false
    }

    fn awake(&self, wanted: bool, session: bool) {
        self.awake.set(wanted, session);
    }

    fn save(&self, _: &str, _: u64) -> std::io::Result<Box<dyn Target>> {
        Err(ErrorKind::PermissionDenied.into())
    }

    fn shares(&self) -> bool {
        false
    }

    fn arrived(&self, _: &str, _: &[String]) {}
}

struct Fingers {
    display: u32,
    there: Option<glass::Hands>,
    /// When the last child was started for them.
    tried: Option<Instant>,
    person: bool,
}

impl Fingers {
    fn does<T>(&mut self, act: impl FnOnce(&mut glass::Hands) -> Option<T>) -> Option<T> {
        if self.there.is_none() && self.tried.is_none_or(|at| at.elapsed() > Duration::from_secs(1)) {
            self.tried = Some(Instant::now());
            self.there = eye().and_then(|way| glass::Hands::open(way, self.display));
        }
        let done = act(self.there.as_mut()?);
        if done.is_none() {
            self.there = None;
        }
        done
    }
}

impl Hands for Fingers {
    fn show(&mut self, display: u32) {
        self.display = display;
        self.does(|hands| hands.show(display).then_some(()));
    }

    fn person_acts(&mut self, person: bool) {
        self.person = person;
    }

    fn apply(&mut self, input: &Input) {
        if self.person {
            self.does(|hands| hands.apply(input).then_some(()));
        }
    }

    fn write(&mut self, text: &str, _: &dyn Fn() -> bool) {
        if self.person {
            self.does(|hands| hands.write(text).then_some(()));
        }
    }

    fn paste(&mut self, _: &str) {}

    fn look(&mut self) -> Vec<ToViewer> {
        self.does(glass::Hands::look).unwrap_or_default()
    }

    fn copied(&mut self) -> Option<Vec<PathBuf>> {
        None
    }

    fn lines(&mut self) -> Vec<&'static str> {
        vec![]
    }

    fn release(&mut self) {
        if let Some(hands) = &mut self.there {
            hands.release();
        }
    }
}
