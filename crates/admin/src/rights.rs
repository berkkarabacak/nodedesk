//! Who a program runs for, and with which rights. Also what it takes to get more.

use std::ffi::c_void;
use windows::core::{w, Owned, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::*;
use windows::Win32::System::Pipes::ImpersonateNamedPipeClient;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;

/// The rights of an administrator, see [`level`].
pub const ADMIN: u32 = 0x3000;

/// How many rights a program has: 0x1000 few, 0x2000 the usual ones, 0x3000 those of an administrator. `None` if this
/// program may not know.
pub fn level(program: u32) -> Option<u32> {
    ask(program, TokenIntegrityLevel, |answer| {
        // SAFETY: Windows has filled in this structure, and what it points to lies inside of the answer.
        unsafe {
            let sid = (*answer.cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid;
            let parts = *GetSidSubAuthorityCount(sid);
            Some(*GetSidSubAuthority(sid, u32::from(parts.checked_sub(1)?)))
        }
    })
}

/// The name that Windows gives the person this program runs for, such as `S-1-5-21-…`.
pub fn person() -> Option<String> {
    // SAFETY: the handle is closed when it goes away.
    let token = unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        Owned::new(token)
    };
    name(*token)
}

/// The same for whoever is at the other end of this pipe. Something must have been read from it before.
pub fn person_at(pipe: HANDLE) -> Option<String> {
    let mut token = HANDLE::default();
    // SAFETY: this thread is the other one only while it asks who that is. If it could not be itself again, everything
    // after this would be done as somebody else.
    unsafe {
        ImpersonateNamedPipeClient(pipe).ok()?;
        let open = OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, true, &mut token);
        if RevertToSelf().is_err() {
            std::process::abort();
        }
        open.ok()?;
        name(*Owned::new(token))
    }
}

fn name(token: HANDLE) -> Option<String> {
    ask_token(token, TokenUser, |answer| {
        let mut text = PWSTR::null();
        // SAFETY: as above. The text is copied before it goes away.
        unsafe {
            ConvertSidToStringSidW((*answer.cast::<TOKEN_USER>()).User.Sid, &mut text).ok()?;
            let person = text.to_string().ok();
            LocalFree(Some(HLOCAL(text.0.cast())));
            person
        }
    })
}

/// What happens when this program asks for the rights of an administrator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Approval {
    /// Windows says yes without a question, because somebody has set up this PC like that.
    Silent,
    /// Windows asks the person, who only has to press "Yes".
    Asks,
    /// This account is no administrator. Another one could approve it, but that would not help.
    Never,
}

pub fn approval() -> Approval {
    let kind = ask(std::process::id(), TokenElevationType, |answer| {
        // SAFETY: Windows has filled in this number.
        Some(unsafe { *answer.cast::<TOKEN_ELEVATION_TYPE>() })
    });
    let more = level(std::process::id()).is_some_and(|level| level >= ADMIN);
    // An administrator who usually works with fewer rights.
    let could = kind == Some(TokenElevationTypeLimited);
    if more || could && policy(w!("ConsentPromptBehaviorAdmin")) == Some(0) {
        Approval::Silent
    } else if could {
        Approval::Asks
    } else {
        Approval::Never
    }
}

/// A rule of this PC about approvals.
fn policy(name: PCWSTR) -> Option<u32> {
    let (mut value, mut length) = (0u32, size_of::<u32>() as u32);
    let place = w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System");
    // SAFETY: at most the four bytes of the number are written.
    let found = unsafe {
        let to: *mut u32 = &mut value;
        RegGetValueW(HKEY_LOCAL_MACHINE, place, name, RRF_RT_REG_DWORD, None, Some(to.cast()), Some(&mut length))
    };
    found.is_ok().then_some(value)
}

fn ask<T>(program: u32, what: TOKEN_INFORMATION_CLASS, read: impl Fn(*const c_void) -> Option<T>) -> Option<T> {
    let mut token = HANDLE::default();
    // SAFETY: both handles are closed when they go away.
    let token = unsafe {
        let process = Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, program).ok()?);
        OpenProcessToken(*process, TOKEN_QUERY, &mut token).ok()?;
        Owned::new(token)
    };
    ask_token(*token, what, read)
}

fn ask_token<T>(token: HANDLE, what: TOKEN_INFORMATION_CLASS, read: impl Fn(*const c_void) -> Option<T>) -> Option<T> {
    // Large enough for the longest answer, and arranged as Windows expects it.
    let mut answer = [0u64; 16];
    let mut length = 0;
    // SAFETY: the size says how much may be written.
    unsafe {
        let to: *mut c_void = answer.as_mut_ptr().cast();
        GetTokenInformation(token, what, Some(to), size_of_val(&answer) as u32, &mut length).ok()?;
    }
    read(answer.as_ptr().cast())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_has_all_rights_already_is_not_asked() {
        let more = level(std::process::id()).unwrap() >= ADMIN;
        assert!(!more || approval() == Approval::Silent);
        assert_eq!(policy(w!("NodeDeskHasNoSuchRule")), None);
    }

    #[test]
    fn a_program_knows_its_rights_and_its_person() {
        let own = level(std::process::id()).unwrap();
        assert!((0x1000..=0x4000).contains(&own), "{own:x}");
        // The idle process belongs to Windows alone.
        assert_eq!(level(0), None);
        assert!(person().unwrap().starts_with("S-1-5-"));
    }
}
