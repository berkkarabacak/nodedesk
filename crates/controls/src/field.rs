//! Whether a click of the person went into a place for text, so that their phone can open its keyboard.
//!
//! Programs are asked only after such a click and only while a viewer wants to know. What they are asked is in
//! [`FIRST`] and [`MORE`]: what kind of thing has the focus and where it is, never what it is called or what is
//! written in it. Nothing of the answers goes to the log.
//!
//! Another program may take its time or hang, so one thread for the whole process does the asking, and nobody ever
//! waits for it. A second one would only hang as well.

use crate::controls::pointer;
use crate::front::{above, class_is};
use crate::win::{Area, RealPixels, Screen};
use nodedesk_wire::{Button, Input, ToViewer};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows::core::{Error, Interface, BSTR, HRESULT};
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;

/// So long after the button went down. A page often moves the focus only when the button comes up, and a browser
/// builds what it can answer with only after the first question.
const LOOKS: [Duration; 4] =
    [Duration::from_millis(60), Duration::from_millis(250), Duration::from_millis(500), Duration::from_millis(1000)];
/// How long a program may take for one answer.
const DEADLINE: Duration = Duration::from_millis(300);
/// A program that leaves so many questions in a row without an answer in time hangs, and is not only busy for a moment.
/// It takes three clicks to ask so many, or more of them in quick succession.
const TIRED: u32 = 9;
/// Such a program is left alone for this long. All others are asked as always.
const REST: Duration = Duration::from_secs(30);

// In pixels on a display at 100 %.
/// A click this close to a field still means the field.
const SLACK: i32 = 8;
/// With the button down, moving further than this is a drag.
const DRAG: i32 = 12;
/// Less than a line of text.
const LINE: i32 = 12;

/// What every program is asked. A web page stays cheap for its browser with these. Asking it for more makes the
/// browser keep a full description of every page until it is closed. `RangeValue` is of no use here, but it is what
/// makes a browser describe the page at all.
const FIRST: [UIA_PROPERTY_ID; 7] = [
    UIA_FrameworkIdPropertyId,
    UIA_IsEnabledPropertyId,
    UIA_BoundingRectanglePropertyId,
    UIA_IsRangeValuePatternAvailablePropertyId,
    UIA_IsValuePatternAvailablePropertyId,
    UIA_ValueIsReadOnlyPropertyId,
    UIA_IsTextEditPatternAvailablePropertyId,
];
/// What everything but a browser is asked as well, about the same thing.
const MORE: [UIA_PROPERTY_ID; 3] =
    [UIA_ControlTypePropertyId, UIA_ClassNamePropertyId, UIA_IsTextPatternAvailablePropertyId];
/// Edge, Chrome and the many programs that are made of one.
const BROWSER: &str = "Chrome";
/// Windows in which everything is a place for text, although it cannot be seen from the answers.
pub(crate) const TERMINALS: [&str; 3] = ["ConsoleWindowClass", "VirtualConsoleClass", "mintty"];

/// What has the focus, as far as it matters here.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Look {
    /// What the program is made with, such as `Win32` or `Chrome`.
    pub framework: String,
    /// The number of the control type. A browser is not asked for it.
    pub kind: Option<i32>,
    disabled: bool,
    /// `None` if it does not say.
    readonly: Option<bool>,
    text_edit: bool,
    text: bool,
    terminal: bool,
    /// The program shows the text cursor of Windows there.
    caret: bool,
    /// The pointer has the shape for text.
    ibeam: bool,
    place: RECT,
}

impl Look {
    // These are the names that Windows has for them.
    #[allow(non_upper_case_globals)]
    pub fn takes_text(&self) -> bool {
        if self.disabled || self.readonly == Some(true) {
            return false;
        }
        if self.terminal {
            return true;
        }
        if self.framework == BROWSER {
            // Boxes to tick and sliders can be changed too, but have no text to edit. A page itself is read-only.
            return self.text_edit;
        }
        match self.kind.map(UIA_CONTROLTYPE_ID) {
            Some(UIA_EditControlTypeId) => true,
            // One that is only a list says that it can be changed.
            Some(UIA_ComboBoxControlTypeId) => self.text_edit || self.text,
            // Word, for example, does not say whether its page can be changed.
            Some(UIA_DocumentControlTypeId) => self.readonly.is_some() || self.caret,
            Some(UIA_TextControlTypeId) => false,
            // Old programs and those made with Java say nothing about themselves.
            Some(UIA_PaneControlTypeId | UIA_WindowControlTypeId | UIA_CustomControlTypeId) => {
                self.text_edit || self.caret || self.ibeam
            }
            _ => self.text_edit,
        }
    }
}

/// Whether the click was meant for the field at `place`. Otherwise something else was clicked while the text cursor
/// stays where it is, such as a button for bold letters. `one` is the size of a pixel at 100 %.
fn meant(click: (i32, i32), place: RECT, ibeam: bool, one: f32) -> bool {
    // Some editors have their real field in a tiny box that nobody sees.
    if place.right <= place.left || place.bottom.saturating_sub(place.top) < pixels(LINE, one) {
        return ibeam;
    }
    let slack = pixels(SLACK, one);
    let along = |at: i32, first: i32, end: i32| at >= first.saturating_sub(slack) && at < end.saturating_add(slack);
    along(click.0, place.left, place.right) && along(click.1, place.top, place.bottom)
}

