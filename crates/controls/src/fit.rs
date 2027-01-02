//! Gives a screen of this PC the shape of the device that shows it, and text that can be read there.
//!
//! It takes the size that fits best out of those that the screen knows. Only the virtual screen can learn the exact one,
//! see [`exact`]. What it was before is in a
//! file until it is so again. What the person or Windows changes meanwhile is left alone, for example when a monitor is
//! connected.

use crate::awake::no_screen_saver;
use crate::keeper::{Keeper, SCREEN};
use nodedesk_wire::PLAIN;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use windows::core::{BOOL, PCWSTR};
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, TRUE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::*;

/// A connection that is only lost for a moment should not make everything jump twice.
const PATIENCE: Duration = Duration::from_secs(60);
/// Programs need a moment until they have understood the new size of text.
const SETTLE: Duration = Duration::from_millis(400);
/// Many windows do not fit into less, counted in points as large as a pixel at 100 percent.
const ROOM: u32 = 600;
/// A phone is held about half as far away as a monitor stands.
const NEAR: f64 = 0.55;
/// The automatic quality sends no larger picture of a large screen, and text that was made smaller on the way is blurred.
const SENT: u32 = 1920;
/// Every size of text and icons that Windows knows, in percent.
const SCALES: [u32; 12] = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500];

/// What a device needs.
#[derive(Debug, Clone, PartialEq)]
pub struct Wish {
    /// Which device this is. After a lost connection it may take over from itself.
    pub who: String,
    /// The room for the picture there, in its pixels, and how many of them are in an inch.
    pub room: (u32, u32),
    pub dots: u32,
    /// What the person chose instead of what fits best.
    pub size: Option<(u32, u32)>,
    pub scale: Option<u32>,
}

/// How the screen is now, and what else there is.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Shape {
    pub size: (u32, u32),
    /// 0 if Windows does not say it.
    pub scale: u32,
    pub sizes: Vec<(u32, u32)>,
    pub scales: Vec<u32>,
}

#[derive(Debug, PartialEq)]
pub enum Refused {
    /// Another device has it in its own shape.
    Taken,
    Not(&'static str),
}

/// There is one for the whole PC.
static NOW: Mutex<Option<Held>> = Mutex::new(None);
/// Counts every [`Fit`].
static TURNS: AtomicU64 = AtomicU64::new(1);

struct Held {
    /// The device whose [`Fit`] decides. Nobody, for a while after it is gone.
    owner: Option<String>,
    /// The number of the last one that decided.
    turn: u64,
    file: PathBuf,
    change: Change,
    windows: Vec<(isize, RECT)>,
    _keeper: Keeper,
}

/// As long as this exists, the screen stays in this shape, and a little longer.
pub struct Fit(u64);

impl Fit {
    /// What has to be undone goes to `file`. The program must call [`crate::keeper::keeper`] first of all.
    pub fn begin(file: &Path, display: u32, wish: &Wish) -> Result<(Self, Shape), Refused> {
        no_screen_saver();
        let _aware = Aware::now();
        let mut now = hold();
        if now.as_ref().is_some_and(|held| held.owner.as_ref().is_some_and(|who| *who != wish.who)) {
            return Err(Refused::Taken);
        }
        // The same screen can simply stay as it is. Another one gets its own shape back first.
        if now.as_ref().is_some_and(|held| held.change.display != display) {
            now.take().into_iter().for_each(Held::undo);
        }
        if now.is_none() {
            undo(file);
            let before = Mode::of(display).ok_or(Refused::Not("the screen is gone"))?;
            // Windows can show a monitor that is gone in a size that it could not make again.
            if !before.possible(display) {
                return Err(Refused::Not("Windows could not bring its present size back"));
            }
            let scale = Scale::of(display).map_or(0, |scale| scale.now());
            let change = Change { display, before, scale, ours: before, our_scale: scale };
            write(file, &change).map_err(|_| Refused::Not("its present size cannot be remembered"))?;
            let _keeper = Keeper::start(SCREEN, file);
            *now = Some(Held { owner: None, turn: 0, file: file.into(), change, windows: windows(), _keeper });
        }
        let Some(held) = now.as_mut() else { return Err(Refused::Not("the screen is gone")) };
        match held.shape(wish) {
            Ok(shape) => {
                held.turn = TURNS.fetch_add(1, Relaxed);
                held.owner = Some(wish.who.clone());
                Ok((Self(held.turn), shape))
            }
            Err(why) => {
                now.take().into_iter().for_each(Held::undo);
                Err(Refused::Not(why))
            }
        }
    }

