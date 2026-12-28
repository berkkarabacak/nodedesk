//! A thin layer over the decoders of the phone, for pictures and for sound.

use crate::video::Broken;
use ndk_sys as sys;
use std::ffi::CStr;
use std::ptr::{null_mut, NonNull};
use std::time::Duration;

/// Something to show pictures on.
pub struct Window(NonNull<sys::ANativeWindow>);

// SAFETY: a window counts its owners and may be used by every thread.
unsafe impl Send for Window {}

impl Window {
    /// Returns `None` for a missing surface and for one that is gone already.
    ///
    /// # Safety
    /// `env` belongs to this thread and `surface` is a `Surface` or null.
    pub unsafe fn new(env: *mut std::ffi::c_void, surface: *mut std::ffi::c_void) -> Option<Self> {
        if surface.is_null() {
            return None;
        }
        NonNull::new(sys::ANativeWindow_fromSurface(env.cast(), surface.cast())).map(Self)
    }
}

impl PartialEq for Window {
    /// True for the very same surface.
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: `new` made this one an owner.
        unsafe { sys::ANativeWindow_release(self.0.as_ptr()) };
    }
}

/// What a decoder must know before it starts.
pub struct Format(NonNull<sys::AMediaFormat>);

impl Format {
    pub fn new(kind: &CStr) -> Result<Self, Broken> {
        // SAFETY: the format copies the text.
        unsafe {
            let format = Self(NonNull::new(sys::AMediaFormat_new()).ok_or(Broken)?);
            sys::AMediaFormat_setString(format.0.as_ptr(), c"mime".as_ptr(), kind.as_ptr());
            Ok(format)
        }
    }

    pub fn number(&mut self, key: &CStr, value: i32) {
        // SAFETY: the format is valid and copies the key.
        unsafe { sys::AMediaFormat_setInt32(self.0.as_ptr(), key.as_ptr(), value) };
    }

    pub fn bytes(&mut self, key: &CStr, value: &[u8]) {
        // SAFETY: the format is valid and copies key and value.
        unsafe { sys::AMediaFormat_setBuffer(self.0.as_ptr(), key.as_ptr(), value.as_ptr().cast(), value.len()) };
    }

    /// Returns `None` for a number that is missing or below zero.
    pub fn read(&self, key: &CStr) -> Option<u32> {
        let mut value = -1;
        // SAFETY: the format is valid. The value stays as it is if there is none.
        unsafe { sys::AMediaFormat_getInt32(self.0.as_ptr(), key.as_ptr(), &mut value) };
        value.try_into().ok()
    }
}

impl Drop for Format {
    fn drop(&mut self) {
        // SAFETY: nobody else has this format.
        unsafe { sys::AMediaFormat_delete(self.0.as_ptr()) };
    }
}

fn check(status: sys::media_status_t) -> Result<(), Broken> {
    (status == sys::media_status_t::AMEDIA_OK).then_some(()).ok_or(Broken)
}

/// A running decoder.
pub struct Codec(NonNull<sys::AMediaCodec>);

/// What a decoder has finished.
pub enum Finished {
    Nothing,
    /// Everything after this has another format.
    Format(Format),
    Piece(Piece),
}

/// A finished picture or piece of sound. It must be given back to the decoder.
pub struct Piece {
    index: usize,
    start: usize,
    length: usize,
    /// The time that was given to [`Codec::put`], in microseconds.
    pub time: u64,
}

impl Codec {
    /// `name` is a certain decoder. Without it, the phone chooses one for `kind`.
    pub fn start(kind: &CStr, name: Option<&CStr>, format: &Format, window: Option<&Window>) -> Result<Self, Broken> {
        let window = window.map_or(null_mut(), |w| w.0.as_ptr());
        // SAFETY: all pointers are valid. The decoder keeps the window as long as it needs it.
        unsafe {
            let codec = match name {
                Some(name) => sys::AMediaCodec_createCodecByName(name.as_ptr()),
                None => sys::AMediaCodec_createDecoderByType(kind.as_ptr()),
            };
            let codec = Self(NonNull::new(codec).ok_or(Broken)?);
            check(sys::AMediaCodec_configure(codec.0.as_ptr(), format.0.as_ptr(), window, null_mut(), 0))?;
            check(sys::AMediaCodec_start(codec.0.as_ptr()))?;
            Ok(codec)
        }
    }

