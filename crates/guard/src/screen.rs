//! The virtual screen of this PC. NodeDesk asks for it when no real screen is lit, see `lit` in `crates/night`, and the
//! driver behind it is set up by [`crate::driver`].
//!
//! There is at most one. It goes away when NodeDesk does not need it any more, and a while after NodeDesk is gone.

use nodedesk_night::glass::{program, SCREEN};
use nodedesk_night::lit::SIZE;
use nodedesk_night::talk::{say, Answer, LARGEST_SCREEN};
use std::ffi::c_void;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;
use windows::core::{w, GUID, HRESULT, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Enumeration::Pnp::*;
use windows::Win32::Devices::Properties::*;
use windows::Win32::Foundation::{DEVPROPKEY, GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Ioctl::{FILE_DEVICE_UNKNOWN, FILE_WRITE_ACCESS, METHOD_BUFFERED};
use windows::Win32::System::IO::DeviceIoControl;

/// How the driver finds out which size is wanted, see `driver/screen.cpp`.
const WANTED_SIZE: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x5b0f2d6e_3c57_4e0b_9b4a_6c1d8e7a2f90), pid: 2 };
/// Where the driver listens, and the one thing that it understands.
const DOOR: GUID = GUID::from_u128(0x8d0e5c1b_2a64_4f0d_9e37_51b7c4d2a6f3);
const ALSO: u32 = FILE_DEVICE_UNKNOWN << 16 | FILE_WRITE_ACCESS << 14 | 0x800 << 2 | METHOD_BUFFERED;
/// So long Windows may take to make it.
const PATIENCE: Duration = Duration::from_secs(10);
/// NodeDesk is back by then after an update, and after somebody has signed in. Without a screen Windows would push all
/// windows together.
const GRACE: Duration = Duration::from_secs(60);

struct Kept {
    screen: Option<Screen>,
    /// Counts everybody who wanted it, so that only the last one takes it away.
    turn: u64,
}

static KEPT: Mutex<Kept> = Mutex::new(Kept { screen: None, turn: 0 });

fn kept() -> MutexGuard<'static, Kept> {
    KEPT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Somebody needs the screen until this is dropped.
pub struct Need(u64);

impl Need {
    pub fn new(size: (u32, u32)) -> io::Result<Self> {
        let mut kept = kept();
        match &kept.screen {
            None => kept.screen = Some(Screen::plug_in(size)?),
            // This one it always has.
            Some(_) if size == SIZE => {}
            Some(screen) => screen.also(size)?,
        }
        kept.turn += 1;
        Ok(Self(kept.turn))
    }

    /// A real screen is there again, so nothing has to wait.
    fn end(self) {
        leave(self.0);
        std::mem::forget(self);
    }
}

impl Drop for Need {
    fn drop(&mut self) {
        let turn = self.0;
        thread::spawn(move || {
            thread::sleep(GRACE);
            leave(turn);
        });
    }
}

fn leave(turn: u64) {
    let mut kept = kept();
    let gone = if kept.turn == turn { kept.screen.take() } else { None };
    drop(kept);
    drop(gone);
}

