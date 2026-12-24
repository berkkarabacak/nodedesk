//! Windows throws away everything that a program sends to the mouse and the keyboard while the window in front belongs
//! to a program with more rights, wherever on the screen it should go, and still calls it a success. Programs that run
//! as administrator are such programs, and some of them have windows that nobody can see. NodeDesk then puts a tiny
//! window of its own in front. After that everything works again, except for the windows of those programs.

use std::ffi::c_void;
use std::sync::mpsc::{channel, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows::core::{w, Owned};
use windows::Win32::Foundation::*;
use windows::Win32::Security::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// After Windows refused, the next try has to wait.
const AGAIN: Duration = Duration::from_millis(500);
/// The rights of a program that somebody starts in the usual way.
const USUAL: u32 = 0x2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Free,
    /// It is free again, because the window of NodeDesk is in front now.
    Freed,
    /// Nothing that is sent now arrives.
    Shut,
}

/// Keeps the way free for what the viewer sends.
#[derive(Default)]
pub struct Front {
    /// The last window in front that lets input through.
    open: isize,
    stand: Option<Stand>,
    refused: Option<Instant>,
}

impl Front {
    /// To be called before every input. Needs [`crate::win::RealPixels`].
    pub fn clear(&mut self) -> Way {
        // SAFETY: only asks for a number.
        let front = unsafe { GetForegroundWindow() };
        if front.0 as isize == self.open || takes_input() || !above(front) {
            self.open = front.0 as isize;
            return Way::Free;
        }
        if self.refused.is_some_and(|at| at.elapsed() < AGAIN) {
            return Way::Shut;
        }
        if self.stand.is_none() {
            self.stand = Stand::new();
        }
        let freed = self.stand.as_ref().is_some_and(Stand::come);
        self.refused = (!freed).then(Instant::now);
        if freed { Way::Freed } else { Way::Shut }
    }

    /// The window of NodeDesk is in front, so what somebody types goes nowhere.
    pub fn is_empty(&self) -> bool {
        // SAFETY: only asks for a number.
        self.stand.as_ref().is_some_and(|stand| unsafe { GetForegroundWindow() }.0 as isize == stand.0)
    }
}

/// Moves the pointer to where it is. Unlike everything else, this fails if input would be thrown away.
fn takes_input() -> bool {
    let mut at = POINT::default();
    // SAFETY: fills in the point. The pointer stays where it is.
    unsafe { GetCursorPos(&mut at).is_err() || SetCursorPos(at.x, at.y).is_ok() }
}

/// The window at this pixel belongs to a program with more rights than this one. Needs [`crate::win::RealPixels`].
pub fn above_at((x, y): (i32, i32)) -> bool {
    // SAFETY: only asks for a number.
    above(unsafe { WindowFromPoint(POINT { x, y }) })
}

fn above(window: HWND) -> bool {
    static OWN: OnceLock<u32> = OnceLock::new();
    let mut program = 0;
    // SAFETY: fills in the number. It stays 0 if there is no such window.
    unsafe { GetWindowThreadProcessId(window, Some(&mut program)) };
    // Windows itself shows this one in place of a window whose program does not answer.
    if program == 0 || class_is(window, "Ghost") {
        return false;
    }
    // SAFETY: only asks for a number.
    let own = *OWN.get_or_init(|| level(unsafe { GetCurrentProcessId() }).unwrap_or(USUAL));
    // Whoever may not even ask has less rights.
    level(program).is_none_or(|level| level > own)
}

fn class_is(window: HWND, name: &str) -> bool {
    let mut class = [0u16; 16];
    // SAFETY: writes at most as much as there is room for.
    let length = unsafe { GetClassNameW(window, &mut class) };
    class[..length.max(0) as usize].iter().copied().eq(name.encode_utf16())
}

