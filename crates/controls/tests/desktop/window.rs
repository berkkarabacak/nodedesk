//! A small window that writes down everything it receives.

use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering::SeqCst};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{GetStockObject, UpdateWindow, HBRUSH, WHITE_BRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::Input::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// A message: number, first and second value.
pub type Message = (u32, usize, isize);

/// One key as a game sees it: place on the keyboard, flags, virtual key.
pub type RawKey = (u16, u16, u16);

static SEEN: Mutex<Vec<Message>> = Mutex::new(vec![]);
static RAW: Mutex<Vec<RawKey>> = Mutex::new(vec![]);
static FRONT: AtomicIsize = AtomicIsize::new(0);
/// How long the window takes for each message, in microseconds.
pub static SLOW: AtomicU64 = AtomicU64::new(0);
/// The pointer over the window, if not the arrow.
static POINTER: AtomicIsize = AtomicIsize::new(0);

pub fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Window {
    pub handle: isize,
    pub edit: isize,
    threads: Vec<(u32, JoinHandle<()>)>,
    pointer: POINT,
    _alone: MutexGuard<'static, ()>,
}

impl Window {
    /// Opens the window in front of everything. Only one exists at a time.
    pub fn open(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self::make(x, y, width, height, true)
    }

    /// Without the guard, for checks with windows of two programs.
    pub fn unguarded(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self::make(x, y, width, height, false)
    }

    fn make(x: i32, y: i32, width: i32, height: i32, guarded: bool) -> Self {
        static ALONE: Mutex<()> = Mutex::new(());
        let alone = hold(&ALONE);
        real_pixels();
        let mut pointer = POINT::default();
        unsafe { GetCursorPos(&mut pointer) }.unwrap();
        let (tell, told) = std::sync::mpsc::channel();
        let ready = tell.clone();
        let window = std::thread::spawn(move || unsafe {
            real_pixels();
            let module = GetModuleHandleW(None).unwrap();
            let class = WNDCLASSW {
                style: CS_DBLCLKS,
                lpfnWndProc: Some(receive),
                hInstance: module.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap(),
                hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
                lpszClassName: w!("NodeDeskTest"),
                ..Default::default()
            };
            RegisterClassW(&class);
            let handle = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                w!("NodeDeskTest"),
                w!("NodeDesk test"),
                WS_POPUP | WS_VISIBLE,
                x,
                y,
                width,
                height,
                None,
                None,
                Some(module.into()),
                None,
            )
            .unwrap();
            let edit = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                None,
                WS_CHILD | WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32),
                0,
                height / 2,
                width,
                height / 2,
                Some(handle),
                None,
                Some(module.into()),
                None,
            )
            .unwrap();
            SendMessageW(edit, 0xc5, Some(WPARAM(1 << 20)), None); // room for a megabyte
            let keyboard = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: RIDEV_INPUTSINK, hwndTarget: handle };
            RegisterRawInputDevices(&[keyboard], size_of::<RAWINPUTDEVICE>() as u32).unwrap();
            let _ = UpdateWindow(handle);
            ready.send((GetCurrentThreadId(), handle.0 as isize, edit.0 as isize)).unwrap();
            pump();
            let _ = DestroyWindow(handle);
        });
        let (id, handle, edit) = told.recv().unwrap();
        FRONT.store(handle, SeqCst);
        let guard = guarded.then(|| std::thread::spawn(move || unsafe {
            real_pixels();
            let hooks = [
                SetWindowsHookExW(WH_KEYBOARD_LL, Some(guard_keys), None, 0).unwrap(),
                SetWindowsHookExW(WH_MOUSE_LL, Some(guard_buttons), None, 0).unwrap(),
            ];
            tell.send((GetCurrentThreadId(), 0, 0)).unwrap();
            pump();
            for hook in hooks {
                UnhookWindowsHookEx(hook).unwrap();
            }
        }));
        let mut threads = vec![(id, window)];
        threads.extend(guard.map(|guard| (told.recv().unwrap().0, guard)));
        clear();
        Self { handle, edit, threads, pointer, _alone: alone }
    }

    pub fn hwnd(&self) -> HWND {
        HWND(self.handle as _)
    }

    pub fn is_in_front(&self) -> bool {
        unsafe { GetForegroundWindow() == self.hwnd() }
    }

    /// Changes the pointer over the window.
    pub fn use_pointer(&self, pointer: HCURSOR) {
        POINTER.store(pointer.0 as isize, SeqCst);
        unsafe { SendMessageW(self.hwnd(), WM_SETCURSOR, None, None) };
    }

    /// Shows a normal text field in the lower half and gives it the keyboard.
    pub fn use_text_field(&self) {
        unsafe {
            let _ = ShowWindow(HWND(self.edit as _), SW_SHOW);
            SendMessageW(self.hwnd(), WM_APP, None, None);
        }
    }

    pub fn text_field(&self) -> String {
        let mut text = vec![0u16; 1 << 20];
        let (size, start) = (WPARAM(text.len()), LPARAM(text.as_mut_ptr() as isize));
        let len = unsafe { SendMessageW(HWND(self.edit as _), WM_GETTEXT, Some(size), Some(start)) };
        String::from_utf16_lossy(&text[..len.0 as usize])
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // The guard goes last.
        for (id, thread) in self.threads.drain(..) {
            unsafe { PostThreadMessageW(id, WM_QUIT, WPARAM(0), LPARAM(0)) }.unwrap();
            thread.join().ok();
        }
        FRONT.store(0, SeqCst);
        SLOW.store(0, SeqCst);
        POINTER.store(0, SeqCst);
        unsafe { SetCursorPos(self.pointer.x, self.pointer.y) }.ok();
    }
}

