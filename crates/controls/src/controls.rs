//! Pointer and keyboard.

use crate::front::{above_at, Front, Way};
use crate::out::Out;
use crate::win::{RealPixels, Screen};
use nodedesk_wire::{Button, Input, ToViewer};
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, POINT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Acts for the person holding the viewer. Lets go of everything when dropped.
pub struct Controls {
    screen: Screen,
    keys: BTreeSet<u16>,
    buttons: BTreeSet<Button>,
    /// Something was let go, but Windows did not take it.
    owes: bool,
    click: Option<Click>,
    /// How often the pointer moved since the last click.
    moves: u32,
    front: Front,
    out: Out,
    /// What comes now is from the person and not from the helper.
    person: bool,
    /// What is sent now gets to the window that it is for.
    arrives: bool,
    /// See [`Self::hit`].
    hit: Option<(i32, i32)>,
    report: Report,
}

/// What the person and the log file should know about input that does not arrive.
#[derive(Default)]
struct Report {
    news: Option<ToViewer>,
    told: Option<(bool, Instant)>,
    lines: Vec<&'static str>,
    /// When each line was written last.
    written: BTreeMap<&'static str, Instant>,
}

/// So long nobody is told the same again.
const TOLD: Duration = Duration::from_secs(3);
const WRITTEN: Duration = Duration::from_secs(60);

impl Report {
    /// See [`ToViewer::Admin`].
    fn admin(&mut self, all: bool) {
        if self.told.is_none_or(|(what, at)| what != all || at.elapsed() >= TOLD) {
            self.told = Some((all, Instant::now()));
            self.news = Some(ToViewer::Admin { all });
        }
    }

    fn write(&mut self, line: &'static str) {
        if self.written.get(line).is_none_or(|at| at.elapsed() >= WRITTEN) {
            self.written.insert(line, Instant::now());
            self.lines.push(line);
        }
    }
}

/// The first half of what may become a double click.
#[derive(Clone, Copy)]
struct Click {
    button: Button,
    at: (i32, i32),
    time: Instant,
}

impl Controls {
    /// Pointer positions refer to this screen. The ids are those of `nodedesk-screen`.
    pub fn new(display: u32) -> Self {
        let (keys, buttons) = (BTreeSet::new(), BTreeSet::new());
        let (front, out, report) = (Front::default(), Out::default(), Report::default());
        let screen = Screen::new(display);
        let (owes, click, moves, person, arrives, hit) = (false, None, 0, true, true, None);
        Self { screen, keys, buttons, owes, click, moves, front, out, person, arrives, hit, report }
    }

    /// From now on the person also reaches programs that run as administrator, if somebody has turned that on at
    /// this PC. It takes a moment until it begins.
    pub fn reach_all(&mut self) {
        self.out.open();
    }

    /// The same with a program that already waits.
    pub fn reach_through(&mut self, door: nodedesk_admin::Door) {
        self.out.give(door);
    }

    /// Whether what comes now is from the person. The helper does not reach programs that run as administrator.
    pub fn person_acts(&mut self, person: bool) {
        self.person = person;
    }

    /// What the person should know, if anything happened since the last call.
    pub fn news(&mut self) -> Option<ToViewer> {
        self.report.news.take()
    }

