//! The loudspeaker, the headphones or whatever else the person listens with.

use crate::loud::Loud;
use crate::store::Store;
use ndk_sys as sys;
use std::ffi::c_void;
use std::ptr::{null_mut, NonNull};
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering::Relaxed};

/// What the loudspeaker plays next. It is never freed, because some versions of
/// Android ask for a little more sound after the loudspeaker was closed.
pub static STORE: Store = Store::new();

/// The person wants to hear nothing.
pub static MUTE: AtomicBool = AtomicBool::new(false);

/// How loud it plays.
pub static LOUD: Loud = Loud::new();

/// The loudspeaker that is gone because something was plugged in or out.
static GONE: AtomicPtr<sys::AAudioStream> = AtomicPtr::new(null_mut());

/// Plays what is in [`STORE`].
pub struct Speaker {
    stream: NonNull<sys::AAudioStream>,
    pub rate: u32,
    /// How often the phone was too slow to ask for more sound in time.
    late: i32,
}

/// Android calls this on a thread of its own whenever it needs more sound.
unsafe extern "C" fn fill(_: *mut sys::AAudioStream, _: *mut c_void, sound: *mut c_void, frames: i32) -> i32 {
    // SAFETY: the loudspeaker was opened with two samples of 16 bits per frame.
    let sound = std::slice::from_raw_parts_mut(sound.cast(), frames.max(0) as usize * 2);
    STORE.take(sound);
    if MUTE.load(Relaxed) {
        sound.fill(0);
    }
    LOUD.hear(sound);
    sys::AAUDIO_CALLBACK_RESULT_CONTINUE as i32
}

unsafe extern "C" fn gone(stream: *mut sys::AAudioStream, _: *mut c_void, _: i32) {
    GONE.store(stream, Relaxed);
}

impl Speaker {
    /// Opens the loudspeaker with an empty store. `rate` is the number of frames per second.
    pub fn open(rate: u32) -> Option<Self> {
        STORE.restart(rate);
        GONE.store(null_mut(), Relaxed);
        let (mut builder, mut stream) = (null_mut(), null_mut());
        // SAFETY: the builder is valid until it is deleted, the functions live for ever.
        unsafe {
            if sys::AAudio_createStreamBuilder(&mut builder) != 0 {
                return None;
            }
            sys::AAudioStreamBuilder_setSampleRate(builder, rate as i32);
            sys::AAudioStreamBuilder_setChannelCount(builder, 2);
            sys::AAudioStreamBuilder_setFormat(builder, sys::AAUDIO_FORMAT_PCM_I16);
            sys::AAudioStreamBuilder_setPerformanceMode(builder, sys::AAUDIO_PERFORMANCE_MODE_LOW_LATENCY as i32);
            sys::AAudioStreamBuilder_setDataCallback(builder, Some(fill), null_mut());
            sys::AAudioStreamBuilder_setErrorCallback(builder, Some(gone), null_mut());
            let opened = sys::AAudioStreamBuilder_openStream(builder, &mut stream);
            sys::AAudioStreamBuilder_delete(builder);
            if opened != 0 {
                return None;
            }
        }
        let speaker = Self { stream: NonNull::new(stream)?, rate, late: 0 };
        // SAFETY: the stream is open.
        unsafe {
            // Two steps ahead is the shortest delay that most phones can keep up with.
            let step = sys::AAudioStream_getFramesPerBurst(stream);
            sys::AAudioStream_setBufferSizeInFrames(stream, step.saturating_mul(2));
            (sys::AAudioStream_requestStart(stream) == 0).then_some(speaker)
        }
    }

    /// False once something was plugged in or out. Also gives the phone more time if it was too slow.
    pub fn works(&mut self) -> bool {
        let stream = self.stream.as_ptr();
        // SAFETY: the stream is open.
        unsafe {
            let late = sys::AAudioStream_getXRunCount(stream);
            if late > self.late {
                self.late = late;
                let step = sys::AAudioStream_getFramesPerBurst(stream);
                let now = sys::AAudioStream_getBufferSizeInFrames(stream);
                sys::AAudioStream_setBufferSizeInFrames(stream, now.saturating_add(step));
            }
        }
        GONE.load(Relaxed) != stream
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        // SAFETY: nobody else has this stream.
        unsafe {
            sys::AAudioStream_requestStop(self.stream.as_ptr());
            sys::AAudioStream_close(self.stream.as_ptr());
        }
    }
}