    /// What the phone calls this decoder.
    pub fn name(&self) -> String {
        let mut name = null_mut();
        // SAFETY: the decoder is valid. The text is ours until it is given back.
        unsafe {
            let found = check(sys::AMediaCodec_getName(self.0.as_ptr(), &mut name));
            if found.is_err() || name.is_null() {
                return "no name".into();
            }
            let text = CStr::from_ptr(name).to_string_lossy().into_owned();
            sys::AMediaCodec_releaseName(self.0.as_ptr(), name);
            text
        }
    }

    /// Returns false if there is no room at the moment.
    pub fn put(&mut self, data: &[u8], time: u64) -> Result<bool, Broken> {
        // SAFETY: the buffer belongs to us until it is queued, and it is large enough.
        unsafe {
            let index = match sys::AMediaCodec_dequeueInputBuffer(self.0.as_ptr(), 0) {
                index @ 0.. => index as usize,
                TRY_AGAIN => return Ok(false),
                _ => return Err(Broken),
            };
            let mut room = 0;
            let buffer = sys::AMediaCodec_getInputBuffer(self.0.as_ptr(), index, &mut room);
            if buffer.is_null() || room < data.len() {
                return Err(Broken);
            }
            buffer.copy_from_nonoverlapping(data.as_ptr(), data.len());
            check(sys::AMediaCodec_queueInputBuffer(self.0.as_ptr(), index, 0, data.len(), time, 0))?;
        }
        Ok(true)
    }

    pub fn finished(&mut self, wait: Duration) -> Result<Finished, Broken> {
        let mut info = sys::AMediaCodecBufferInfo { offset: 0, size: 0, presentationTimeUs: 0, flags: 0 };
        let wait = wait.as_micros() as i64;
        loop {
            // SAFETY: the decoder is valid and writes only to `info`.
            match unsafe { sys::AMediaCodec_dequeueOutputBuffer(self.0.as_ptr(), &mut info, wait) } {
                index @ 0.. => {
                    return Ok(Finished::Piece(Piece {
                        index: index as usize,
                        start: info.offset.max(0) as usize,
                        length: info.size.max(0) as usize,
                        time: info.presentationTimeUs.max(0) as u64,
                    }))
                }
                TRY_AGAIN => return Ok(Finished::Nothing),
                NEW_FORMAT => {
                    // SAFETY: the format that comes back is ours.
                    let format = unsafe { sys::AMediaCodec_getOutputFormat(self.0.as_ptr()) };
                    return Ok(Finished::Format(Format(NonNull::new(format).ok_or(Broken)?)));
                }
                OTHER_BUFFERS => {}
                _ => return Err(Broken),
            }
        }
    }

    pub fn data(&self, piece: &Piece) -> &[u8] {
        let mut size = 0;
        // SAFETY: the buffer stays valid until the piece is given back, which needs the decoder for itself.
        unsafe {
            let buffer = sys::AMediaCodec_getOutputBuffer(self.0.as_ptr(), piece.index, &mut size);
            if buffer.is_null() || piece.start.checked_add(piece.length).is_none_or(|end| end > size) {
                return &[];
            }
            std::slice::from_raw_parts(buffer.add(piece.start), piece.length)
        }
    }

    /// Gives a piece back without showing it.
    pub fn drop_piece(&mut self, piece: Piece) -> Result<(), Broken> {
        // SAFETY: the piece came from this decoder.
        check(unsafe { sys::AMediaCodec_releaseOutputBuffer(self.0.as_ptr(), piece.index, false) })
    }

    /// Shows a picture with the next change of the screen. If several are shown
    /// for the same change, the last one wins and the others cause no delay.
    pub fn show_piece(&mut self, piece: Piece) -> Result<(), Broken> {
        let mut now = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        // SAFETY: the piece came from this decoder.
        check(unsafe {
            libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut now);
            let now = now.tv_sec * 1_000_000_000 + now.tv_nsec;
            sys::AMediaCodec_releaseOutputBufferAtTime(self.0.as_ptr(), piece.index, now)
        })
    }
}

impl Drop for Codec {
    fn drop(&mut self) {
        // SAFETY: nobody else has this decoder. It lets go of its window before this returns.
        unsafe { sys::AMediaCodec_delete(self.0.as_ptr()) };
    }
}

const TRY_AGAIN: isize = sys::AMEDIACODEC_INFO_TRY_AGAIN_LATER as isize;
const NEW_FORMAT: isize = sys::AMEDIACODEC_INFO_OUTPUT_FORMAT_CHANGED as isize;
const OTHER_BUFFERS: isize = sys::AMEDIACODEC_INFO_OUTPUT_BUFFERS_CHANGED as isize;
