//! Reads a Windows screen and encodes it with the PC's video hardware.
//!
//! The types exist on every platform. Opening a screen works on Windows only.
//!
//! The way of a picture: Windows hands over the composed screen (`capture`),
//! the graphics card shrinks and converts it and says what changed (`paint`),
//! `motion` finds out how far a page was scrolled, `budget` decides how finely
//! the picture is encoded, and `encode` does that.

// Only Windows needs these, but their tests run everywhere.
#[cfg(any(windows, test))]
#[cfg_attr(not(windows), allow(dead_code))]
mod budget;
#[cfg(any(windows, test))]
#[cfg_attr(not(windows), allow(dead_code))]
mod header;
#[cfg(any(windows, test))]
#[cfg_attr(not(windows), allow(dead_code))]
mod motion;
#[cfg_attr(not(windows), path = "elsewhere.rs")]
mod pc;

use nodedesk_wire::Display;
use std::marker::PhantomData;
use std::time::Duration;

/// One encoded picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Encoded {
    /// A decoder can start with this picture.
    pub key: bool,
    /// Something on the screen is different from the picture before.
    pub new: bool,
    /// [`now`] at the moment the screen was read.
    pub at: u64,
    /// H.264 in Annex B form, already through [`nodedesk_wire::h264::show_at_once`].
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScreenError {
    /// Windows shows its lock or permission screen.
    Locked,
    /// This screen does not exist or is switched off.
    Off,
    /// The screen changed its size, colours or graphics card. Open it again.
    Changed,
    /// For the log only.
    Failed(String),
}

/// A part of a screen between two corners, 0 to 65535 in both directions as in [`nodedesk_wire::Input::Move`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    pub from: (u16, u16),
    pub to: (u16, u16),
}

/// A single picture of a screen, with the mouse pointer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Still {
    pub size: (u32, u32),
    pub jpeg: Vec<u8>,
}

/// Every screen, the main one first. The id is the number in Windows' `\\.\DISPLAYn`.
pub fn displays() -> Vec<Display> {
    pc::displays()
}

/// The virtual screen that the guard can make for this PC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Own {
    /// Windows does not have it.
    Missing,
    /// It is there, and so are others, or it is not part of the desktop yet.
    Beside,
    /// It is the only screen of the desktop.
    Alone,
}

/// An error if Windows does not say it at the moment.
pub fn own() -> std::io::Result<Own> {
    pc::own()
}

/// Whether any other screen of the desktop than the virtual one is lit.
pub fn lit() -> bool {
    pc::lit()
}

/// How many monitors are plugged in, also those that are off. The screen of a laptop itself does not count.
pub fn monitors() -> usize {
    pc::monitors()
}

/// Makes the virtual screen the only one of the desktop. Windows does not remember this: as soon as the screen is gone,
/// everything is arranged as before.
pub fn alone() -> std::io::Result<()> {
    pc::alone()
}

/// Takes a single picture, also while the screen is open. It is as large as the screen would be if Windows did not
/// enlarge everything, and at most 1920 x 1080. A part is as sharp as the screen itself, as far as this size allows.
pub fn still(display: u32, part: Option<Part>) -> Result<Still, ScreenError> {
    pc::still(display, part)
}

/// Microseconds on a clock that never jumps.
pub fn now() -> u64 {
    pc::now()
}

/// An open screen. It stays on the thread that opened it.
pub struct Screen {
    screen: pc::Screen,
    _here: PhantomData<*const ()>,
}

/// How a screen is opened. Mostly for the checks of this crate.
#[derive(Debug, Clone, Copy, Default)]
pub struct Checks {
    /// Use only this way to encode: 0 the video hardware of the screen's graphics
    /// card, 1 any other video hardware, 2 the encoder of Windows.
    pub way: Option<usize>,
    /// Do as if Windows could not say what changed.
    pub find_changes: bool,
    /// Copy the screen in a slower way that also works on the lock screen. Nothing looks then whether the PC is locked,
    /// so that is up to the caller.
    pub plain: bool,
}

impl Screen {
    /// `limit` is the largest picture to produce. Its shape is always that of the screen.
    pub fn open(display: u32, limit: (u32, u32), fps: u32, bitrate: u32) -> Result<Self, ScreenError> {
        Self::open_checked(display, limit, fps, bitrate, Checks::default())
    }

    pub fn open_checked(
        display: u32,
        limit: (u32, u32),
        fps: u32,
        bitrate: u32,
        checks: Checks,
    ) -> Result<Self, ScreenError> {
        let screen = pc::Screen::open(display, limit, fps, bitrate, checks)?;
        Ok(Self { screen, _here: PhantomData })
    }

    /// The size of the pictures.
    pub fn size(&self) -> (u32, u32) {
        self.screen.size()
    }

    /// The size that the pictures would have if the screen were opened with this limit.
    pub fn size_within(&self, limit: (u32, u32)) -> (u32, u32) {
        self.screen.size_within(limit)
    }

    /// The newest picture. `None` if the screen did not change within `wait`.
    pub fn next(&mut self, wait: Duration) -> Result<Option<Encoded>, ScreenError> {
        self.screen.next(wait)
    }

    /// Makes [`Screen::next`] return the newest picture at once, even if nothing
    /// changed. With `key` it is a key picture. Without it the encoder
    /// sharpens what it sent before. A tiny picture then means that nothing is
    /// left to sharpen.
    pub fn refresh(&mut self, key: bool) {
        self.screen.refresh(key);
    }

    /// Makes [`Screen::next`] return the same picture once more at once, so coarse that the
    /// viewer sees no difference and that it needs only about a hundred bytes. It pushes the
    /// one before out of a decoder that keeps the newest. If something on the screen changed
    /// or after [`Screen::refresh`], an ordinary picture comes in its place.
    pub fn push(&mut self) {
        self.screen.push();
    }

    pub fn set_bitrate(&mut self, bits_per_second: u32) {
        self.screen.set_bitrate(bits_per_second);
    }

    /// How many pictures per second are enough from now on.
    pub fn set_fps(&mut self, fps: u32) {
        self.screen.set_fps(fps);
    }

    /// For the log: what took how many milliseconds while it was opened, and which encoders failed.
    pub fn steps(&self) -> String {
        self.screen.steps()
    }

    /// For the log, for example `hardware, 2880x1800 to 1920x1200, HDR`.
    pub fn describe(&self) -> String {
        self.screen.describe()
    }
}
