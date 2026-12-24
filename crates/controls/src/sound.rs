//! What the PC plays, as AAC.

use data_encoding::BASE64;
use nodedesk_wire::{SoundFormat, SoundPacket};
use std::collections::VecDeque;
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{implement, Error, Owned, Result as Answer, PCWSTR};
use windows::Win32::Foundation::{ERROR_NOT_FOUND, HANDLE, PROPERTYKEY};
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

const RATE: u32 = 48_000;
const CHANNELS: u32 = 2;

/// Stays on the thread that opened it.
pub struct Sound {
    listener: Listener,
    cutter: Cutter,
    encoder: Encoder,
    // The last one, because the others need it while they are dropped.
    _windows: Windows,
}

impl Sound {
    /// Listens to the current output device. The PC keeps playing as usual.
    pub fn open() -> Result<Self, String> {
        let windows = Windows::start().map_err(say)?;
        let encoder = Encoder::new().map_err(|_| "This Windows has no sound encoder.")?;
        let listener = Listener::new().map_err(say)?;
        Ok(Self { cutter: Cutter::new(listener.period), listener, encoder, _windows: windows })
    }

    pub fn format(&self) -> SoundFormat {
        SoundFormat { rate: RATE, channels: CHANNELS, config: BASE64.encode(&self.encoder.config) }
    }

    /// The next packet. `None` if nothing was played within `wait`. After an error, for example when
    /// headphones were plugged in, open it again.
    pub fn next(&mut self, wait: Duration) -> Result<Option<SoundPacket>, String> {
        let begun = Instant::now();
        loop {
            if let Some(packet) = self.encoder.packet().map_err(say)? {
                return Ok(Some(packet));
            }
            if let Some((at, samples)) = self.cutter.frame() {
                self.encoder.add(at, &samples).map_err(say)?;
            } else if self.listener.output.changed.load(SeqCst) {
                return Err("The PC uses another sound output now.".into());
            } else if !self.listener.read(&mut self.cutter).map_err(say)? {
                self.cutter.nothing(now());
                let left = wait.saturating_sub(begun.elapsed());
                if left.is_zero() {
                    return Ok(None);
                }
                // Windows reports new sound at once, but not that a sound is over.
                self.listener.wait(if self.cutter.resting() { left } else { left.min(Duration::from_millis(10)) });
            }
        }
    }
}

fn say(error: Error) -> String {
    if error.code() == ERROR_NOT_FOUND.to_hresult() {
        return "This PC has no sound output.".into();
    }
    format!("Windows could not record the sound ({:#010x}).", error.code().0)
}

/// The clock of Windows in microseconds. The times of the samples come from the same one.
fn now() -> u64 {
    let (mut ticks, mut per_second) = (0, 0);
    // SAFETY: both only write one number and never fail.
    unsafe {
        let _ = QueryPerformanceCounter(&mut ticks);
        let _ = QueryPerformanceFrequency(&mut per_second);
    }
    (i128::from(ticks) * 1_000_000 / i128::from(per_second.max(1))) as u64
}

/// The parts of Windows that everything here needs, on this thread.
struct Windows {
    joined: bool,
}