pub fn real_pixels() {
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

unsafe fn pump() {
    let mut message = MSG::default();
    while GetMessageW(&mut message, None, 0, 0).as_bool() {
        let _ = TranslateMessage(&message);
        DispatchMessageW(&message);
    }
}

unsafe extern "system" fn receive(window: HWND, message: u32, first: WPARAM, second: LPARAM) -> LRESULT {
    match message {
        WM_MOUSEFIRST..=WM_MOUSELAST | WM_KEYFIRST..=WM_KEYLAST => {
            hold(&SEEN).push((message, first.0, second.0));
            std::thread::sleep(Duration::from_micros(SLOW.load(SeqCst)));
        }
        WM_INPUT => {
            let mut raw = RAWINPUT::default();
            let mut size = size_of::<RAWINPUT>() as u32;
            let head = size_of::<RAWINPUTHEADER>() as u32;
            GetRawInputData(HRAWINPUT(second.0 as _), RID_INPUT, Some((&raw mut raw).cast()), &mut size, head);
            let key = raw.data.keyboard;
            hold(&RAW).push((key.MakeCode, key.Flags, key.VKey));
        }
        WM_SETCURSOR if POINTER.load(SeqCst) != 0 => {
            SetCursor(Some(HCURSOR(POINTER.load(SeqCst) as _)));
            return LRESULT(1);
        }
        WM_APP => {
            let edit = GetWindow(window, GW_CHILD).unwrap();
            windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(edit)).unwrap();
        }
        _ => {}
    }
    DefWindowProcW(window, message, first, second)
}

/// Swallows keys that would go to another program, in case something else came to the front.
unsafe extern "system" fn guard_keys(code: i32, first: WPARAM, second: LPARAM) -> LRESULT {
    let key = &*(second.0 as *const KBDLLHOOKSTRUCT);
    let injected = key.flags.contains(LLKHF_INJECTED);
    if code >= 0 && injected && GetForegroundWindow().0 as isize != FRONT.load(SeqCst) {
        eprintln!("kept a key away from another window");
        return LRESULT(1);
    }
    CallNextHookEx(None, code, first, second)
}

/// The same for clicks and the wheel.
unsafe extern "system" fn guard_buttons(code: i32, first: WPARAM, second: LPARAM) -> LRESULT {
    let mouse = &*(second.0 as *const MSLLHOOKSTRUCT);
    if code >= 0 && mouse.flags & LLMHF_INJECTED != 0 && first.0 as u32 != WM_MOUSEMOVE {
        real_pixels(); // Windows calls hooks with the setting of the process
        let under = GetAncestor(WindowFromPoint(mouse.pt), GA_ROOT);
        if under.0 as isize != FRONT.load(SeqCst) {
            let mut class = [0u16; 64];
            let length = GetClassNameW(under, &mut class) as usize;
            eprintln!(
                "kept a click at {:?} away from a window of class {}",
                mouse.pt,
                String::from_utf16_lossy(&class[..length])
            );
            return LRESULT(1);
        }
    }
    CallNextHookEx(None, code, first, second)
}

pub fn clear() {
    hold(&SEEN).clear();
    hold(&RAW).clear();
}

pub fn raw_keys() -> Vec<RawKey> {
    hold(&RAW).clone()
}

/// Everything of these kinds that arrived since the last [`clear`].
pub fn seen(kinds: &[u32]) -> Vec<Message> {
    hold(&SEEN).iter().filter(|m| kinds.contains(&m.0)).copied().collect()
}

pub fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let begun = Instant::now();
    while !done() {
        assert!(begun.elapsed() < Duration::from_secs(20), "never saw {what}: {:?}", hold(&SEEN).last());
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Waits until nothing new arrives any more.
pub fn settle() {
    let mut before = usize::MAX;
    loop {
        let now = hold(&SEEN).len() + hold(&RAW).len();
        if now == before {
            return;
        }
        before = now;
        std::thread::sleep(Duration::from_millis(100));
    }
}
