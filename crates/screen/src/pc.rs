//! The parts put together on Windows.

mod capture;
mod card;
mod displays;
mod encode;
mod paint;
mod still;

use crate::budget::Budget;
use crate::{Checks, Encoded, ScreenError};
use capture::{Capture, Frame, News};
use card::Card;
use displays::Monitor;
use encode::{Encoder, Way};
use nodedesk_wire::{fit, h264, Display};
use paint::Paint;
pub use still::still;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows::core::{Error, HRESULT, PWSTR};
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Media::MediaFoundation::{MFStartup, MFSTARTUP_LITE, MF_VERSION};
use windows::Win32::System::Com::CoIncrementMTAUsage;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, OpenInputDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS,
};
use windows::Win32::System::Threading::{
    GetCurrentThread, GetThreadPriority, SetThreadPriority, THREAD_PRIORITY, THREAD_PRIORITY_HIGHEST,
};

/// How long Windows may take for the first picture. It always sends one, even if nothing moves. On
/// a PC with far too much to do that takes seconds, and starting again would take even longer.
const FIRST: Duration = Duration::from_secs(5);
/// How often to ask whether the screen still has the same size and colours.
const CHECK: Duration = Duration::from_millis(500);
/// Phones decode at most this many squares of 16 x 16 pixels in a picture.
const MOST_SQUARES: u64 = 36_864;

pub fn displays() -> Vec<Display> {
    displays::all()
}

pub fn now() -> u64 {
    static FREQUENCY: OnceLock<u64> = OnceLock::new();
    let frequency = *FREQUENCY.get_or_init(|| {
        let mut value = 0;
        let _ = unsafe { QueryPerformanceFrequency(&mut value) };
        value.max(1) as u64
    });
    let mut count = 0;
    let _ = unsafe { QueryPerformanceCounter(&mut count) };
    let count = count.max(0) as u64;
    // In two steps, because the plain product becomes too large after a few weeks.
    count / frequency * 1_000_000 + count % frequency * 1_000_000 / frequency
}

pub struct Screen {
    // Windows must stop sending pictures before the rest goes away.
    capture: Capture,
    encoder: Encoder,
    paint: Paint,
    card: Card,
    display: u32,
    monitor: Monitor,
    size: (u32, u32),
    fps: u32,
    way: Way,
    budget: Budget,
    /// The key picture made while opening.
    first: Option<Encoded>,
    /// Somebody wants the newest picture again ...
    repeat: bool,
    /// ... or a key picture.
    key: bool,
    at: u64,
    checked: Instant,
    _priority: Priority,
}

impl Screen {
    pub fn open(display: u32, limit: (u32, u32), fps: u32, bitrate: u32, checks: Checks) -> Result<Self, ScreenError> {
        let priority = Priority::raise();
        let (monitor, card, capture) = begin(display, fps, checks.find_changes, false)?;
        let trouble = |what: &'static str| {
            let card = &card;
            move |e: Error| trouble(card, what, e)
        };
        let source = capture.size();
        let size = decodable(source, limit);
        let mut paint = Paint::new(&card, source, size, monitor.white).map_err(trouble("paint"))?;
        let News::Frame(frame) = capture.wait(Instant::now() + FIRST) else {
            return Err(ScreenError::Off);
        };
        let blocks = frame.texture().and_then(|t| paint.draw(&t)).map_err(trouble("paint"))?;
        let at = frame.at;
        drop(frame);
        let mut budget = Budget::new(bitrate);
        budget.look(blocks.into_iter(), at);
        budget.look_closer(paint.lines().map_err(trouble("paint"))?);
        paint.accept();
        let quality = budget.choose(true, false, at);
        let ways = Way::ALL.into_iter().enumerate().filter(|(i, _)| checks.way.is_none_or(|w| w == *i));
        let (encoder, way, data) = start(ways.map(|(_, w)| w), &card, &mut paint, size, fps, quality, vec![])?;
        budget.spent(data.len());
        Ok(Self {
            capture,
            encoder,
            paint,
            card,
            display,
            monitor,
            size,
            fps,
            way,
            budget,
            first: Some(Encoded { key: true, at, data }),
            repeat: false,
            key: false,
            at,
            checked: Instant::now(),
            _priority: priority,
        })
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn next(&mut self, wait: Duration) -> Result<Option<Encoded>, ScreenError> {
        if let Some(first) = self.first.take() {
            return Ok(Some(first));
        }
        let end = Instant::now() + wait;
        loop {
            if self.checked.elapsed() >= CHECK {
                self.check()?;
            }
            // Something new is better than a repetition, so look for it first.
            let until = if self.repeat { Instant::now() } else { end.min(self.checked + CHECK) };
            let new = match self.capture.wait(until) {
                News::Gone => {
                    self.check()?;
                    return Err(ScreenError::Changed);
                }
                News::Frame(frame) => self.take(frame)?,
                News::Nothing => None,
            };
            match new {
                Some(at) => return self.encode(at).map(Some),
                None if self.repeat => return self.encode(now()).map(Some),
                None if Instant::now() >= end => return Ok(None),
                None => {}
            }
        }
    }