    /// The device was turned, or the person chose something else.
    pub fn change(&self, wish: &Wish) -> Result<Shape, Refused> {
        no_screen_saver();
        let _aware = Aware::now();
        match hold().as_mut().filter(|held| held.turn == self.0) {
            Some(held) => held.shape(wish).map_err(Refused::Not),
            None => Err(Refused::Taken),
        }
    }

    /// The person does not want it any more, so nothing has to wait.
    pub fn end(self) {
        self.leave(Duration::ZERO);
        std::mem::forget(self);
    }

    /// From now on nobody decides, and after this time everything is as before, unless somebody has begun until then.
    fn leave(&self, time: Duration) {
        let turn = self.0;
        match hold().as_mut().filter(|held| held.turn == turn) {
            Some(held) => held.owner = None,
            None => return,
        }
        // The windows take a moment, and the person already goes on.
        std::thread::spawn(move || {
            std::thread::sleep(time);
            let _aware = Aware::now();
            let mut now = hold();
            if now.as_ref().is_some_and(|held| held.turn == turn && held.owner.is_none()) {
                now.take().into_iter().for_each(Held::undo);
            }
        });
    }
}

impl Drop for Fit {
    fn drop(&mut self) {
        self.leave(PATIENCE);
    }
}

/// Undoes what is still in `file`, unless a device needs it at the moment.
pub fn mend(file: &Path) {
    let now = hold();
    if now.is_none() && file.exists() {
        let _aware = Aware::now();
        undo(file);
    }
}

/// Nobody waits any more.
#[cfg(test)]
fn end() {
    let _aware = Aware::now();
    hold().take().into_iter().for_each(Held::undo);
}

fn hold() -> MutexGuard<'static, Option<Held>> {
    NOW.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Held {
    fn shape(&mut self, wish: &Wish) -> Result<Shape, &'static str> {
        let display = self.change.display;
        let mode = Mode::of(display).ok_or("the screen is gone")?;
        let sizes = sizes(display, wish.room);
        let (own, letters) = exact(wish.room, wish.dots);
        let right = || Some(own).filter(|own| sizes.contains(own)).or_else(|| best(&sizes, wish.room));
        let size = chosen(&sizes, wish.size).or_else(right).ok_or("the screen knows no other size")?;
        let new = mode.turned_to(size);
        if (new.size, new.turn) != (mode.size, mode.turn) {
            // Written down first. Otherwise nobody could tell after a crash whose size that is.
            self.change.ours = new;
            write(&self.file, &self.change).map_err(|_| "its present size cannot be remembered")?;
            if !new.set(display, false) {
                return Err("Windows refused the size");
            }
        }
        let mut shape = Shape { size, scale: 0, sizes, scales: vec![] };
        // It depends on the size, so Windows has to be asked again.
        if let Some(scale) = Scale::of(display) {
            shape.scales = scale.all().to_vec();
            let wanted = wish.scale.or((size == own).then_some(letters));
            shape.scale = wanted.filter(|one| shape.scales.contains(one)).unwrap_or_else(|| readable(size, wish.room, wish.dots, &shape.scales));
            self.change.our_scale = shape.scale;
            write(&self.file, &self.change).map_err(|_| "its present size cannot be remembered")?;
            if scale.now() != shape.scale && !scale.set(shape.scale) {
                shape.scale = scale.now();
                self.change.our_scale = shape.scale;
            }
        }
        Ok(shape)
    }

