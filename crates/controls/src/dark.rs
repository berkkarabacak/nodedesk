//! Makes every screen of this PC black while somebody at another device sees the picture as always.
//!
//! Windows can change all colours on their way to the screens, behind the place where NodeDesk reads the picture. No
//! window lies over the others, so nothing can come in front of it. If NodeDesk ends, for whatever reason, Windows
//! takes the change back by itself. Mouse and keyboard at the PC go on working, and any key there gives the screen back.

use crate::desk::locked;
use crate::front::above;
use crate::out::last_sent;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::thread::JoinHandle;
use std::time::Duration;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::Magnification::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// How often it looks whether the screen has to come back.
const LOOK: Duration = Duration::from_millis(100);
/// Windows notes the time of an input a moment after it was sent.
const SOON: i32 = 500;

/// There is one for all who want it.
static NOW: Mutex<Weak<Night>> = Mutex::new(Weak::new());
/// Somebody at this PC has pressed a key.
static PRESSED: AtomicBool = AtomicBool::new(false);

/// As long as one of these exists and [`Self::holds`], the screens are black.
pub struct Dark(Arc<Night>);

struct Night {
    /// The screens are as always again.
    over: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Dark {
    /// `None` if Windows does not do it, or shows its lock screen.
    pub fn begin() -> Option<Self> {
        Self::with(0.0)
    }

    /// 0 is black, and 1 leaves everything as it is.
    fn with(light: f32) -> Option<Self> {
        let mut now = NOW.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(night) = now.upgrade().filter(|night| !night.over.load(SeqCst)) {
            return Some(Self(night));
        }
        let (over, stop) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let (tell, told) = channel();
        let live = { let (over, stop) = (over.clone(), stop.clone()); move || {
            live(light, &stop, &tell);
            over.store(true, SeqCst);
        } };
        let thread = std::thread::Builder::new().name("nodedesk-dark".into()).spawn(live).ok()?;
        let night = Arc::new(Night { over, stop, thread: Some(thread) });
        if !told.recv().unwrap_or(false) {
            return None;
        }
        *now = Arc::downgrade(&night);
        Some(Self(night))
    }

    /// False as soon as the screens are as always again: a key was pressed at this PC, or Windows shows its lock or
    /// permission screen.
    pub fn holds(&self) -> bool {
        !self.0.over.load(SeqCst)
    }
}

impl Drop for Night {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
        if let Some(thread) = self.thread.take() {
            thread.join().ok();
        }
    }
}

/// All calls for the colours have to come from the same thread. Windows also tells it about the keys.
fn live(light: f32, stop: &AtomicBool, tell: &Sender<bool>) {
    let colours = Colours::change(light);
    tell.send(colours.is_some()).ok();
    if colours.is_none() {
        return;
    }
    let mut last = last_input();
    while !stop.load(SeqCst) && !PRESSED.load(SeqCst) && !locked() {
        let input = last_input();
        // Windows tells nobody about the keys that a program with more rights gets, only that there was something.
        if input != std::mem::replace(&mut last, input) && from_here(input, last_sent()) && foreign() {
            return;
        }
        // SAFETY: plain calls. The first one waits, and Windows calls `key` during both.
        unsafe {
            MsgWaitForMultipleObjects(None, false, LOOK.as_millis() as u32, QS_ALLINPUT);
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
        }
    }
}

/// Changes the colours of all screens until it is dropped.
struct Colours(HHOOK);

impl Colours {
    fn change(light: f32) -> Option<Self> {
        if locked() {
            return None;
        }
        PRESSED.store(false, SeqCst);
        // SAFETY: `key` is a function of this program, which stays where it is. Without it nobody could give the screen
        // back, so it comes first.
        unsafe {
            let module = GetModuleHandleW(None).ok()?;
            let keys = SetWindowsHookExW(WH_KEYBOARD_LL, Some(key), Some(module.into()), 0).ok()?;
            let this = Self(keys);
            (MagInitialize().as_bool() && MagSetFullscreenColorEffect(&times(light)).as_bool()).then_some(this)
        }
    }
}

impl Drop for Colours {
    fn drop(&mut self) {
        // SAFETY: ends what `change` began. Windows takes the colours back with the last line too.
        unsafe {
            let _ = MagSetFullscreenColorEffect(&times(1.0));
            let _ = MagUninitialize();
            UnhookWindowsHookEx(self.0).ok();
        }
    }
}

/// Every colour times this.
fn times(light: f32) -> MAGCOLOREFFECT {
    let mut effect = MAGCOLOREFFECT::default();
    for (n, value) in effect.transform.iter_mut().step_by(6).enumerate() {
        *value = if n < 3 { light } else { 1.0 };
    }
    effect
}

unsafe extern "system" fn key(code: i32, kind: WPARAM, about: LPARAM) -> LRESULT {
    let down = matches!(kind.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
    // SAFETY: for this code Windows promises that it leads there.
    if code == HC_ACTION as i32 && down && !unsafe { (*(about.0 as *const KBDLLHOOKSTRUCT)).flags }.contains(LLKHF_INJECTED) {
        PRESSED.store(true, SeqCst);
    }
    // SAFETY: passes on what came in.
    unsafe { CallNextHookEx(None, code, kind, about) }
}

/// When something last came from any mouse or keyboard, on the clock of [`last_sent`].
fn last_input() -> u32 {
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: the size says how much may be written.
    let _ = unsafe { GetLastInputInfo(&mut last) };
    last.dwTime
}

/// It was not NodeDesk that sent this input.
fn from_here(input: u32, sent: u32) -> bool {
    input.wrapping_sub(sent) as i32 > SOON
}

fn foreign() -> bool {
    // SAFETY: only asks for a number.
    above(unsafe { GetForegroundWindow() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_takes_every_colour_and_nothing_else() {
        let rows = |light| times(light).transform.chunks(5).map(<[f32]>::to_vec).collect::<Vec<_>>();
        assert_eq!(rows(0.0)[..3], vec![vec![0.0; 5]; 3]);
        assert_eq!(rows(0.0)[3..], [[0.0, 0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 0.0, 1.0]]);
        for (n, row) in rows(1.0).iter().enumerate() {
            assert!(row.iter().enumerate().all(|(m, value)| *value == f32::from(u8::from(n == m))));
        }
    }

    #[test]
    fn what_nodedesk_sent_does_not_count_as_a_key_of_this_pc() {
        assert!(!from_here(1_000, 1_000) && !from_here(1_400, 1_000) && !from_here(900, 1_000));
        assert!(from_here(1_600, 1_000));
        // The clock begins again at 0 after 49 days.
        assert!(!from_here(100, u32::MAX - 100) && from_here(600, u32::MAX - 100));
    }

    /// Hardly visible: the colours stay almost as they are.
    #[test]
    #[ignore = "changes the colours of the real screens a little for a moment"]
    fn all_who_want_it_share_one() {
        let first = Dark::with(0.98).expect("Windows shows its own screen now");
        let second = Dark::begin().expect("there is one already");
        assert!(Arc::ptr_eq(&first.0, &second.0) && second.holds());
        drop(first);
        std::thread::sleep(Duration::from_millis(300));
        assert!(second.holds(), "the other one still wants it");
        PRESSED.store(true, SeqCst);
        std::thread::sleep(Duration::from_millis(300));
        assert!(!second.holds());
        let third = Dark::with(0.98).unwrap();
        assert!(third.holds() && !second.holds(), "a new wish begins again");
    }
}
