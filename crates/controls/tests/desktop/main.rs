//! What arrives in a real window. These checks move the pointer and type, but only
//! in a small window of their own, so they run only when somebody asks for them:
//!
//!     cargo test --test desktop -- --ignored --nocapture

#![cfg(windows)]

mod window;

use nodedesk_controls::awake::Awake;
use nodedesk_controls::controls::Controls;
use nodedesk_controls::{cursor, desk};
use nodedesk_wire::{Button, Input, ToViewer};
use std::path::Path;
use std::time::{Duration, Instant};
use window::{clear, raw_keys, seen, settle, wait, Window, SLOW};
use windows::core::{w, HSTRING, PWSTR};
use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Security::Authorization::ConvertStringSidToSidW;
use windows::Win32::Security::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The number and the size of the main display, in pixels.
fn main_display() -> (u32, i32, i32) {
    window::real_pixels();
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    unsafe {
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        assert!(GetMonitorInfoW(monitor, &raw mut info.monitorInfo).as_bool());
        let name = windows::core::PCWSTR(info.szDevice.as_ptr());
        assert!(EnumDisplaySettingsW(name, ENUM_CURRENT_SETTINGS, &mut mode).as_bool());
        let number = name.to_string().unwrap().trim_start_matches(r"\\.\DISPLAY").parse().unwrap();
        (number, mode.dmPelsWidth as i32, mode.dmPelsHeight as i32)
    }
}

/// Someone is connected, so a screen saver goes away.
fn begin() -> Awake {
    let awake = Awake::new();
    awake.set(false, true);
    wait("the desktop", || !desk::locked() && unsafe { GetCursorPos(&mut POINT::default()) }.is_ok());
    std::thread::sleep(Duration::from_millis(300));
    awake
}

fn pointer() -> (i32, i32) {
    let mut at = POINT::default();
    unsafe { GetCursorPos(&mut at) }.unwrap();
    (at.x, at.y)
}

/// The position of a pixel along one side of the display.
fn share(pixel: i32, size: i32) -> u16 {
    (f64::from(pixel) * 65535.0 / f64::from(size - 1)).round() as u16
}

/// The place in a mouse message, inside the window.
fn place(second: isize) -> (i32, i32) {
    (i32::from(second as i16), i32::from((second >> 16) as i16))
}

const MOVED: &[u32] = &[WM_MOUSEMOVE];
const BUTTONS: &[u32] = &[
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_LBUTTONDBLCLK, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_RBUTTONDBLCLK,
];
const KEYS: &[u32] = &[WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP];

struct Hand {
    controls: Controls,
    width: i32,
    height: i32,
}

impl Hand {
    fn new() -> Self {
        let (display, width, height) = main_display();
        Self { controls: Controls::new(display), width, height }
    }

    fn go(&mut self, x: i32, y: i32) {
        self.controls.apply(&Input::Move { x: share(x, self.width), y: share(y, self.height) });
    }

    fn button(&mut self, button: Button, down: bool) {
        self.controls.apply(&Input::Button { button, down });
    }

    fn click(&mut self) {
        self.button(Button::Left, true);
        self.button(Button::Left, false);
    }

    fn key(&mut self, vk: VIRTUAL_KEY, down: bool) {
        self.controls.apply(&Input::Key { vk: vk.0, down });
    }

    fn write(&mut self, text: &str) {
        self.controls.apply(&Input::Text { text: text.into() });
    }
}

/// A window that has the keyboard, in the middle of the screen.
fn in_front(hand: &mut Hand) -> Window {
    let (x, y) = (hand.width / 2 - 300, hand.height / 2 - 200);
    let window = Window::open(x, y, 600, 400);
    std::thread::sleep(Duration::from_millis(200));
    hand.go(x + 300, y + 100);
    hand.click();
    wait("the test window in front", || window.is_in_front());
    settle();
    std::thread::sleep(Duration::from_millis(600)); // no double click with what follows
    clear();
    window
}

