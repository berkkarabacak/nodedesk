//! Only one NodeDesk runs at a time. Starting it again opens the window of the first.

use std::ptr::null;
use std::time::Duration;
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, OpenEventW, SetEvent, WaitForSingleObject, INFINITE, SYNCHRONIZATION_SYNCHRONIZE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};

/// The first NodeDesk keeps it and the next ones ring it.
pub struct Bell(HANDLE);

// SAFETY: Windows lets any thread use the handle of an event.
unsafe impl Send for Bell {}

fn wide(name: &str) -> Vec<u16> {
    name.encode_utf16().chain([0]).collect()
}

/// `None` if there is a NodeDesk already. With `ring` that one opens its window.
/// If it is just ending, this one waits and takes its place.
pub fn first(name: &str, ring: bool) -> Option<Bell> {
    let (name, goodbye) = (wide(name), wide(&format!("{name}-goodbye")));
    // Five seconds are more than a goodbye takes.
    for _ in 0..50 {
        // SAFETY: the names end with a zero, and no handle is used after it was closed.
        unsafe {
            SetLastError(0);
            let bell = CreateEventW(null(), 0, 0, name.as_ptr());
            // Access is denied if the first one runs with more rights.
            if !matches!(GetLastError(), ERROR_ALREADY_EXISTS | ERROR_ACCESS_DENIED) {
                return Some(Bell(bell));
            }
            if bell.is_null() {
                return None;
            }
            let ending = OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, 0, goodbye.as_ptr());
            if ending.is_null() {
                if ring {
                    // The person has just clicked on this one, so only it may bring a window to the front.
                    AllowSetForegroundWindow(ASFW_ANY);
                    SetEvent(bell);
                }
                return None;
            }
            CloseHandle(ending);
            CloseHandle(bell);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    None
}

/// From now on a new start waits for the end of this one. Windows takes the sign away with the program.
pub fn goodbye(name: &str) {
    // SAFETY: the name ends with a zero. The handle stays open on purpose.
    unsafe { CreateEventW(null(), 1, 0, wide(&format!("{name}-goodbye")).as_ptr()) };
}

impl Bell {
    /// False if there is nothing to wait for.
    fn wait(&self) -> bool {
        // SAFETY: this owns the handle.
        unsafe { WaitForSingleObject(self.0, INFINITE) == WAIT_OBJECT_0 }
    }

    pub fn answer(self, open: impl Fn() + Send + 'static) {
        let waiting = move || {
            while self.wait() {
                open();
            }
        };
        std::thread::Builder::new().name("bell".into()).spawn(waiting).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Instant;

    #[test]
    fn a_second_start_rings_the_first() {
        let name = format!("nodedesk-test-{}", std::process::id());
        let (tell, rings) = mpsc::channel();
        first(&name, true).unwrap().answer(move || tell.send(()).unwrap());
        assert!(first(&name, false).is_none());
        assert!(rings.recv_timeout(Duration::from_millis(100)).is_err());
        for _ in 0..2 {
            assert!(first(&name, true).is_none());
            rings.recv_timeout(Duration::from_secs(5)).unwrap();
        }
        assert!(first(&format!("{name}-other"), true).is_some());
    }

    #[test]
    fn a_new_start_takes_the_place_of_one_that_is_ending() {
        let (name, start) = (format!("nodedesk-ending-{}", std::process::id()), Instant::now());
        let old = first(&name, true).unwrap();
        goodbye(&name);
        std::thread::spawn(move || {
            let old = old;
            std::thread::sleep(Duration::from_millis(500));
            // SAFETY: nobody uses it any more. Windows does the same when a program ends.
            unsafe { CloseHandle(old.0) };
        });
        assert!(first(&name, true).is_some());
        assert!(start.elapsed() >= Duration::from_millis(500));
    }
}