    fn undo(self) {
        if self.change.undo() {
            std::fs::remove_file(&self.file).ok();
            // A program that changes the size of its text just then may choose another size for its window once more.
            for _ in 0..3 {
                std::thread::sleep(SETTLE);
                if !put_back(&self.windows) {
                    break;
                }
            }
        }
    }
}

/// What was changed, and what it was before.
#[derive(Debug, Clone, PartialEq)]
struct Change {
    display: u32,
    before: Mode,
    scale: u32,
    ours: Mode,
    our_scale: u32,
}

impl Change {
    /// False if Windows refuses it now. Somebody can try again later.
    fn undo(&self) -> bool {
        let Some(mode) = Mode::of(self.display) else { return true };
        // Somebody else has changed it since, so it is theirs.
        if (mode.size, mode.turn) != (self.ours.size, self.ours.turn) {
            return true;
        }
        let kept = Scale::of(self.display).is_none_or(|scale| scale.now() == self.our_scale);
        if (mode.size, mode.turn) != (self.before.size, self.before.turn)
            && !self.before.set(self.display, true)
            && !self.before.set(self.display, false)
        {
            return false;
        }
        if let Some(scale) = Scale::of(self.display).filter(|scale| kept && self.scale != 0 && scale.now() != self.scale) {
            scale.set(self.scale);
        }
        true
    }

    fn line(&self) -> String {
        let mode = |mode: &Mode| format!("{} {} {} {}", mode.size.0, mode.size.1, mode.turn, mode.rate);
        format!("{} {} {} {} {}", self.display, mode(&self.before), self.scale, mode(&self.ours), self.our_scale)
    }

    fn read(line: &str) -> Option<Self> {
        let all: Vec<u32> = line.split_whitespace().map(|word| word.parse().ok()).collect::<Option<_>>()?;
        let [display, w, h, turn, rate, scale, our_w, our_h, our_turn, our_rate, our_scale] = all[..] else { return None };
        let before = Mode { size: (w, h), turn, rate };
        Some(Self { display, before, scale, ours: Mode { size: (our_w, our_h), turn: our_turn, rate: our_rate }, our_scale })
    }
}

fn undo(file: &Path) {
    let Ok(line) = std::fs::read_to_string(file) else { return };
    if Change::read(&line).is_none_or(|change| change.undo()) {
        std::fs::remove_file(file).ok();
    }
}

/// The old file stays whole until the new one is.
fn write(file: &Path, change: &Change) -> std::io::Result<()> {
    let new = file.with_extension("new");
    std::fs::write(&new, change.line())?;
    std::fs::rename(new, file)
}

/// How much of the room a picture fills, from 0 to 1, and how many of its own pixels it has for each of the room's.
fn fills(size: (u32, u32), room: (u32, u32)) -> (f64, f64) {
    let (across, down) = (f64::from(room.0) / f64::from(size.0), f64::from(room.1) / f64::from(size.1));
    let by = across.min(down);
    (by / across.max(down), 1.0 / by)
}

/// What the person chose, also after the device was turned.
fn chosen(sizes: &[(u32, u32)], size: Option<(u32, u32)>) -> Option<(u32, u32)> {
    let (w, h) = size?;
    [(w, h), (h, w)].into_iter().find(|size| sizes.contains(size))
}

/// The size that fits best. One that fills a little less but is much sharper is better.
fn best(sizes: &[(u32, u32)], room: (u32, u32)) -> Option<(u32, u32)> {
    let good = |size: &(u32, u32)| {
        let (full, sharp) = fills(*size, room);
        full * sharp.min(1.0 / sharp).sqrt()
    };
    let best = |all: &mut dyn Iterator<Item = (u32, u32)>| all.max_by(|a, b| good(a).total_cmp(&good(b)));
    best(&mut sizes.iter().copied().filter(|(w, h)| *w.max(h) <= SENT)).or_else(|| best(&mut sizes.iter().copied()))
}

