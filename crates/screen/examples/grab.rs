//! Records a screen into an H.264 file and prints times and sizes.
//!
//!     cargo run --example grab -- <seconds> <file> [option=value …]
//!
//! Options and their usual values:
//!     edge=1920 fps=60 mbit=6    as in `Screen::open`
//!     display=<number>           instead of the main screen
//!     way=0..2       encode only with the hardware of the screen's own graphics
//!                    card, any hardware by way of memory, or without hardware
//!     window=still   opens a small window with known colours in the corner;
//!     window=cursor  the same with a blinking text cursor;
//!     window=scroll  the same with text that moves all the time

#[cfg(not(windows))]
fn main() {
    println!("There is no screen to read here.");
}

#[cfg(windows)]
fn main() {
    windows_only::main();
}

#[cfg(windows)]
mod windows_only {
    use nodedesk_screen::{displays, now, Checks, Encoded, Screen, ScreenError};
    use std::fs::File;
    use std::io::Write;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
    use std::sync::Arc;
    use std::thread::{sleep, spawn};
    use std::time::{Duration, Instant};
    use windows::core::w;
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::System::StationsAndDesktops::*;
    use windows::Win32::UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
    use windows::Win32::UI::WindowsAndMessaging::*;

    pub fn main() {
        let arguments: Vec<String> = std::env::args().skip(1).collect();
        let [seconds, file, options @ ..] = arguments.as_slice() else {
            println!("Usage: grab <seconds> <file> [option=value …]");
            return;
        };
        let option = |name: &str| options.iter().find_map(|o| o.strip_prefix(name)?.strip_prefix('='));
        let number = |name, usual: f64| option(name).map_or(usual, |v| v.parse().expect("a number"));
        let displays = displays();
        for display in &displays {
            println!("{display:?}");
        }
        let main = displays.first().map_or(1, |d| d.id);
        let window = option("window").map(Window::open);
        let edge = number("edge", 1920.0) as u32;
        let way = option("way").map(|v| v.parse().expect("0 to 2"));
        let checks = Checks { way, plain: option("plain").is_some(), ..Checks::default() };
        let open = || {
            let begun = Instant::now();
            let (display, fps, rate) = (number("display", main.into()), number("fps", 60.0), number("mbit", 6.0) * 1e6);
            let screen = Screen::open_checked(display as u32, (edge, edge), fps as u32, rate as u32, checks)?;
            println!("open after {:?}: {}", begun.elapsed(), screen.describe());
            Ok::<_, ScreenError>(screen)
        };
        let mut screen = open().expect("a screen");
        let mut file = File::create(file).expect("a file");
        let end = Instant::now() + Duration::from_secs_f64(seconds.parse().expect("seconds"));
        let (mut second, mut all) = (Report::default(), Report::default());
        let (mut sharpen, mut repeated) = (true, false);
        while Instant::now() < end {
            match screen.next(Duration::from_millis(90)) {
                Ok(Some(picture)) => {
                    sharpen = !std::mem::take(&mut repeated) || picture.data.len() >= 1500;
                    let changed = window.as_ref().map_or(0, |w| w.changed.swap(0, Relaxed));
                    file.write_all(&picture.data).expect("room on the disk");
                    second.add(&picture, changed);
                    all.add(&picture, changed);
                }
                // As the host does it: a still picture gets sharper until that costs nothing.
                Ok(None) if sharpen => {
                    repeated = true;
                    screen.refresh(false);
                }
                Ok(None) => {}
                Err(problem) => {
                    println!("{problem:?}");
                    sleep(Duration::from_millis(200));
                    screen = open().expect("the screen again");
                }
            }
            if second.begun.elapsed() >= Duration::from_secs(1) {
                std::mem::take(&mut second).print("");
            }
        }
        all.print("all together: ");
    }

    struct Report {
        begun: Instant,
        sizes: Vec<usize>,
        keys: usize,
        /// Milliseconds from reading the screen, and from the change in the window, to the finished picture.
        encoded: Vec<f64>,
        whole: Vec<f64>,
    }

    impl Default for Report {
        fn default() -> Self {
            Self { begun: Instant::now(), sizes: vec![], keys: 0, encoded: vec![], whole: vec![] }
        }
    }

    impl Report {
        fn add(&mut self, picture: &Encoded, changed: u64) {
            let since = |then: u64| now().saturating_sub(then) as f64 / 1e3;
            self.sizes.push(picture.data.len());
            self.keys += usize::from(picture.key);
            self.encoded.push(since(picture.at));
            if changed > 0 && changed < picture.at {
                self.whole.push(since(changed));
            }
        }

