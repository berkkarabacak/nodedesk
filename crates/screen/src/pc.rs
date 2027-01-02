//! The parts put together on Windows.

mod capture;
mod card;
#[cfg(test)]
mod decode;
mod displays;
mod encode;
mod own;
mod paint;
mod plain;
mod still;

use crate::budget::Budget;
use crate::{Checks, Encoded, ScreenError};
use capture::{Capture, Frame, News, Usual};
use card::Card;
use displays::Monitor;
use encode::{Encoder, Way};
use nodedesk_wire::{fit, h264, Display};
use paint::Paint;
pub use own::{alone, lit, monitors, own};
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
    /// See [`Checks::plain`].
    plain: bool,
    monitor: Monitor,
    size: (u32, u32),
    fps: u32,
    way: Way,
    budget: Budget,
    /// The key picture made while opening.
    first: Option<Encoded>,
    /// Somebody wants the newest picture again, and better ...
    repeat: bool,
    /// ... or a key picture ...
    key: bool,
    /// ... or one that changes nothing.
    push: bool,
    at: u64,
    checked: Instant,
    steps: Steps,
    _priority: Priority,
}

/// How long the parts of the opening took, for the log. It takes seconds on some PCs, and then somebody has to
/// find out where.
#[derive(Default)]
struct Steps {
    card: Duration,
    capture: Duration,
    frame: Duration,
    encoder: Duration,
    picture: Duration,
    /// The encoders before the one that works, each with its reason and its time.
    failed: Vec<String>,
}

impl Steps {
    /// Adds up to nearly the whole time, together with the encoders that failed.
    fn describe(&self) -> String {
        let ms = Duration::as_millis;
        let mut all = format!(
            "card {}, capture {}, first frame {}, encoder {}, first picture {}",
            ms(&self.card), ms(&self.capture), ms(&self.frame), ms(&self.encoder), ms(&self.picture)
        );
        if !self.failed.is_empty() {
            all += &format!(", failed before: {}", self.failed.join("; "));
        }
        all
    }
}