    /// New lines for the log file.
    pub fn lines(&mut self) -> Vec<&'static str> {
        std::mem::take(&mut self.report.lines)
    }

    pub fn show(&mut self, display: u32) {
        self.screen = Screen::new(display);
    }

    /// The pixel where the last input pressed the left button. `None` if it was something else, or if the click did
    /// not get to the window there.
    pub fn hit(&self) -> Option<(i32, i32)> {
        self.hit
    }

    pub fn apply(&mut self, input: &Input) {
        let _pixels = RealPixels::here();
        self.hit = None;
        if self.owes {
            self.release();
        }
        if !matches!(input, Input::Release | Input::Unknown) {
            self.look_ahead(input);
        }
        match input {
            Input::Move { x, y } => {
                if let Some(area) = self.screen.area() {
                    self.go(area.pixel(*x, *y));
                }
            }
            Input::Nudge { dx, dy } => {
                if let (Some(area), Some((x, y))) = (self.screen.area(), pointer()) {
                    self.go(area.nearest((x.saturating_add(*dx), y.saturating_add(*dy))));
                }
            }
            // Without the screen that is shown, the pointer is somewhere else. Letting go still counts.
            Input::Button { down: true, .. } | Input::Wheel { .. } if self.screen.area().is_none() => {
                self.report.write("Nothing can be clicked, because the shown screen is gone");
            }
            Input::Button { button, down } => self.button(*button, *down),
            Input::Wheel { dx, dy } => wheel(&mut self.out, *dx, *dy),
            Input::Key { vk, down } => self.key(*vk, *down),
            Input::Text { text } => write(&mut self.out, text, &|| true),
            Input::Release => self.release(),
            Input::Unknown => {}
        }
    }

    /// Types a text. A long one ends early when `go_on` says no.
    pub fn write(&mut self, text: &str, go_on: &dyn Fn() -> bool) {
        let _pixels = RealPixels::here();
        if self.owes {
            self.release();
        }
        self.look_ahead(&Input::Text { text: String::new() });
        write(&mut self.out, text, go_on);
    }

    /// Makes sure that the input arrives. If a program with more rights is in the way, the person hears about it.
    fn look_ahead(&mut self, input: &Input) {
        self.arrives = true;
        if let Some(there) = self.out.news() {
            self.report.write(if there {
                "Programs that run as administrator can be used"
            } else {
                "The part for programs that run as administrator did not start"
            });
        }
        // All of it takes one way, whatever is in front. A window comes to the front a moment after the click, so
        // choosing for each window would tear a drag or a shortcut apart.
        if self.out.go_through(self.person) {
            return;
        }
        match self.front.clear() {
            Way::Free => {}
            Way::Freed => self.report.write("A program with more rights was in front, so no input arrived. It does again"),
            Way::Shut => {
                self.report.write("A program with more rights is in front and keeps all input away");
                self.arrives = false;
                return self.report.admin(true);
            }
        }
        let lost = match input {
            Input::Button { down: true, .. } | Input::Wheel { .. } => pointer().is_some_and(above_at),
            Input::Key { vk, down: true } => writes(*vk, &self.keys) && self.front.is_empty(),
            Input::Text { .. } => self.front.is_empty(),
            _ => false,
        };
        if lost {
            self.arrives = false;
            self.report.write("A program with more rights keeps input away from its window");
            self.report.admin(false);
        }
    }

    pub fn release(&mut self) {
        if !(self.keys.is_empty() && self.buttons.is_empty()) {
            let _pixels = RealPixels::here();
            if !self.out.go_through(true) {
                self.front.clear();
            }
        }
        // While the lock screen is showing, Windows takes nothing. Then the next call tries again.
        self.owes = !self.out.send(&ups(&self.keys, &self.buttons));
        if !self.owes {
            self.keys.clear();
            self.buttons.clear();
        }
    }

    fn go(&mut self, pixel: (i32, i32)) {
        self.moves = self.moves.saturating_add(1);
        jump(&mut self.out, pixel);
    }

    fn button(&mut self, button: Button, down: bool) {
        let side = Side::of(button);
        if down {
            self.aim(button);
        } else if !self.buttons.contains(&button) && !is_down(side.key) {
            return;
        }
        let taken = self.out.send(&[side.event(down)]);
        if down && taken && self.arrives && button == Button::Left {
            self.hit = pointer();
        }
        self.owes |= !note(&mut self.buttons, button, down, taken);
    }

    /// Windows sees a double click only if both clicks hit almost the same pixel. A finger does not, so the
    /// second of two quick clicks goes where the first one was.
    fn aim(&mut self, button: Button) {
        let (Some(area), Some(here)) = (self.screen.area(), pointer()) else { return };
        // Slower than this, two taps are usually meant for two places that are close together.
        // SAFETY: reads a setting.
        let quick = Duration::from_millis(unsafe { GetDoubleClickTime() }.min(300).into());
        let mut click = Click { button, at: here, time: Instant::now() };
        if let Some(last) = self.click.filter(|c| c.button == button && c.time.elapsed() < quick) {
            if same_place(last.at, here, area.width.min(area.height), self.moves) {
                click.at = last.at;
                jump(&mut self.out, last.at);
            }
        }
        (self.click, self.moves) = (Some(click), 0);
    }

    fn key(&mut self, vk: u16, down: bool) {
        // Mouse buttons, text and numbers without a key are no keys.
        if matches!(vk, 0..=2 | 4..=7 | 0xe7 | 0xff..) {
            return;
        }
        if !down && !self.keys.contains(&vk) && !is_down(VIRTUAL_KEY(vk)) {
            return;
        }
        let taken = self.out.send(&[press(vk, down)]);
        self.owes |= !note(&mut self.keys, vk, down, taken);
    }
}

