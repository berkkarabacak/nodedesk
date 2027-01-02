//! Keeps the PC reachable.

use crate::controls;
use crate::desk::{input_desktop, plugged_in, SCREEN_SAVER};
use crate::hurry::{hurry, never_doze};
use crate::quick::Quick;
use crate::win::Notice;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use windows::core::{w, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Power::*;
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::System::SystemServices::{
    GUID_ACDC_POWER_SOURCE, GUID_CONSOLE_DISPLAY_STATE, GUID_LIDSWITCH_STATE_CHANGE, POWER_REQUEST_CONTEXT_VERSION,
};
use windows::Win32::System::Threading::{
    GetCurrentThreadId, POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
};

/// Lets the PC sleep as usual again when dropped.
pub struct Awake {
    needs: Arc<Mutex<Needs>>,
    _notices: [Notice; 3],
}

impl Awake {
    pub fn new() -> Self {
        never_doze();
        let needs = Arc::new(Mutex::new(Needs {
            wanted: false,
            session: false,
            files: false,
            plugged: plugged_in(),
            closed: false,
            request: Request::new(),
            held: (false, false),
            quick: None,
        }));
        // Windows says what is true now and what changes later, on threads of its own.
        let note = |change: fn(&mut Needs, u32)| {
            let needs = Arc::downgrade(&needs);
            move |value| {
                if let Some(needs) = needs.upgrade() {
                    let mut needs = hold(&needs);
                    change(&mut needs, value);
                    needs.update();
                }
            }
        };
        let notices = [
            Notice::new(&GUID_ACDC_POWER_SOURCE, note(|needs, source| {
                needs.plugged = source == 0;
                needs.renew();
            })),
            Notice::new(&GUID_LIDSWITCH_STATE_CHANGE, note(|needs, open| needs.closed = open == 0)),
            // Comes on when a person wakes the PC, but not when the PC wakes by itself.
            Notice::new(&GUID_CONSOLE_DISPLAY_STATE, note(|needs, display| {
                if display == 1 {
                    needs.renew();
                }
            })),
        ];
        Self { needs, _notices: notices }
    }

    /// `wanted`: the person wants to reach this PC at any time. `session`: someone is connected now.
    pub fn set(&self, wanted: bool, session: bool) {
        let mut needs = hold(&self.needs);
        let before = needs.session;
        (needs.wanted, needs.session) = (wanted, session);
        needs.update();
        if session != before {
            hurry(session);
            needs.quick = session.then(Quick::new);
        }
        if session && !before {
            wake();
        }
    }

    /// Files are on their way. The PC stays on for them, but nobody has to look at it.
    pub fn busy(&self, on: bool) {
        let mut needs = hold(&self.needs);
        needs.files = on;
        needs.update();
    }
}

impl Default for Awake {
    fn default() -> Self {
        Self::new()
    }
}

fn hold(needs: &Mutex<Needs>) -> MutexGuard<'_, Needs> {
    needs.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Needs {
    wanted: bool,
    session: bool,
    files: bool,
    plugged: bool,
    closed: bool,
    request: Option<Request>,
    /// What Windows was asked for last.
    held: (bool, bool),
    /// While someone is connected.
    quick: Option<Quick>,
}

/// Whether the PC and its display must stay on.
fn needed(wanted: bool, session: bool, files: bool, plugged: bool, closed: bool) -> (bool, bool) {
    let reachable = wanted && plugged;
    // Behind a closed lid Windows switches the display off and then locks itself. Files do not mind that.
    (session || files || reachable, session || (reachable && closed))
}

impl Needs {
    /// Windows ends every request when a person puts the PC to sleep, and on battery after a while. This asks again.
    fn renew(&mut self) {
        let Some(request) = Request::new() else { return };
        // The old one ends only after the new one began, so that the display does not go off in between.
        let _before = self.request.replace(request);
        self.held = (false, false);
        self.update();
    }

    fn update(&mut self) {
        let need = needed(self.wanted, self.session, self.files, self.plugged, self.closed);
        let before = std::mem::replace(&mut self.held, need);
        let Some(request) = &self.request else { return };
        if need.0 != before.0 {
            request.hold(PowerRequestSystemRequired, need.0);
            // Laptops that never sleep completely stop ordinary programs without this one.
            request.hold(PowerRequestExecutionRequired, need.0);
        }
        if need.1 != before.1 {
            request.hold(PowerRequestDisplayRequired, need.1);
        }
    }
}

/// Everything asked for with it ends when it is dropped.
struct Request(HANDLE);

// SAFETY: a power request belongs to the process and may be used from any thread.
unsafe impl Send for Request {}

impl Request {
    fn new() -> Option<Self> {
        let mut reason: Vec<u16> = "NodeDesk keeps this PC reachable\0".encode_utf16().collect();
        let context = REASON_CONTEXT {
            Version: POWER_REQUEST_CONTEXT_VERSION,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 { SimpleReasonString: PWSTR(reason.as_mut_ptr()) },
        };
        // SAFETY: Windows copies the text.
        unsafe { PowerCreateRequest(&context) }.ok().map(Self)
    }

    fn hold(&self, what: POWER_REQUEST_TYPE, on: bool) {
        // SAFETY: the handle is open. Without this Windows only sleeps earlier.
        let _ = unsafe {
            if on {
                PowerSetRequest(self.0, what)
            } else {
                PowerClearRequest(self.0, what)
            }
        };
    }
}

impl Drop for Request {
    fn drop(&mut self) {
        // SAFETY: opened by `new` and closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Switches the display on and ends a screen saver, the way a person at the PC does it.
pub(crate) fn wake() {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, SeqCst) {
        return;
    }
    // A thread of its own, because it has to go to the desktop of the screen saver and may have to wait there.
    let thread = std::thread::Builder::new().name("nodedesk-wake".into()).spawn(|| {
        touch_until_awake();
        BUSY.store(false, SeqCst);
    });
    if thread.is_err() {
        BUSY.store(false, SeqCst);
    }
}

/// Ends a screen saver and waits for that, but not for long. While one runs, Windows lets nobody change a screen.
pub(crate) fn no_screen_saver() {
    let begun = Instant::now();
    while input_desktop().as_deref() == Some(SCREEN_SAVER) && begun.elapsed() < Duration::from_secs(2) {
        wake();
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn touch_until_awake() {
    if input_desktop().as_deref() != Some(SCREEN_SAVER) {
        return controls::touch();
    }
    for _ in 0..50 {
        on_screen_saver(|| {
            controls::touch();
            controls::tap_shift();
        });
        std::thread::sleep(Duration::from_millis(100));
        if input_desktop().as_deref() != Some(SCREEN_SAVER) {
            return;
        }
    }
}

/// Input reaches a desktop only from threads that belong to it. So nothing here can reach the person's programs.
fn on_screen_saver(run: impl FnOnce()) {
    // SAFETY: the thread has no windows, goes back to its own desktop and only then closes the other one.
    unsafe {
        let rights = DESKTOP_READOBJECTS.0 | DESKTOP_WRITEOBJECTS.0 | DESKTOP_JOURNALPLAYBACK.0;
        let Ok(own) = GetThreadDesktop(GetCurrentThreadId()) else { return };
        let Ok(saver) = OpenDesktopW(w!("Screen-saver"), DESKTOP_CONTROL_FLAGS(0), false, rights) else { return };
        if SetThreadDesktop(saver).is_ok() {
            run();
            SetThreadDesktop(own).ok();
        }
        CloseDesktop(saver).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pc_stays_on_only_as_long_as_it_must() {
        let cases = [
            // wanted, connected, plugged in, lid closed: PC, display
            (false, false, true, true, (false, false)),
            (true, false, true, false, (true, false)),
            (true, false, true, true, (true, true)),
            (true, false, false, true, (false, false)),
            (false, true, false, false, (true, true)),
            (true, true, false, true, (true, true)),
        ];
        for (wanted, session, plugged, closed, needs) in cases {
            assert_eq!(needed(wanted, session, false, plugged, closed), needs, "{wanted} {session} {plugged} {closed}");
        }
    }

    #[test]
    fn files_keep_the_pc_on_but_never_its_display() {
        for case in 0..32 {
            let [wanted, session, files, plugged, closed] = [1, 2, 4, 8, 16].map(|bit| case & bit != 0);
            let (system, display) = needed(wanted, session, files, plugged, closed);
            let without = needed(wanted, session, false, plugged, closed);
            let all = format!("{wanted} {session} {files} {plugged} {closed}");
            assert_eq!(system, session || files || (wanted && plugged), "{all}");
            assert_eq!(display, session || (wanted && plugged && closed), "{all}");
            assert_eq!((system, display), (files || without.0, without.1), "{all}");
        }
    }

    #[test]
    fn after_a_sleep_windows_is_asked_again_for_the_same() {
        let (request, held) = (Request::new(), (false, false));
        let mut needs = Needs { wanted: true, session: false, files: false, plugged: true, closed: false, request, held, quick: None };
        needs.update();
        let before = needs.request.as_ref().unwrap().0;
        needs.renew();
        assert_ne!(needs.request.as_ref().unwrap().0, before);
        assert_eq!(needs.held, (true, false));
    }
}