        fn print(mut self, title: &str) {
            let time = self.begun.elapsed().as_secs_f64();
            if self.sizes.is_empty() {
                println!("{title}nothing changed");
                return;
            }
            let middle = |all: &mut Vec<f64>| {
                all.sort_by(f64::total_cmp);
                let at = |part: f64| all.get((all.len() as f64 * part) as usize).copied().unwrap_or(f64::NAN);
                format!("{:.1} ms (95 %: {:.1})", at(0.5), at(0.95))
            };
            println!(
                "{title}{:.1} pictures/s, {} key, {:.2} Mbit/s, largest {} bytes, ready in {}{}",
                self.sizes.len() as f64 / time,
                self.keys,
                self.sizes.iter().sum::<usize>() as f64 * 8.0 / time / 1e6,
                self.sizes.iter().max().unwrap_or(&0),
                middle(&mut self.encoded),
                if self.whole.is_empty() { String::new() } else { format!(", {} after the change", middle(&mut self.whole)) },
            );
        }
    }

    /// A small window in the corner that never takes the focus.
    struct Window {
        /// When its text cursor changed last, unless somebody asked already.
        changed: Arc<AtomicU64>,
        end: Arc<AtomicBool>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    impl Window {
        fn open(what: &str) -> Self {
            let (changed, end) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicBool::new(false)));
            let (c, e, what) = (changed.clone(), end.clone(), what.to_string());
            let thread = spawn(move || unsafe { show(&what, &c, &e) });
            sleep(Duration::from_millis(300));
            Self { changed, end, thread: Some(thread) }
        }
    }

    impl Drop for Window {
        fn drop(&mut self) {
            self.end.store(true, Relaxed);
            let _ = self.thread.take().map(|t| t.join());
        }
    }

    const WIDTH: i32 = 480;
    const HEIGHT: i32 = 240;
    const LINE: i32 = 24;
    /// Red, green, blue, white, black, grey, yellow, orange, dark blue, light brown; written as 0xBBGGRR.
    const COLOURS: [u32; 10] =
        [0x0000ff, 0x00ff00, 0xff0000, 0xffffff, 0, 0x808080, 0x00ffff, 0x0080ff, 0x3c2814, 0x8cb4d2];

    unsafe fn show(what: &str, changed: &AtomicU64, end: &AtomicBool) {
        // Otherwise Windows would enlarge the window and mix its colours.
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // A screen saver has a desktop of its own.
        if let Ok(desktop) = OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_ACCESS_FLAGS(0x83)) {
            let _ = SetThreadDesktop(desktop);
        }
        let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
        let window = CreateWindowExW(
            style, w!("STATIC"), w!(""), WS_POPUP, 8, 8, WIDTH, HEIGHT, None, None, None, None,
        )
        .expect("a window");
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        // Windows paints an empty window once. This happens now and not later over the page.
        let _ = UpdateWindow(window);
        let screen = GetDC(Some(window));
        // Painted into memory first, so that nothing half done is ever shown.
        let (page, bits) = (CreateCompatibleDC(Some(screen)), CreateCompatibleBitmap(screen, WIDTH, HEIGHT));
        SelectObject(page, bits.into());
        for round in 0.. {
            paint(page, what, round);
            if what == "cursor" {
                changed.store(now(), Relaxed);
            }
            let _ = BitBlt(screen, 0, 0, WIDTH, HEIGHT, Some(page), 0, 0, SRCCOPY);
            let next = Instant::now() + Duration::from_millis(if what == "scroll" { 8 } else { 530 });
            while Instant::now() < next || what == "still" {
                let mut message = MSG::default();
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&message);
                }
                if end.load(Relaxed) {
                    let _ = DestroyWindow(window);
                    return;
                }
                sleep(Duration::from_millis(4));
            }
        }
    }

    unsafe fn paint(page: HDC, what: &str, round: i32) {
        let fill = |x, y, width, height, colour| {
            let brush = CreateSolidBrush(COLORREF(colour));
            FillRect(page, &RECT { left: x, top: y, right: x + width, bottom: y + height }, brush);
            let _ = DeleteObject(brush.into());
        };
        fill(0, 0, WIDTH, HEIGHT, 0xffffff);
        SelectObject(page, GetStockObject(DEFAULT_GUI_FONT));
        let moved = if what == "scroll" { round * 3 } else { 0 };
        for line in moved / LINE..moved / LINE + HEIGHT / LINE {
            let text: Vec<u16> = format!("Line {line}: The quick brown fox jumps over the lazy dog").encode_utf16().collect();
            let _ = TextOutW(page, 8, 52 + line * LINE - moved, &text);
        }
        for (x, colour) in (0..).step_by(48).zip(COLOURS) {
            fill(x, 0, 48, 48, colour);
        }
        if what == "cursor" && round % 2 == 1 {
            fill(400, 100, 2, 20, 0);
        }
    }
}