/// The size with exactly the shape of the room, and how large text is there. The text is as large as it is good for the
/// device and leaves enough room for windows. There are as many pixels as the automatic quality sends without making
/// them fewer.
pub fn exact(room: (u32, u32), dots: u32) -> ((u32, u32), u32) {
    let (across, down) = (f64::from(room.0.max(2)), f64::from(room.1.max(2)));
    // Pixels of the device for each point.
    let text = (f64::from(dots) * NEAR / 96.0).min(across.min(down) / f64::from(ROOM)).max(1.0);
    let all = across * down;
    let fits = |by: f64| by <= 1.0 && all * by * by <= f64::from(PLAIN);
    let good = SCALES.iter().rev().map(|scale| (f64::from(*scale) / 100.0 / text, *scale)).find(|(by, _)| fits(*by));
    let (by, scale) = good.unwrap_or(((f64::from(PLAIN) / all).sqrt().min(1.0), SCALES[0]));
    let even = |side: f64| (side * by / 2.0).round() as u32 * 2;
    ((even(across), even(down)), scale)
}

/// Whether this screen can have this size, turned or not.
pub fn knows(display: u32, size: (u32, u32)) -> bool {
    chosen(&sizes(display, size), Some(size)).is_some()
}

/// How large text has to be so that it can be read there. A phone is held about half as far away as a monitor stands,
/// and there it is right with 96 dots in an inch.
fn readable(size: (u32, u32), room: (u32, u32), dots: u32, scales: &[u32]) -> u32 {
    let wanted = f64::from(dots) * fills(size, room).1 / 96.0 * 100.0 * NEAR;
    let most = size.0.min(size.1) * 100 / ROOM;
    let near = |scale: &u32| (f64::from(*scale) - wanted).abs();
    let fit = scales.iter().copied().filter(|scale| *scale <= most).min_by(|a, b| near(a).total_cmp(&near(b)));
    fit.or(scales.first().copied()).unwrap_or(100)
}

/// Size and direction of a screen.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Mode {
    size: (u32, u32),
    /// Quarters of a turn, as Windows counts them.
    turn: u32,
    rate: u32,
}

impl Mode {
    fn of(display: u32) -> Option<Self> {
        let mode = ask(display, ENUM_CURRENT_SETTINGS)?;
        // SAFETY: for a screen Windows fills in this part.
        let turn = unsafe { mode.Anonymous1.Anonymous2.dmDisplayOrientation }.0;
        Some(Self { size: (mode.dmPelsWidth, mode.dmPelsHeight), turn, rate: mode.dmDisplayFrequency })
    }

    /// The same screen with this size, turned if it has to be.
    fn turned_to(self, size: (u32, u32)) -> Self {
        let lies = |(across, down): (u32, u32)| across >= down;
        let turn = if lies(size) == lies(self.size) { self.turn } else if self.turn.is_multiple_of(2) { 1 } else { 0 };
        Self { size, turn, ..self }
    }

    fn possible(&self, display: u32) -> bool {
        self.give(display, true, CDS_TEST)
    }

    /// `exact`: also with the same pictures per second.
    fn set(&self, display: u32, exact: bool) -> bool {
        // Windows does not keep it, so after its next start everything is as always.
        self.give(display, exact, CDS_TYPE(0))
    }

    fn give(&self, display: u32, exact: bool, how: CDS_TYPE) -> bool {
        let Some(mut mode) = ask(display, ENUM_CURRENT_SETTINGS) else { return false };
        (mode.dmPelsWidth, mode.dmPelsHeight) = self.size;
        mode.dmDisplayFrequency = self.rate;
        mode.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYORIENTATION;
        if exact {
            mode.dmFields |= DM_DISPLAYFREQUENCY;
        }
        // SAFETY: both live longer than the call.
        unsafe {
            mode.Anonymous1.Anonymous2.dmDisplayOrientation = DEVMODE_DISPLAY_ORIENTATION(self.turn);
            ChangeDisplaySettingsExW(PCWSTR(device(display).as_ptr()), Some(&mode), None, how, None) == DISP_CHANGE_SUCCESSFUL
        }
    }
}

