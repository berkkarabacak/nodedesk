//! Local, user-started voice control. No IPC endpoint accepts text or audio.
//! Only this process opens the microphone. The bundled recognizer receives
//! PCM over a private pipe and returns fixed state names, never transcripts.

#[derive(Clone, serde::Serialize)]
pub struct Status {
    phase: &'static str,
    message: String,
}

impl Status {
    fn new(phase: &'static str) -> Self {
        Self { phase, message: String::new() }
    }
}

#[cfg(windows)]
static SESSION: session::Controller = session::Controller::new();

/// Not async, so that a stop right after it cannot overtake it.
#[tauri::command]
pub fn voice_start() -> Result<(), String> {
    #[cfg(windows)]
    { SESSION.start(win::listen) }
    #[cfg(not(windows))]
    { Err("Voice control requires NodeDesk for Windows.".into()) }
}

#[tauri::command]
pub async fn voice_stop() -> Result<(), String> {
    // The driver of the microphone may take its time. The window must not wait for it.
    tauri::async_runtime::spawn_blocking(stop).await.map_err(|error| error.to_string())?
}

/// Whether it listens, or is just starting or stopping.
pub fn active() -> bool {
    !matches!(voice_status().phase, "idle" | "error")
}

/// Returns when the microphone is closed.
pub fn stop() -> Result<(), String> {
    #[cfg(windows)]
    { SESSION.stop() }
    #[cfg(not(windows))]
    { Ok(()) }
}

#[tauri::command]
pub fn voice_status() -> Status {
    #[cfg(windows)]
    { SESSION.status() }
    #[cfg(not(windows))]
    { Status::new("idle") }
}

#[cfg(any(windows, test))]
mod session {
    use super::Status;
    use std::io::{BufRead, Read};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
    use std::thread::{self, JoinHandle};

    pub(super) const FAILED: &str = "Voice control stopped unexpectedly. Start again to retry.";
    const STOPPING: &str = "Voice control is still stopping. Try again in a moment.";

    pub(super) struct State {
        cancelled: AtomicBool,
        status: Mutex<Status>,
    }

    impl State {
        pub(super) fn cancelled(&self) -> bool {
            self.cancelled.load(Ordering::Acquire)
        }

        pub(super) fn publish(&self, status: Status) {
            *self.status.lock().unwrap_or_else(|e| e.into_inner()) = status;
        }
    }

    struct Worker {
        state: Arc<State>,
        thread: JoinHandle<()>,
    }

    // Only the commands touch the slot. In particular, joining while holding
    // this lock excludes a second Start without deadlocking the worker.
    pub(super) struct Controller(Mutex<Option<Worker>>);

    impl Controller {
        pub(super) const fn new() -> Self {
            Self(Mutex::new(None))
        }

        /// `None` while a stop waits for the microphone. The window must not wait with it.
        fn slot(&self) -> Option<MutexGuard<'_, Option<Worker>>> {
            match self.0.try_lock() {
                Ok(slot) => Some(slot),
                Err(TryLockError::Poisoned(e)) => Some(e.into_inner()),
                Err(TryLockError::WouldBlock) => None,
            }
        }

        pub(super) fn start(
            &self,
            listen: impl FnOnce(&State) -> Result<(), String> + Send + 'static,
        ) -> Result<(), String> {
            let mut slot = self.slot().ok_or(STOPPING)?;
            if slot.as_ref().is_some_and(|w| !w.thread.is_finished()) {
                return Err("Voice control is already running.".into());
            }
            let state = Arc::new(State {
                cancelled: AtomicBool::new(false),
                status: Mutex::new(Status::new("starting")),
            });
            let shared = state.clone();
            let thread = thread::Builder::new().name("voice".into()).spawn(move || {
                let status = match listen(&shared) {
                    Ok(()) => Status::new("idle"),
                    Err(message) => Status { phase: "error", message },
                };
                shared.publish(status);
            }).map_err(|_| "Could not start the voice worker.")?;
            *slot = Some(Worker { state, thread });
            Ok(())
        }