fn pixels(at_100: i32, one: f32) -> i32 {
    (at_100 as f32 * one).round() as i32
}

fn far(from: (i32, i32), to: (i32, i32), limit: i32) -> bool {
    from.0.abs_diff(to.0).max(from.1.abs_diff(to.1)) > limit.unsigned_abs()
}

/// How large a pixel at 100 % is on the display with this place.
fn scale((x, y): (i32, i32)) -> f32 {
    let (mut dpi, mut same) = (0, 0);
    // SAFETY: fills in the two numbers. There is always a nearest display.
    let known = unsafe {
        GetDpiForMonitor(MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST), MDT_EFFECTIVE_DPI, &mut dpi, &mut same)
    };
    if known.is_ok() && dpi > 0 { dpi as f32 / 96.0 } else { 1.0 }
}

/// The part of `place` on the shown screen, for the viewer.
fn on_screen(place: RECT, screen: Area) -> Option<nodedesk_wire::Area> {
    let first = (place.left.max(screen.x), place.top.max(screen.y));
    let end = (place.right.min(screen.x + screen.width), place.bottom.min(screen.y + screen.height));
    if first.0 >= end.0 || first.1 >= end.1 {
        return None;
    }
    let ((left, top), (right, bottom)) = (screen.position(first)?, screen.position((end.0 - 1, end.1 - 1))?);
    Some(nodedesk_wire::Area { left, top, right, bottom })
}

/// Why there is nothing to see.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blind {
    /// The program did not answer in time.
    Late,
    /// Nothing has the focus, or it belongs to a program with more rights.
    Nothing,
}

/// Looks at what has the focus. Stays on the thread that opened it, which must not have windows.
pub struct Eyes {
    automation: IUIAutomation,
    first: IUIAutomationCacheRequest,
    more: IUIAutomationCacheRequest,
    _pixels: RealPixels,
}

impl Eyes {
    /// `None` if Windows does not offer this.
    pub fn open() -> Option<Self> {
        // SAFETY: the usual beginning. Without the deadlines nobody is ever asked.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().ok()?;
            let automation: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok()?;
            let settings: IUIAutomation2 = automation.cast().ok()?;
            settings.SetAutoSetFocus(false).ok()?;
            settings.SetConnectionTimeout(DEADLINE.as_millis() as u32).ok()?;
            settings.SetTransactionTimeout(DEADLINE.as_millis() as u32).ok()?;
            let (first, more) = (request(&automation, &FIRST).ok()?, request(&automation, &MORE).ok()?);
            Some(Self { automation, first, more, _pixels: RealPixels::here() })
        }
    }

    pub fn focus(&self) -> Result<Look, Blind> {
        // SAFETY: only asks for a number.
        let front = unsafe { GetForegroundWindow() };
        if front.is_invalid() || above(front) {
            return Err(Blind::Nothing);
        }
        let terminal = TERMINALS.iter().any(|name| class_is(front, name));
        // SAFETY: the request is a valid one.
        let look = self.look(|| unsafe { self.automation.GetFocusedElementBuildCache(&self.first) })?;
        Ok(Look { terminal: terminal || look.terminal, caret: caret(), ibeam: ibeam(), ..look })
    }

    fn look(&self, ask: impl FnOnce() -> windows::core::Result<IUIAutomationElement>) -> Result<Look, Blind> {
        let begun = Instant::now();
        let blind = |error: Error| {
            let late = error.code() == HRESULT(UIA_E_TIMEOUT as i32) || begun.elapsed() >= DEADLINE;
            if late { Blind::Late } else { Blind::Nothing }
        };
        let element = ask().map_err(blind)?;
        let framework = read::<BSTR>(&element, UIA_FrameworkIdPropertyId).unwrap_or_default().to_string();
        let yes = |id| read::<bool>(&element, id).unwrap_or(false);
        let changes = yes(UIA_IsValuePatternAvailablePropertyId);
        let mut look = Look {
            disabled: read(&element, UIA_IsEnabledPropertyId) == Some(false),
            readonly: read(&element, UIA_ValueIsReadOnlyPropertyId).filter(|_| changes),
            text_edit: yes(UIA_IsTextEditPatternAvailablePropertyId),
            // SAFETY: it was asked for.
            place: unsafe { element.CachedBoundingRectangle() }.unwrap_or_default(),
            framework,
            ..Look::default()
        };
        if look.framework != BROWSER {
            // The same thing again, not the one that has the focus by now.
            // SAFETY: the request is a valid one.
            let element = unsafe { element.BuildUpdatedCache(&self.more) }.map_err(blind)?;
            look.kind = read(&element, UIA_ControlTypePropertyId);
            look.text = read(&element, UIA_IsTextPatternAvailablePropertyId).unwrap_or(false);
            look.terminal = read::<BSTR>(&element, UIA_ClassNamePropertyId).is_some_and(|class| class == "TermControl");
        }
        Ok(look)
    }

    fn answer(&self, click: &Click) -> Answer {
        let one = scale(click.place);
        match self.focus() {
            Err(Blind::Late) => Answer::Late,
            Err(Blind::Nothing) => Answer::No,
            Ok(mut look) => {
                // Its shape says nothing about the click once the pointer is somewhere else.
                look.ibeam &= pointer().is_some_and(|now| !far(click.place, now, pixels(DRAG, one)));
                if !look.takes_text() || !meant(click.place, look.place, look.ibeam, one) {
                    return Answer::No;
                }
                Answer::Field(Screen::new(click.display).area().and_then(|screen| on_screen(look.place, screen)))
            }
        }
    }
}