#[test]
#[ignore = "moves the pointer"]
fn positions_are_exact_to_the_pixel() {
    let _awake = begin();
    let mut hand = Hand::new();
    let (width, height) = (hand.width, hand.height);
    println!("display {width}x{height}");
    let corners = [(0, 0), (width - 1, 0), (0, height - 1), (width - 1, height - 1), (width / 2, height / 2)];
    for (n, (x, y)) in corners.into_iter().enumerate() {
        let window = Window::open((x - 60).clamp(0, width - 120), (y - 60).clamp(0, height - 120), 120, 120);
        std::thread::sleep(Duration::from_millis(200));
        clear();
        let (px, py) =
            if n < 4 { (if x > 0 { 65535 } else { 0 }, if y > 0 { 65535 } else { 0 }) } else { (32768, 32768) };
        hand.controls.apply(&Input::Move { x: px, y: py });
        wait("the pointer", || !seen(MOVED).is_empty());
        let mut at = POINT::default();
        (at.x, at.y) = place(seen(MOVED).last().unwrap().2);
        let _ = unsafe { ClientToScreen(window.hwnd(), &mut at) };
        println!("position {px},{py}: window saw pixel {},{}", at.x, at.y);
        assert_eq!((at.x, at.y), (x, y));
        assert_eq!(pointer(), (x, y));
    }
    // Every column and every row, over windows of our own.
    let begun = Instant::now();
    {
        let _window = Window::open(0, height / 2, width, 20);
        for x in 0..width {
            hand.go(x, height / 2 + 10);
            assert_eq!(pointer(), (x, height / 2 + 10));
        }
    }
    let _window = Window::open(width / 2, 0, 20, height);
    for y in 0..height {
        hand.go(width / 2 + 10, y);
        assert_eq!(pointer(), (width / 2 + 10, y));
    }
    println!("{} pixels hit exactly, {:?} per move", width + height, begun.elapsed() / (width + height) as u32);
}

#[test]
#[ignore = "moves the pointer"]
fn a_nudge_moves_by_whole_pixels_and_stays_on_the_display() {
    let _awake = begin();
    let mut hand = Hand::new();
    let (width, height) = (hand.width, hand.height);
    let nudge = |hand: &mut Hand, dx, dy| hand.controls.apply(&Input::Nudge { dx, dy });
    {
        let _window = Window::open(width / 2 - 200, height / 2 - 200, 400, 400);
        hand.go(width / 2, height / 2);
        let mut want = (width / 2, height / 2);
        for (dx, dy) in [(1, 0), (0, 1), (-1, -1), (7, -3), (40, 40), (-90, 13), (0, 0)] {
            nudge(&mut hand, dx, dy);
            want = (want.0 + dx, want.1 + dy);
            assert_eq!(pointer(), want);
        }
    }
    let _window = Window::open(width - 200, height - 200, 200, 200);
    hand.go(width - 100, height - 100);
    nudge(&mut hand, i32::MAX, i32::MAX);
    assert_eq!(pointer(), (width - 1, height - 1));
    nudge(&mut hand, 3, -5);
    assert_eq!(pointer(), (width - 1, height - 6));
    // A display that does not exist gets nothing.
    let mut nowhere = Controls::new(4711);
    nowhere.apply(&Input::Move { x: 0, y: 0 });
    nowhere.apply(&Input::Nudge { dx: -50, dy: -50 });
    assert_eq!(pointer(), (width - 1, height - 6));
}