impl Screen {
    pub fn open(display: u32, limit: (u32, u32), fps: u32, bitrate: u32, checks: Checks) -> Result<Self, ScreenError> {
        let priority = Priority::raise();
        let mut steps = Steps::default();
        let (monitor, card, capture) = begin(display, fps, &checks, false, &mut steps)?;
        let begun = Instant::now();
        let trouble = |what: &'static str| {
            let card = &card;
            move |e: Error| trouble(card, what, e)
        };
        let source = capture.size();
        let size = decodable(source, limit);
        let mut paint = Paint::new(&card, source, size, monitor.white).map_err(trouble("paint"))?;
        steps.picture = begun.elapsed();
        let begun = Instant::now();
        let News::Frame(frame) = capture.wait(Instant::now() + FIRST) else {
            return Err(ScreenError::Off);
        };
        steps.frame = begun.elapsed();
        let begun = Instant::now();
        let blocks = frame.texture().and_then(|t| paint.draw(&t)).map_err(trouble("paint"))?;
        let at = frame.at;
        drop(frame);
        let mut budget = Budget::new(bitrate);
        budget.look(blocks.into_iter(), at);
        budget.look_closer(paint.lines().map_err(trouble("paint"))?);
        paint.accept();
        let quality = budget.choose(true, false, at);
        let ways = Way::ALL.into_iter().enumerate().filter(|(i, _)| checks.way.is_none_or(|w| w == *i));
        steps.picture += begun.elapsed();
        let (encoder, way, data) = start(ways.map(|(_, w)| w), &card, &mut paint, size, fps, quality, &mut steps)?;
        budget.spent(data.len());
        Ok(Self {
            capture,
            encoder,
            paint,
            card,
            display,
            plain: checks.plain,
            monitor,
            size,
            fps,
            way,
            budget,
            first: Some(Encoded { key: true, new: true, at, data }),
            repeat: false,
            key: false,
            push: false,
            at,
            checked: Instant::now(),
            steps,
            _priority: priority,
        })
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn size_within(&self, limit: (u32, u32)) -> (u32, u32) {
        decodable(self.capture.size(), limit)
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
            let again = self.repeat || self.push;
            let until = if again { Instant::now() } else { end.min(self.checked + CHECK) };
            let new = match self.capture.wait(until) {
                News::Gone => {
                    self.check()?;
                    return Err(ScreenError::Changed);
                }
                News::Frame(frame) => self.take(frame)?,
                News::Nothing => None,
            };
            match new {
                Some(at) => return self.encode(at, true).map(Some),
                None if again => return self.encode(now(), false).map(Some),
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

    pub fn push(&mut self) {
        self.push = self.first.is_none();
    }

    pub fn set_bitrate(&mut self, bits_per_second: u32) {
        self.budget.set_rate(bits_per_second);
    }

    pub fn set_fps(&mut self, fps: u32) {
        self.fps = fps;
        self.capture.set_fps(fps);
    }

    pub fn steps(&self) -> String {
        self.steps.describe()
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

    /// Encodes the picture painted last. `new`: something in it is.
    fn encode(&mut self, at: u64, new: bool) -> Result<Encoded, ScreenError> {
        let (better, key) = (std::mem::take(&mut self.repeat), std::mem::take(&mut self.key));
        let push = std::mem::take(&mut self.push) && !new && !better;
        let quality = if push { self.budget.repeat() } else { self.budget.choose(key, better, now()) };
        let picture = self.paint.picture(self.way != Way::Own).map_err(|e| trouble(&self.card, "paint", e))?;
        let data = match self.encoder.encode(&picture, key, quality) {
            Ok(data) => data,
            Err(e) => self.replace(e)?,
        };
        self.budget.spent(data.len());
        // Every picture has its own time, even if two come from the same moment.
        self.at = at.max(self.at + 1);
        Ok(Encoded { key: h264::is_key(&data), new, at: self.at, data })
    }

    /// The encoder has failed. Goes on with the next kind, which begins with a key picture.
    fn replace(&mut self, e: Error) -> Result<Vec<u8>, ScreenError> {
        let quality = self.budget.choose(true, false, now());
        let ways = Way::ALL.into_iter().skip_while(|w| *w != self.way).skip(1);
        let mut steps = Steps { failed: vec![problem(self.way, e)], ..Steps::default() };
        let (encoder, way, data) =
            start(ways, &self.card, &mut self.paint, self.size, self.fps, quality, &mut steps)?;
        (self.encoder, self.way) = (encoder, way);
        Ok(data)
    }

    fn check(&mut self) -> Result<(), ScreenError> {
        self.checked = Instant::now();
        if !self.plain && locked() {
            return Err(ScreenError::Locked);
        }
        let monitor = find(self.display, self.plain)?;
        if monitor != self.monitor || self.card.is_lost() {
            return Err(ScreenError::Changed);
        }
        Ok(())
    }
}

fn find(display: u32, plain: bool) -> Result<Monitor, ScreenError> {
    let mut monitor = displays::find(display).ok_or(ScreenError::Off)?;
    if plain {
        // This way always gives ordinary colours.
        monitor.white = None;
    }
    Ok(monitor)
}

/// Starts to receive the pictures of a screen.
fn begin(
    display: u32,
    fps: u32,
    checks: &Checks,
    pointer: bool,
    steps: &mut Steps,
) -> Result<(Monitor, Card, Capture), ScreenError> {
    let begun = Instant::now();
    prepare().map_err(|e| failed("prepare", e))?;
    if !checks.plain && locked() {
        return Err(ScreenError::Locked);
    }
    let monitor = find(display, checks.plain)?;
    let card = Card::of(&monitor).map_err(|e| failed("graphics", e))?;
    steps.card = begun.elapsed();
    let begun = Instant::now();
    let capture = if checks.plain {
        Capture::plain(&card.device, &monitor)
    } else {
        Usual::start(&card.device, &monitor, fps, checks.find_changes, pointer).map(Capture::Usual)
    };
    let capture = capture.map_err(|e| match e.code() {
        // The screen has just been switched off, or it has no size for a moment.
        E_INVALIDARG => ScreenError::Off,
        _ => trouble(&card, "capture", e),
    })?;
    steps.capture = begun.elapsed();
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
    steps: &mut Steps,
) -> Result<(Encoder, Way, Vec<u8>), ScreenError> {
    for way in ways {
        // Windows takes a while to find them, above all for the first time.
        let mut begun = Instant::now();
        for which in encode::encoders(way, card.id) {
            let on_card = (way == Way::Own).then_some(&card.device);
            let picture = paint.picture(on_card.is_none()).map_err(|e| trouble(card, "paint", e))?;
            let first = Encoder::open(&which, on_card, size, fps, quality).and_then(|mut encoder| {
                let opened = Instant::now();
                Ok((encoder.encode(&picture, true, quality)?, encoder, opened))
            });
            let failure = match first {
                Ok((data, encoder, opened)) if h264::is_key(&data) && h264::headers(&data).is_some() => {
                    steps.encoder = opened.duration_since(begun);
                    steps.picture += opened.elapsed();
                    return Ok((encoder, way, data));
                }
                Ok(_) => format!("{}: no key picture", way.name()),
                Err(e) => problem(way, e),
            };
            steps.failed.push(format!("{failure} after {} ms", begun.elapsed().as_millis()));
            begun = Instant::now();
        }
    }
    if card.is_lost() {
        return Err(ScreenError::Changed);
    }
    Err(ScreenError::Failed(format!("no video encoder works: {}", steps.failed.join("; "))))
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

#[cfg(test)]
mod tests {
    use super::decode::Decoder;
    use super::paint::tests::{screen, Colour};
    use super::*;
    use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;

    /// A multiple of 16, so that nothing is added at the edges.
    const SIZE: (u32, u32) = (1280, 800);

    /// A page that nobody has: lines of thin strokes like small text, a photo and coloured boxes with thin frames.
    /// `seed` chooses what is written.
    fn page(seed: u32) -> impl Fn(u32, u32) -> Colour {
        const SIDE: u32 = 900;
        const PHOTO: u32 = 400;
        fn mix(a: u32, b: u32, c: u32) -> u32 {
            let n = a.wrapping_mul(0x9e37_79b1) ^ b.wrapping_mul(0x85eb_ca77) ^ c.wrapping_mul(0xc2b2_ae3d);
            (n ^ n >> 15).wrapping_mul(0x2c1b_3c6d) >> 16
        }
        move |x, y| {
            if x >= SIDE && y < PHOTO {
                let (across, down) = (f64::from(x - SIDE) / 380.0, f64::from(y) / 400.0);
                let wave = ((across * 23.0 + f64::from(seed)).sin() * (down * 17.0).cos() + 1.0) / 2.0;
                let grain = f64::from(mix(x, y, 7) % 100) / 1000.0;
                return [wave * 0.8, down * 0.7, across * 0.9].map(|c| (c + grain).min(1.0));
            }
            if x >= SIDE {
                let (x, y) = (x - SIDE, y - PHOTO);
                let colour = mix(x / 65, y / 60, 3);
                let frame = x % 65 == 0 || y % 60 == 0;
                return if frame { [0.0; 3] } else { [0, 4, 8].map(|part| f64::from(colour >> part & 15) / 15.0) };
            }
            let (letter, column, row) = (mix(y / 22, x / 9, seed), x % 9, y % 22);
            let stroke = mix(letter, row / 3, 1) % 7;
            let ink = [stroke, letter % 7].contains(&column) || row == 4 + letter % 14 && column < 7;
            if (4..18).contains(&row) && letter % 6 != 0 && ink { [0.1, 0.1, 0.15] } else { [1.0; 3] }
        }
    }

    /// Everything that comes after the capture, and a viewer that shows what it gets.
    struct Studio {
        paint: Paint,
        encoder: Encoder,
        way: Way,
        budget: Budget,
        viewer: Decoder,
        now: u64,
        original: Vec<u8>,
        shown: Vec<u8>,
    }

    impl Studio {
        /// With the first of these ways that works. `None` if there is none, or no decoder for its pictures.
        fn open(card: &Card, ways: &[Way], rate: u32, first: &ID3D11Texture2D) -> Option<Self> {
            let mut paint = Paint::new(card, SIZE, SIZE, None).unwrap();
            let mut budget = Budget::new(rate);
            budget.look(paint.draw(first).unwrap().into_iter(), 0);
            budget.look_closer(paint.lines().unwrap());
            paint.accept();
            let quality = budget.choose(true, false, 0);
            let mut viewer = Decoder::open(SIZE).ok()?;
            let (encoder, way, data) =
                start(ways.iter().copied(), card, &mut paint, SIZE, 60, quality, &mut Steps::default()).ok()?;
            budget.spent(data.len());
            let shown = viewer.decode(&data).unwrap();
            let original = pixels(&mut paint);
            Some(Self { paint, encoder, way, budget, viewer, now: 0, original, shown })
        }

        fn show(&mut self, screen: &ID3D11Texture2D) {
            self.now += 1_000_000;
            assert!(self.budget.look(self.paint.draw(screen).unwrap().into_iter(), self.now));
            self.budget.look_closer(self.paint.lines().unwrap());
            self.paint.accept();
            self.original = pixels(&mut self.paint);
            let quality = self.budget.choose(false, false, self.now);
            self.encode(quality);
        }

        /// The quality and the size.
        fn better(&mut self) -> (u8, usize) {
            self.now += 90_000;
            let quality = self.budget.choose(false, true, self.now);
            (quality, self.encode(quality))
        }

        fn push(&mut self) -> usize {
            let quality = self.budget.repeat();
            self.encode(quality)
        }

        fn encode(&mut self, quality: u8) -> usize {
            let picture = self.paint.picture(self.way != Way::Own).unwrap();
            let data = self.encoder.encode(&picture, false, quality).unwrap();
            assert!(!h264::is_key(&data));
            self.budget.spent(data.len());
            self.shown = self.viewer.decode(&data).unwrap();
            data.len()
        }

        /// How far each square of 8 x 8 values is from the original, as a sum of squares.
        fn wrong(&self) -> Vec<u32> {
            let width = SIZE.0 as usize;
            let mut squares = vec![0; self.original.len() / 64];
            for (at, (a, b)) in self.original.iter().zip(&self.shown).enumerate() {
                let (x, y) = (at % width, at / width);
                squares[y / 8 * (width / 8) + x / 8] += u32::from(a.abs_diff(*b)).pow(2);
            }
            squares
        }
    }

    /// The picture as the encoder gets it.
    fn pixels(paint: &mut Paint) -> Vec<u8> {
        let buffer = paint.picture(true).unwrap();
        let (mut start, mut length) = (std::ptr::null_mut(), 0);
        unsafe {
            buffer.Lock(&mut start, None, Some(&mut length)).unwrap();
            let pixels = std::slice::from_raw_parts(start, length as usize).to_vec();
            buffer.Unlock().unwrap();
            pixels
        }
    }

    /// The host lets in eight devices, and each of them has an encoder of its own. A graphics card may not have that
    /// many, but then another way has to be found.
    #[test]
    fn eight_viewers_get_pictures_at_the_same_time() {
        if prepare().is_err() {
            return println!("This Windows has no video parts");
        }
        let monitor = displays::all().first().and_then(|d| displays::find(d.id));
        let card = || monitor.as_ref().and_then(|m| Card::of(m).ok()).unwrap_or_else(Card::for_tests);
        // As in the host, everybody has their own connection to the graphics card.
        let cards: Vec<_> = (0..8).map(|_| card()).collect();
        let pages = |seed| -> Vec<_> { cards.iter().map(|card| screen(card, SIZE, None, page(seed))).collect() };
        let (first, second) = (pages(1), pages(2));
        let mut studios = vec![];
        for (card, first) in cards.iter().zip(&first) {
            let Some(studio) = Studio::open(card, &Way::ALL, 40_000_000, first) else {
                assert!(studios.is_empty(), "no pictures for viewer {}", studios.len() + 1);
                return println!("This PC has no encoder, or nothing that decodes");
            };
            studios.push(studio);
        }
        println!("{:?}", studios.iter().map(|studio| studio.way).collect::<Vec<_>>());
        for (studio, second) in studios.iter_mut().zip(&second) {
            studio.show(second);
        }
        let end = |studio: &mut Studio| {
            assert!((0..12).any(|_| studio.better().0 == 51), "the host does not ask more often");
            studio.wrong().iter().map(|n| u64::from(*n)).sum::<u64>() / studio.original.len() as u64
        };
        let ends: Vec<_> = studios.iter_mut().map(end).collect();
        assert!(ends.iter().all(|wrong| *wrong < 16), "{ends:?}");
    }

    /// With the encoders of this PC and a made-up page. Nobody's screen is needed.
    #[test]
    fn a_push_is_tiny_and_the_viewer_does_not_see_it() {
        // Worse by 4 of 256 on average within a square of 8 x 8. Nobody sees that.
        const VISIBLE: i64 = 64 * 4 * 4;
        let sum = |squares: &[u32]| squares.iter().map(|n| u64::from(*n)).sum::<u64>();
        // Some graphics cards change a square or two of all 24,000 a little more.
        let unseen = |worse: &[i64]| worse[0] < 4 * VISIBLE && worse[4] < VISIBLE;
        // The largest of three pushes, and how much worse the squares to the right of `from` got, the worst ones first.
        let push = |studio: &mut Studio, from: u32| {
            let before = studio.wrong();
            let size = (0..3).map(|_| studio.push()).max().unwrap();
            let after = studio.wrong();
            // Not every encoder repeats a picture exactly.
            assert!(sum(&after) <= sum(&before) / 1000 * 1002, "{} to {}", sum(&before), sum(&after));
            let columns = SIZE.0 as usize / 8;
            let squares = before.iter().zip(&after).enumerate().filter(|(i, _)| i % columns >= from as usize / 8);
            let mut worse: Vec<_> = squares.map(|(_, (a, b))| i64::from(*b) - i64::from(*a)).collect();
            worse.sort_unstable_by(|a, b| b.cmp(a));
            (size, worse[..5].to_vec())
        };
        if prepare().is_err() {
            return println!("This Windows has no video parts");
        }
        let monitor = displays::all().first().and_then(|d| displays::find(d.id));
        let card = monitor.and_then(|m| Card::of(&m).ok()).unwrap_or_else(Card::for_tests);
        let first = screen(&card, SIZE, None, page(1));
        let second = screen(&card, SIZE, None, page(2));
        // Another page on the left. The right side stays as it is.
        let half = screen(&card, SIZE, None, |x, y| if x < 640 { page(3)(x, y) } else { page(2)(x, y) });
        for (way, rate) in Way::ALL.into_iter().flat_map(|way| [(way, 400_000), (way, 40_000_000)]) {
            // What the viewer sees at the end, and the qualities on the way there: with pushes and without.
            let runs = [true, false].map(|pushing| {
                let mut studio = Studio::open(&card, &[way], rate, &first)?;
                studio.show(&second);
                let coarse = if pushing { push(&mut studio, 0).0 } else { 0 };
                assert!(coarse < 1500, "{way:?}, {rate}: {coarse} bytes, and the host would not go on");
                let mut steps = vec![];
                while steps.last() != Some(&51) {
                    steps.push(studio.better().0);
                    assert!(steps.len() <= 12, "{way:?}, {rate}: the host does not ask more often");
                }
                let end = sum(&studio.wrong());
                if pushing {
                    let (size, worse) = push(&mut studio, 0);
                    assert!(size < 200 && unseen(&worse), "{way:?}, {rate}: {size} bytes, worse by {worse:?}");
                    studio.show(&half);
                    let (size, worse) = push(&mut studio, 640 + 64);
                    assert!(size < 1500 && unseen(&worse), "{way:?}, {rate}: {size} bytes, worse by {worse:?}");
                }
                Some((steps, end))
            });
            let [Some((pushed, end)), Some((plain, usual))] = runs else {
                println!("{way:?}: this PC has none, or nothing that decodes");
                continue;
            };
            println!("{way:?}, {rate}: {pushed:?} and {plain:?}, wrong by {end} and {usual}");
            assert!(pushed.len().abs_diff(plain.len()) <= 1 && pushed.iter().rev().nth(1) == plain.iter().rev().nth(1));
            assert!(end <= usual / 10 * 11, "{way:?}, {rate}: {end} in place of {usual}");
        }
    }

    #[test]
    fn the_log_says_what_took_how_long() {
        let ms = Duration::from_millis;
        let mut steps =
            Steps { card: ms(695), capture: ms(195), frame: ms(82), encoder: ms(754), picture: ms(13), failed: vec![] };
        let usual = "card 695, capture 195, first frame 82, encoder 754, first picture 13";
        assert_eq!(steps.describe(), usual);
        steps.failed = vec!["hardware: 80004005 after 3001 ms".into(), "hardware: no key picture after 40 ms".into()];
        let failed = "failed before: hardware: 80004005 after 3001 ms; hardware: no key picture after 40 ms";
        assert_eq!(steps.describe(), format!("{usual}, {failed}"));
    }
}
