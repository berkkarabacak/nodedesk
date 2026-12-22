//! Session-scoped WinMM audio. The controller reads the Windows default input.
//! The host writes only to the standard VB-CABLE playback pin. Neither endpoint
//! changes any system defaults. Each stream stays on its owning worker thread.

use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::{self, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

// Wire format: signed 16-bit little-endian mono PCM, 16 kHz, 20 ms per frame.
const RATE: u32 = 16_000;
pub(super) const MAX_FRAME: usize = RATE as usize / 50 * 2;
const _: () = assert!(MAX_FRAME == super::wire::PCM_BYTES);
const SLOTS: usize = 4;
const STALLED: Duration = Duration::from_secs(3);
const NO_MIC: &str = "Check your default recording device and allow microphone access for desktop apps in Windows.";
const NO_CABLE: &str = "The virtual cable is unavailable. Reconnect using Windows Remote Desktop to forward your microphone.";

type Handle = *mut c_void;
const CALLBACK_FUNCTION: u32 = 0x0003_0000;
const WIM_DATA: u32 = 0x03c0;
const WOM_DONE: u32 = 0x03bd;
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

// WAVEINCAPSW is the common prefix of WAVEOUTCAPSW.
#[repr(C)]
#[derive(Default)]
struct InputCaps {
    manufacturer: u16,
    product: u16,
    version: u32,
    name: [u16; 32],
    formats: u32,
    channels: u16,
    reserved: u16,
}

#[repr(C)]
#[derive(Default)]
struct OutputCaps {
    common: InputCaps,
    support: u32,
}

#[link(name = "winmm")]
unsafe extern "system" {
    fn waveInMessage(h: Handle, message: u32, arg1: usize, arg2: usize) -> u32;
    fn waveInGetNumDevs() -> u32;
    fn waveOutGetNumDevs() -> u32;
    fn waveInGetDevCapsW(id: usize, caps: *mut InputCaps, len: u32) -> u32;
    fn waveOutGetDevCapsW(id: usize, caps: *mut OutputCaps, len: u32) -> u32;
    fn waveInOpen(h: *mut Handle, id: u32, fmt: *const Format, cb: usize, user: usize, flags: u32) -> u32;
    fn waveOutOpen(h: *mut Handle, id: u32, fmt: *const Format, cb: usize, user: usize, flags: u32) -> u32;
    fn waveInPrepareHeader(h: Handle, header: *mut Header, len: u32) -> u32;
    fn waveOutPrepareHeader(h: Handle, header: *mut Header, len: u32) -> u32;
    fn waveInAddBuffer(h: Handle, header: *mut Header, len: u32) -> u32;
    fn waveOutWrite(h: Handle, header: *mut Header, len: u32) -> u32;
    fn waveInStart(h: Handle) -> u32;
    fn waveInReset(h: Handle) -> u32;
    fn waveOutReset(h: Handle) -> u32;
    fn waveInUnprepareHeader(h: Handle, header: *mut Header, len: u32) -> u32;
    fn waveOutUnprepareHeader(h: Handle, header: *mut Header, len: u32) -> u32;
    fn waveInClose(h: Handle) -> u32;
    fn waveOutClose(h: Handle) -> u32;
}

fn default_input() -> Result<u32, String> {
    let mut device = u32::MAX;
    let mut flags = 0_u32;
    // SAFETY: the mapper query takes two writable DWORDs. Resolve a specific
    // input so a format error cannot make WinMM try a different microphone.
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

fn name(caps: &InputCaps) -> String {
    let len = caps.name.iter().position(|&c| c == 0).unwrap_or(caps.name.len());
    String::from_utf16_lossy(&caps.name[..len])
}

fn output_name(id_or_handle: usize) -> Option<String> {
    let mut caps = OutputCaps::default();
    // SAFETY: waveOutGetDevCapsW accepts a numeric device ID or open handle.
    let result = unsafe { waveOutGetDevCapsW(id_or_handle, &mut caps, size_of::<OutputCaps>() as u32) };
    (result == 0).then(|| name(&caps.common))
}

// WinMM exposes at most 31 UTF-16 code units plus the terminating NUL. Require
// the complete available endpoint name, including the driver name. Deliberately
// exclude generic "cable" matches, renamed endpoints and the separate 16ch pin.
fn cable_pin(actual: &str, expected: &str) -> bool {
    actual.eq_ignore_ascii_case(expected)
        || expected.get(..31).is_some_and(|s| actual.eq_ignore_ascii_case(s))
}

const RENDER: &str = "CABLE Input (VB-Audio Virtual Cable)";
const RECORD: &str = "CABLE Output (VB-Audio Virtual Cable)";

fn cable_id() -> Option<u32> {
    // SAFETY: endpoint enumeration needs no handles or application buffers.
    let (outputs, inputs) = unsafe { (waveOutGetNumDevs(), waveInGetNumDevs()) };
    let mut matches = (0..outputs).filter(|&id| {
        output_name(id as usize).is_some_and(|s| cable_pin(&s, RENDER))
    });
    let device = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    // Require the corresponding recording endpoint but never open it here.
    let visible = (0..inputs).any(|id| {
        let mut caps = InputCaps::default();
        // SAFETY: caps is writable for exactly the requested number of bytes.
        let result = unsafe { waveInGetDevCapsW(id as usize, &mut caps, size_of::<InputCaps>() as u32) };
        result == 0 && cable_pin(&name(&caps), RECORD)
    });
    visible.then_some(device)
}

pub(super) fn available() -> bool {
    cable_id().is_some()
}

// The header is the first field so the completed WAVEHDR pointer returned by
// WinMM also identifies the slot. The callback never calls back into WinMM.
#[repr(C)]
struct Slot {
    header: Header,
    samples: [u8; MAX_FRAME],
    returned: AtomicBool,
}

unsafe extern "system" fn completed(_: Handle, msg: u32, _: usize, arg: usize, _: usize) {
    if matches!(msg, WIM_DATA | WOM_DONE) && arg != 0 {
        // SAFETY: only prepared slots belonging to this stream are enqueued.
        // This store is the last access before ownership returns to the worker.
        unsafe { (*(arg as *const Slot)).returned.store(true, Ordering::Release) };
    }
}

#[derive(Clone, Copy)]
enum Side {
    Capture,
    Playback,
}

struct Stream {
    handle: Handle,
    side: Side,
    slots: Vec<*mut Slot>,
    index: usize,
    last_progress: Instant,
}

impl Stream {
    fn open(side: Side) -> Result<Self, String> {
        let mut handle = null_mut();
        let cb = completed as *const () as usize;
        // SAFETY: PCM is a valid WAVEFORMATEX. Both callbacks have the same
        // ABI. Playback is never opened with WAVE_MAPPER or a default fallback.
        let result = unsafe {
            match side {
                Side::Capture => waveInOpen(&mut handle, default_input()?, &PCM, cb, 0, CALLBACK_FUNCTION),
                Side::Playback => {
                    let id = cable_id().ok_or(NO_CABLE)?;
                    waveOutOpen(&mut handle, id, &PCM, cb, 0, CALLBACK_FUNCTION)
                }
            }
        };
        if result != 0 || handle.is_null() {
            return Err(match side {
                Side::Capture => NO_MIC.into(),
                Side::Playback => NO_CABLE.into(),
            });
        }
        let mut stream = Self {
            handle,
            side,
            slots: Vec::with_capacity(SLOTS),
            index: 0,
            last_progress: Instant::now(),
        };
        // Re-check the actual open handle before playing even one sample.
        // Numeric device IDs can change between enumeration and opening.
        if matches!(side, Side::Playback)
            && !output_name(handle as usize).is_some_and(|n| cable_pin(&n, RENDER))
        {
            return Err(NO_CABLE.into());
        }
        for _ in 0..SLOTS {
            stream.prepare()?;
        }
        Ok(stream)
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
            match self.side {
                Side::Capture => waveInPrepareHeader(self.handle, header, HEADER_SIZE),
                Side::Playback => waveOutPrepareHeader(self.handle, header, HEADER_SIZE),
            }
        };
        if result != 0 {
            // SAFETY: a failed preparation does not enqueue or retain the slot.
            unsafe { drop(Box::from_raw(slot)) };
            return Err("Windows could not prepare the voice buffers.".into());
        }
        self.slots.push(slot);
        Ok(())
    }

    fn ready(&self) -> Result<bool, String> {
        // SAFETY: the allocation stays live throughout the stream. While
        // queued, only this atomic field can be read by the worker.
        let returned = unsafe { (*self.slots[self.index]).returned.load(Ordering::Acquire) };
        if !returned && self.last_progress.elapsed() > STALLED {
            return Err("The voice device stopped responding. Check it and reconnect.".into());
        }
        Ok(returned)
    }

    fn enqueue(&mut self) -> Result<(), String> {
        let slot = self.slots[self.index];
        // SAFETY: a slot is submitted only on first use or after completion.
        // A successful submission hands the entire header and samples to WinMM.
        let result = unsafe {
            (*slot).returned.store(false, Ordering::Relaxed);
            let header = slot.cast::<Header>();
            match self.side {
                Side::Capture => waveInAddBuffer(self.handle, header, HEADER_SIZE),
                Side::Playback => waveOutWrite(self.handle, header, HEADER_SIZE),
            }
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
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: reset stops recording/playback immediately and hands pending
        // headers back via the completion callback. No new buffers are queued.
        unsafe {
            match self.side {
                Side::Capture => waveInReset(self.handle),
                Side::Playback => waveOutReset(self.handle),
            };
        }
        let deadline = Instant::now() + Duration::from_millis(50);
        for slot in self.slots.drain(..) {
            // SAFETY: only free after both the callback and unprepare succeed.
            // If a broken driver retains a pointer, keep that allocation alive
            // rather than risking a late callback into freed memory.
            unsafe {
                while !(*slot).returned.load(Ordering::Acquire) && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(1));
                }
                if !(*slot).returned.load(Ordering::Acquire) {
                    continue;
                }
                let header = slot.cast::<Header>();
                let result = match self.side {
                    Side::Capture => waveInUnprepareHeader(self.handle, header, HEADER_SIZE),
                    Side::Playback => waveOutUnprepareHeader(self.handle, header, HEADER_SIZE),
                };
                if result == 0 {
                    drop(Box::from_raw(slot));
                }
            }
        }
        // SAFETY: this stream owns exactly one matching device handle.
        unsafe {
            match self.side {
                Side::Capture => waveInClose(self.handle),
                Side::Playback => waveOutClose(self.handle),
            };
        }
    }
}