fn request(automation: &IUIAutomation, all: &[UIA_PROPERTY_ID]) -> windows::core::Result<IUIAutomationCacheRequest> {
    // SAFETY: plain calls.
    unsafe {
        let request = automation.CreateCacheRequest()?;
        // The usual filter would ask a browser for more than it should.
        request.SetTreeFilter(&automation.CreateTrueCondition()?)?;
        // Without it nothing more can be asked about the same thing.
        request.SetAutomationElementMode(AutomationElementMode_Full)?;
        for id in all {
            request.AddProperty(*id)?;
        }
        Ok(request)
    }
}

/// `None` if the program does not say.
fn read<T: for<'a> TryFrom<&'a VARIANT>>(element: &IUIAutomationElement, id: UIA_PROPERTY_ID) -> Option<T> {
    // SAFETY: a plain call.
    T::try_from(&unsafe { element.GetCachedPropertyValueEx(id, true) }.ok()?).ok()
}

/// The windows with the focus and the text cursor. All of them are empty if Windows does not say.
fn front() -> GUITHREADINFO {
    let mut front = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    // SAFETY: the size says how much may be written.
    let known = unsafe { GetGUIThreadInfo(0, &mut front) }.is_ok();
    if known { front } else { GUITHREADINFO::default() }
}

fn caret() -> bool {
    let front = front();
    !front.hwndCaret.is_invalid() && front.hwndCaret == front.hwndFocus
}

/// The number of the program that has the focus. Windows shows apps from its store in a window of its own, so the
/// window in front counts only if nothing has the focus.
fn program() -> u32 {
    let focus = front().hwndFocus;
    let mut program = 0;
    // SAFETY: fills in the number. It stays 0 if there is no such window.
    unsafe {
        let window = if focus.is_invalid() { GetForegroundWindow() } else { focus };
        GetWindowThreadProcessId(window, Some(&mut program));
    }
    program
}

fn ibeam() -> bool {
    let mut now = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
    // SAFETY: the size says how much may be written. The pointer of Windows itself is shared and never freed.
    unsafe { GetCursorInfo(&mut now).is_ok() && LoadCursorW(None, IDC_IBEAM).is_ok_and(|ibeam| ibeam == now.hCursor) }
}

#[derive(Debug)]
enum Answer {
    /// The click went into a place for text.
    Field(Option<nodedesk_wire::Area>),
    No,
    Late,
}

struct Click {
    watch: u64,
    /// When it was, on the clock of the viewer.
    at: u32,
    place: (i32, i32),
    display: u32,
    begun: Instant,
    tell: Sender<(u32, ToViewer)>,
}

enum Ask {
    Click(Click),
    /// The click of this [`Watch`] does not matter any more.
    Forget(u64),
}

/// Lets go of programs that do not answer, each for itself: how many questions in a row had no answer, and when the
/// last one was.
#[derive(Default)]
struct Patience(HashMap<u32, (u32, Instant)>);

impl Patience {
    fn note(&mut self, program: u32, late: bool, now: Instant) {
        if late {
            let before = self.0.get(&program).map_or(0, |(late, _)| *late);
            self.0.insert(program, (before + 1, now));
        } else {
            self.0.remove(&program);
        }
    }

    fn is_over(&mut self, program: u32, now: Instant) -> bool {
        self.0.retain(|_, (_, last)| now.saturating_duration_since(*last) < REST);
        self.0.get(&program).is_some_and(|(late, _)| *late >= TIRED)
    }
}