        pub(super) fn status(&self) -> Status {
            let Some(slot) = self.slot() else { return Status { phase: "error", message: STOPPING.into() } };
            match slot.as_ref() {
                None => Status::new("idle"),
                Some(w) => w.state.status.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            }
        }

        pub(super) fn stop(&self) -> Result<(), String> {
            let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(w) = slot.take() {
                w.state.cancelled.store(true, Ordering::Release);
                w.thread.join().map_err(|_| FAILED)?;
            }
            Ok(())
        }
    }

    // Bound the read even for a broken helper. Unexpected data, malformed
    // lines, explicit errors and EOF all terminate the session.
    pub(super) fn event(reader: &mut impl BufRead) -> Option<&'static str> {
        let mut line = Vec::new();
        Read::take(reader, 16).read_until(b'\n', &mut line).ok()?;
        match line.as_slice() {
            b"listening\n" | b"listening\r\n" => Some("listening"),
            b"paused\n" | b"paused\r\n" => Some("paused"),
            b"note\n" | b"note\r\n" => Some("note"),
            b"stopped\n" | b"stopped\r\n" => Some("stopped"),
            _ => None,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn bounded_status_only_protocol() {
            let mut input = &b"listening\r\npaused\nnote\nstopped\r\n"[..];
            for expected in ["listening", "paused", "note", "stopped"] {
                assert_eq!(event(&mut input), Some(expected));
            }
            assert_eq!(event(&mut input), None);
            for invalid in ["", "error\n", "paused", "note hello\n", "listening\0\n", "unknown\n"] {
                assert_eq!(event(&mut invalid.as_bytes()), None);
            }
            let mut long = &[b'x'; 128][..];
            assert_eq!(event(&mut long), None);
            assert_eq!(long.len(), 112);
        }

        #[test]
        fn only_one_worker_and_stop_waits_for_release() {
            let controller = Controller::new();
            let (tx, rx) = std::sync::mpsc::channel();
            controller.start(move |state| {
                while !state.cancelled() {
                    thread::park_timeout(std::time::Duration::from_millis(2));
                }
                tx.send(()).unwrap();
                Ok(())
            }).unwrap();
            assert_eq!(controller.status().phase, "starting");
            assert!(controller.start(|_| Ok(())).is_err());
            controller.stop().unwrap();
            rx.try_recv().unwrap();
            controller.stop().unwrap();
            assert_eq!(controller.status().phase, "idle");
            controller.start(|_| Ok(())).unwrap();
            controller.stop().unwrap();
        }

        #[test]
        fn a_microphone_that_hangs_holds_up_only_the_stop() {
            let controller = Arc::new(Controller::new());
            let (tell, stopping) = std::sync::mpsc::channel();
            let (release, hangs) = std::sync::mpsc::channel::<()>();
            controller.start(move |state| {
                while !state.cancelled() {
                    thread::park_timeout(std::time::Duration::from_millis(2));
                }
                tell.send(()).unwrap();
                hangs.recv_timeout(std::time::Duration::from_secs(5)).ok();
                Ok(())
            }).unwrap();
            let other = controller.clone();
            let stop = thread::spawn(move || other.stop());
            stopping.recv().unwrap();
            assert_eq!(controller.status().message, STOPPING);
            assert_eq!(controller.start(|_| Ok(())), Err(STOPPING.into()));
            drop(release);
            stop.join().unwrap().unwrap();
            assert_eq!(controller.status().phase, "idle");
        }
    }
}