fn device(display: u32) -> Vec<u16> {
    format!(r"\\.\DISPLAY{display}").encode_utf16().chain([0]).collect()
}

fn ask(display: u32, which: ENUM_DISPLAY_SETTINGS_MODE) -> Option<DEVMODEW> {
    let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    // SAFETY: both live longer than the call.
    unsafe { EnumDisplaySettingsW(PCWSTR(device(display).as_ptr()), which, &mut mode) }.as_bool().then_some(mode)
}

/// What the screen knows, the largest first, turned like the room.
fn sizes(display: u32, room: (u32, u32)) -> Vec<(u32, u32)> {
    let all = (0..).map_while(|nth| ask(display, ENUM_DISPLAY_SETTINGS_MODE(nth)));
    turned(all.map(|mode| (mode.dmPelsWidth, mode.dmPelsHeight)), room)
}

fn turned(all: impl Iterator<Item = (u32, u32)>, room: (u32, u32)) -> Vec<(u32, u32)> {
    let mut all: Vec<_> = all.map(|(a, b)| (a.max(b), a.min(b))).filter(|(_, short)| *short >= ROOM).collect();
    all.sort_by_key(|(long, short)| std::cmp::Reverse((long * short, *long)));
    all.dedup();
    if room.0 < room.1 {
        all.iter_mut().for_each(|(a, b)| std::mem::swap(a, b));
    }
    all
}

/// How large text and icons are on one screen. Windows only tells its own settings page about it, so everything is
/// checked, and nothing is changed if the answer looks different one day.
struct Scale {
    source: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    /// Places in [`SCALES`]: the one that Windows recommends, the present one and the last possible one.
    usual: usize,
    now: usize,
    most: usize,
}

const GET_SCALE: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_TYPE(-3);
const SET_SCALE: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_TYPE(-4);

/// Steps from the recommended one.
#[repr(C)]
struct Steps {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    least: i32,
    now: i32,
    most: i32,
}

#[repr(C)]
struct Step {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    now: i32,
}

impl Scale {
    fn of(display: u32) -> Option<Self> {
        let source = source(display)?;
        let header = DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: GET_SCALE, size: size_of::<Steps>() as u32, ..source };
        let mut steps = Steps { header, least: 1, now: 1, most: 1 };
        // SAFETY: the header says how large the rest is.
        if unsafe { DisplayConfigGetDeviceInfo(&mut steps.header) } != 0 {
            return None;
        }
        let (usual, now, most) = places(steps.least, steps.now, steps.most)?;
        Some(Self { source, usual, now, most })
    }

    fn now(&self) -> u32 {
        SCALES[self.now]
    }

    fn all(&self) -> &'static [u32] {
        &SCALES[..=self.most]
    }

    fn set(&self, scale: u32) -> bool {
        let Some(place) = self.all().iter().position(|one| *one == scale) else { return false };
        let header = DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: SET_SCALE, size: size_of::<Step>() as u32, ..self.source };
        let step = Step { header, now: place as i32 - self.usual as i32 };
        // SAFETY: the header says how large the rest is.
        unsafe { DisplayConfigSetDeviceInfo(&step.header) == 0 }
    }
}

/// `None` if the steps make no sense.
fn places(least: i32, now: i32, most: i32) -> Option<(usize, usize, usize)> {
    let place = |step: i32| usize::try_from(step.checked_sub(least)?).ok().filter(|place| *place < SCALES.len());
    let (usual, most) = (place(0)?, place(most)?);
    // Windows remembers the step also when the present size does not allow that much. It uses the last one then.
    Some((usual, place(now)?.min(most), most))
}