    pub fn refresh(&mut self, key: bool) {
        // The picture made while opening is still waiting, and it is a key picture.
        if self.first.is_none() {
            self.repeat = true;
            self.key |= key;
        }
    }

    pub fn set_bitrate(&mut self, bits_per_second: u32) {
        self.budget.set_rate(bits_per_second);
    }

    pub fn describe(&self) -> String {
        let ((from_w, from_h), (w, h)) = (self.capture.size(), self.size);
        let colours = if self.monitor.white.is_some() { ", HDR" } else { "" };
        format!("{}, {from_w}x{from_h} to {w}x{h}{colours}", self.way.name())
    }

    /// Paints what Windows sent. Returns its time if anything in it is new.
    fn take(&mut self, frame: Frame) -> Result<Option<u64>, ScreenError> {
        let size = frame.size().map_err(|e| trouble(&self.card, "capture", e))?;
        if size != self.capture.size() {
            return Err(ScreenError::Changed);
        }
        let blocks = frame.texture().and_then(|t| self.paint.draw(&t)).map_err(|e| trouble(&self.card, "paint", e))?;
        let new = self.budget.look(blocks.into_iter(), frame.at);
        if new {
            self.budget.look_closer(self.paint.lines().map_err(|e| trouble(&self.card, "paint", e))?);
            self.paint.accept();
        }
        Ok(new.then_some(frame.at))
    }

    /// Encodes the picture painted last.
    fn encode(&mut self, at: u64) -> Result<Encoded, ScreenError> {
        let (better, key) = (std::mem::take(&mut self.repeat), std::mem::take(&mut self.key));
        let quality = self.budget.choose(key, better, now());
        let picture = self.paint.picture(self.way != Way::Own).map_err(|e| trouble(&self.card, "paint", e))?;
        let data = match self.encoder.encode(&picture, key, quality) {
            Ok(data) => data,
            Err(e) => self.replace(e)?,
        };
        self.budget.spent(data.len());
        // Every picture has its own time, even if two come from the same moment.
        self.at = at.max(self.at + 1);
        Ok(Encoded { key: h264::is_key(&data), at: self.at, data })
    }

    /// The encoder has failed. Goes on with the next kind, which begins with a key picture.
    fn replace(&mut self, e: Error) -> Result<Vec<u8>, ScreenError> {
        let quality = self.budget.choose(true, false, now());
        let ways = Way::ALL.into_iter().skip_while(|w| *w != self.way).skip(1);
        let problems = vec![problem(self.way, e)];
        let (encoder, way, data) =
            start(ways, &self.card, &mut self.paint, self.size, self.fps, quality, problems)?;
        (self.encoder, self.way) = (encoder, way);
        Ok(data)
    }

    fn check(&mut self) -> Result<(), ScreenError> {
        self.checked = Instant::now();
        if locked() {
            return Err(ScreenError::Locked);
        }
        let monitor = displays::find(self.display).ok_or(ScreenError::Off)?;
        if monitor != self.monitor || self.card.is_lost() {
            return Err(ScreenError::Changed);
        }
        Ok(())
    }
}