impl Windows {
    fn start() -> Answer<Self> {
        // SAFETY: `drop` undoes both. If the thread was set up in another way before, that is fine too.
        unsafe {
            let this = Self { joined: CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
            MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
            Ok(this)
        }
    }
}

impl Drop for Windows {
    fn drop(&mut self) {
        // SAFETY: `start` ran on this thread.
        unsafe {
            MFShutdown().ok();
            if self.joined {
                CoUninitialize();
            }
        }
    }
}

/// Hears from Windows when the PC begins to play on another device.
#[implement(IMMNotificationClient)]
struct Changes(Arc<AtomicBool>);

impl IMMNotificationClient_Impl for Changes_Impl {
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Answer<()> {
        if flow == eRender && role == eConsole {
            self.0.store(true, SeqCst);
        }
        Ok(())
    }

    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Answer<()> {
        Ok(())
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> Answer<()> {
        Ok(())
    }

    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Answer<()> {
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Answer<()> {
        Ok(())
    }
}

/// The device that this PC plays on.
struct Output {
    devices: IMMDeviceEnumerator,
    changes: IMMNotificationClient,
    /// It is another one now. Asking Windows again and again instead would take too long, about 20 ms each time.
    changed: Arc<AtomicBool>,
}

impl Output {
    fn new() -> Answer<Self> {
        let changed = Arc::new(AtomicBool::new(false));
        let changes: IMMNotificationClient = Changes(changed.clone()).into();
        // SAFETY: `drop` ends it.
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            devices.RegisterEndpointNotificationCallback(&changes)?;
            Ok(Self { devices, changes, changed })
        }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        // SAFETY: registered by `new`.
        unsafe { self.devices.UnregisterEndpointNotificationCallback(&self.changes) }.ok();
    }
}

struct Listener {
    output: Output,
    client: IAudioClient,
    capture: IAudioCaptureClient,
    ready: Owned<HANDLE>,
    /// So often Windows reports sound, in microseconds.
    period: u64,
}

impl Listener {
    fn new() -> Answer<Self> {
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: CHANNELS as u16,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * CHANNELS * 2,
            nBlockAlign: CHANNELS as u16 * 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let how = AUDCLNT_STREAMFLAGS_LOOPBACK
            | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
            | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
            | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        let output = Output::new()?;
        // SAFETY: everything handed over lives longer than the call, and the event as long as the client.
        unsafe {
            let device = output.devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            // Windows counts in steps of 100 nanoseconds here.
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, how, ROOM as i64 * 10, 0, &format, None)?;
            let mut period = 0;
            client.GetDevicePeriod(Some(&mut period), None)?;
            let ready = Owned::new(CreateEventW(None, false, false, None)?);
            client.SetEventHandle(*ready)?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Self { output, client, capture, ready, period: period.unsigned_abs() / 10 })
        }
    }

    /// Takes one portion of samples. False if there is none.
    fn read(&self, cutter: &mut Cutter) -> Answer<bool> {
        let (mut start, mut frames, mut flags, mut time) = (std::ptr::null_mut(), 0, 0, 0);
        // SAFETY: Windows says how many frames there are, and they are given back after they were copied.
        unsafe {
            if self.capture.GetNextPacketSize()? == 0 {
                return Ok(false);
            }
            self.capture.GetBuffer(&mut start, &mut frames, &mut flags, None, Some(&mut time))?;
            let (now, at, count) = (now(), time / 10, frames as usize * CHANNELS as usize);
            if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || start.is_null() {
                cutter.add(now, at, std::iter::repeat_n(0, count));
            } else {
                cutter.add(now, at, std::slice::from_raw_parts(start.cast::<i16>(), count).iter().copied());
            }
            self.capture.ReleaseBuffer(frames)?;
        }
        Ok(true)
    }

    fn wait(&self, longest: Duration) {
        // SAFETY: the event is open.
        unsafe { WaitForSingleObject(*self.ready, longest.as_millis() as u32) };
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        // SAFETY: started by `new`.
        unsafe { self.client.Stop() }.ok();
    }
}

/// Samples in one AAC packet, for both ears together.
const FRAME: usize = 1024 * CHANNELS as usize;
/// So many silent frames are still sent, about half a second. Pauses between words then need no new start.
const TAIL: u32 = 24;
/// So much sound waits in Windows until it is fetched, in microseconds.
const ROOM: u64 = 200_000;

/// Cuts the sound into frames and leaves out silence. All times are in microseconds.
struct Cutter {
    samples: VecDeque<i16>,
    /// When the first of them was played.
    at: u64,
    /// Silent frames in a row.
    silent: u32,
    /// When Windows had news, and until when the sound was known then.
    heard: (u64, u64),
    /// So often it usually has some.
    period: u64,
}

impl Cutter {
    fn new(period: u64) -> Self {
        Self { samples: VecDeque::new(), at: 0, silent: TAIL + 1, heard: (0, 0), period: period.max(10_000) }
    }

    /// Samples that were played from `at` on.
    fn add(&mut self, now: u64, at: u64, samples: impl Iterator<Item = i16>) {
        // Some devices have no idea of the time.
        let at = at.clamp(now.saturating_sub(ROOM), now);
        self.at = at.saturating_sub(micros(self.samples.len()));
        self.samples.extend(samples);
        self.heard = (now, self.end());
    }

    /// Windows has no news. It reports nothing at all while nobody plays anything, but the end of the last sound
    /// has to get out of the encoder. So silence follows it, up to where news would begin that came now.
    fn nothing(&mut self, now: u64) {
        let pause = now.saturating_sub(self.heard.0);
        if pause > self.period.saturating_mul(3) && !self.resting() {
            let until = self.heard.1.saturating_add(pause - self.period);
            let missing = until.saturating_sub(self.end()).min(1_000_000);
            let count = missing * u64::from(RATE) / 1_000_000 * u64::from(CHANNELS);
            self.samples.extend(std::iter::repeat_n(0, count as usize));
        }
    }

