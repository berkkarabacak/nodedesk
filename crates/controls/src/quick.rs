//! Makes the network quick while two devices are connected.
//!
//! A Wi-Fi card that saves power sleeps between two packets, and each click and each picture then waits until it wakes
//! up. Windows has a mode for live pictures in which it does not. Every program may ask for it, and it ends with the
//! program. Short waits are another thing: without being asked, Windows makes 16 ms out of each of them, and a large
//! picture leaves in several parts with such waits in between.

use std::ffi::c_void;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::Duration;
use windows::core::{s, w, GUID};
use windows::Win32::Foundation::{FreeLibrary, HANDLE, HMODULE};
use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

/// Another card may come, or another program may end the mode for all.
const AGAIN: Duration = Duration::from_secs(20);

/// As long as this exists. There may be several.
pub struct Quick {
    _end: Option<Sender<()>>,
}

impl Quick {
    /// Returns at once. The Wi-Fi can take a moment.
    pub fn new() -> Self {
        let (end, ended) = channel();
        let thread = std::thread::Builder::new().name("nodedesk-quick".into()).spawn(move || {
            // SAFETY: changes only this process, and ends below.
            let precise = unsafe { timeBeginPeriod(1) } == 0;
            let wifi = Wifi::open();
            loop {
                wifi.iter().for_each(Wifi::hurry);
                if ended.recv_timeout(AGAIN) != Err(RecvTimeoutError::Timeout) {
                    break;
                }
            }
            if precise {
                // SAFETY: belongs to the one above.
                unsafe { timeEndPeriod(1) };
            }
        });
        Self { _end: thread.is_ok().then_some(end) }
    }
}

impl Default for Quick {
    fn default() -> Self {
        Self::new()
    }
}

/// What `wlanapi.h` calls `wlan_intf_opcode_media_streaming_mode`.
const LIVE: i32 = 3;
/// The version of the interface since Windows Vista.
const VERSION: u32 = 2;

type Open = unsafe extern "system" fn(u32, *const c_void, *mut u32, *mut HANDLE) -> u32;
type Close = unsafe extern "system" fn(HANDLE, *const c_void) -> u32;
type Cards = unsafe extern "system" fn(HANDLE, *const c_void, *mut *mut List) -> u32;
type Ask = unsafe extern "system" fn(HANDLE, *const GUID, i32, *const c_void, *mut u32, *mut *mut c_void, *mut i32) -> u32;
type Set = unsafe extern "system" fn(HANDLE, *const GUID, i32, u32, *const c_void, *const c_void) -> u32;
type Free = unsafe extern "system" fn(*const c_void);

#[repr(C)]
struct List {
    count: u32,
    index: u32,
    cards: [Card; 1],
}

#[repr(C)]
struct Card {
    id: GUID,
    name: [u16; 256],
    state: i32,
}

/// The part of Windows for Wi-Fi. It is missing on some servers, so NodeDesk must start without it.
struct Wifi {
    library: HMODULE,
    handle: HANDLE,
    close: Close,
    cards: Cards,
    ask: Ask,
    set: Set,
    free: Free,
}

impl Wifi {
    fn open() -> Option<Self> {
        // SAFETY: the types are those of `wlanapi.h`, and the library stays as long as the functions are used.
        unsafe {
            let library = LoadLibraryExW(w!("wlanapi.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let all = || {
                Some((
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, Open>(GetProcAddress(library, s!("WlanOpenHandle"))?),
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, Close>(GetProcAddress(library, s!("WlanCloseHandle"))?),
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, Cards>(GetProcAddress(library, s!("WlanEnumInterfaces"))?),
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, Ask>(GetProcAddress(library, s!("WlanQueryInterface"))?),
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, Set>(GetProcAddress(library, s!("WlanSetInterface"))?),
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, Free>(GetProcAddress(library, s!("WlanFreeMemory"))?),
                ))
            };
            let (mut version, mut handle) = (0, HANDLE::default());
            match all() {
                Some((open, close, cards, ask, set, free)) if open(VERSION, std::ptr::null(), &mut version, &mut handle) == 0 => {
                    Some(Self { library, handle, close, cards, ask, set, free })
                }
                _ => {
                    FreeLibrary(library).ok();
                    None
                }
            }
        }
    }

    fn each(&self, mut card: impl FnMut(&GUID)) {
        let mut list = std::ptr::null_mut();
        // SAFETY: the list has as many cards as it says, and is given back after the last use.
        unsafe {
            if (self.cards)(self.handle, std::ptr::null(), &mut list) != 0 || list.is_null() {
                return;
            }
            let first = (&raw const (*list).cards).cast::<Card>();
            (0..(*list).count as usize).for_each(|nth| card(&(*first.add(nth)).id));
            (self.free)(list.cast());
        }
    }

    /// `None` if the card does not say it.
    fn live(&self, card: &GUID) -> Option<bool> {
        let (mut size, mut answer, mut kind) = (0, std::ptr::null_mut(), 0);
        // SAFETY: the answer is a number if it is that large, and it is given back.
        unsafe {
            if (self.ask)(self.handle, card, LIVE, std::ptr::null(), &mut size, &mut answer, &mut kind) != 0 || answer.is_null() {
                return None;
            }
            let on = (size as usize >= size_of::<i32>()).then(|| answer.cast::<i32>().read_unaligned() != 0);
            (self.free)(answer);
            on
        }
    }

    fn hurry(&self) {
        self.each(|card| {
            if self.live(card) != Some(true) {
                let on = 1i32;
                // SAFETY: Windows copies the number. A card that cannot do it stays as it is.
                unsafe { (self.set)(self.handle, card, LIVE, size_of::<i32>() as u32, (&raw const on).cast(), std::ptr::null()) };
            }
        });
    }
}

impl Drop for Wifi {
    fn drop(&mut self) {
        // SAFETY: opened by `open` and closed once. Windows ends the mode with it.
        unsafe {
            (self.close)(self.handle, std::ptr::null());
            FreeLibrary(self.library).ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn live() -> Vec<Option<bool>> {
        let mut all = vec![];
        if let Some(wifi) = Wifi::open() {
            wifi.each(|card| all.push(wifi.live(card)));
        }
        all
    }

    /// Until the cards are like this. Another program may want the same meanwhile.
    fn until(on: bool) -> bool {
        let begun = Instant::now();
        while live().contains(&Some(!on)) {
            if begun.elapsed() > Duration::from_secs(5) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        true
    }

    #[test]
    fn the_wifi_is_quick_until_the_last_one_is_gone() {
        let before = live();
        println!("before: {before:?}");
        let (one, two) = (Quick::new(), Quick::new());
        assert!(until(true), "{:?}", live());
        drop(one);
        std::thread::sleep(Duration::from_millis(300));
        println!("one of two is gone: {:?}", live());
        drop(two);
        if before.iter().all(|card| *card != Some(true)) {
            assert!(until(false), "{:?}", live());
        }
    }
}
