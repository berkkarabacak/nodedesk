//! Where mouse and keyboard events leave NodeDesk: straight to Windows, or through the program with more rights.

use crate::awake::wake;
use crate::desk::{input_desktop, SCREEN_SAVER};
use nodedesk_admin::Door;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT};

/// All devices that are connected go through the same door, because the program behind it lets in only one.
type Shared = Arc<Mutex<Door>>;

/// When NodeDesk last sent something, in milliseconds since Windows started.
static SENT: AtomicU32 = AtomicU32::new(0);

pub(crate) fn last_sent() -> u32 {
    SENT.load(Relaxed)
}

#[derive(Default)]
pub struct Out {
    door: Option<Shared>,
    /// The program with more rights is just starting.
    coming: Option<Receiver<Option<Shared>>>,
    /// What is sent now goes through the door.
    through: bool,
}

impl Out {
    /// Starts the program with more rights if the person at this PC has turned it on. Does not wait for it.
    pub fn open(&mut self) {
        if nodedesk_admin::is_on() {
            let (tell, coming) = channel();
            let start = move || drop(tell.send(share(&OPEN, Door::open)));
            if std::thread::Builder::new().name("nodedesk-door".into()).spawn(start).is_ok() {
                self.coming = Some(coming);
            }
        }
    }

    pub fn give(&mut self, door: Door) {
        self.door = Some(Arc::new(Mutex::new(door)));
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
        // SAFETY: only asks for a number.
        SENT.store(unsafe { GetTickCount() }, Relaxed);
        if !taken && input_desktop().as_deref() == Some(SCREEN_SAVER) {
            wake();
        }
        taken
    }

    /// `None` if the program with more rights is gone.
    fn pass(&mut self, events: &[INPUT]) -> Option<bool> {
        let taken = hold(self.door.as_ref()?).send(events).ok();
        if taken.is_none() {
            (self.door, self.through) = (None, false);
        }
        taken
    }
}

/// The door that is open. The program ends when nobody needs it any more.
static OPEN: Mutex<Weak<Mutex<Door>>> = Mutex::new(Weak::new());

/// The door that another device uses already, or a new one. Whoever comes second waits until the first one has it.
fn share(open: &Mutex<Weak<Mutex<Door>>>, new: impl FnOnce() -> Option<Door>) -> Option<Shared> {
    let mut open = hold(open);
    if let Some(door) = open.upgrade().filter(|door| hold(door).answers()) {
        return Some(door);
    }
    let door = Arc::new(Mutex::new(new()?));
    *open = Arc::downgrade(&door);
    Some(door)
}

fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn straight(events: &[INPUT]) -> bool {
    // SAFETY: the size is that of one event.
    let taken = unsafe { SendInput(events, size_of::<INPUT>() as i32) };
    taken as usize == events.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;
    use std::time::Duration;

    #[test]
    fn two_devices_share_one_door() {
        let name = format!(r"\\.\pipe\NodeDesk.Out.test.{}", std::process::id());
        let open = Mutex::new(Weak::new());
        let begin = || {
            let there = name.clone();
            // Everybody may come in here. It only gets questions without events.
            thread::spawn(move || nodedesk_admin::serve_at(&there, "D:(A;;GRGW;;;WD)"))
        };
        let through = || {
            (0..200).find_map(|_| {
                thread::sleep(Duration::from_millis(20));
                Door::at(&name).ok()
            })
        };
        let program = begin();
        let first = share(&open, through).unwrap();
        let second = share(&open, || panic!("there is one already")).unwrap();
        assert!(Arc::ptr_eq(&first, &second));
        drop(first);
        assert!(hold(&second).answers(), "the other one still needs it");
        drop(second);
        assert!(program.join().unwrap().is_err(), "it ends with the last one");
        assert!(share(&open, || None).is_none());
        let program = begin();
        let third = share(&open, through).unwrap();
        assert!(hold(&third).answers());
        drop(third);
        assert!(program.join().unwrap().is_err());
    }
}