/// Which of the graphics cards' pictures is on this screen.
fn source(display: u32) -> Option<DISPLAYCONFIG_DEVICE_INFO_HEADER> {
    let (mut paths, mut modes) = (0, 0);
    // SAFETY: Windows fills in no more than fits.
    let paths = unsafe {
        GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes).ok().ok()?;
        let mut path = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
        let mut mode = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
        QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut paths, path.as_mut_ptr(), &mut modes, mode.as_mut_ptr(), None).ok().ok()?;
        path.truncate(paths as usize);
        path
    };
    let wanted = device(display);
    paths.into_iter().find_map(|path| {
        let header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
            adapterId: path.sourceInfo.adapterId,
            id: path.sourceInfo.id,
        };
        let mut name = DISPLAYCONFIG_SOURCE_DEVICE_NAME { header, ..Default::default() };
        // SAFETY: the header says how large the rest is.
        let known = unsafe { DisplayConfigGetDeviceInfo(&mut name.header) } == 0;
        (known && name.viewGdiDeviceName.starts_with(&wanted)).then_some(name.header)
    })
}

/// Where every open window is. Windows moves them when the screen gets smaller, and not back.
fn windows() -> Vec<(isize, RECT)> {
    unsafe extern "system" fn add(window: HWND, list: LPARAM) -> BOOL {
        let mut place = RECT::default();
        let shown = IsWindowVisible(window).as_bool() && !IsIconic(window).as_bool() && !IsZoomed(window).as_bool();
        if shown && GetWindowTextLengthW(window) > 0 && GetWindowRect(window, &mut place).is_ok() {
            (*(list.0 as *mut Vec<(isize, RECT)>)).push((window.0 as isize, place));
        }
        TRUE
    }
    let mut all = vec![];
    // SAFETY: Windows calls `add` only during this call.
    unsafe { EnumWindows(Some(add), LPARAM(&mut all as *mut _ as isize)) }.ok();
    all
}

/// False if all were in their place already.
fn put_back(windows: &[(isize, RECT)]) -> bool {
    let now = self::windows();
    let mut moved = false;
    for (window, place) in windows {
        // One that is gone, minimised or maximised by now has no old place.
        if now.iter().any(|(one, now)| one == window && now != place) {
            moved = true;
            let how = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS;
            let (across, down) = (place.right - place.left, place.bottom - place.top);
            // SAFETY: a window that has gone just now is only an error.
            unsafe { SetWindowPos(HWND(*window as *mut _), None, place.left, place.top, across, down, how) }.ok();
        }
    }
    moved
}

/// Windows tells this thread real pixels until it is dropped.
struct Aware(DPI_AWARENESS_CONTEXT);

impl Aware {
    fn now() -> Self {
        // SAFETY: a plain call for this thread.
        Self(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) })
    }
}