impl Drop for Controls {
    fn drop(&mut self) {
        self.release();
    }
}

/// A key that goes to the program in front, not one that Windows itself listens to or that only helps others.
fn writes(vk: u16, held: &BTreeSet<u16>) -> bool {
    let helps = |vk: &u16| matches!(vk, 0x10..=0x12 | 0x14 | 0x5b | 0x5c | 0x90 | 0x91 | 0xa0..=0xa5);
    !helps(&vk) && !held.iter().any(|held| helps(held) && !matches!(held, 0x10 | 0x14 | 0xa0 | 0xa1))
}

/// Keeps the list of what is held. False if this one still has to be let go.
fn note<T: Ord>(held: &mut BTreeSet<T>, one: T, down: bool, taken: bool) -> bool {
    if taken && down {
        held.insert(one);
    } else if taken {
        held.remove(&one);
    }
    taken || down
}

/// What lets go of all of these.
fn ups(keys: &BTreeSet<u16>, buttons: &BTreeSet<Button>) -> Vec<INPUT> {
    // The buttons first, so that a drag with Ctrl still ends as a copy.
    let mut events: Vec<_> = buttons.iter().map(|button| Side::of(*button).event(false)).collect();
    // Alt or the Windows key alone would open a menu. A key without a meaning in between prevents that.
    if keys.iter().any(|vk| matches!(vk, 0x12 | 0xa4 | 0xa5 | 0x5b | 0x5c)) {
        events.extend([press(0xe8, true), press(0xe8, false)]);
    }
    events.extend(keys.iter().map(|vk| press(*vk, false)));
    events
}

/// Whether two quick clicks were meant for the same place. `edge` is the shorter side of the screen.
fn same_place(first: (i32, i32), second: (i32, i32), edge: i32, moves: u32) -> bool {
    // A finger comes down once and misses by a millimetre or two. A mouse gets there in many small steps,
    // and then a place a little further away is meant.
    let slack = if moves <= 1 { edge / 40 } else { edge / 200 };
    first.0.abs_diff(second.0).max(first.1.abs_diff(second.1)) <= slack.unsigned_abs()
}

/// One of the real buttons of a mouse.
struct Side {
    key: VIRTUAL_KEY,
    down: MOUSE_EVENT_FLAGS,
    up: MOUSE_EVENT_FLAGS,
}

impl Side {
    /// The button that does what the person expects. For left-handed people the right one is the main button.
    fn of(button: Button) -> Self {
        // SAFETY: reads a setting.
        let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        let (key, down, up) = match (button, swapped) {
            (Button::Middle, _) => (VK_MBUTTON, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
            (Button::Left, false) | (Button::Right, true) => (VK_LBUTTON, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
            (Button::Right, false) | (Button::Left, true) => (VK_RBUTTON, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        };
        Self { key, down, up }
    }

    fn event(&self, down: bool) -> INPUT {
        mouse(if down { self.down } else { self.up }, 0, 0, 0)
    }
}

/// Moves the pointer by one pixel and back.
pub(crate) fn touch() {
    let _pixels = RealPixels::here();
    if let Some((x, y)) = pointer() {
        // SAFETY: reads a setting.
        let first = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
        let mut out = Out::default();
        jump(&mut out, (if x > first { x - 1 } else { x + 1 }, y));
        jump(&mut out, (x, y));
    }
}

pub(crate) fn tap_shift() {
    Out::default().send(&[press(VK_SHIFT.0, true), press(VK_SHIFT.0, false)]);
}

/// Switches the display on. It needs no pointer, which has no place while there is no screen, and the key does nothing
/// in any program.
pub fn stir() {
    Out::default().send(&[press(VK_F24.0, true), press(VK_F24.0, false)]);
}

pub(crate) fn pointer() -> Option<(i32, i32)> {
    let mut at = POINT::default();
    // SAFETY: fills in the point.
    unsafe { GetCursorPos(&mut at) }.ok()?;
    Some((at.x, at.y))
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: only reads the state of a key.
    unsafe { GetAsyncKeyState(key.0.into()) < 0 }
}

/// Puts the pointer on this pixel. Needs [`RealPixels`].
fn jump(out: &mut Out, (x, y): (i32, i32)) {
    // SAFETY: reads where all displays together begin and end.
    let [left, top, width, height] = [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN]
        .map(|what| unsafe { GetSystemMetrics(what) });
    let how = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
    out.send(&[mouse(how, step(x, left, width), step(y, top, height), 0)]);
}

/// Windows divides all displays together into 65536 steps. The middle of the pixel is safe from its rounding.
fn step(at: i32, first: i32, size: i32) -> i32 {
    let step = ((i64::from(at) - i64::from(first)) * 65_536 + 32_768) / i64::from(size.max(1));
    step.clamp(0, 65_535) as i32
}

fn wheel(out: &mut Out, dx: i32, dy: i32) {
    let turns = [(MOUSEEVENTF_HWHEEL, dx), (MOUSEEVENTF_WHEEL, dy)];
    // Programs receive 16 bits of it.
    let turn = |(how, by): (_, i32)| mouse(how, 0, 0, by.clamp(i16::MIN.into(), i16::MAX.into()));
    out.send(&turns.into_iter().filter(|(_, by)| *by != 0).map(turn).collect::<Vec<_>>());
}

fn mouse(how: MOUSE_EVENT_FLAGS, dx: i32, dy: i32, data: i32) -> INPUT {
    let mi = MOUSEINPUT { dx, dy, mouseData: data.cast_unsigned(), dwFlags: how, time: 0, dwExtraInfo: 0 };
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }
}

fn keyboard(vk: VIRTUAL_KEY, scan: u16, how: KEYBD_EVENT_FLAGS, down: bool) -> INPUT {
    let how = if down { how } else { how | KEYEVENTF_KEYUP };
    let ki = KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: how, time: 0, dwExtraInfo: 0 };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }
}

