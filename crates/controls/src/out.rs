//! Where mouse and keyboard events leave NodeDesk: straight to Windows, or through the program with more rights.

use crate::awake::wake;
use crate::desk::{input_desktop, SCREEN_SAVER};
use nodedesk_admin::Door;
use std::sync::mpsc::{channel, Receiver};
use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT};

#[derive(Default)]
pub struct Out {
    door: Option<Door>,
    /// The program with more rights is just starting.
    coming: Option<Receiver<Option<Door>>>,
    /// What is sent now goes through the door.
    through: bool,
}

impl Out {
    /// Starts the program with more rights if the person at this PC has turned it on. Does not wait for it.
    pub fn open(&mut self) {
        if nodedesk_admin::is_on() {
            let (tell, coming) = channel();
            let start = move || drop(tell.send(Door::open()));
            if std::thread::Builder::new().name("nodedesk-door".into()).spawn(start).is_ok() {
                self.coming = Some(coming);
            }
        }
    }

    pub fn give(&mut self, door: Door) {
        self.door = Some(door);
    }

    /// `None` while there is nothing new. Then whether the program with more rights is there.
    pub fn news(&mut self) -> Option<bool> {
        let door = self.coming.as_ref()?.try_recv().ok()?;
        (self.coming, self.door) = (None, door);
        Some(self.door.is_some())
    }

    /// Chooses the way for what is sent from now on. True if it leads through the program with more rights.
    pub fn go_through(&mut self, wanted: bool) -> bool {
        self.through = wanted && self.door.is_some();
        self.through
    }

    /// False if Windows did not take all of it.
    pub fn send(&mut self, events: &[INPUT]) -> bool {
        if events.is_empty() {
            return true;
        }
        let taken = if self.through { self.pass(events) } else { None }.unwrap_or_else(|| straight(events));
        if !taken && input_desktop().as_deref() == Some(SCREEN_SAVER) {
            wake();
        }
        taken
    }

    /// `None` if the program with more rights is gone.
    fn pass(&mut self, events: &[INPUT]) -> Option<bool> {
        let taken = self.door.as_mut()?.send(events).ok();
        if taken.is_none() {
            (self.door, self.through) = (None, false);
        }
        taken
    }
}

fn straight(events: &[INPUT]) -> bool {
    // SAFETY: the size is that of one event.
    let taken = unsafe { SendInput(events, size_of::<INPUT>() as i32) };
    taken as usize == events.len()
}
