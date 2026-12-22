//! Local, attended Windows control. No network listener, persistent grants or shell.
//! Only the host webview sees the lease token. Closing it stops renewals.
#[cfg(any(windows, test))]
use serde::Deserialize;

// Other platforms refuse the command without decoding a Windows input payload.
#[cfg(not(any(windows, test)))]
pub type Event = serde::de::IgnoredAny;

#[cfg(any(windows, test))]
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Event {
    Pointer { x: u16, y: u16, button: u8, action: Action },
    Wheel { delta: i16 },
    Key { vk: u16, down: bool },
    Reset,
    Renew,
}

#[cfg(any(windows, test))]
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Action { Move, Down, Up }

#[cfg(any(windows, test))]
fn supported_key(vk: u16) -> bool {
    matches!(vk, 8 | 9 | 13 | 16..=20 | 27 | 32..=40 | 45..=46 | 48..=57 |
        65..=90 | 96..=121 | 144 | 145 | 186..=192 | 219..=222)
}

#[cfg(windows)]
mod win {
    use super::{Action, Event, supported_key};
    use std::collections::BTreeSet;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    struct Control {
        token: String,
        expires: Instant,
        deadline: Instant,
        pressed: BTreeSet<u16>,
        buttons: BTreeSet<u8>,
    }
    static GRANT: Mutex<Option<Control>> = Mutex::new(None);
    const TTL: Duration = Duration::from_secs(7);
    const STOP: &str = "Control ended on the sharing computer.";

    fn send(event: INPUT) -> Result<(), String> {
        // SAFETY: the array is one initialized INPUT, valid through the call.
        if unsafe { SendInput(1, &event, std::mem::size_of::<INPUT>() as i32) } == 1 {
            Ok(())
        } else {
            Err("Windows blocked input. Elevated and protected screens are unavailable.".into())
        }
    }

    fn mouse(flags: u32, x: u16, y: u16, data: u32) -> Result<(), String> {
        send(INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 { mi: MOUSEINPUT {
                dx: i32::from(x), dy: i32::from(y), mouseData: data, dwFlags: flags,
                ..Default::default()
            }},
        })
    }

    fn key(vk: u16, down: bool) -> Result<(), String> {
        let mut flags = if down { 0 } else { KEYEVENTF_KEYUP };
        if matches!(vk, 33..=40 | 45 | 46) { flags |= KEYEVENTF_EXTENDEDKEY; }
        send(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: flags, ..Default::default() } },
        })
    }

    fn click(button: u8, down: bool) -> Result<(), String> {
        let flag = match (button, down) {
            (0, true) => MOUSEEVENTF_LEFTDOWN,
            (0, false) => MOUSEEVENTF_LEFTUP,
            (1, true) => MOUSEEVENTF_MIDDLEDOWN,
            (1, false) => MOUSEEVENTF_MIDDLEUP,
            (2, true) => MOUSEEVENTF_RIGHTDOWN,
            (2, false) => MOUSEEVENTF_RIGHTUP,
            _ => return Err("Invalid button".into()),
        };
        mouse(flag, 0, 0, 0)
    }

    fn single_display() -> bool {
        // SAFETY: GetSystemMetrics accepts a scalar metric index.
        unsafe { GetSystemMetrics(SM_CMONITORS) == 1 }
    }

    impl Control {
        fn release(&mut self) {
            for vk in std::mem::take(&mut self.pressed) { let _ = key(vk, false); }
            for b in std::mem::take(&mut self.buttons) { let _ = click(b, false); }
        }

        fn valid(&self) -> bool {
            let now = Instant::now();
            now < self.expires && now < self.deadline && single_display()
        }

        fn apply(&mut self, event: Event) -> Result<(), String> {
            match event {
                Event::Renew => self.expires = Instant::now() + TTL,
                Event::Reset => self.release(),
                Event::Wheel { delta } => mouse(MOUSEEVENTF_WHEEL, 0, 0, i32::from(delta.clamp(-600, 600)) as u32)?,
                Event::Key { vk, down } if supported_key(vk) => {
                    if down {
                        key(vk, true)?;
                        self.pressed.insert(vk);
                    } else if self.pressed.contains(&vk) {
                        key(vk, false)?;
                        self.pressed.remove(&vk);
                    }
                }
                Event::Pointer { x, y, button, action } if button < 3 => {
                    mouse(MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_MOVE, x, y, 0)?;
                    match action {
                        Action::Down => { click(button, true)?; self.buttons.insert(button); }
                        Action::Up if self.buttons.contains(&button) => { click(button, false)?; self.buttons.remove(&button); }
                        _ => {}
                    }
                }
                _ => return Err("Unsupported input".into()),
            }
            Ok(())
        }
    }

    impl Drop for Control {
        fn drop(&mut self) { self.release(); }
    }

    fn monitor(token: String, started: std::sync::mpsc::SyncSender<bool>) {
        // The emergency shortcut belongs to this thread only for this session.
        // SAFETY: null HWND registers a thread hotkey and PeekMessage writes a local MSG.
        unsafe {
            if RegisterHotKey(std::ptr::null_mut(), 1, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, VK_F11 as u32) == 0 {
                let _ = started.send(false);
                return;
            }
            let _ = started.send(true);
            loop {
                std::thread::sleep(Duration::from_millis(80));
                let mut msg = MSG::default();
                let stop = PeekMessageW(&mut msg, std::ptr::null_mut(), WM_HOTKEY, WM_HOTKEY, PM_REMOVE) != 0;
                let Ok(mut grant) = GRANT.lock() else { break };
                match grant.as_ref() {
                    Some(current) if current.token == token => {
                        if stop || !current.valid() { *grant = None; break; }
                    }
                    _ => break,
                }
            }
            UnregisterHotKey(std::ptr::null_mut(), 1);
        }
    }

    pub fn request() -> Result<String, String> {
        if !single_display() {
            return Err("Control requires one active monitor. Choose view only instead.".into());
        }
        if GRANT.lock().map_err(|_| STOP)?.is_some() { return Err("Already controlling".into()); }
        let title: Vec<_> = "NodeDesk · Remote support\0".encode_utf16().collect();
        let prompt: Vec<_> = "Allow this helper to use your mouse and keyboard for this session?\n\nThey can open apps and change files as you. Only allow someone you trust. Press Ctrl+Shift+F11 to revoke control, or Stop sharing to end the call.\0".encode_utf16().collect();
        // SAFETY: both strings are NUL terminated and live until the dialog closes.
        let result = unsafe { MessageBoxW(std::ptr::null_mut(), prompt.as_ptr(), title.as_ptr(),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING | MB_SETFOREGROUND) };
        if result != IDYES { return Err("Control was declined.".into()); }
        let mut grant = GRANT.lock().map_err(|_| STOP)?;
        if grant.is_some() { return Err("Already controlling".into()); }
        let token = crate::state::random_code(32);
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let local = token.clone();
        std::thread::spawn(move || monitor(local, tx));
        if rx.recv_timeout(Duration::from_secs(2)) != Ok(true) {
            return Err("Ctrl+Shift+F11 is unavailable. Use view only.".into());
        }
        *grant = Some(Control {
            token: token.clone(), expires: Instant::now() + TTL,
            deadline: Instant::now() + Duration::from_secs(3600),
            pressed: BTreeSet::new(), buttons: BTreeSet::new(),
        });
        Ok(token)
    }

    pub fn input(token: String, event: Event) -> Result<(), String> {
        let mut grant = GRANT.lock().map_err(|_| STOP)?;
        let active = grant.as_mut().ok_or(STOP)?;
        if active.token != token || !active.valid() { return Err(STOP.into()); }
        active.apply(event)
    }

    pub fn stop(token: String) {
        if let Ok(mut grant) = GRANT.lock() {
            if grant.as_ref().is_some_and(|g| g.token == token) { *grant = None; }
        }
    }
}