/// Keeps the screen for NodeDesk at the other end. One byte from there says that it is not needed any more.
pub fn serve(mut way: File, size: (u32, u32)) -> io::Result<()> {
    if size.0 > LARGEST_SCREEN || size.1 > LARGEST_SCREEN {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let need = match Need::new(size) {
        Ok(need) => need,
        Err(error) => {
            let driver = program().and_then(|program| fs::read_to_string(program.with_file_name(SCREEN)).ok()).unwrap_or_default();
            return say(&mut way, &Answer::Failed(if driver.is_empty() { error.to_string() } else { driver }));
        }
    };
    say(&mut way, &Answer::Done)?;
    if way.read_exact(&mut [0]).is_ok() {
        need.end();
        say(&mut way, &Answer::Done)?;
    }
    Ok(())
}

/// Windows has the screen until this is dropped, or until the program ends.
struct Screen(HSWDEVICE);

// SAFETY: the handle may be closed on every thread.
unsafe impl Send for Screen {}

impl Screen {
    fn plug_in(size: (u32, u32)) -> io::Result<Self> {
        let wanted = both(size);
        let property = DEVPROPERTY {
            CompKey: DEVPROPCOMPKEY { Key: WANTED_SIZE, Store: DEVPROP_STORE_SYSTEM, LocaleName: PCWSTR::null() },
            Type: DEVPROP_TYPE_UINT64,
            BufferSize: size_of::<u64>() as u32,
            Buffer: (&raw const wanted).cast_mut().cast(),
        };
        // A list of texts, so it ends with two zeros.
        let kind = w!("NodeDeskScreen\0");
        let can = SWDeviceCapabilitiesRemovable.0 | SWDeviceCapabilitiesSilentInstall.0 | SWDeviceCapabilitiesDriverRequired.0;
        let about = SW_DEVICE_CREATE_INFO {
            cbSize: size_of::<SW_DEVICE_CREATE_INFO>() as u32,
            pszInstanceId: w!("0"),
            pszzHardwareIds: kind,
            pszzCompatibleIds: kind,
            CapabilityFlags: can as u32,
            pszDeviceDescription: w!("NodeDesk virtual screen"),
            ..Default::default()
        };
        let (tell, told) = sync_channel(1);
        // It stays for ever, because Windows may answer too late.
        let tell: *mut SyncSender<HRESULT> = Box::into_raw(Box::new(tell));
        // SAFETY: Windows copies everything before this returns, and the sender stays.
        let screen = Self(unsafe {
            SwDeviceCreate(w!("NodeDesk"), w!("HTREE\\ROOT\\0"), &about, Some(&[property]), Some(made), Some(tell.cast()))?
        });
        told.recv_timeout(PATIENCE).map_err(|_| io::ErrorKind::TimedOut)?.ok()?;
        Ok(screen)
    }
}

impl Screen {
    /// It can have this size too. If that is new, Windows sees it being plugged in again.
    fn also(&self, size: (u32, u32)) -> io::Result<()> {
        let place = door()?;
        let wanted = both(size);
        // SAFETY: everything lives longer than the calls, and the door is closed by `File`.
        unsafe {
            let access = (GENERIC_READ | GENERIC_WRITE).0;
            let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
            let door = CreateFileW(PCWSTR(place.as_ptr()), access, share, None, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, None)?;
            let door = File::from_raw_handle(door.0);
            let way = HANDLE(door.as_raw_handle());
            DeviceIoControl(way, ALSO, Some((&raw const wanted).cast()), size_of::<u64>() as u32, None, 0, None, None)?;
        }
        Ok(())
    }
}

/// The way to the driver.
fn door() -> io::Result<Vec<u16>> {
    let mut list = [0; 1024];
    // SAFETY: Windows fills in no more than there is room for.
    let answer = unsafe { CM_Get_Device_Interface_ListW(&DOOR, PCWSTR::null(), &mut list, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) };
    // The names come one after the other, each with a zero at its end.
    let first: Vec<u16> = list.iter().copied().take_while(|letter| *letter != 0).chain([0]).collect();
    if answer == CR_SUCCESS && first.len() > 1 { Ok(first) } else { Err(io::ErrorKind::NotFound.into()) }
}

fn both((width, height): (u32, u32)) -> u64 {
    u64::from(width) << 32 | u64::from(height)
}

unsafe extern "system" fn made(_device: HSWDEVICE, result: HRESULT, tell: *const c_void, _name: PCWSTR) {
    // SAFETY: this is the sender from above.
    unsafe { &*tell.cast::<SyncSender<HRESULT>>() }.try_send(result).ok();
}

impl Drop for Screen {
    fn drop(&mut self) {
        // SAFETY: closed once.
        unsafe { SwDeviceClose(self.0) };
    }
}
