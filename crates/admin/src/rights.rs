//! Who a program runs for, and with which rights.

use std::ffi::c_void;
use windows::core::{Owned, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::*;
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
    person_of(std::process::id())
}

/// The same for another program.
pub fn person_of(program: u32) -> Option<String> {
    ask(program, TokenUser, |answer| {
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

fn ask<T>(program: u32, what: TOKEN_INFORMATION_CLASS, read: impl Fn(*const c_void) -> Option<T>) -> Option<T> {
    // Large enough for the longest answer, and arranged as Windows expects it.
    let mut answer = [0u64; 16];
    let mut length = 0;
    // SAFETY: both handles are closed when they go away. The size says how much may be written.
    unsafe {
        let process = Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, program).ok()?);
        let mut token = HANDLE::default();
        OpenProcessToken(*process, TOKEN_QUERY, &mut token).ok()?;
        let token = Owned::new(token);
        let to: *mut c_void = answer.as_mut_ptr().cast();
        GetTokenInformation(*token, what, Some(to), size_of_val(&answer) as u32, &mut length).ok()?;
    }
    read(answer.as_ptr().cast())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_knows_its_rights_and_its_person() {
        let own = level(std::process::id()).unwrap();
        assert!((0x1000..=0x4000).contains(&own), "{own:x}");
        // The idle process belongs to Windows alone.
        assert_eq!(level(0), None);
        assert!(person().unwrap().starts_with("S-1-5-"));
    }
}