/// One look at a time. The newest click counts, whoever made it, and waits at most for the look that is on its way.
fn live(asks: &Receiver<Ask>, program: impl Fn(&Click) -> u32, look: impl Fn(&Click) -> Answer) {
    let mut patience = Patience::default();
    let mut open: Option<(Click, Duration)> = None;
    loop {
        let ask = match &open {
            None => asks.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some((click, due)) => asks.recv_timeout(due.saturating_sub(click.begun.elapsed())),
        };
        match ask {
            Ok(Ask::Click(click)) => open = Some((click, LOOKS[0])),
            Ok(Ask::Forget(watch)) => drop(open.take_if(|(click, _)| click.watch == watch)),
            Err(RecvTimeoutError::Timeout) => {
                let Some((click, _)) = open.take() else { continue };
                let program = program(&click);
                // By the next look, the click may have brought another program to the front.
                if !patience.is_over(program, Instant::now()) {
                    let answer = look(&click);
                    patience.note(program, matches!(answer, Answer::Late), Instant::now());
                    if let Answer::Field(area) = answer {
                        click.tell.send((click.at, ToViewer::Field { at: click.at, area })).ok();
                        continue;
                    }
                }
                // Also after a late answer: most programs are only busy for a moment.
                let since = click.begun.elapsed();
                open = LOOKS.into_iter().find(|due| *due > since).map(|due| (click, due));
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Windows sometimes refuses if another part of the program begins with this at the same moment. After three times it
/// is the next click that tries again, for the ones after it. `None` if nobody will ask any more.
fn opened<T>(asks: &Receiver<Ask>, open: impl Fn() -> Option<T>) -> Option<T> {
    loop {
        for _ in 0..3 {
            if let Some(eyes) = open() {
                return Some(eyes);
            }
            std::thread::sleep(DEADLINE);
        }
        // Whatever was asked meanwhile is too old by now.
        asks.try_iter().for_each(drop);
        asks.recv().ok()?;
    }
}

/// The way to the thread that asks. It starts with the first use and stays until the program ends.
fn asker() -> Option<Sender<Ask>> {
    static ASKER: OnceLock<Option<Sender<Ask>>> = OnceLock::new();
    let start = || {
        let (ask, asks) = channel();
        let run = move || {
            if let Some(eyes) = opened(&asks, Eyes::open) {
                live(&asks, |_| program(), |click| eyes.answer(click));
            }
        };
        std::thread::Builder::new().name("nodedesk-field".into()).spawn(run).ok().map(|_| ask)
    };
    ASKER.get_or_init(start).clone()
}

/// Watches the clicks of one viewer. Nothing in here waits for another program.
pub struct Watch {
    number: u64,
    display: u32,
    ask: Option<Sender<Ask>>,
    tell: Sender<(u32, ToViewer)>,
    told: Receiver<(u32, ToViewer)>,
    /// The click whose answer still counts.
    open: Option<u32>,
    /// Where the left button is down since that click, and how far it may move.
    held: Option<((i32, i32), i32)>,
}

impl Watch {
    /// Pointer positions refer to this screen, as with [`crate::controls::Controls`].
    pub fn new(display: u32) -> Self {
        Self::with(display, asker())
    }

    fn with(display: u32, ask: Option<Sender<Ask>>) -> Self {
        static NUMBER: AtomicU64 = AtomicU64::new(1);
        let (tell, told) = channel();
        Self { number: NUMBER.fetch_add(1, Relaxed), display, ask, tell, told, open: None, held: None }
    }

    pub fn show(&mut self, display: u32) {
        self.forget();
        self.display = display;
    }

    /// The person has just pressed the left button at this pixel. `at` is when, on the clock of their viewer.
    pub fn clicked(&mut self, place: (i32, i32), at: u32) {
        let _pixels = RealPixels::here();
        self.open = Some(at);
        self.held = Some((place, pixels(DRAG, scale(place))));
        let (watch, tell) = (self.number, self.tell.clone());
        self.send(Ask::Click(Click { watch, at, place, display: self.display, begun: Instant::now(), tell }));
    }

    /// To be called after every input, before [`Self::clicked`]. `person` is false for the helper.
    pub fn after(&mut self, input: &Input, person: bool) {
        if self.open.is_none() {
            return;
        }
        let _pixels = RealPixels::here();
        let dragged = self.held.is_some_and(|(from, limit)| pointer().is_some_and(|now| far(from, now, limit)));
        if ends(input, person) || dragged {
            self.forget();
        } else if matches!(input, Input::Button { .. }) {
            self.held = None;
        }
    }

    /// The last click does not matter any more.
    pub fn forget(&mut self) {
        self.held = None;
        if self.open.take().is_some() {
            self.send(Ask::Forget(self.number));
        }
    }

    /// See [`ToViewer::Field`].
    pub fn news(&mut self) -> Option<ToViewer> {
        // An answer may have been on its way when its click was forgotten.
        let (_, news) = self.told.try_iter().find(|(at, _)| Some(*at) == self.open)?;
        self.open = None;
        Some(news)
    }

    fn send(&self, ask: Ask) {
        if let Some(way) = &self.ask {
            way.send(ask).ok();
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.forget();
    }
}

/// Whether nobody waits for the keyboard any more after this. Letting go of the button belongs to the click.
fn ends(input: &Input, person: bool) -> bool {
    let harmless =
        matches!(input, Input::Move { .. } | Input::Nudge { .. } | Input::Button { button: Button::Left, down: false });
    !person || !harmless
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;
    use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::LibraryLoader::LoadLibraryW;

    fn look(framework: &str, kind: UIA_CONTROLTYPE_ID, readonly: Option<bool>) -> Look {
        let kind = (framework != BROWSER).then_some(kind.0);
        Look { framework: framework.into(), kind, readonly, ..Look::default() }
    }

    #[test]
    fn only_places_for_text_take_text() {
        let (edit, document) = (UIA_EditControlTypeId, UIA_DocumentControlTypeId);
        let (combo, pane, plain) = (UIA_ComboBoxControlTypeId, UIA_PaneControlTypeId, UIA_TextControlTypeId);
        let web = |readonly, text_edit| Look { text_edit, ..look(BROWSER, edit, readonly) };
        let (yes, no) = (Some(false), Some(true));
        let cases = [
            ("a field", look("Win32", edit, yes), true),
            ("a field that says nothing about itself", look("WPF", edit, None), true),
            ("one that can only be read", look("Win32", edit, no), false),
            ("one that is turned off", Look { disabled: true, ..look("Win32", edit, yes) }, false),
            ("a large field", Look { text_edit: true, ..look("Win32", document, yes) }, true),
            ("a page of Word", Look { caret: true, ..look("Win32", document, None) }, true),
            ("a page that is only shown", look("Win32", document, None), false),
            ("a page of Firefox", look("Gecko", document, no), false),
            ("a list to choose from", look("Win32", combo, yes), false),
            ("a list with a field", Look { text: true, ..look("XAML", combo, yes) }, true),
            ("a button", look("Win32", UIA_ButtonControlTypeId, None), false),
            ("a text on a window", Look { text_edit: true, ..look("XAML", plain, None) }, false),
            ("the new terminal", Look { terminal: true, text: true, ..look("XAML", plain, None) }, true),
            ("the old terminal", Look { terminal: true, text: true, ..look("Win32", document, None) }, true),
            ("a program made with Java", Look { ibeam: true, ..look("Win32", pane, None) }, true),
            ("an old program", Look { caret: true, ..look("Win32", pane, None) }, true),
            ("a game", look("Win32", pane, None), false),
            ("something else with text to edit", Look { text_edit: true, ..look("Qt", UIA_GroupControlTypeId, None) }, true),
            ("nothing known", Look::default(), false),
            ("a field on a page", web(yes, true), true),
            ("the text of a mail on a page", web(None, true), true),
            ("a box to tick on a page", web(yes, false), false),
            ("a page", web(no, true), false),
            ("a link", web(None, false), false),
            ("a field on a page that is turned off", Look { disabled: true, ..web(yes, true) }, false),
            ("the pointer over text on a page", Look { ibeam: true, caret: true, ..web(None, false) }, false),
        ];
        for (what, look, wanted) in cases {
            assert_eq!(look.takes_text(), wanted, "{what}");
        }
    }

    #[test]
    fn the_click_has_to_be_in_the_field() {
        let field = RECT { left: 100, top: 200, right: 300, bottom: 220 };
        for (click, ibeam, one, wanted) in [
            ((150, 210), false, 1.0, true),
            ((92, 192), false, 1.0, true),
            ((307, 227), false, 1.0, true),
            ((91, 210), false, 1.0, false),
            ((150, 228), false, 1.0, false),
            ((150, 228), false, 1.5, true),
            // A button for bold letters, and text next to a field that keeps the focus.
            ((150, 100), false, 1.0, false),
            ((150, 100), true, 1.0, false),
        ] {
            assert_eq!(meant(click, field, ibeam, one), wanted, "{click:?} {ibeam} {one}");
        }
        // The pointer decides where the place is not known or only a tiny box.
        let tiny = RECT { bottom: 202, ..field };
        for place in [RECT::default(), tiny, RECT { right: 100, ..field }] {
            assert!(meant((150, 201), place, true, 1.0) && !meant((150, 201), place, false, 1.0), "{place:?}");
        }
        let whole = RECT { left: i32::MIN, top: i32::MIN, right: i32::MAX, bottom: i32::MAX };
        assert!(meant((0, 0), whole, false, 3.0));
    }

    #[test]
    fn the_place_is_cut_to_the_shown_screen() {
        let screen = Area { x: -1000, y: 0, width: 1000, height: 500 };
        let place = |left, top, right, bottom| {
            let area = on_screen(RECT { left, top, right, bottom }, screen)?;
            let (first, last) = (screen.pixel(area.left, area.top), screen.pixel(area.right, area.bottom));
            Some((first.0, first.1, last.0, last.1))
        };
        assert_eq!(place(-900, 10, -800, 30), Some((-900, 10, -801, 29)));
        assert_eq!(place(-5000, -5000, 5000, 5000), Some((-1000, 0, -1, 499)));
        assert_eq!(place(-10, 490, 200, 700), Some((-10, 490, -1, 499)));
        assert_eq!(place(0, 0, 100, 100), None);
        assert_eq!(place(-900, 10, -900, 30), None);
        assert_eq!(place(i32::MAX, 0, i32::MIN, 9), None);
    }

    #[test]
    fn nobody_is_asked_for_a_text() {
        // Everything that may be asked. None of it holds a name or anything that somebody wrote.
        let harmless = [
            30024, // the framework
            30010, // whether it is turned on
            30001, // where it is
            30033, 30043, 30149, 30040, // which patterns there are
            30046, // whether it can only be read
            30003, // the control type
            30012, // the class
        ];
        for id in FIRST.iter().chain(&MORE) {
            assert!(harmless.contains(&id.0), "{}", id.0);
        }
        // A browser would describe every page in full from then on.
        assert!(!FIRST.iter().any(|id| MORE.contains(id)));
        // Nothing takes another way. The tests themselves do not count.
        let code = include_str!("field.rs").split("mod tests").next().unwrap();
        let ways = ["GetText", "GetSelection", "CurrentName", "CachedName", "CachedValue", "GetCurrent", "Pattern(", "AddPattern", "SetFocus("];
        for way in ways {
            // `SetAutoSetFocus(false)` is the opposite.
            assert!(!code.replace("SetAutoSetFocus(false)", "").contains(way), "{way}");
        }
    }

    #[test]
    fn what_ends_the_question() {
        let button = |button, down| Input::Button { button, down };
        for (input, wanted) in [
            (Input::Move { x: 1, y: 1 }, false),
            (Input::Nudge { dx: 1, dy: 1 }, false),
            (button(Button::Left, false), false),
            (button(Button::Left, true), true),
            (button(Button::Right, true), true),
            (button(Button::Middle, true), true),
            (Input::Wheel { dx: 0, dy: 120 }, true),
            (Input::Key { vk: 13, down: true }, true),
            (Input::Text { text: "a".into() }, true),
            (Input::Release, true),
        ] {
            assert_eq!(ends(&input, true), wanted, "{input:?}");
            assert!(ends(&input, false), "the helper: {input:?}");
        }
        assert!(!far((100, 100), (112, 88), 12) && far((100, 100), (113, 100), 12) && far((i32::MIN, 0), (i32::MAX, 0), 12));
    }

    #[test]
    fn who_never_gets_an_answer_stops_asking_for_a_while() {
        let (mut patience, begun) = (Patience::default(), Instant::now());
        let late = |patience: &mut Patience, times, now| {
            for _ in 0..times {
                assert!(!patience.is_over(1, now));
                patience.note(1, true, now);
            }
        };
        late(&mut patience, TIRED - 1, begun);
        // One answer, and it starts from the beginning.
        patience.note(1, false, begun);
        late(&mut patience, TIRED, begun);
        assert!(patience.is_over(1, begun) && patience.is_over(1, begun + REST - Duration::from_millis(1)));
        // The others have nothing to do with it.
        patience.note(2, true, begun);
        assert!(!patience.is_over(2, begun) && patience.is_over(1, begun));
        // Then it takes as many again.
        assert!(!patience.is_over(1, begun + REST));
        late(&mut patience, TIRED, begun + REST);
        assert!(patience.is_over(1, begun + REST));
        // What was long ago does not count any more, and nothing of it is kept.
        assert!(!patience.is_over(1, begun + 3 * REST) && patience.0.is_empty());
    }

    /// Two viewers one after the other, and programs that answer as `look` says.
    fn two(look: impl Fn(&Click) -> Answer + Send + 'static) -> (Watch, Watch, Arc<AtomicU32>) {
        with_programs(|_| 1, look)
    }

    /// The same with several programs. `program` says which one has the focus.
    fn with_programs(
        program: impl Fn(&Click) -> u32 + Send + 'static,
        look: impl Fn(&Click) -> Answer + Send + 'static,
    ) -> (Watch, Watch, Arc<AtomicU32>) {
        let (ask, asks) = channel();
        let looks = Arc::new(AtomicU32::new(0));
        let count = looks.clone();
        std::thread::spawn(move || {
            live(&asks, program, |click| {
                count.fetch_add(1, Relaxed);
                look(click)
            });
        });
        (Watch::with(1, Some(ask.clone())), Watch::with(1, Some(ask)), looks)
    }

    fn hear(watch: &mut Watch, time: u64) -> Option<u32> {
        let begun = Instant::now();
        while begun.elapsed() < Duration::from_millis(time) {
            if let Some(ToViewer::Field { at, .. }) = watch.news() {
                return Some(at);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    }

    /// The place of a click that hits a field. Everything else does not.
    const FIELD: (i32, i32) = (7, 7);

    fn fields(click: &Click) -> Answer {
        if click.place == FIELD { Answer::Field(None) } else { Answer::No }
    }

    #[test]
    fn the_answer_has_the_time_of_its_click() {
        let (mut watch, _, looks) = two(fields);
        watch.clicked(FIELD, 11);
        assert_eq!(hear(&mut watch, 2000), Some(11));
        // Once is enough.
        assert_eq!((hear(&mut watch, 400), looks.load(Relaxed)), (None, 1));
        // Beside every field it looks until the end and then says nothing.
        watch.clicked((500, 500), 12);
        assert_eq!((hear(&mut watch, 1500), looks.load(Relaxed)), (None, 5));
    }

    #[test]
    fn a_newer_click_or_something_else_ends_the_question() {
        let (mut watch, _, looks) = two(fields);
        watch.clicked(FIELD, 21);
        watch.clicked((500, 500), 22);
        assert_eq!(hear(&mut watch, 200), None);
        watch.clicked(FIELD, 23);
        watch.after(&Input::Text { text: "a".into() }, true);
        let before = looks.load(Relaxed);
        assert_eq!((hear(&mut watch, 400), looks.load(Relaxed)), (None, before));
        // The answer was there already when the person did something else.
        watch.clicked(FIELD, 24);
        std::thread::sleep(Duration::from_millis(400));
        watch.show(2);
        assert_eq!(watch.news(), None);
        watch.clicked(FIELD, 25);
        assert_eq!(hear(&mut watch, 2000), Some(25));
    }

    #[test]
    fn a_program_that_hangs_disturbs_neither_the_old_viewer_nor_the_next_one() {
        let (mut old, mut new, _) = two(|click| {
            if click.at == 31 {
                std::thread::sleep(Duration::from_millis(600));
            }
            fields(click)
        });
        old.clicked(FIELD, 31);
        std::thread::sleep(Duration::from_millis(200));
        // The thread hangs now. Nothing here waits for it.
        let begun = Instant::now();
        new.clicked(FIELD, 32);
        drop(old);
        assert!(begun.elapsed() < Duration::from_millis(100));
        assert_eq!(hear(&mut new, 3000), Some(32));
    }

    #[test]
    fn a_program_that_is_busy_for_a_moment_is_asked_again() {
        for busy in [1, 2, 3] {
            let late = AtomicU32::new(0);
            let (mut watch, _, looks) = two(move |click| {
                if late.fetch_add(1, Relaxed) < busy { Answer::Late } else { fields(click) }
            });
            watch.clicked(FIELD, 41);
            assert_eq!((hear(&mut watch, 2000), looks.load(Relaxed)), (Some(41), busy + 1));
        }
        // Nobody waits for the keyboard for ever.
        let (mut watch, _, looks) = two(|_| Answer::Late);
        watch.clicked(FIELD, 42);
        assert_eq!((hear(&mut watch, 1800), looks.load(Relaxed)), (None, 4));
    }

    #[test]
    fn a_new_click_does_not_wait_until_a_busy_program_was_asked_again() {
        let (mut old, mut new, looks) = with_programs(|click| click.at, |click| {
            if click.at == 43 {
                std::thread::sleep(DEADLINE);
                return Answer::Late;
            }
            fields(click)
        });
        old.clicked(FIELD, 43);
        // In the middle of the second question. There would be a third one.
        let begun = Instant::now();
        while looks.load(Relaxed) < 2 {
            assert!(begun.elapsed() < Duration::from_secs(5), "nobody asked again");
            std::thread::sleep(Duration::from_millis(5));
        }
        new.clicked(FIELD, 44);
        assert_eq!((hear(&mut new, 2000), looks.load(Relaxed)), (Some(44), 3));
        assert_eq!((hear(&mut old, 700), looks.load(Relaxed)), (None, 3));
    }

    #[test]
    fn only_the_program_that_never_answers_is_let_alone() {
        // The click at this place brings the window of the other program to the front, but not at once.
        const BEHIND: (i32, i32) = (8, 8);
        let hangs = |click: &Click| {
            click.place != FIELD && (click.place != BEHIND || click.begun.elapsed() < Duration::from_millis(200))
        };
        let (mut watch, _, looks) = with_programs(
            move |click| if hangs(click) { 1 } else { 2 },
            move |click| if hangs(click) { Answer::Late } else { Answer::Field(None) },
        );
        for at in 0..TIRED + 3 {
            watch.clicked((500, 500), at);
            std::thread::sleep(Duration::from_millis(120));
        }
        assert_eq!(looks.load(Relaxed), TIRED);
        watch.clicked(FIELD, 51);
        assert_eq!((hear(&mut watch, 2000), looks.load(Relaxed)), (Some(51), TIRED + 1));
        watch.clicked(BEHIND, 52);
        assert_eq!((hear(&mut watch, 2000), looks.load(Relaxed)), (Some(52), TIRED + 2));
        // And that has not changed anything for the first one.
        watch.clicked((500, 500), 53);
        assert_eq!((hear(&mut watch, 1300), looks.load(Relaxed)), (None, TIRED + 2));
    }

    #[test]
    fn if_windows_refuses_the_next_click_tries_again() {
        let (ask, asks) = channel();
        let tries = AtomicU32::new(0);
        let open = || (tries.fetch_add(1, Relaxed) == 3).then_some("eyes");
        ask.send(Ask::Forget(1)).unwrap();
        let clicks = std::thread::spawn(move || {
            // The second time only counts on a slow PC, where the first one may come too early.
            for _ in 0..2 {
                std::thread::sleep(5 * DEADLINE);
                ask.send(Ask::Forget(2)).unwrap();
            }
        });
        let begun = Instant::now();
        assert_eq!(opened(&asks, open), Some("eyes"));
        // Not by itself, and not because of something that was asked long ago.
        assert!(begun.elapsed() >= 4 * DEADLINE, "{:?}", begun.elapsed());
        clicks.join().unwrap();
        assert_eq!(opened(&asks, || None::<()>), None);
    }

    const NOTHING: WINDOW_STYLE = WINDOW_STYLE(0);

    /// Windows that are never shown and never get the focus. Their thread does not answer as long as it is `busy`.
    fn hidden(all: Vec<(PCWSTR, i32)>, busy: Duration) -> Vec<HWND> {
        let all: Vec<_> = all.into_iter().map(|(class, style)| (class.0 as usize, style)).collect();
        let (tell, told) = channel();
        std::thread::spawn(move || unsafe {
            LoadLibraryW(w!("Msftedit.dll")).unwrap();
            let _pixels = RealPixels::here();
            let look = WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
            let top = CreateWindowExW(look, w!("STATIC"), None, WS_POPUP, 0, 0, 300, 300, None, None, None, None).unwrap();
            let make = |(class, style): &(usize, i32)| {
                let (class, style) = (PCWSTR(*class as _), WS_CHILD | WINDOW_STYLE(style.cast_unsigned()));
                let (x, y, width, height) = (10, 20, 100, 30);
                CreateWindowExW(WINDOW_EX_STYLE(0), class, None, style, x, y, width, height, Some(top), None, None, None)
                    .unwrap()
                    .0 as isize
            };
            tell.send(all.iter().map(make).collect::<Vec<_>>()).unwrap();
            std::thread::sleep(busy);
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                DispatchMessageW(&message);
            }
        });
        told.recv().unwrap().into_iter().map(|window| HWND(window as _)).collect()
    }

    /// One test at a time. Two threads that ask at the same moment disturb each other, and NodeDesk has only one.
    fn eyes() -> (Eyes, MutexGuard<'static, ()>) {
        static ALONE: Mutex<()> = Mutex::new(());
        let alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
        (Eyes::open().unwrap(), alone)
    }

    /// The same questions as for what has the focus, but only to a window of this test.
    fn at(eyes: &Eyes, window: HWND) -> Result<Look, Blind> {
        eyes.look(|| unsafe { eyes.automation.ElementFromHandleBuildCache(window, &eyes.first) })
    }

    #[test]
    fn real_controls_of_windows_are_told_apart() {
        let cases = [
            ("a field", w!("EDIT"), 0, UIA_EditControlTypeId, true),
            ("read-only", w!("EDIT"), ES_READONLY, UIA_EditControlTypeId, false),
            ("a password", w!("EDIT"), ES_PASSWORD, UIA_EditControlTypeId, true),
            ("a large field", w!("RICHEDIT50W"), ES_MULTILINE, UIA_DocumentControlTypeId, true),
            ("a large one, read-only", w!("RICHEDIT50W"), ES_MULTILINE | ES_READONLY, UIA_DocumentControlTypeId, false),
            ("a list to choose from", w!("COMBOBOX"), CBS_DROPDOWNLIST, UIA_ComboBoxControlTypeId, false),
            ("a button", w!("BUTTON"), 0, UIA_ButtonControlTypeId, false),
            ("turned off", w!("EDIT"), WS_DISABLED.0.cast_signed(), UIA_EditControlTypeId, false),
        ];
        let windows = hidden(cases.iter().map(|case| (case.1, case.2)).collect(), Duration::ZERO);
        let (eyes, _alone) = eyes();
        for ((what, _, _, kind, wanted), window) in cases.into_iter().zip(windows) {
            let look = at(&eyes, window).unwrap();
            assert_eq!((look.kind, look.takes_text()), (Some(kind.0), wanted), "{what}: {look:?}");
            let place = look.place;
            assert!(place.right > place.left && meant((place.left + 1, place.top + 1), place, false, 1.0), "{what}: {look:?}");
        }
    }

    #[test]
    fn the_field_of_a_list_is_a_field() {
        let list = hidden(vec![(w!("COMBOBOX"), CBS_DROPDOWN)], Duration::ZERO)[0];
        // The focus is in this one, not in the list around it.
        let field = unsafe { FindWindowExW(Some(list), None, w!("EDIT"), None) }.unwrap();
        let (eyes, _alone) = eyes();
        let look = at(&eyes, field).unwrap();
        assert!(look.takes_text(), "{look:?}");
    }

    #[test]
    fn a_window_that_hangs_costs_less_than_a_second() {
        // The window comes last, or it is no longer busy after a long wait for the other tests.
        let (eyes, _alone) = eyes();
        let window = hidden(vec![(w!("EDIT"), NOTHING.0.cast_signed())], Duration::from_secs(5))[0];
        let begun = Instant::now();
        assert_eq!(at(&eyes, window), Err(Blind::Late));
        assert!(begun.elapsed() < Duration::from_secs(1), "{:?}", begun.elapsed());
    }

    #[test]
    fn a_real_window_that_is_busy_for_a_moment_is_found() {
        let (eyes, _alone) = eyes();
        // What it heard, and how often the window did not answer in time.
        let once = || {
            let window = hidden(vec![(w!("EDIT"), NOTHING.0.cast_signed())], Duration::from_millis(700))[0];
            let (ask, asks) = channel();
            let mut watch = Watch::with(1, Some(ask));
            let heard = std::thread::spawn(move || {
                watch.clicked(FIELD, 61);
                hear(&mut watch, 3000)
            });
            let late = AtomicU32::new(0);
            live(&asks, |_| program(), |_| match at(&eyes, window) {
                Ok(look) if look.takes_text() => Answer::Field(None),
                Err(Blind::Late) => {
                    late.fetch_add(1, Relaxed);
                    Answer::Late
                }
                _ => Answer::No,
            });
            (heard.join().unwrap(), late.load(Relaxed))
        };
        // A slow PC may need all its patience for itself, so it gets three chances.
        let all: Vec<_> = (0..3).map(|_| once()).collect();
        assert!(all.iter().any(|(heard, late)| *heard == Some(61) && *late > 0), "{all:?}");
    }
}
