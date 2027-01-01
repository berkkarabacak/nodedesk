//! Whether the PC is locked, and who is signed in.

use windows::core::PWSTR;
use windows::Win32::System::RemoteDesktop::*;

/// What one session of Windows is doing. The one that the monitor shows is called the console.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Nobody is signed in. Windows shows the sign-in screen.
    Nobody,
    /// Somebody is, and the lock screen is in front.
    Locked,
    Open,
}

/// The session that the monitor and the keyboard of this PC belong to now.
pub fn console() -> Option<u32> {
    // SAFETY: only asks.
    Some(unsafe { WTSGetActiveConsoleSessionId() }).filter(|session| *session != u32::MAX)
}

/// The session that this program runs in.
pub fn own() -> Option<u32> {
    let mut session = 0;
    // SAFETY: fills in the number.
    unsafe { ProcessIdToSessionId(std::process::id(), &mut session) }.ok()?;
    Some(session)
}

/// `None` if Windows does not say it. Then nothing may be assumed.
pub fn of(session: u32) -> Option<State> {
    let mut answer = PWSTR::null();
    let mut length = 0;
    // SAFETY: Windows allocates the answer, which is read only if it is long enough, and freed once.
    unsafe {
        WTSQuerySessionInformationW(None, session, WTSSessionInfoEx, &mut answer, &mut length).ok()?;
        let about = answer.0 as *const WTSINFOEXW;
        let long = length as usize >= size_of::<WTSINFOEXW>() && (*about).Level == 1;
        let state = long.then(|| {
            let about = (*about).Data.WTSInfoExLevel1;
            if about.UserName[0] == 0 {
                State::Nobody
            } else if about.SessionFlags == WTS_SESSIONSTATE_LOCK as i32 {
                State::Locked
            } else {
                // Also if it is not known.
                State::Open
            }
        });
        WTSFreeMemory(answer.0.cast());
        state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn somebody_is_signed_in_while_a_test_runs() {
        assert!(matches!(of(own().unwrap()), Some(State::Open | State::Locked)));
        assert_eq!(of(u32::MAX - 7), None);
    }
}
