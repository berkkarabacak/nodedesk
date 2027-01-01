//! Asks Windows for the rights to change something on this PC. Windows then asks the person at this PC.

use crate::place::Trouble;
use crate::rights::person;
use std::path::Path;
use windows::core::{w, Owned, HRESULT, HSTRING, PCWSTR};
use windows::Win32::Foundation::ERROR_CANCELLED;
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

/// Sets up the virtual microphone, see [`crate::cable`]. `program` as in [`change`].
pub fn set_up_cable(program: &Path) -> Result<(), Trouble> {
    run(program, "cable")
}

/// Runs `program`, which is `nodedesk-admin.exe` as it came with NodeDesk, and waits until it is done.
pub fn change(program: &Path, on: bool) -> Result<(), Trouble> {
    if on { run(program, &format!("on {}", person().ok_or(Trouble::Other)?)) } else { run(program, "off") }
}

/// Starts a program of NodeDesk with the rights of an administrator, and waits until it is done. Anything but 0 is a
/// [`Trouble`].
pub fn run(program: &Path, words: &str) -> Result<(), Trouble> {
    let (file, words) = (HSTRING::from(program), HSTRING::from(words));
    let mut what = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(words.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: the texts live until this is over, and the handle is closed when it goes away.
    let code = unsafe {
        ShellExecuteExW(&mut what).map_err(|error| {
            if error.code() == HRESULT::from_win32(ERROR_CANCELLED.0) { Trouble::Refused } else { Trouble::Other }
        })?;
        let running = Owned::new(what.hProcess);
        WaitForSingleObject(*running, INFINITE);
        let mut code = 0;
        GetExitCodeProcess(*running, &mut code).map_err(|_| Trouble::Other)?;
        code
    };
    match code {
        0 => Ok(()),
        3 => Err(Trouble::Account),
        _ => Err(Trouble::Other),
    }
}