/// A key as a real keyboard would send it.
fn press(vk: u16, down: bool) -> INPUT {
    let (scan, extended) = scan_code(vk);
    keyboard(VIRTUAL_KEY(vk), scan, if extended { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) }, down)
}

/// Where the key is on the keyboard. Games and terminals look at this.
fn scan_code(vk: u16) -> (u16, bool) {
    // SAFETY: only looks things up. The program in front may use another keyboard layout than this one.
    let layout = unsafe {
        let front = GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None));
        if front.is_invalid() { GetKeyboardLayout(0) } else { front }
    };
    scan_code_in(layout, vk)
}

fn scan_code_in(layout: HKL, vk: u16) -> (u16, bool) {
    // SAFETY: only looks it up.
    let code = match (unsafe { MapVirtualKeyExW(vk.into(), MAPVK_VK_TO_VSC_EX, Some(layout)) }, vk) {
        // F13 to F24, which a few layouts do not know.
        (0, 0x7c..=0x86) => u32::from(vk) - 0x7c + 0x64,
        (0, 0x87) => 0x76,
        (code, _) => code,
    };
    match VIRTUAL_KEY(vk) {
        // Windows names the keys of the number block that do the same, or something else entirely.
        VK_PAUSE => (0x45, false),
        VK_NUMLOCK => (0x45, true),
        VK_CANCEL => (0x46, true),
        VK_SNAPSHOT => (0x37, true),
        VK_INSERT | VK_DELETE | VK_HOME | VK_END | VK_PRIOR | VK_NEXT | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN => {
            ((code & 0xff) as u16, true)
        }
        _ => ((code & 0xff) as u16, code >> 8 == 0xe0),
    }
}

/// Types the text whatever keyboard layout is active.
fn write(out: &mut Out, text: &str, go_on: &dyn Fn() -> bool) {
    let mut events = vec![];
    let mut typed = 0;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' | '\n' => {
                if c == '\r' {
                    chars.next_if_eq(&'\n');
                }
                events.extend([press(VK_RETURN.0, true), press(VK_RETURN.0, false)]);
            }
            '\t' => events.extend([press(VK_TAB.0, true), press(VK_TAB.0, false)]),
            c if c.is_control() => {}
            c => {
                // Both halves of a character like 👋 go down before the first one comes up.
                let mut units = [0; 2];
                for down in [true, false] {
                    events.extend(
                        c.encode_utf16(&mut units)
                            .iter()
                            .map(|u| keyboard(VIRTUAL_KEY(0), *u, KEYEVENTF_UNICODE, down)),
                    );
                }
            }
        }
        if events.len() >= 200 {
            if !go_on() {
                return;
            }
            out.send(&events);
            typed += events.len() / 2;
            if typed > 2000 {
                catch_up(events.len() / 2, go_on);
            }
            events.clear();
        }
    }
    if go_on() {
        out.send(&events);
    }
}