pub(crate) struct Capture(Stream);

impl Capture {
    pub(crate) fn start() -> Result<Self, String> {
        let mut stream = Stream::open(Side::Capture)?;
        for _ in 0..SLOTS {
            stream.enqueue()?;
        }
        // SAFETY: all capture buffers have been prepared and queued.
        if unsafe { waveInStart(stream.handle) } != 0 {
            return Err(NO_MIC.into());
        }
        Ok(Self(stream))
    }

    pub(crate) fn poll(&mut self) -> Result<Option<Vec<u8>>, String> {
        if !self.0.ready()? {
            return Ok(None);
        }
        let slot = self.0.slots[self.0.index];
        // SAFETY: ready() acquired ownership of the completed input buffer.
        // Copy only initialized samples and pad a short buffer with silence.
        let bytes = unsafe { (*slot).header.recorded as usize };
        if bytes == 0 || bytes > MAX_FRAME || !bytes.is_multiple_of(2) {
            return Err("The default microphone returned invalid audio.".into());
        }
        let mut data = vec![0_u8; MAX_FRAME];
        unsafe {
            ptr::copy_nonoverlapping((*slot).header.data, data.as_mut_ptr(), bytes);
            (*slot).header.recorded = 0;
        }
        self.0.enqueue()?;
        Ok(Some(data))
    }
}