#[tauri::command]
pub async fn request_control() -> Result<String, String> {
    #[cfg(windows)]
    { tauri::async_runtime::spawn_blocking(win::request).await.map_err(|e| e.to_string())? }
    #[cfg(not(windows))]
    { Err("Control is available on Windows only.".into()) }
}

#[tauri::command]
pub fn support_input(token: String, event: Event) -> Result<(), String> {
    #[cfg(windows)]
    { win::input(token, event) }
    #[cfg(not(windows))]
    { let _ = (token, event); Err("Windows only".into()) }
}

#[tauri::command]
pub fn end_control(token: String) {
    #[cfg(windows)]
    win::stop(token);
    #[cfg(not(windows))]
    let _ = token;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decode_typed_input_from_the_webview() {
        let pointer = r#"{"kind":"pointer","x":20,"y":50,"button":1,"action":"down"}"#;
        let Event::Pointer { x, y, button, action } = serde_json::from_str(pointer).unwrap()
        else { panic!("expected pointer"); };
        assert_eq!((x, y, button), (20, 50, 1));
        assert!(matches!(action, Action::Down));

        let wheel = r#"{"kind":"wheel","delta":-120}"#;
        let Event::Wheel { delta } = serde_json::from_str(wheel).unwrap()
        else { panic!("expected wheel"); };
        assert_eq!(delta, -120);

        let key = r#"{"kind":"key","vk":65,"down":true}"#;
        let Event::Key { vk, down } = serde_json::from_str(key).unwrap()
        else { panic!("expected key"); };
        assert_eq!(vk, 65);
        assert!(down);
    }

    #[test]
    fn strict_messages() {
        assert!(serde_json::from_str::<Event>(r#"{"kind":"pointer","x":65536,"y":0,"button":0,"action":"move"}"#).is_err());
        assert!(serde_json::from_str::<Event>(r#"{"kind":"pointer","x":0,"y":0,"button":0,"action":"down","extra":true}"#).is_err());
        assert!(serde_json::from_str::<Event>(r#"{"kind":"shell"}"#).is_err());
        assert!(supported_key(65) && !supported_key(0) && !supported_key(0x5B));
    }

    #[test]
    fn stale_or_missing_permission_is_refused() {
        assert!(support_input("stale".to_string(), Event::Renew).is_err());
        end_control("stale".to_string());
    }
}
