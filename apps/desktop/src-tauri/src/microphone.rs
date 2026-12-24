//! The microphone that is set as the default in Windows, for voice control.
//! It is open only while a [`Capture`] exists, and that stays on one thread.

use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::{self, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

// The voice helper expects signed 16-bit little-endian mono sound in pieces of 20 ms.
const RATE: u32 = 16_000;
const MAX_FRAME: usize = RATE as usize / 50 * 2;
const SLOTS: usize = 4;
const STALLED: Duration = Duration::from_secs(3);
const NO_MIC: &str = "Check your default recording device and allow microphone access for desktop apps in Windows.";

type Handle = *mut c_void;
const CALLBACK_FUNCTION: u32 = 0x0003_0000;
const WIM_DATA: u32 = 0x03c0;
const PREFERRED_GET: u32 = 0x2015; // DRVM_MAPPER_PREFERRED_GET
const HEADER_SIZE: u32 = size_of::<Header>() as u32;

#[repr(C, packed(2))]
struct Format {
    encoding: u16,
    channels: u16,
    rate: u32,
    bytes_per_sec: u32,
    block_align: u16,
    bits_per_sample: u16,
    extra: u16,
}

const PCM: Format = Format {
    encoding: 1, // WAVE_FORMAT_PCM
    channels: 1,
    rate: RATE,
    bytes_per_sec: RATE * 2,
    block_align: 2,
    bits_per_sample: 16,
    extra: 0,
};

#[repr(C)]
#[derive(Default)]
struct Header {
    data: *mut u8,
    length: u32,
    recorded: u32,
    user: usize,
    flags: u32,
    loops: u32,
    next: *mut Header,
    reserved: usize,
}

#[link(name = "winmm")]
unsafe extern "system" {
    fn waveInMessage(h: Handle, message: u32, arg1: usize, arg2: usize) -> u32;
    fn waveInOpen(h: *mut Handle, id: u32, fmt: *const Format, cb: usize, user: usize, flags: u32) -> u32;
    fn waveInPrepareHeader(h: Handle, header: *mut Header, len: u32) -> u32;
    fn waveInAddBuffer(h: Handle, header: *mut Header, len: u32) -> u32;
    fn waveInStart(h: Handle) -> u32;
    fn waveInReset(h: Handle) -> u32;
    fn waveInUnprepareHeader(h: Handle, header: *mut Header, len: u32) -> u32;
    fn waveInClose(h: Handle) -> u32;
}

fn default_input() -> Result<u32, String> {
    let mut device = u32::MAX;
    let mut flags = 0_u32;
    // SAFETY: the mapper query takes two writable DWORDs. Resolve a specific
    // input so a format error cannot make Windows try a different microphone.
    let result = unsafe {
        waveInMessage(
            u32::MAX as usize as Handle,
            PREFERRED_GET,
            ptr::addr_of_mut!(device) as usize,
            ptr::addr_of_mut!(flags) as usize,
        )
    };
    if result != 0 || device == u32::MAX {
        return Err(NO_MIC.into());
    }
    Ok(device)
}

// The header is the first field so the pointer that Windows returns also
// identifies the slot. The callback never calls back into Windows.
#[repr(C)]
struct Slot {
    header: Header,
    samples: [u8; MAX_FRAME],
    returned: AtomicBool,
}

unsafe extern "system" fn completed(_: Handle, msg: u32, _: usize, arg: usize, _: usize) {
    if msg == WIM_DATA && arg != 0 {
        // SAFETY: only prepared slots belonging to this capture are enqueued.
        // This store is the last access before ownership returns to the worker.
        unsafe { (*(arg as *const Slot)).returned.store(true, Ordering::Release) };
    }
}

pub struct Capture {
    handle: Handle,
    slots: Vec<*mut Slot>,
    index: usize,
    last_progress: Instant,
}

impl Capture {
    pub fn start() -> Result<Self, String> {
        let mut handle = null_mut();
        let cb = completed as *const () as usize;
        // SAFETY: PCM is a valid WAVEFORMATEX and the callback has the expected ABI.
        let result = unsafe { waveInOpen(&mut handle, default_input()?, &PCM, cb, 0, CALLBACK_FUNCTION) };
        if result != 0 || handle.is_null() {
            return Err(NO_MIC.into());
        }
        let mut capture =
            Self { handle, slots: Vec::with_capacity(SLOTS), index: 0, last_progress: Instant::now() };
        for _ in 0..SLOTS {
            capture.prepare()?;
        }
        for _ in 0..SLOTS {
            capture.enqueue()?;
        }
        // SAFETY: all buffers have been prepared and queued.
        if unsafe { waveInStart(capture.handle) } != 0 {
            return Err(NO_MIC.into());
        }
        Ok(capture)
    }

    fn prepare(&mut self) -> Result<(), String> {
        let slot = Box::into_raw(Box::new(Slot {
            header: Header { length: MAX_FRAME as u32, ..Header::default() },
            samples: [0; MAX_FRAME],
            returned: AtomicBool::new(true),
        }));
        // SAFETY: the raw Box has a stable address. The driver receives one
        // initialized WAVEHDR pointing at a lifetime-matched sample array.
        let result = unsafe {
            let header = slot.cast::<Header>();
            (*header).data = ptr::addr_of_mut!((*slot).samples).cast::<u8>();
            waveInPrepareHeader(self.handle, header, HEADER_SIZE)
        };
        if result != 0 {
            // SAFETY: a failed preparation does not enqueue or retain the slot.
            unsafe { drop(Box::from_raw(slot)) };
            return Err("Windows could not prepare the voice buffers.".into());
        }
        self.slots.push(slot);
        Ok(())
    }

    /// The slot that Windows fills next, once it is back.
    fn returned(&self) -> Result<Option<*mut Slot>, String> {
        let Some(&slot) = self.slots.get(self.index) else { return Ok(None) };
        // SAFETY: the allocation stays live as long as the capture. While
        // queued, only this atomic field can be read by the worker.
        if unsafe { (*slot).returned.load(Ordering::Acquire) } {
            return Ok(Some(slot));
        }
        if self.last_progress.elapsed() > STALLED {
            return Err("The voice device stopped responding. Check it and reconnect.".into());
        }
        Ok(None)
    }

    fn enqueue(&mut self) -> Result<(), String> {
        let Some(&slot) = self.slots.get(self.index) else { return Ok(()) };
        // SAFETY: a slot is submitted only on first use or after completion.
        // A successful submission hands the entire header and samples to Windows.
        let result = unsafe {
            (*slot).returned.store(false, Ordering::Relaxed);
            waveInAddBuffer(self.handle, slot.cast::<Header>(), HEADER_SIZE)
        };
        if result != 0 {
            // SAFETY: a failed submission leaves this slot with the caller.
            unsafe { (*slot).returned.store(true, Ordering::Release) };
            return Err("Windows rejected a voice buffer. Reconnect the audio device.".into());
        }
        self.index = (self.index + 1) % SLOTS;
        self.last_progress = Instant::now();
        Ok(())
    }

    /// The next 20 ms, if they are complete.
    pub fn poll(&mut self) -> Result<Option<Vec<u8>>, String> {
        let Some(slot) = self.returned()? else { return Ok(None) };
        // SAFETY: the completed input buffer belongs to the worker again.
        // Copy only recorded samples and pad a short buffer with silence.
        let bytes = unsafe { (*slot).header.recorded as usize };
        if bytes == 0 || bytes > MAX_FRAME || !bytes.is_multiple_of(2) {
            return Err("The default microphone returned invalid audio.".into());
        }
        let mut data = vec![0_u8; MAX_FRAME];
        unsafe {
            ptr::copy_nonoverlapping((*slot).header.data, data.as_mut_ptr(), bytes);
            (*slot).header.recorded = 0;
        }
        self.enqueue()?;
        Ok(Some(data))
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        // SAFETY: reset stops recording at once and hands pending headers back
        // via the completion callback. No new buffers are queued.
        unsafe { waveInReset(self.handle) };
        let deadline = Instant::now() + Duration::from_millis(50);
        for slot in self.slots.drain(..) {
            // SAFETY: only free after both the callback and unprepare succeed.
            // If a broken driver retains a pointer, keep that allocation alive
            // rather than risking a late callback into freed memory.
            unsafe {
                while !(*slot).returned.load(Ordering::Acquire) && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(1));
                }
                if (*slot).returned.load(Ordering::Acquire)
                    && waveInUnprepareHeader(self.handle, slot.cast::<Header>(), HEADER_SIZE) == 0
                {
                    drop(Box::from_raw(slot));
                }
            }
        }
        // SAFETY: this capture owns exactly one device handle.
        unsafe { waveInClose(self.handle) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structures_and_pieces_have_the_size_that_windows_expects() {
        assert_eq!(size_of::<Format>(), 18);
        assert_eq!(size_of::<Header>(), 48);
        assert_eq!(MAX_FRAME, 640);
    }

    #[test]
    fn callback_returns_only_completed_frames() {
        let slot =
            Slot { header: Header::default(), samples: [0; MAX_FRAME], returned: AtomicBool::new(false) };
        let addr = ptr::addr_of!(slot) as usize;
        // SAFETY: this test substitutes a live slot for a buffer owned by Windows.
        unsafe { completed(null_mut(), 0, 0, addr, 0) };
        assert!(!slot.returned.load(Ordering::Acquire));
        unsafe { completed(null_mut(), WIM_DATA, 0, addr, 0) };
        assert!(slot.returned.load(Ordering::Acquire));
    }
}