#[test]
#[ignore = "clicks in its own window"]
fn clicks_double_clicks_and_the_wheel_arrive() {
    let _awake = begin();
    let mut hand = Hand::new();
    let window = in_front(&mut hand);
    let (x, y) = (hand.width / 2, hand.height / 2 - 100);
    let inside = |x: i32, y: i32| (x - (hand_middle().0 - 300), y - (hand_middle().1 - 200));
    let kinds = || seen(BUTTONS).iter().map(|m| m.0).collect::<Vec<_>>();
    let pause = || std::thread::sleep(Duration::from_millis(700));

    for (button, down, up) in [
        (Button::Left, WM_LBUTTONDOWN, WM_LBUTTONUP),
        (Button::Middle, WM_MBUTTONDOWN, WM_MBUTTONUP),
        (Button::Right, WM_RBUTTONDOWN, WM_RBUTTONUP),
    ] {
        clear();
        hand.go(x + 5, y - 7);
        // Nothing was pressed yet, so this goes nowhere.
        hand.button(button, false);
        hand.button(button, true);
        hand.button(button, false);
        hand.button(button, false);
        settle();
        assert_eq!(kinds(), [down, up]);
        assert!(seen(BUTTONS).iter().all(|m| place(m.2) == inside(x + 5, y - 7)), "{:?}", seen(BUTTONS));
        pause();
    }

    // Two taps of a finger, a millimetre or two apart: 21 pixels on a screen of 1080. A slow PC needs some of the
    // 300 ms for itself.
    let near = hand.width.min(hand.height) / 50;
    clear();
    hand.go(x, y);
    hand.click();
    std::thread::sleep(Duration::from_millis(50));
    hand.go(x + near, y + near / 2);
    hand.click();
    settle();
    println!("two taps, {near} pixels apart: {:x?}", kinds());
    assert_eq!(kinds(), [WM_LBUTTONDOWN, WM_LBUTTONUP, WM_LBUTTONDBLCLK, WM_LBUTTONUP]);
    assert!(seen(BUTTONS).iter().all(|m| place(m.2) == inside(x, y)));
    pause();

    // The same with more time in between: two rows of a list.
    clear();
    hand.go(x, y);
    hand.click();
    std::thread::sleep(Duration::from_millis(400));
    hand.go(x + near, y + near / 2);
    hand.click();
    settle();
    assert_eq!(kinds(), [WM_LBUTTONDOWN, WM_LBUTTONUP, WM_LBUTTONDOWN, WM_LBUTTONUP]);
    pause();

    // Two different places stay two clicks, also for a mouse that comes near in small steps.
    clear();
    hand.go(x, y);
    hand.click();
    hand.go(x + 100, y);
    hand.click();
    settle();
    assert_eq!(kinds(), [WM_LBUTTONDOWN, WM_LBUTTONUP, WM_LBUTTONDOWN, WM_LBUTTONUP]);
    pause();
    clear();
    hand.go(x, y);
    hand.click();
    for step in 1..=5 {
        hand.controls.apply(&Input::Nudge { dx: 5, dy: 0 });
        assert_eq!(pointer().0, x + 5 * step);
    }
    hand.click();
    settle();
    assert_eq!(kinds(), [WM_LBUTTONDOWN, WM_LBUTTONUP, WM_LBUTTONDOWN, WM_LBUTTONUP]);
    assert_eq!(place(seen(BUTTONS)[2].2), inside(x + 25, y));

    clear();
    for (dx, dy) in
        [(0, 120), (0, -120), (0, 30), (0, -7), (120, 0), (-45, 0), (60, -60), (0, 0), (0, i32::MAX), (i32::MIN, 0)]
    {
        hand.controls.apply(&Input::Wheel { dx, dy });
    }
    settle();
    let turned: Vec<_> =
        seen(&[WM_MOUSEWHEEL, WM_MOUSEHWHEEL]).iter().map(|m| (m.0, i32::from((m.1 >> 16) as i16))).collect();
    let (tall, wide) = (WM_MOUSEWHEEL, WM_MOUSEHWHEEL);
    println!("wheel: {turned:?}");
    assert_eq!(
        turned,
        [
            (tall, 120),
            (tall, -120),
            (tall, 30),
            (tall, -7),
            (wide, 120),
            (wide, -45),
            (wide, 60),
            (tall, -60),
            (tall, 32767),
            (wide, -32768)
        ]
    );

    // Somebody who sees a display that is gone clicks nowhere, although the pointer is still in the window.
    clear();
    hand.controls.show(4711);
    hand.click();
    hand.controls.apply(&Input::Wheel { dx: 0, dy: 120 });
    settle();
    assert!(kinds().is_empty() && seen(&[WM_MOUSEWHEEL]).is_empty());
    drop(window);
}

fn hand_middle() -> (i32, i32) {
    let (_, width, height) = main_display();
    (width / 2, height / 2)
}

#[test]
#[ignore = "types into its own window"]
fn keys_arrive_as_from_a_real_keyboard() {
    let _awake = begin();
    let mut hand = Hand::new();
    let _window = in_front(&mut hand);
    let keys = [
        VK_A, VK_RETURN, VK_ESCAPE, VK_LEFT, VK_UP, VK_DELETE, VK_HOME, VK_NEXT, VK_NUMPAD7, VK_DIVIDE, VK_F5, VK_F13,
        VK_F24, VK_LCONTROL, VK_RCONTROL, VK_LSHIFT, VK_RSHIFT, VK_SHIFT, VK_CONTROL, VK_OEM_PERIOD, VK_BACK, VK_TAB,
        VK_SPACE,
    ];
    for vk in keys {
        clear();
        hand.key(vk, true);
        hand.key(vk, false);
        hand.key(vk, false);
        settle();
        let messages = seen(KEYS);
        let code = |m: &window::Message| ((m.2 >> 16) as u16 & 0xff, m.2 >> 24 & 1 == 1);
        println!(
            "{vk:?}: {:?} raw {:x?}",
            messages.iter().map(|m| (m.0, m.1, code(m))).collect::<Vec<_>>(),
            raw_keys()
        );
        assert_eq!(messages.iter().map(|m| m.0).collect::<Vec<_>>(), [WM_KEYDOWN, WM_KEYUP], "{vk:?}");
        let (scan, extended) = code(&messages[0]);
        assert_eq!(code(&messages[1]), (scan, extended));
        // Games read the keyboard this way. Bit 0 means up, bit 1 means extended.
        let flags = u16::from(extended) << 1;
        assert_eq!(
            raw_keys().iter().map(|r| (r.0, r.1)).collect::<Vec<_>>(),
            [(scan, flags), (scan, flags | 1)],
            "{vk:?}"
        );
    }
    // A held key repeats, and modifiers count.
    clear();
    hand.key(VK_LSHIFT, true);
    for _ in 0..3 {
        hand.key(VK_A, true);
    }
    hand.key(VK_A, false);
    hand.key(VK_LSHIFT, false);
    settle();
    let letters: String = seen(&[WM_CHAR]).iter().filter_map(|m| char::from_u32(m.1 as u32)).collect();
    println!("Shift and three times A: {letters:?}");
    assert_eq!(letters, "AAA");
    // Mouse buttons and numbers without a key are not keys.
    clear();
    for vk in [0, 1, 2, 4, 5, 6, 7, 0xe7, 0xff, 0x100, 0xffff] {
        hand.controls.apply(&Input::Key { vk, down: true });
    }
    hand.controls.apply(&Input::Unknown);
    settle();
    assert_eq!((seen(KEYS), raw_keys()), (vec![], vec![]));
}