    /// It has been silent for so long that nothing is sent any more.
    fn resting(&self) -> bool {
        self.silent > TAIL
    }

    fn end(&self) -> u64 {
        self.at.saturating_add(micros(self.samples.len()))
    }

    /// The next frame that is worth sending, and when it was played.
    fn frame(&mut self) -> Option<(u64, Vec<i16>)> {
        while self.samples.len() >= FRAME {
            let frame: Vec<i16> = self.samples.drain(..FRAME).collect();
            let at = self.at;
            self.at = at.saturating_add(micros(FRAME));
            // The last bit may flicker although nothing plays.
            let silent = frame.iter().all(|sample| sample.unsigned_abs() <= 2);
            self.silent = if silent { self.silent.saturating_add(1) } else { 0 };
            if !self.resting() {
                return Some((at, frame));
            }
        }
        None
    }
}

fn micros(samples: usize) -> u64 {
    samples as u64 * 1_000_000 / u64::from(RATE * CHANNELS)
}

struct Encoder {
    transform: IMFTransform,
    config: Vec<u8>,
    room: u32,
    /// Frames whose packets are not out yet, and when the last one was played.
    inside: usize,
    last: u64,
}

impl Encoder {
    fn new() -> Answer<Self> {
        // SAFETY: the types are complete before they are used.
        unsafe {
            let transform: IMFTransform = CoCreateInstance(&AACMFTEncoder, None, CLSCTX_INPROC_SERVER)?;
            let kind = |format| -> Answer<IMFMediaType> {
                let kind = MFCreateMediaType()?;
                kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                kind.SetGUID(&MF_MT_SUBTYPE, format)?;
                kind.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                kind.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE)?;
                kind.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, CHANNELS)?;
                Ok(kind)
            };
            transform.SetInputType(0, &kind(&MFAudioFormat_PCM)?, 0)?;
            let aac = kind(&MFAudioFormat_AAC)?;
            aac.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 128_000 / 8)?;
            aac.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0)?; // no headers
            transform.SetOutputType(0, &aac, 0)?;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            let mut about = [0; 64];
            let mut length = 0;
            transform.GetOutputCurrentType(0)?.GetBlob(&MF_MT_USER_DATA, &mut about, Some(&mut length))?;
            // Twelve bytes about the format in general come first.
            let config = about.get(12..length as usize).unwrap_or_default().to_vec();
            let room = transform.GetOutputStreamInfo(0)?.cbSize;
            Ok(Self { transform, config, room, inside: 0, last: 0 })
        }
    }

    fn add(&mut self, at: u64, samples: &[i16]) -> Answer<()> {
        let size = size_of_val(samples);
        // SAFETY: the buffer has room for exactly these samples.
        unsafe {
            let buffer = MFCreateMemoryBuffer(size as u32)?;
            let mut start = std::ptr::null_mut();
            buffer.Lock(&mut start, None, None)?;
            start.copy_from_nonoverlapping(samples.as_ptr().cast(), size);
            buffer.Unlock()?;
            buffer.SetCurrentLength(size as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(at as i64 * 10)?;
            sample.SetSampleDuration(micros(samples.len()) as i64 * 10)?;
            self.transform.ProcessInput(0, &sample, 0)?;
        }
        self.inside += 1;
        self.last = at;
        Ok(())
    }

    fn packet(&mut self) -> Answer<Option<SoundPacket>> {
        // SAFETY: the buffer has the size that the encoder asked for. Windows leaves the sample to us.
        unsafe {
            let sample = MFCreateSample()?;
            sample.AddBuffer(&MFCreateMemoryBuffer(self.room)?)?;
            let mut out =
                [MFT_OUTPUT_DATA_BUFFER { pSample: ManuallyDrop::new(Some(sample.clone())), ..Default::default() }];
            let result = self.transform.ProcessOutput(0, &mut out, &mut 0);
            let [out] = out;
            drop((ManuallyDrop::into_inner(out.pSample), ManuallyDrop::into_inner(out.pEvents)));
            match result {
                Err(error) if error.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(None),
                other => other?,
            }
            let buffer = sample.ConvertToContiguousBuffer()?;
            let (mut start, mut length) = (std::ptr::null_mut(), 0);
            buffer.Lock(&mut start, None, Some(&mut length))?;
            let data = std::slice::from_raw_parts(start, length as usize).to_vec();
            buffer.Unlock()?;
            self.inside = self.inside.saturating_sub(1);
            Ok(Some(SoundPacket { at: self.last.saturating_sub(micros(FRAME * self.inside)), data }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ten milliseconds, as Windows reports them.
    const PORTION: usize = 960;

    /// Feeds portions that begin at `from` milliseconds and are reported 27 ms later. Returns the times of all
    /// frames that come out.
    fn play(cutter: &mut Cutter, from: u64, portions: u64, loud: i16) -> Vec<u64> {
        let mut times = vec![];
        for n in 0..portions {
            let at = (from + n * 10) * 1000;
            cutter.add(at + 27_000, at, std::iter::repeat_n(loud, PORTION));
            while let Some((at, frame)) = cutter.frame() {
                assert_eq!(frame.len(), FRAME);
                times.push(at);
            }
        }
        times
    }

    #[test]
    fn sound_goes_out_and_silence_does_not() {
        let mut cutter = Cutter::new(10_000);
        assert!(play(&mut cutter, 1000, 500, 0).is_empty());
        assert!(play(&mut cutter, 6000, 500, -2).is_empty());
        // One second of sound, at once, without a gap and with the right times.
        let sound = play(&mut cutter, 11_000, 100, 100);
        assert!((46..=47).contains(&sound.len()), "{}", sound.len());
        assert!(sound[0].abs_diff(11_000_000) < 22_000, "{}", sound[0]);
        assert!(sound.windows(2).all(|t| (21_300..21_400).contains(&(t[1] - t[0]))), "{sound:?}");
        // Half a second of the silence behind it, and then nothing.
        let silence = play(&mut cutter, 12_000, 500, 0);
        assert!((24..=25).contains(&silence.len()), "{}", silence.len());
        assert!(!play(&mut cutter, 17_000, 3, 3).is_empty());
    }

    #[test]
    fn the_end_gets_out_when_windows_falls_silent() {
        let mut cutter = Cutter::new(10_000);
        let before = play(&mut cutter, 1000, 50, 100).len();
        // The last news came 17 ms after the end. While Windows is only a little late, nothing is made up.
        let (end, news) = (1_500_000, 1_517_000);
        cutter.nothing(news + 30_000);
        assert_eq!((cutter.frame(), cutter.end()), (None, end));
        let mut after = 0;
        for later in (40_000..5_000_000).step_by(10_000) {
            cutter.nothing(news + later);
            while let Some((at, _)) = cutter.frame() {
                // Never ahead of what Windows would report now, and never far behind.
                let behind = end + later - 10_000 - (at + micros(FRAME));
                assert!(behind < 32_000, "{behind}");
                after += 1;
            }
        }
        // The rest of the sound, and half a second of silence.
        assert_eq!(before + after, 24 + 24);
        assert!(!play(&mut cutter, 9000, 5, 100).is_empty());
    }

    #[test]
    fn impossible_times_are_corrected() {
        let mut cutter = Cutter::new(0);
        for at in [0, u64::MAX] {
            cutter.add(5_000_000, at, std::iter::repeat_n(100, FRAME));
            assert!((4_800_000..=5_000_000).contains(&cutter.frame().unwrap().0));
        }
    }

    #[test]
    fn a_new_usual_device_is_noticed() {
        let changed = Arc::new(AtomicBool::new(false));
        let changes: IMMNotificationClient = Changes(changed.clone()).into();
        // SAFETY: what Windows would call.
        unsafe {
            changes.OnDefaultDeviceChanged(eCapture, eConsole, PCWSTR::null()).unwrap();
            changes.OnDefaultDeviceChanged(eRender, eCommunications, PCWSTR::null()).unwrap();
            assert!(!changed.load(SeqCst));
            changes.OnDefaultDeviceChanged(eRender, eConsole, PCWSTR::null()).unwrap();
        }
        assert!(changed.load(SeqCst));
    }

    #[test]
    fn a_missing_device_is_explained() {
        assert_eq!(say(ERROR_NOT_FOUND.into()), "This PC has no sound output.");
        assert_eq!(say(AUDCLNT_E_DEVICE_INVALIDATED.into()), "Windows could not record the sound (0x88890004).");
    }
}