#[cfg(windows)]
mod win {
    use super::{session::{event, State, FAILED}, Status};
    use crate::microphone::Capture;
    use std::io::{BufReader, Write};
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command, Stdio};
    use std::ptr::null_mut;
    use std::sync::mpsc::{sync_channel, TryRecvError, TrySendError};
    use std::thread;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, VK_F9,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{PeekMessageW, MSG, PM_REMOVE, WM_HOTKEY};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const STARTUP: Duration = Duration::from_secs(45);
    const LIMIT: Duration = Duration::from_secs(4 * 60 * 60);
    const INSTALL: &str = "Could not open the offline voice helper. Reinstall NodeDesk for Windows.";

    struct Shortcut;

    impl Shortcut {
        fn register() -> Result<Self, String> {
            let mods = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
            // SAFETY: a null HWND binds this shortcut to the calling worker.
            if unsafe { RegisterHotKey(null_mut(), 1, mods, VK_F9 as u32) } == 0 {
                return Err("Ctrl+Alt+F9 is unavailable. Free this shortcut before enabling voice control.".into());
            }
            Ok(Self)
        }

        fn pressed(&self) -> bool {
            let mut msg = MSG::default();
            // SAFETY: local MSG storage, polling only the worker's own queue.
            unsafe { PeekMessageW(&mut msg, null_mut(), WM_HOTKEY, WM_HOTKEY, PM_REMOVE) != 0 }
        }
    }

    impl Drop for Shortcut {
        fn drop(&mut self) {
            // SAFETY: paired with registration on this worker.
            unsafe { UnregisterHotKey(null_mut(), 1); }
        }
    }

    struct Helper(Child);

    impl Drop for Helper {
        fn drop(&mut self) {
            // The writer may be blocked in an OS pipe. Terminate the helper
            // first, so it cannot execute queued audio and both pipes close.
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    pub(super) fn listen(state: &State) -> Result<(), String> {
        if state.cancelled() { return Ok(()); }
        let started = Instant::now();
        let exe = std::env::current_exe().map_err(|_| INSTALL)?;
        let folder = exe.parent().ok_or(INSTALL)?.join("payload").join("Voice");
        // Drop order is intentional: stop the helper before closing WinMM.
        let mut devices = None;
        let mut child = Helper(Command::new(folder.join("NodeDesk.Voice.exe"))
            .arg("--listen")
            .current_dir(&folder)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn().map_err(|_| INSTALL)?);
        let mut input = child.0.stdin.take().ok_or(FAILED)?;
        let mut output = BufReader::new(child.0.stdout.take().ok_or(FAILED)?);

        // Never block the thread servicing Ctrl+Alt+F9 on a helper pipe. Allow
        // one second of 20 ms frames at most, then stop instead of replaying
        // stale commands. No capture device is shared across threads.
        let (audio, frames) = sync_channel::<Vec<u8>>(50);
        thread::Builder::new().name("voice-input".into()).spawn(move || {
            for frame in frames {
                if input.write_all(&frame).is_err() { break; }
            }
        }).map_err(|_| FAILED)?;
        let (events, statuses) = sync_channel(8);
        thread::Builder::new().name("voice-status".into()).spawn(move || {
            while let Some(phase) = event(&mut output) {
                if events.try_send(phase).is_err() || phase == "stopped" { break; }
            }
        }).map_err(|_| FAILED)?;

        while !state.cancelled() {
            if started.elapsed() >= LIMIT {
                return Err("Voice control stopped after four hours. Start again to continue.".into());
            }
            if devices.is_none() && started.elapsed() >= STARTUP {
                return Err("The offline voice helper took too long to start.".into());
            }
            match statuses.try_recv() {
                Ok("stopped") => return Ok(()),
                Ok(phase) => {
                    if devices.is_none() {
                        if phase != "listening" { return Err(FAILED.into()); }
                        if state.cancelled() { break; }
                        let shortcut = Shortcut::register()?;
                        devices = Some((Capture::start()?, shortcut));
                    }
                    state.publish(Status::new(phase));
                }
                Err(TryRecvError::Disconnected) => return Err(FAILED.into()),
                Err(TryRecvError::Empty) => {}
            }
            if let Some((capture, shortcut)) = &mut devices {
                if shortcut.pressed() || state.cancelled() { break; }
                if let Some(frame) = capture.poll()? {
                    match audio.try_send(frame) {
                        Ok(()) => continue,
                        Err(TrySendError::Full(_)) => return Err(FAILED.into()),
                        Err(TrySendError::Disconnected(_)) => {
                            // The helper exits immediately after emitting
                            // "stopped". Its stdin can close before the reader
                            // thread delivers that final line.
                            if matches!(statuses.recv_timeout(Duration::from_millis(40)), Ok("stopped")) {
                                return Ok(());
                            }
                            return Err(FAILED.into());
                        }
                    }
                }
            }
            thread::sleep(Duration::from_millis(8));
        }
        Ok(())
    }
}