/// Starts to receive the pictures of a screen.
fn begin(
    display: u32,
    fps: u32,
    find_changes: bool,
    pointer: bool,
) -> Result<(Monitor, Card, Capture), ScreenError> {
    prepare().map_err(|e| failed("prepare", e))?;
    if locked() {
        return Err(ScreenError::Locked);
    }
    let monitor = displays::find(display).ok_or(ScreenError::Off)?;
    let card = Card::of(&monitor).map_err(|e| failed("graphics", e))?;
    let capture = Capture::start(&card.device, &monitor, fps, find_changes, pointer).map_err(|e| match e.code() {
        // The screen has just been switched off, or it has no size for a moment.
        E_INVALIDARG => ScreenError::Off,
        _ => trouble(&card, "capture", e),
    })?;
    Ok((monitor, card, capture))
}

/// Opens the first encoder that really makes a key picture out of the current one.
fn start(
    ways: impl Iterator<Item = Way>,
    card: &Card,
    paint: &mut Paint,
    size: (u32, u32),
    fps: u32,
    quality: u8,
    mut problems: Vec<String>,
) -> Result<(Encoder, Way, Vec<u8>), ScreenError> {
    for way in ways {
        for which in encode::encoders(way, card.id) {
            let on_card = (way == Way::Own).then_some(&card.device);
            let picture = paint.picture(on_card.is_none()).map_err(|e| trouble(card, "paint", e))?;
            let first = Encoder::open(&which, on_card, size, fps, quality)
                .and_then(|mut encoder| Ok((encoder.encode(&picture, true, quality)?, encoder)));
            match first {
                Ok((data, encoder)) if h264::is_key(&data) && h264::headers(&data).is_some() => {
                    return Ok((encoder, way, data));
                }
                Ok(_) => problems.push(format!("{}: no key picture", way.name())),
                Err(e) => problems.push(problem(way, e)),
            }
        }
    }
    if card.is_lost() {
        return Err(ScreenError::Changed);
    }
    Err(ScreenError::Failed(format!("no video encoder works: {}", problems.join("; "))))
}

fn problem(way: Way, e: Error) -> String {
    format!("{}: {:08x}", way.name(), e.code().0)
}

/// The size of the pictures: in the shape of the screen, within the limit, and not too much for a phone.
fn decodable(screen: (u32, u32), limit: (u32, u32)) -> (u32, u32) {
    let mut size = fit(screen, limit);
    let squares = |(w, h): (u32, u32)| u64::from(w.div_ceil(16)) * u64::from(h.div_ceil(16));
    while squares(size) > MOST_SQUARES {
        size = fit(screen, (size.0 - size.0.div_ceil(64), size.1));
    }
    size
}

/// Lets this thread go first on a busy PC, as long as its screen is open.
struct Priority(i32);

impl Priority {
    fn raise() -> Self {
        unsafe {
            let before = GetThreadPriority(GetCurrentThread());
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            Self(before)
        }
    }
}

impl Drop for Priority {
    fn drop(&mut self) {
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY(self.0)) };
    }
}

/// Things that a program needs once.
fn prepare() -> windows::core::Result<()> {
    static DONE: OnceLock<Result<(), HRESULT>> = OnceLock::new();
    let start = || unsafe {
        // The thread that opens a screen may not have prepared anything for Windows objects.
        CoIncrementMTAUsage()?;
        MFStartup(MF_VERSION, MFSTARTUP_LITE)
    };
    (*DONE.get_or_init(|| start().map_err(|e| e.code()))).map_err(Error::from)
}

/// Windows shows its lock or permission screen. No program may look at that.
fn locked() -> bool {
    let mut answer = PWSTR::null();
    let mut length = 0;
    unsafe {
        let asked = WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut answer, &mut length);
        let state = answer.0 as *const WTSINFOEXW;
        let session = asked.is_ok()
            && length as usize >= size_of::<WTSINFOEXW>()
            && (*state).Data.WTSInfoExLevel1.SessionFlags == WTS_SESSIONSTATE_LOCK as i32;
        if asked.is_ok() {
            WTSFreeMemory(answer.0 as *mut _);
        }
        match OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) {
            Ok(desktop) => {
                let _ = CloseDesktop(desktop);
                session
            }
            Err(_) => true,
        }
    }
}

fn trouble(card: &Card, what: &str, e: Error) -> ScreenError {
    if card.is_lost() {
        ScreenError::Changed
    } else {
        failed(what, e)
    }
}

fn failed(what: &str, e: Error) -> ScreenError {
    ScreenError::Failed(format!("{what}: {:08x}", e.code().0))
}