impl Drop for Aware {
    fn drop(&mut self) {
        // SAFETY: gives back what `now` got.
        unsafe { SetThreadDpiAwarenessContext(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const USUAL: [(u32, u32); 12] = [
        (640, 480), (1024, 768), (1280, 1024), (1366, 768), (1600, 1200), (1920, 1080), (1920, 1200), (1920, 1440),
        (2048, 1536), (2560, 1440), (2560, 1600), (3840, 2160),
    ];
    const FOLD: (u32, u32) = (2184, 1968);
    const PHONE: (u32, u32) = (1220, 2712);

    fn fitted(room: (u32, u32), dots: u32) -> ((u32, u32), u32) {
        let size = best(&turned(USUAL.into_iter(), room), room).unwrap();
        (size, readable(size, room, dots, &SCALES))
    }

    #[test]
    fn a_foldable_phone_and_a_phone_get_the_size_that_fits_best() {
        assert_eq!(fitted(FOLD, 367), ((1920, 1440), 175));
        assert_eq!(fitted((FOLD.1, FOLD.0), 367), ((1440, 1920), 175));
        assert_eq!(fitted(PHONE, 446), ((1080, 1920), 175));
        assert_eq!(fitted((PHONE.1, PHONE.0), 446), ((1920, 1080), 175));
    }

    #[test]
    fn the_exact_shape_has_large_text_and_is_sent_as_it_is() {
        for (room, dots, size, scale) in [
            ((PHONE.1, PHONE.0), 446, (2000, 900), 150),
            (PHONE, 446, (900, 2000), 150),
            (FOLD, 367, (1558, 1404), 150),
            ((1080, 2424), 420, (900, 2020), 150),
            ((1920, 1080), 96, (1920, 1080), 100),
            ((3840, 2160), 96, (2024, 1138), 100),
        ] {
            assert_eq!(exact(room, dots), (size, scale), "{room:?}");
        }
        for room in [PHONE, FOLD, (1080, 1080), (720, 1600), (4000, 300), (0, 0), (u32::MAX, u32::MAX)] {
            for dots in [0, 160, 600, u32::MAX] {
                let ((w, h), scale) = exact(room, dots);
                assert!(w % 2 == 0 && h % 2 == 0 && w >= 2 && h >= 2 && w as f64 * h as f64 <= f64::from(PLAIN) * 1.01, "{w}x{h}");
                // The rest is the rounding to whole pixels.
                assert!(scale == 100 || w.min(h) * 100 / scale >= ROOM - 2, "{room:?} {dots}: {w}x{h} at {scale}");
            }
        }
    }

    #[test]
    fn a_screen_that_only_knows_large_sizes_gets_one_of_them() {
        assert_eq!(best(&[(3840, 2160), (2560, 1600)], FOLD), Some((2560, 1600)));
    }

    /// Another PC of the same size as this one.
    #[test]
    fn a_monitor_keeps_its_size_and_small_text() {
        assert_eq!(fitted((1920, 1080), 96), ((1920, 1080), 100));
    }

    #[test]
    fn windows_keep_enough_room_whatever_the_dots_are() {
        for size in USUAL {
            for dots in [0, 1, 160, 5000, u32::MAX] {
                let scale = readable(size, FOLD, dots, &SCALES);
                assert!(scale == 100 || size.1 * 100 / scale >= ROOM, "{size:?} {dots}");
            }
        }
        assert_eq!(readable(FOLD, FOLD, 367, &[]), 100);
        assert_eq!(best(&[], FOLD), None);
    }

    #[test]
    fn sizes_are_turned_like_the_room_and_come_once() {
        let all = [(1920, 1080), (1080, 1920), (640, 480), (2560, 1440)];
        assert_eq!(turned(all.into_iter(), PHONE), [(1440, 2560), (1080, 1920)]);
        assert_eq!(turned(all.into_iter(), FOLD), [(2560, 1440), (1920, 1080)]);
        let upright = [(1440, 2560), (1080, 1920)];
        for size in [(1080, 1920), (1920, 1080)] {
            assert_eq!(chosen(&upright, Some(size)), Some((1080, 1920)));
        }
        assert_eq!(chosen(&upright, Some((2184, 1968))), None);
    }

    #[test]
    fn a_screen_is_turned_only_if_it_has_to_be() {
        let lies = Mode { size: (1920, 1080), turn: 0, rate: 60 };
        assert_eq!(lies.turned_to((2048, 1536)).turn, 0);
        assert_eq!(lies.turned_to((1536, 2048)).turn, 1);
        // One that hangs upside down, and a tablet that stands upright by itself.
        assert_eq!(Mode { turn: 2, ..lies }.turned_to((1600, 1200)).turn, 2);
        assert_eq!(Mode { size: (1200, 1920), turn: 0, rate: 60 }.turned_to((1920, 1200)).turn, 1);
        assert_eq!(Mode { size: (1080, 1920), turn: 3, rate: 60 }.turned_to((1920, 1080)).turn, 0);
    }

    #[test]
    fn steps_that_make_no_sense_change_nothing() {
        // As on a real PC: 150 recommended, 175 now, 350 at most.
        assert_eq!(places(-2, 1, 6), Some((2, 3, 8)));
        assert_eq!(places(0, 0, 0), Some((0, 0, 0)));
        // 200 was chosen before the screen was turned, and now there are 175 at most.
        assert_eq!(places(0, 4, 3), Some((0, 3, 3)));
        for (least, now, most) in [(1, 1, 1), (0, -1, 2), (-2, 0, 40), (i32::MIN, 0, i32::MAX), (-50, 0, 1)] {
            assert_eq!(places(least, now, most), None, "{least} {now} {most}");
        }
    }

    #[test]
    fn what_was_before_is_read_again_and_nonsense_is_not() {
        let before = Mode { size: (3840, 2160), turn: 0, rate: 60 };
        let ours = Mode { size: (1080, 1920), turn: 1, rate: 60 };
        let change = Change { display: 5, before, scale: 175, ours, our_scale: 200 };
        assert_eq!(Change::read(&change.line()), Some(change));
        for line in ["", "5", "1 2 3 4 5 6 7 8 9 10 x", "1 2 3 4 5 6 7 8 9 10 11 12", "-1 2 3 4 5 6 7 8 9 10 11"] {
            assert_eq!(Change::read(line), None, "{line}");
        }
    }

    /// Prints how long each step takes. Everything is as before at the end.
    #[test]
    #[ignore = "changes the size of the main screen of this PC for a few seconds"]
    fn the_screen_takes_another_shape_and_gets_its_own_back() {
        use std::time::Instant;
        let _aware = Aware::now();
        let display = (1..=64).find(|n| Mode::of(*n).is_some()).expect("a screen");
        let look = || (Mode::of(display), Scale::of(display).map(|scale| scale.now()), windows());
        struct End;
        impl Drop for End {
            fn drop(&mut self) {
                end();
            }
        }
        let _end = End;
        let before = look();
        println!("{:?} {:?}, {} windows", before.0, before.1, before.2.len());
        let file = std::env::temp_dir().join(format!("nodedesk-fit-{}", std::process::id()));
        let from = |who: &str, room, dots| Wish { who: who.into(), room, dots, size: None, scale: None };
        let wish = |room, dots| from("phone", room, dots);
        let begun = Instant::now();
        let (fit, shape) = Fit::begin(&file, display, &wish(FOLD, 367)).unwrap();
        println!("{:?} {} after {:?}", shape.size, shape.scale, begun.elapsed());
        assert_eq!(Fit::begin(&file, display, &from("other", PHONE, 446)).err(), Some(Refused::Taken));
        std::thread::sleep(Duration::from_secs(1));
        let begun = Instant::now();
        let turned = fit.change(&wish(PHONE, 446));
        println!("{turned:?} after {:?}", begun.elapsed());
        std::thread::sleep(Duration::from_secs(1));
        let now = look();
        let begun = Instant::now();
        std::mem::forget(fit);
        end();
        println!("back after {:?}", begun.elapsed());
        std::thread::sleep(Duration::from_millis(500));
        let after = look();
        let same = |all: &[(isize, RECT)]| before.2.iter().filter(|one| all.contains(one)).count();
        println!("windows in their place: {} meanwhile, {} at the end", same(&now.2), same(&after.2));
        for (window, place) in &before.2 {
            let now = after.2.iter().find(|(one, _)| one == window).map(|(_, now)| now);
            println!("  {place:?} -> {now:?}");
        }
        assert_eq!((after.0, after.1, file.exists()), (before.0, before.1, false));
        let turned = turned.unwrap();
        assert_eq!((turned.size, Some(turned.scale)), (now.0.unwrap().size, now.1));
    }
}