pub(super) struct Playback(Stream);

impl Playback {
    pub(super) fn start() -> Result<Self, String> {
        Stream::open(Side::Playback).map(Self)
    }

    pub(super) fn play(&mut self, data: &[u8]) -> Result<(), String> {
        if data.len() != MAX_FRAME {
            return Err("Invalid voice frame size.".into());
        }
        if !self.0.ready()? {
            // Bounded latency during network bursts. Never wait on playback.
            return Ok(());
        }
        let slot = self.0.slots[self.0.index];
        // SAFETY: this is a returned, fixed-size slot with no external writers.
        unsafe { ptr::copy_nonoverlapping(data.as_ptr(), (*slot).header.data, MAX_FRAME) };
        self.0.enqueue()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn winmm_layout_and_pcm_packet_size() {
        assert_eq!(size_of::<Format>(), 18);
        assert_eq!(size_of::<InputCaps>(), 80);
        assert_eq!(size_of::<OutputCaps>(), 84);
        assert_eq!(size_of::<Header>(), if cfg!(target_pointer_width = "64") { 48 } else { 32 });
        assert_eq!(MAX_FRAME, 640);
        let sample = (-1234_i16).to_le_bytes();
        let packet = sample.repeat(MAX_FRAME / 2);
        assert_eq!(packet.len(), MAX_FRAME);
        assert!(packet.as_chunks::<2>().0.iter().all(|s| i16::from_le_bytes(*s) == -1234));
    }

    #[test]
    fn only_standard_cable_pins_match() {
        assert!(cable_pin(RENDER, RENDER));
        assert!(cable_pin("CABLE Input (VB-Audio Virtual C", RENDER));
        assert!(cable_pin("CABLE Output (VB-Audio Virtual ", RECORD));
        for other in ["", "Speakers", RECORD, "CABLE Input", "CABLE In 16ch (VB-Audio Virtual Cable)",
            "CABLE Input (Built-in Audio)", "Speakers (VB-Audio Virtual Cable)"] {
            assert!(!cable_pin(other, RENDER));
        }
    }

    #[test]
    #[ignore = "expects a disposable Windows runner without VB-CABLE"]
    fn disposable_windows_never_falls_back_to_speakers() {
        assert_eq!(std::env::var("GITHUB_ACTIONS").as_deref(), Ok("true"));
        assert_eq!(std::env::var("RUNNER_ENVIRONMENT").as_deref(), Ok("github-hosted"));
        assert!(!available());
        assert!(Playback::start().is_err());
    }

    #[test]
    fn callback_returns_only_completed_frames() {
        let slot = Slot {
            header: Header::default(),
            samples: [0; MAX_FRAME],
            returned: AtomicBool::new(false),
        };
        let addr = ptr::addr_of!(slot) as usize;
        // SAFETY: this test substitutes a live slot for a WinMM-owned buffer.
        unsafe { completed(null_mut(), 0, 0, addr, 0) };
        assert!(!slot.returned.load(Ordering::Acquire));
        unsafe { completed(null_mut(), WIM_DATA, 0, addr, 0) };
        assert!(slot.returned.load(Ordering::Acquire));
        slot.returned.store(false, Ordering::Release);
        unsafe { completed(null_mut(), WOM_DONE, 0, addr, 0) };
        assert!(slot.returned.load(Ordering::Acquire));
    }
}
