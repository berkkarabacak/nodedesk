//! Brings the field for the PIN or the password to the sign-in screen.
//!
//! Windows may have chosen the face of the person instead. Behind a closed lid, or with nobody in front of the PC, the
//! camera sees nobody, and then there is no field at all, until somebody opens the "Sign-in options" and picks another
//! way. This does that for whoever looks from elsewhere. It reads which ways there are, and never what is in a field.

use crate::eye::Rule;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::thread::{self, sleep};
use std::time::{Duration, Instant};
use windows::core::{w, Interface, Result, PCWSTR};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::FindWindowW;

const LOOK: Duration = Duration::from_millis(150);
/// The field comes a moment after the rest, and a face is usually known by then.
const PATIENCE: Duration = Duration::from_millis(1200);
/// After that the person does it, if at all.
const END: Duration = Duration::from_secs(6);
/// No answer takes longer, in milliseconds.
const DEADLINE: u32 = 1000;

/// What the sign-in screen calls its parts. It is the same in every language. The long numbers are those that Windows
/// gives to the PIN and to the password.
const OPTIONS: PCWSTR = w!("SignInOptionsLink");
const PIN: PCWSTR = w!("SignInOptionsItem_{D6886603-9D2F-4EB2-B667-1971041FA96B}");
const PASSWORD: PCWSTR = w!("SignInOptionsItem_{60B78E88-EAD8-445C-9CFD-0B87F74EA6CD}");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Wait,
    /// Shows which ways there are.
    Open,
    /// Takes the PIN, or the password if there is no PIN.
    Pick,
    Done,
}

/// `field`: there is one. `ways`: the PIN or the password can be picked. `options`: they can be opened. `opened`: this
/// was done already.
fn next(field: bool, ways: bool, options: bool, opened: bool, waited: Duration) -> Step {
    if field {
        Step::Done
    } else if waited < PATIENCE {
        Step::Wait
    } else if ways {
        Step::Pick
    } else if options && !opened {
        Step::Open
    } else {
        Step::Wait
    }
}

/// Looks after it on a thread of its own, because nobody should wait for that.
pub fn bring(rule: Rule) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, SeqCst) {
        return;
    }
    let begun = thread::Builder::new().name("nodedesk-field".into()).spawn(move || {
        // Without it the person still can do it.
        let _ = look_after(rule);
        BUSY.store(false, SeqCst);
    });
    if begun.is_err() {
        BUSY.store(false, SeqCst);
    }
}

fn look_after(rule: Rule) -> Result<()> {
    // SAFETY: the usual beginning. The thread ends after this.
    let automation: IUIAutomation2 = unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let automation: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        let automation: IUIAutomation2 = automation.cast()?;
        automation.SetConnectionTimeout(DEADLINE)?;
        automation.SetTransactionTimeout(DEADLINE)?;
        automation
    };
    let (begun, mut opened) = (Instant::now(), false);
    while begun.elapsed() < END && rule() {
        // Permission questions have another window, and nothing is picked there.
        // SAFETY: only looks for a window of the desktop that this program belongs to.
        if let Ok(window) = unsafe { FindWindowW(w!("LogonUI Logon Window"), None) } {
            // SAFETY: plain calls.
            let all = unsafe { automation.ElementFromHandle(window)? };
            let field = find(&automation, &all, UIA_IsPasswordPropertyId, &VARIANT::from(true)).is_some();
            let named = |name: PCWSTR| {
                // SAFETY: it is one of the names above.
                let name = unsafe { name.to_string() }.unwrap_or_default();
                find(&automation, &all, UIA_AutomationIdPropertyId, &VARIANT::from(name.as_str()))
            };
            let (way, options) = (named(PIN).or_else(|| named(PASSWORD)), named(OPTIONS));
            match next(field, way.is_some(), options.is_some(), opened, begun.elapsed()) {
                Step::Done => break,
                Step::Wait => {}
                step => {
                    opened = true;
                    if let Some(there) = if step == Step::Pick { way } else { options } {
                        press(&there)?;
                    }
                    if step == Step::Pick {
                        break;
                    }
                }
            }
        }
        sleep(LOOK);
    }
    Ok(())
}

fn find(
    automation: &IUIAutomation,
    all: &IUIAutomationElement,
    what: UIA_PROPERTY_ID,
    value: &VARIANT,
) -> Option<IUIAutomationElement> {
    // SAFETY: plain calls. Nothing found is an error here.
    unsafe { all.FindFirst(TreeScope_Descendants, &automation.CreatePropertyCondition(what, value).ok()?) }.ok()
}

fn press(there: &IUIAutomationElement) -> Result<()> {
    // SAFETY: plain calls.
    unsafe { there.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?.Invoke() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_that_is_there_stays() {
        assert_eq!(next(true, true, true, false, END), Step::Done);
        assert_eq!(next(true, false, false, false, Duration::ZERO), Step::Done);
    }

    #[test]
    fn a_face_gets_its_moment_and_then_the_pin_is_picked() {
        assert_eq!(next(false, false, true, false, Duration::ZERO), Step::Wait);
        assert_eq!(next(false, true, true, false, PATIENCE / 2), Step::Wait);
        assert_eq!(next(false, false, true, false, PATIENCE), Step::Open);
        assert_eq!(next(false, false, true, true, PATIENCE), Step::Wait, "they are opened once");
        assert_eq!(next(false, true, true, true, PATIENCE), Step::Pick);
    }

    #[test]
    fn nothing_is_pressed_where_there_is_nothing() {
        assert_eq!(next(false, false, false, false, END), Step::Wait);
    }
}
