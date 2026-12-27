//! The microphone of the phone. It is open only as long as the person wants the PC to hear them.

use ndk_sys as sys;
use nodedesk_viewer::Voice;
use std::ptr::{null_mut, NonNull};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

/// Enough for speech, and what most programs that listen to speech work with.
const RATE: i32 = 16_000;
/// How long to wait for the next samples. The person may want to stop meanwhile.
const WAIT: i64 = 100_000_000;
/// A microphone that says nothing at all for so long does not work.
const SILENT: Duration = Duration::from_secs(3);
/// Twice within this time is not about a headset that was plugged in.
const AGAIN: Duration = Duration::from_secs(2);
/// If the connection is gone, the app finds that out by itself and turns the microphone off.
const SOON: Duration = Duration::from_millis(500);

struct Mic {
    stream: NonNull<sys::AAudioStream>,
    rate: u32,
}

impl Mic {
    fn open() -> Option<Self> {
        let (mut builder, mut stream) = (null_mut(), null_mut());
        // SAFETY: the builder is valid until it is deleted.
        unsafe {
            if sys::AAudio_createStreamBuilder(&mut builder) != 0 {
                return None;
            }
            sys::AAudioStreamBuilder_setDirection(builder, sys::AAUDIO_DIRECTION_INPUT as sys::aaudio_direction_t);
            sys::AAudioStreamBuilder_setSampleRate(builder, RATE);
            sys::AAudioStreamBuilder_setChannelCount(builder, 1);
            sys::AAudioStreamBuilder_setFormat(builder, sys::AAUDIO_FORMAT_PCM_I16);
            // Android then takes out what the phone itself plays, such as the sound of the PC.
            let preset = sys::AAUDIO_INPUT_PRESET_VOICE_COMMUNICATION as sys::aaudio_input_preset_t;
            sys::AAudioStreamBuilder_setInputPreset(builder, preset);
            let opened = sys::AAudioStreamBuilder_openStream(builder, &mut stream);
            sys::AAudioStreamBuilder_delete(builder);
            if opened != 0 {
                return None;
            }
        }
        let mut mic = Self { stream: NonNull::new(stream)?, rate: 0 };
        // SAFETY: the stream is open.
        unsafe {
            mic.rate = sys::AAudioStream_getSampleRate(stream).max(0) as u32;
            let right = sys::AAudioStream_getChannelCount(stream) == 1
                && sys::AAudioStream_getFormat(stream) == sys::AAUDIO_FORMAT_PCM_I16;
            (right && mic.rate > 0 && sys::AAudioStream_requestStart(stream) == 0).then_some(mic)
        }
    }

    /// Returns how many samples there are now, or `None` if this microphone is gone.
    fn read(&self, samples: &mut [i16]) -> Option<usize> {
        // SAFETY: the stream is open and has one sample of 16 bits per frame.
        let count = unsafe {
            sys::AAudioStream_read(self.stream.as_ptr(), samples.as_mut_ptr().cast(), samples.len() as i32, WAIT)
        };
        usize::try_from(count).ok()
    }
}

impl Drop for Mic {
    fn drop(&mut self) {
        // SAFETY: nobody else has this stream.
        unsafe {
            sys::AAudioStream_requestStop(self.stream.as_ptr());
            sys::AAudioStream_close(self.stream.as_ptr());
        }
    }
}

/// Turns the microphone on and off. `speak` begins to send, with so many samples per second. `failed` is called if
/// it goes off although nobody wanted that.
pub fn run(orders: &Receiver<bool>, speak: impl Fn(u32) -> Option<Voice>, failed: impl Fn()) {
    while let Ok(mut on) = orders.recv() {
        while on {
            on = match listen(orders, &speak) {
                Some(next) => next,
                None => orders.recv_timeout(SOON).unwrap_or_else(|_| {
                    failed();
                    false
                }),
            };
        }
    }
}

/// Returns what the person wants next, or `None` if it does not work.
fn listen(orders: &Receiver<bool>, speak: &impl Fn(u32) -> Option<Voice>) -> Option<bool> {
    loop {
        let mic = Mic::open()?;
        let voice = speak(mic.rate)?;
        let mut samples = vec![0; mic.rate as usize / 50];
        let begun = Instant::now();
        let mut heard = begun;
        loop {
            if let Ok(next) = orders.try_recv() {
                return Some(next);
            }
            match mic.read(&mut samples) {
                Some(0) if heard.elapsed() > SILENT => return None,
                Some(0) => {}
                Some(count) => {
                    heard = Instant::now();
                    if !voice.say(samples.get(..count)?) {
                        return None;
                    }
                }
                // Something was plugged in or out. The next one is another microphone.
                None if begun.elapsed() > AGAIN => break,
                None => return None,
            }
        }
    }
}
