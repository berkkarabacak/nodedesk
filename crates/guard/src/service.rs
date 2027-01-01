//! What Windows wants from a service.

use crate::door;
use std::io;
use std::sync::OnceLock;
use windows::core::{w, PWSTR};
use windows::Win32::System::Services::*;

pub const NAME: windows::core::PCWSTR = w!("NodeDeskGuard");

/// How this program tells Windows what it is doing.
static TELL: OnceLock<Status> = OnceLock::new();

struct Status(SERVICE_STATUS_HANDLE);

// SAFETY: this is only a number, and Windows takes it from every thread.
unsafe impl Send for Status {}
// SAFETY: as above.
unsafe impl Sync for Status {}

/// Returns when the service has ended.
pub fn run() -> io::Result<()> {
    let table = [
        SERVICE_TABLE_ENTRYW { lpServiceName: PWSTR(NAME.0.cast_mut()), lpServiceProc: Some(begin) },
        SERVICE_TABLE_ENTRYW::default(),
    ];
    // SAFETY: the table ends with an empty entry and lives until this returns.
    Ok(unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) }?)
}

extern "system" fn begin(_count: u32, _words: *mut PWSTR) {
    // SAFETY: the function lives as long as the program.
    let Ok(handle) = (unsafe { RegisterServiceCtrlHandlerExW(NAME, Some(hear), None) }) else { return };
    TELL.get_or_init(|| Status(handle));
    tell(SERVICE_RUNNING);
    let ended = door::serve();
    // Windows starts it again after an error.
    if ended.is_err() {
        std::process::exit(1);
    }
    tell(SERVICE_STOPPED);
}

extern "system" fn hear(order: u32, _kind: u32, _data: *mut core::ffi::c_void, _own: *mut core::ffi::c_void) -> u32 {
    if order == SERVICE_CONTROL_STOP || order == SERVICE_CONTROL_SHUTDOWN {
        // Every child ends with this program, see `child`.
        tell(SERVICE_STOPPED);
        std::process::exit(0);
    }
    0
}

fn tell(state: SERVICE_STATUS_CURRENT_STATE) {
    let Some(Status(handle)) = TELL.get() else { return };
    let status = SERVICE_STATUS {
        dwServiceType: SERVICE_WIN32_OWN_PROCESS,
        dwCurrentState: state,
        dwControlsAccepted: if state == SERVICE_RUNNING { SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN } else { 0 },
        ..Default::default()
    };
    // SAFETY: the handle stays valid as long as the program runs. If it fails, Windows notices by itself.
    unsafe { SetServiceStatus(*handle, &status) }.ok();
}