/// Waits until the program in front took this many more characters or has none left, because Windows throws
/// input away once a program is 10,000 events behind.
fn catch_up(characters: usize, go_on: &dyn Fn() -> bool) {
    let mut front = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    // SAFETY: the size says how much may be written.
    if unsafe { GetGUIThreadInfo(0, &mut front) }.is_err() {
        return;
    }
    let window = if front.hwndFocus.is_invalid() { front.hwndActive } else { front.hwndFocus };
    // A program answers when it asks for its next event, so with every answer it took one. A character is up to
    // five of them: down, up, the character itself and what games read.
    for _ in 0..characters * 5 {
        // SAFETY: this message does nothing, and a program that hangs is not waited for.
        let answer =
            unsafe { SendMessageTimeoutW(window, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 2000, None) };
        if answer.0 == 0 || !go_on() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pixel_is_hit_exactly_on_any_arrangement() {
        for (first, size) in [(0, 2880), (0, 1), (-1920, 4480), (-15360, 23040), (0, 32767)] {
            for at in first..first + size {
                // The arithmetic Windows does with the steps.
                assert_eq!(
                    first + ((i64::from(step(at, first, size)) * i64::from(size)) >> 16) as i32,
                    at,
                    "{first} {size}"
                );
            }
        }
        assert_eq!(step(i32::MIN, 0, 100), 0);
        assert_eq!(step(i32::MAX, -5, 100), 65_535);
        assert_eq!(step(7, 0, 0), 65_535);
    }

    #[test]
    fn two_taps_of_a_finger_count_as_the_same_place_but_two_targets_of_a_mouse_do_not() {
        assert!(same_place((500, 500), (540, 465), 1800, 1));
        assert!(!same_place((500, 500), (546, 500), 1800, 1));
        assert!(same_place((500, 500), (505, 495), 1080, 9));
        assert!(!same_place((500, 500), (500, 520), 1080, 9));
        assert!(!same_place((i32::MIN, 0), (i32::MAX, 0), 1080, 1));
    }

    #[test]
    fn what_windows_did_not_take_changes_nothing() {
        let mut held = BTreeSet::new();
        // Nothing goes down on the lock screen, so later nothing has to come up.
        assert!(note(&mut held, VK_A.0, true, false) && held.is_empty());
        assert!(note(&mut held, VK_A.0, true, true) && held.contains(&VK_A.0));
        assert!(!note(&mut held, VK_A.0, false, false) && held.contains(&VK_A.0));
        assert!(note(&mut held, VK_A.0, false, true) && held.is_empty());
    }

    #[test]
    fn only_keys_for_the_program_in_front_are_missed_there() {
        let held = |keys: &[VIRTUAL_KEY]| keys.iter().map(|vk| vk.0).collect();
        for (vk, keys, wanted) in [
            (VK_A, &[][..], true), (VK_RETURN, &[], true), (VK_A, &[VK_LSHIFT], true),
            // The start menu, the list of windows and shortcuts work without a program in front.
            (VK_LWIN, &[], false), (VK_TAB, &[VK_LMENU], false), (VK_ESCAPE, &[VK_LCONTROL, VK_LSHIFT], false),
        ] {
            assert_eq!(writes(vk.0, &held(keys)), wanted, "{vk:?} {keys:?}");
        }
    }

    #[test]
    fn the_same_is_not_said_again_and_again() {
        let mut report = Report::default();
        report.admin(false);
        assert_eq!(report.news.take(), Some(ToViewer::Admin { all: false }));
        report.admin(false);
        assert_eq!(report.news.take(), None);
        report.admin(true);
        assert_eq!(report.news.take(), Some(ToViewer::Admin { all: true }));
        report.told = Some((true, Instant::now() - TOLD));
        report.admin(true);
        assert!(report.news.is_some());
        for line in ["one", "two", "one"] {
            report.write(line);
        }
        assert_eq!(report.lines, ["one", "two"]);
    }

    #[test]
    fn letting_go_ends_a_drag_first_and_opens_no_menu() {
        // Every key and whether it goes down. A button of the mouse counts as key 0.
        let events = |keys: &[VIRTUAL_KEY], buttons: &[Button]| -> Vec<(u16, bool)> {
            let all = ups(&keys.iter().map(|vk| vk.0).collect(), &buttons.iter().copied().collect());
            let what = |event: &INPUT| {
                if event.r#type != INPUT_KEYBOARD {
                    return (0, false);
                }
                // SAFETY: the type says that this is a key.
                let key = unsafe { event.Anonymous.ki };
                (key.wVk.0, !key.dwFlags.contains(KEYEVENTF_KEYUP))
            };
            all.iter().map(what).collect()
        };
        assert_eq!(events(&[VK_CONTROL], &[Button::Left]), [(0, false), (VK_CONTROL.0, false)]);
        assert_eq!(events(&[VK_SHIFT, VK_A], &[]), [(VK_SHIFT.0, false), (VK_A.0, false)]);
        for menu in [VK_MENU, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN] {
            assert_eq!(events(&[menu], &[]), [(0xe8, true), (0xe8, false), (menu.0, false)]);
        }
    }

    #[test]
    fn keys_have_the_codes_of_a_real_keyboard() {
        let cases = [
            (VK_RETURN, 0x1c, false), (VK_ESCAPE, 0x01, false), (VK_SPACE, 0x39, false), (VK_F1, 0x3b, false),
            (VK_F12, 0x58, false), (VK_LSHIFT, 0x2a, false), (VK_RSHIFT, 0x36, false), (VK_LCONTROL, 0x1d, false),
            (VK_RCONTROL, 0x1d, true), (VK_LMENU, 0x38, false), (VK_RMENU, 0x38, true), (VK_LWIN, 0x5b, true),
            (VK_RWIN, 0x5c, true), (VK_APPS, 0x5d, true), (VK_LEFT, 0x4b, true), (VK_UP, 0x48, true),
            (VK_RIGHT, 0x4d, true), (VK_DOWN, 0x50, true), (VK_INSERT, 0x52, true), (VK_DELETE, 0x53, true),
            (VK_HOME, 0x47, true), (VK_END, 0x4f, true), (VK_PRIOR, 0x49, true), (VK_NEXT, 0x51, true),
            (VK_NUMPAD0, 0x52, false), (VK_NUMPAD5, 0x4c, false), (VK_MULTIPLY, 0x37, false), (VK_DIVIDE, 0x35, true),
            (VK_NUMLOCK, 0x45, true), (VK_PAUSE, 0x45, false), (VK_SNAPSHOT, 0x37, true), (VK_SCROLL, 0x46, false),
            (VK_CAPITAL, 0x3a, false), (VK_SHIFT, 0x2a, false), (VK_CONTROL, 0x1d, false), (VK_MENU, 0x38, false),
            (VK_1, 0x02, false), (VK_BACK, 0x0e, false), (VK_TAB, 0x0f, false),
        ];
        for (vk, scan, extended) in cases {
            assert_eq!(scan_code(vk.0), (scan, extended), "{vk:?}");
        }
    }

    /// F13 to F24 with their codes. Hardly any keyboard has them, so people like them for their own shortcuts.
    fn rare_keys() -> impl Iterator<Item = (u16, u16)> {
        (VK_F13.0..=VK_F24.0).zip((0x64..=0x6e).chain([0x76]))
    }

    #[test]
    fn shortcuts_of_people_are_pressed_key_by_key() {
        // As the phone sends Ctrl+Alt+F13, and the same with every other rare key.
        for (vk, scan) in rare_keys() {
            let (ctrl, alt, key) = ((VK_CONTROL.0, 0x1d), (VK_MENU.0, 0x38), (vk, scan));
            let steps = [(ctrl, true), (alt, true), (key, true), (key, false), (alt, false), (ctrl, false)];
            for ((vk, scan), down) in steps {
                let event = press(vk, down);
                assert_eq!(event.r#type, INPUT_KEYBOARD);
                // SAFETY: the type says that this is a key.
                let sent = unsafe { event.Anonymous.ki };
                // It counts by its name, so programs that wait for it hear it whatever layout is active.
                let up = if down { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_KEYUP };
                assert_eq!((sent.wVk.0, sent.wScan, sent.dwFlags), (vk, scan, up), "{vk:#x} {down}");
            }
        }
    }

    #[test]
    fn letters_and_rare_keys_are_keys_in_every_layout() {
        let mut layouts = [HKL::default(); 64];
        // SAFETY: fills in the layouts that this PC has.
        let count = unsafe { GetKeyboardLayoutList(Some(&mut layouts)) }.clamp(0, 64) as usize;
        assert!(count > 0);
        for layout in &layouts[..count] {
            for vk in (b'A'..=b'Z').chain(b'0'..=b'9') {
                let (scan, extended) = scan_code_in(*layout, vk.into());
                assert!(scan != 0 && !extended, "{} {layout:?}", char::from(vk));
            }
            for (vk, scan) in rare_keys() {
                assert_eq!(scan_code_in(*layout, vk), (scan, false), "{vk:#x} {layout:?}");
            }
        }
    }
}
