//! What a session needs from the PC. The tests put a pretended PC in its place.

use nodedesk_screen::{Encoded, ScreenError};
use nodedesk_wire::{Display, Input, SoundFormat, SoundPacket, ToViewer, MAX_CLIPBOARD};
use std::time::{Duration, Instant};

/// Called from several threads. What it hands out stays on the thread that asked for it.
pub trait Desk: Send + Sync + 'static {
    /// The main screen first.
    fn displays(&self) -> Vec<Display>;
    fn screen(
        &self,
        display: u32,
        limit: (u32, u32),
        fps: u32,
        bitrate: u32,
    ) -> Result<Box<dyn Screen>, ScreenError>;
    fn hands(&self, display: u32) -> Box<dyn Hands>;
    fn sound(&self) -> Result<Box<dyn Sound>, String>;
    /// The lock or permission screen is showing.
    fn locked(&self) -> bool;
    /// `wanted`: stay reachable at any time. `session`: someone is connected now.
    fn awake(&self, wanted: bool, session: bool);
}

/// See [`nodedesk_screen::Screen`].
pub trait Screen {
    fn size(&self) -> (u32, u32);
    fn next(&mut self, wait: Duration) -> Result<Option<Encoded>, ScreenError>;
    fn refresh(&mut self, key: bool);
    fn set_bitrate(&mut self, bits_per_second: u32);
    fn describe(&self) -> String;
}

/// Pointer, keyboard and clipboard.
pub trait Hands {
    fn show(&mut self, display: u32);
    fn apply(&mut self, input: &Input);
    /// Types a text. A long one ends early when `go_on` says no.
    fn write(&mut self, text: &str, go_on: &dyn Fn() -> bool);
    fn paste(&mut self, text: &str);
    /// What changed about the pointer and the clipboard since the last call.
    fn look(&mut self) -> Vec<ToViewer>;
    fn release(&mut self);
}

/// See [`nodedesk_controls::sound::Sound`].
pub trait Sound {
    fn format(&self) -> SoundFormat;
    fn next(&mut self, wait: Duration) -> Result<Option<SoundPacket>, String>;
}

/// The PC NodeDesk runs on.
pub struct ThisPc {
    awake: nodedesk_controls::awake::Awake,
}

impl ThisPc {
    pub fn new() -> Self {
        Self { awake: nodedesk_controls::awake::Awake::new() }
    }
}

impl Default for ThisPc {
    fn default() -> Self {
        Self::new()
    }
}

impl Desk for ThisPc {
    fn displays(&self) -> Vec<Display> {
        nodedesk_screen::displays()
    }

    fn screen(
        &self,
        display: u32,
        limit: (u32, u32),
        fps: u32,
        bitrate: u32,
    ) -> Result<Box<dyn Screen>, ScreenError> {
        Ok(Box::new(nodedesk_screen::Screen::open(display, limit, fps, bitrate)?))
    }

    fn hands(&self, display: u32) -> Box<dyn Hands> {
        Box::new(PcHands {
            controls: nodedesk_controls::controls::Controls::new(display),
            cursor: nodedesk_controls::cursor::Watch::new(display),
            clipboard: nodedesk_controls::clipboard::Watch::new(),
            waiting: None,
        })
    }

    fn sound(&self) -> Result<Box<dyn Sound>, String> {
        Ok(Box::new(nodedesk_controls::sound::Sound::open()?))
    }

    fn locked(&self) -> bool {
        nodedesk_controls::desk::locked()
    }

    fn awake(&self, wanted: bool, session: bool) {
        self.awake.set(wanted, session);
    }
}

impl Screen for nodedesk_screen::Screen {
    fn size(&self) -> (u32, u32) {
        self.size()
    }

    fn next(&mut self, wait: Duration) -> Result<Option<Encoded>, ScreenError> {
        self.next(wait)
    }

    fn refresh(&mut self, key: bool) {
        self.refresh(key);
    }

    fn set_bitrate(&mut self, bits_per_second: u32) {
        self.set_bitrate(bits_per_second);
    }

    fn describe(&self) -> String {
        self.describe()
    }
}

struct PcHands {
    controls: nodedesk_controls::controls::Controls,
    cursor: nodedesk_controls::cursor::Watch,
    clipboard: nodedesk_controls::clipboard::Watch,
    /// Text that did not get onto the clipboard, because another program was using it, and since when it waits.
    waiting: Option<(String, Instant)>,
}

impl Hands for PcHands {
    fn show(&mut self, display: u32) {
        self.controls.show(display);
        self.cursor.show(display);
    }

    fn apply(&mut self, input: &Input) {
        if matches!(input, Input::Key { vk: 0x56 | 0x2d, down: true }) {
            if let Some((text, _)) = self.waiting.take() {
                self.paste(&text);
            }
            // Ctrl+V or Shift+Insert would insert what was there before. The person sees that nothing came, and
            // can simply try again.
            if self.waiting.is_some() {
                return;
            }
        }
        self.controls.apply(input);
    }

    fn write(&mut self, text: &str, go_on: &dyn Fn() -> bool) {
        self.controls.write(text, go_on);
    }

    fn paste(&mut self, text: &str) {
        self.waiting = self.clipboard.set(text).is_err().then(|| (text.into(), Instant::now()));
    }

    fn look(&mut self) -> Vec<ToViewer> {
        let mut news = self.cursor.look();
        if let Some(text) = self.clipboard.changed() {
            // Newer text counts, but not the one that was just being copied and so was in the way.
            self.waiting.take_if(|(_, since)| since.elapsed() > Duration::from_secs(1));
            // Half of a long text would look like all of it.
            if text.len() <= MAX_CLIPBOARD {
                news.push(ToViewer::Clipboard { text });
            }
        }
        news
    }

    fn release(&mut self) {
        self.controls.release();
    }
}

impl Sound for nodedesk_controls::sound::Sound {
    fn format(&self) -> SoundFormat {
        self.format()
    }

    fn next(&mut self, wait: Duration) -> Result<Option<SoundPacket>, String> {
        self.next(wait)
    }
}