#[test]
#[ignore = "presses keys over its own window"]
fn a_program_that_waits_for_ctrl_alt_f13_hears_it() {
    let _awake = begin();
    let mut hand = Hand::new();
    let _window = in_front(&mut hand);
    // It has no window, like a program that waits in the background.
    let (tell, heard) = std::sync::mpsc::channel();
    let program = std::thread::spawn(move || unsafe {
        RegisterHotKey(None, 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_F13.0.into()).unwrap();
        tell.send(GetCurrentThreadId() as isize).unwrap();
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            if message.message == WM_HOTKEY {
                tell.send(message.lParam.0).unwrap();
            }
        }
        UnregisterHotKey(None, 1).unwrap();
    });
    let thread = heard.recv().expect("nobody else waits for this shortcut") as u32;
    let keys = [VK_CONTROL, VK_MENU, VK_F13];
    for _ in 0..2 {
        keys.iter().for_each(|vk| hand.key(*vk, true));
        keys.iter().rev().for_each(|vk| hand.key(*vk, false));
        let what = heard.recv_timeout(Duration::from_secs(5)).expect("the shortcut");
        println!("heard {what:#x}");
        assert_eq!(what, isize::from(VK_F13.0 as i16) << 16 | (MOD_CONTROL | MOD_ALT).0 as isize);
    }
    settle();
    assert!(heard.try_recv().is_err(), "each time once");
    assert!(keys.iter().all(|vk| unsafe { GetAsyncKeyState(vk.0.into()) } >= 0), "nothing stays held");
    unsafe { PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0)) }.unwrap();
    program.join().unwrap();
}

/// 2,000 characters of many scripts, with line breaks and tabs.
fn long_text(length: usize) -> String {
    let line = "Işık ağaçta, çağrı 漢字かな 👋🏽 Привет, عربي. ½ €\t{x}\n";
    line.chars().cycle().take(length - 1).chain(['.']).collect()
}