/// How many rights a program has: 0x1000 few, 0x2000 the usual ones, 0x3000 those of an administrator. `None` if this
/// program may not know.
fn level(program: u32) -> Option<u32> {
    // Large enough for the longest answer, and arranged as Windows expects it.
    let mut answer = [0u64; 16];
    let mut length = 0;
    // SAFETY: both handles are closed when they go away. The size says how much may be written, and what the answer
    // points to lies inside of it.
    unsafe {
        let process = Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, program).ok()?);
        let mut token = HANDLE::default();
        OpenProcessToken(*process, TOKEN_QUERY, &mut token).ok()?;
        let token = Owned::new(token);
        let room = size_of_val(&answer) as u32;
        let to: *mut c_void = answer.as_mut_ptr().cast();
        GetTokenInformation(*token, TokenIntegrityLevel, Some(to), room, &mut length).ok()?;
        let sid = (*to.cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid;
        let parts = *GetSidSubAuthorityCount(sid);
        Some(*GetSidSubAuthority(sid, u32::from(parts.checked_sub(1)?)))
    }
}

/// A window that nobody sees: one clear pixel, far outside of every display. Lives on a thread of its own.
struct Stand(isize);

/// Asks the window to come to the front. The answer is 1 if it did.
const COME: u32 = WM_APP;
/// Asks it to hide, unless it is in front.
const HIDE: u32 = WM_APP + 1;

impl Stand {
    fn new() -> Option<Self> {
        let (tell, told) = channel();
        std::thread::Builder::new().name("nodedesk-stand".into()).spawn(move || live(&tell)).ok()?;
        told.recv().ok().map(Self)
    }

    fn come(&self) -> bool {
        let mut answer = 0;
        // SAFETY: a number in, a number out, and nobody waits longer than a second.
        unsafe {
            SendMessageTimeoutW(HWND(self.0 as _), COME, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 1000, Some(&mut answer));
        }
        answer == 1
    }
}

impl Drop for Stand {
    fn drop(&mut self) {
        // SAFETY: the window ends itself and its thread. Whatever was in front before comes back.
        unsafe { PostMessageW(Some(HWND(self.0 as _)), WM_CLOSE, WPARAM(0), LPARAM(0)) }.ok();
    }
}

fn live(tell: &Sender<isize>) {
    // SAFETY: the usual life of a window. The name of its class is known only to this program.
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else { return };
        let class = WNDCLASSW {
            lpfnWndProc: Some(answer),
            hInstance: module.into(),
            lpszClassName: w!("NodeDeskStand"),
            ..Default::default()
        };
        // Fails from the second time on, because the class is still there.
        RegisterClassW(&class);
        let look = WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TRANSPARENT;
        let place = (-32_000, -32_000, 1, 1);
        let Ok(window) = CreateWindowExW(
            look, class.lpszClassName, w!("NodeDesk"), WS_POPUP, place.0, place.1, place.2, place.3,
            None, None, Some(module.into()), None,
        ) else {
            return;
        };
        SetLayeredWindowAttributes(window, COLORREF(0), 0, LWA_ALPHA).ok();
        tell.send(window.0 as isize).ok();
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            DispatchMessageW(&message);
        }
    }
}

unsafe extern "system" fn answer(window: HWND, message: u32, first: WPARAM, second: LPARAM) -> LRESULT {
    match message {
        COME => {
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            // Windows allows this if the last input came from NodeDesk ...
            if !SetForegroundWindow(window).as_bool() || GetForegroundWindow() != window {
                // ... and otherwise still puts a window in front that is made small and large again.
                let _ = ShowWindow(window, SW_MINIMIZE);
                let _ = ShowWindow(window, SW_RESTORE);
            }
            LRESULT((GetForegroundWindow() == window).into())
        }
        // Otherwise it would be next in line when the program in front is closed.
        WM_ACTIVATE if first.0 & 0xffff == WA_INACTIVE as usize => {
            PostMessageW(Some(window), HIDE, WPARAM(0), LPARAM(0)).ok();
            LRESULT(0)
        }
        HIDE => {
            if GetForegroundWindow() != window {
                let _ = ShowWindow(window, SW_HIDE);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(window, message, first, second),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_knows_its_own_rights_and_is_not_above_itself() {
        let own = level(std::process::id()).unwrap();
        assert!((0x1000..=0x4000).contains(&own), "{own:x}");
        // The idle process belongs to Windows alone.
        assert_eq!(level(0), None);
        let stand = Stand::new().unwrap();
        assert!(!above(HWND(stand.0 as _)));
        assert!(class_is(HWND(stand.0 as _), "NodeDeskStand") && !class_is(HWND(stand.0 as _), "Ghost"));
        assert!(!above(HWND::default()));
    }
}