/// Waits until so many arrived, or until nothing new came for five seconds.
fn arrived(all: usize, count: impl Fn() -> usize) -> usize {
    let mut last = (0, Instant::now());
    while last.0 < all && last.1.elapsed() < Duration::from_secs(5) {
        let now = count();
        if now != last.0 {
            last = (now, Instant::now());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    last.0
}

#[test]
#[ignore = "types into its own window"]
fn long_text_arrives_complete_and_in_order() {
    let _awake = begin();
    let mut hand = Hand::new();
    let _window = in_front(&mut hand);
    for (length, slow) in [(2000, 0), (2000, 1000), (6000, 1000), (20_000, 0)] {
        SLOW.store(slow, std::sync::atomic::Ordering::SeqCst);
        clear();
        let text = long_text(length);
        let begun = Instant::now();
        hand.write(&text);
        let sent = begun.elapsed();
        let units = text.encode_utf16().count();
        println!("{} of {units} arrived", arrived(units, || seen(&[WM_CHAR]).len()));
        println!(
            "{length} characters typed in {sent:?}, received after {:?} (window needs {slow} µs per message)",
            begun.elapsed()
        );
        settle();
        let units: Vec<_> = seen(&[WM_CHAR]).iter().map(|m| m.1 as u16).collect();
        assert_eq!(String::from_utf16(&units).unwrap().replace('\r', "\n"), text);
    }
    SLOW.store(0, std::sync::atomic::Ordering::SeqCst);
}

#[test]
#[ignore = "types into its own window"]
fn text_arrives_in_an_ordinary_text_field() {
    let _awake = begin();
    let mut hand = Hand::new();
    let window = in_front(&mut hand);
    window.use_text_field();
    let text = long_text(2000);
    hand.write(&text.replace('\n', "\r\n"));
    hand.write("\u{3}\u{8}\u{1b}\0");
    let field = || window.text_field().replace("\r\n", "\n");
    arrived(text.chars().count(), || field().chars().count());
    let field = field();
    let same = field.chars().zip(text.chars()).take_while(|(a, b)| a == b).count();
    let around = |text: &str| text.chars().skip(same.saturating_sub(5)).take(20).collect::<String>();
    println!(
        "{} characters in the field, {same} the same: {:?} {:?}",
        field.chars().count(),
        around(&field),
        around(&text)
    );
    assert_eq!(field, text);
}

#[test]
#[ignore = "types and clicks in its own window"]
fn nothing_stays_held() {
    let _awake = begin();
    let mut hand = Hand::new();
    let _window = in_front(&mut hand);
    let held = || {
        [VK_LSHIFT, VK_RCONTROL, VK_A, VK_LBUTTON, VK_RBUTTON].map(|vk| unsafe { GetAsyncKeyState(vk.0.into()) } < 0)
    };
    let hold_all = |hand: &mut Hand| {
        for vk in [VK_LSHIFT, VK_RCONTROL, VK_A] {
            hand.key(vk, true);
        }
        hand.button(Button::Left, true);
        hand.button(Button::Right, true);
        assert_eq!(held(), [true; 5]);
    };
    assert_eq!(held(), [false; 5]);
    hold_all(&mut hand);
    hand.controls.release();
    assert_eq!(held(), [false; 5]);
    settle();
    clear();
    hand.controls.release();
    settle();
    assert!(seen(KEYS).is_empty() && seen(BUTTONS).is_empty());
    hold_all(&mut hand);
    hand.controls.apply(&Input::Release);
    assert_eq!(held(), [false; 5]);
    hold_all(&mut hand);
    // An up without a down counts if Windows says that the key is held.
    let mut other = Hand::new();
    other.key(VK_A, false);
    other.button(Button::Left, false);
    assert_eq!(held(), [true, true, false, false, true]);
    drop(hand);
    assert_eq!(held(), [false; 5]);
}

fn file_pointer(name: &str) -> HCURSOR {
    let path = HSTRING::from(format!(r"{}\Cursors\{name}", std::env::var("SystemRoot").unwrap()));
    HCURSOR(unsafe { LoadImageW(None, &path, IMAGE_CURSOR, 0, 0, LR_LOADFROMFILE | LR_DEFAULTSIZE) }.unwrap().0)
}

/// Saves what the viewer gets as raw pictures and says where.
#[test]
#[ignore = "shows pointers in its own window"]
fn pointer_shapes_can_be_read() {
    let _awake = begin();
    let mut hand = Hand::new();
    let window = in_front(&mut hand);
    let mut watch = cursor::Watch::new(main_display().0);
    let news = watch.look();
    assert!(
        matches!(news[..], [ToViewer::CursorShape { .. }, ToViewer::Cursor { shown: true, .. }]),
        "{} messages",
        news.len()
    );
    assert_eq!(watch.look(), []);
    // From here on every pointer counts as new.
    let look = || cursor::Watch::new(main_display().0).look();
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("pointers");
    std::fs::create_dir_all(&folder).unwrap();
    println!("pictures in {}", folder.display());
    let shared = [
        ("arrow", IDC_ARROW), ("text", IDC_IBEAM), ("hand", IDC_HAND), ("resize", IDC_SIZENWSE), ("wide", IDC_SIZEWE),
        ("cross", IDC_CROSS), ("wait", IDC_WAIT), ("no", IDC_NO),
    ];
    let files = [
        "arrow_r.cur", "arrow_i.cur", "beam_r.cur", "beam_i.cur", "beam_rl.cur", "cross_r.cur", "wait_r.cur", "aero_arrow.cur",
        "aero_arrow_xl.cur", "aero_link.cur", "aero_nwse.cur", "lperson.cur", "larrow.cur", "aero_busy.ani",
    ];
    let shared = shared.map(|(name, id)| (name, unsafe { LoadCursorW(None, id) }.unwrap()));
    for (name, pointer) in shared.into_iter().chain(files.map(|name| (name, file_pointer(name)))) {
        window.use_pointer(pointer);
        for message in look() {
            let ToViewer::CursorShape { width, height, hot_x, hot_y, rgba } = message else { continue };
            println!("{name}: {width}x{height}, hot spot {hot_x},{hot_y}, {} bytes as text", rgba.len());
            let file = format!("{name} {width} {height} {hot_x} {hot_y}.raw");
            std::fs::write(folder.join(file), data_encoding::BASE64.decode(rgba.as_bytes()).unwrap()).unwrap();
        }
    }
    let nothing =
        unsafe { CreateCursor(None, 0, 0, 32, 32, [0xffu8; 128].as_ptr().cast(), [0u8; 128].as_ptr().cast()) }.unwrap();
    window.use_pointer(nothing);
    let news = watch.look();
    assert!(matches!(&news[..], [ToViewer::CursorShape { width: 1, height: 1, .. }]), "{news:?}");
}

/// Drawing objects, windows objects and other handles of this process.
fn handles() -> [u32; 3] {
    let mut count = 0;
    unsafe {
        let own = GetCurrentProcess();
        GetProcessHandleCount(own, &mut count).unwrap();
        [GetGuiResources(own, GR_GDIOBJECTS), GetGuiResources(own, GR_USEROBJECTS), count]
    }
}

#[test]
#[ignore = "shows pointers in its own window"]
fn many_looks_cost_little_and_leave_nothing_behind() {
    let _awake = begin();
    let mut hand = Hand::new();
    let window = in_front(&mut hand);
    let mut watch = cursor::Watch::new(main_display().0);
    let pointers = [IDC_ARROW, IDC_IBEAM, IDC_CROSS].map(|id| unsafe { LoadCursorW(None, id) }.unwrap());
    let mut look = |change: bool| {
        let (mut time, mut messages) = (Duration::ZERO, 0);
        for n in 0..1000 {
            if change {
                window.use_pointer(pointers[n % 3]);
            }
            let begun = Instant::now();
            messages += watch.look().len();
            time += begun.elapsed();
        }
        println!("1,000 looks, {messages} messages, {:?} each", time / 1000);
        messages
    };
    look(true);
    let before = handles();
    assert!(look(false) <= 1);
    for _ in 0..9 {
        assert!(look(true) >= 999);
    }
    let after = handles();
    println!("handles before {before:?}, after {after:?}");
    assert!(after.iter().zip(before).all(|(after, before)| *after <= before + 5));
}

/// The window of the program with more rights, for the one with few rights.
const ABOVE: &str = "NODEDESK_TEST_ABOVE";

/// To a program with few rights, this one is what a program that runs as administrator is to NodeDesk.
#[test]
#[ignore = "clicks in its own windows"]
fn a_program_with_more_rights_in_front_does_not_stop_the_clicks() {
    let _awake = begin();
    let mut hand = Hand::new();
    let (x, y) = (hand.width / 2 - 320, hand.height / 2 - 100);
    let window = Window::unguarded(x, y, 300, 200);
    let other = start_with_few_rights("few_rights_are_enough_to_click", &format!("{ABOVE}={}", window.handle));
    let mut clicks = 0;
    for round in 0..2 {
        wait("the window of the other program", || unsafe { FindWindowW(w!("NodeDeskTest"), &HSTRING::from(format!("ready {round}"))) }.is_ok());
        assert_eq!(under(x + 150, y + 100), window.hwnd());
        hand.go(x + 150, y + 100);
        hand.click();
        clicks += 1;
        wait("the window with more rights in front", || window.is_in_front());
    }
    let code = unsafe {
        WaitForSingleObject(other, 60_000);
        let mut code = 0;
        GetExitCodeProcess(other, &mut code).unwrap();
        CloseHandle(other).unwrap();
        code
    };
    assert_eq!(code, 0, "the program with few rights is not content");
    settle();
    assert_eq!(seen(&[WM_LBUTTONDOWN, WM_LBUTTONDBLCLK]).len(), clicks, "only the clicks of this program arrived");
    assert!(seen(KEYS).is_empty());
}

/// With the real part and a real program that runs as administrator. Turn the part on and open the Task Manager
/// before. It is closed in the end, which shows that keys arrive.
#[test]
#[ignore = "needs the part for programs that run as administrator and an open Task Manager"]
fn the_real_task_manager_can_be_used() {
    let _awake = begin();
    let mut hand = Hand::new();
    let window = unsafe { FindWindowW(w!("TaskManagerWindow"), None) }.expect("an open Task Manager");
    assert!(!unsafe { IsZoomed(window) }.as_bool(), "it has to be movable");
    let place = || {
        let mut place = RECT::default();
        unsafe { GetWindowRect(window, &mut place) }.unwrap();
        (place.left, place.top)
    };
    // Takes it by its title and moves it aside.
    let drag = |hand: &mut Hand, by: i32| {
        let (x, y) = (place().0 + 200, place().1 + 24);
        hand.go(x, y);
        settle();
        hand.button(Button::Left, true);
        for step in 1..=10 {
            hand.go(x + by * step / 10, y);
            std::thread::sleep(Duration::from_millis(30));
        }
        hand.button(Button::Left, false);
        std::thread::sleep(Duration::from_millis(500));
    };
    let before = place();
    drag(&mut hand, 120);
    assert_eq!(place(), before, "it is out of reach without the part");
    assert_eq!(hand.controls.news(), Some(ToViewer::Admin { all: false }));

    hand.controls.reach_all();
    let mut lines = Vec::new();
    wait("the part with more rights", || {
        hand.go(before.0 + 200, before.1 + 24);
        lines.extend(hand.controls.lines());
        lines.iter().any(|line| line.starts_with("Programs that run as administrator"))
    });
    println!("{lines:?}");
    drag(&mut hand, 120);
    let after = place();
    println!("The window went from {before:?} to {after:?}");
    assert!((after.0 - before.0 - 120).abs() < 20, "the mouse arrives");
    drag(&mut hand, -120);

    // The helper stays outside.
    let before = place();
    hand.controls.person_acts(false);
    drag(&mut hand, 120);
    assert_eq!(place(), before, "the helper does not get there");
    hand.controls.person_acts(true);

    hand.go(before.0 + 200, before.1 + 24);
    hand.click();
    // Keys go to the window in front, and it gets there a moment after the click.
    wait("the Task Manager in front", || unsafe { GetForegroundWindow() } == window);
    std::thread::sleep(Duration::from_millis(300));
    for (key, down) in [(VK_MENU, true), (VK_F4, true), (VK_F4, false), (VK_MENU, false)] {
        hand.key(key, down);
    }
    wait("the Task Manager to close", || !unsafe { IsWindow(Some(window)) }.as_bool());
}

const DOOR: &str = "NODEDESK_TEST_DOOR";

/// Here this program is both: the one that runs as administrator, and the part of NodeDesk that has as many rights.
#[test]
#[ignore = "clicks in its own windows"]
fn the_part_with_more_rights_reaches_a_program_with_more_rights() {
    let _awake = begin();
    let mut hand = Hand::new();
    let (x, y) = (hand.width / 2 - 320, hand.height / 2 - 100);
    let window = Window::unguarded(x, y, 300, 200);
    hand.go(x + 150, y + 100);
    hand.click();
    wait("the window in front", || window.is_in_front());
    settle();
    clear();
    let door = format!(r"\\.\pipe\NodeDesk.Admin.desktop.{}", std::process::id());
    let there = door.clone();
    // Also for a program with few rights, because that is what stands for NodeDesk here.
    std::thread::spawn(move || nodedesk_admin::serve_at(&there, "D:(A;;GA;;;WD)S:(ML;;NW;;;LW)"));
    let other = start_with_few_rights("more_rights_are_only_for_the_person", &format!("{DOOR}={door}|{}", window.handle));
    let code = unsafe {
        WaitForSingleObject(other, 60_000);
        let mut code = 0;
        GetExitCodeProcess(other, &mut code).unwrap();
        CloseHandle(other).unwrap();
        code
    };
    assert_eq!(code, 0, "the program with few rights is not content");
    settle();
    assert_eq!(seen(BUTTONS).len(), 2, "one click, the one of the person");
    let typed: Vec<_> = seen(&[WM_CHAR]).iter().map(|m| m.1).collect();
    assert_eq!(typed, "Hé".encode_utf16().map(usize::from).collect::<Vec<_>>());
}

#[test]
#[ignore = "belongs to the one before"]
fn more_rights_are_only_for_the_person() {
    let Ok(setting) = std::env::var(DOOR) else { return };
    let (door, above) = setting.split_once('|').unwrap();
    let above = HWND(above.parse::<isize>().unwrap() as _);
    let mut hand = Hand::new();
    let (x, y) = (hand.width / 2 - 170, hand.height / 2);
    let mut way = None;
    wait("the door", || {
        way = nodedesk_admin::Door::at(door).ok();
        way.is_some()
    });
    hand.controls.reach_through(way.unwrap());
    assert_eq!(under(x, y), above);
    unsafe { SetCursorPos(x, y) }.unwrap_err();
    hand.go(x, y);
    hand.click();
    assert_eq!(pointer(), (x, y));
    hand.write("Hé");
    assert_eq!(hand.controls.news(), None, "everything arrives");
    assert_eq!(unsafe { GetForegroundWindow() }, above);
    std::thread::sleep(Duration::from_millis(300));

    // The helper has no more rights than before.
    hand.controls.person_acts(false);
    hand.click();
    hand.write("x");
    assert_eq!(hand.controls.news(), Some(ToViewer::Admin { all: false }));
}

#[test]
#[ignore = "belongs to the one before"]
fn few_rights_are_enough_to_click() {
    let Some(above) = std::env::var(ABOVE).ok().and_then(|handle| handle.parse::<isize>().ok()) else { return };
    let above = HWND(above as _);
    let mut hand = Hand::new();
    let (x, y) = (hand.width / 2 + 20, hand.height / 2 - 100);
    let window = Window::unguarded(x, y, 300, 200);
    let ready = |round| {
        unsafe { SetWindowTextW(window.hwnd(), &HSTRING::from(format!("ready {round}"))) }.unwrap();
        wait("the window with more rights in front", || unsafe { GetForegroundWindow() } == above);
        std::thread::sleep(Duration::from_millis(500));
        clear();
    };
    ready(0);
    // Windows says that it takes this, but nothing happens.
    unsafe { SetCursorPos(x + 100, y + 100) }.unwrap_err();
    assert_eq!(under(x + 150, y + 100), window.hwnd());
    let begun = Instant::now();
    hand.go(x + 150, y + 100);
    println!("the way is free after {:?}", begun.elapsed());
    assert_eq!(pointer(), (x + 150, y + 100));
    hand.click();
    wait("the click", || seen(BUTTONS).len() == 2);
    wait("the own window in front", || window.is_in_front());
    assert_eq!(hand.controls.news(), None, "nobody has to know");
    assert_eq!(hand.controls.lines().len(), 1);
    // The other window itself stays closed, and the person hears about it.
    let (left, top) = (hand.width / 2 - 170, y + 100);
    assert_eq!(under(left, top), above);
    hand.go(left, top);
    hand.click();
    assert_eq!(pointer(), (left, top));
    assert_eq!(hand.controls.news(), Some(ToViewer::Admin { all: false }));
    assert!(window.is_in_front());

    std::thread::sleep(Duration::from_secs(3));
    ready(1);
    hand.write("a");
    assert_eq!(hand.controls.news(), Some(ToViewer::Admin { all: false }), "the text went nowhere");
    assert!(!window.is_in_front() && unsafe { GetForegroundWindow() } != above);
    hand.go(x + 150, y + 100);
    hand.click();
    wait("the own window in front again", || window.is_in_front());
    hand.write("b");
    wait("the letter", || seen(&[WM_CHAR]).iter().any(|m| m.1 == usize::from(b'b')));
}

fn under(x: i32, y: i32) -> HWND {
    unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) }
}

/// Runs one of these tests in a program of its own, which has fewer rights than this one.
fn start_with_few_rights(test: &str, setting: &str) -> HANDLE {
    let own = std::env::current_exe().unwrap();
    let mut line: Vec<u16> =
        format!("\"{}\" --ignored --exact {test} --nocapture", own.display()).encode_utf16().chain([0]).collect();
    let mut settings: Vec<u16> = vec![];
    for one in std::env::vars().map(|(name, value)| format!("{name}={value}")).chain([setting.into()]) {
        settings.extend(one.encode_utf16().chain([0]));
    }
    settings.push(0);
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_ALL_ACCESS, &mut token).unwrap();
        let mut few = HANDLE::default();
        DuplicateTokenEx(token, TOKEN_ALL_ACCESS, None, SecurityImpersonation, TokenPrimary, &mut few).unwrap();
        let mut sid = PSID::default();
        ConvertStringSidToSidW(w!("S-1-16-4096"), &mut sid).unwrap();
        let label = TOKEN_MANDATORY_LABEL { Label: SID_AND_ATTRIBUTES { Sid: sid, Attributes: 0x20 } };
        let size = size_of_val(&label) as u32 + GetLengthSid(sid);
        SetTokenInformation(few, TokenIntegrityLevel, (&raw const label).cast(), size).unwrap();
        let start = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
        let mut started = PROCESS_INFORMATION::default();
        let (line, settings) = (Some(PWSTR(line.as_mut_ptr())), Some(settings.as_ptr().cast()));
        CreateProcessAsUserW(
            Some(few), None, line, None, None, true, CREATE_UNICODE_ENVIRONMENT, settings, None, &start, &mut started,
        )
        .unwrap();
        CloseHandle(started.hThread).unwrap();
        CloseHandle(few).unwrap();
        CloseHandle(token).unwrap();
        LocalFree(Some(HLOCAL(sid.0)));
        started.hProcess
    }
}
