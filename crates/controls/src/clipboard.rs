//! Plain text on the clipboard, and which files were copied.

pub use crate::Copied;
use nodedesk_wire::MAX_CLIPBOARD;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::{CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE,
};

/// Notices what was copied on the PC. Use it on one thread.
pub struct Watch {
    /// The number that Windows gave to the last content that was looked at.
    seen: u32,
    reading: Option<Receiver<Option<Content>>>,
}

struct Content {
    number: u32,
    what: Copied,
}


impl Watch {
    /// What is on the clipboard now does not count as new.
    pub fn new() -> Self {
        Self { seen: number(), reading: None }
    }

    /// What was copied since the last call. [`Copied::Other`] for what a program marked as private and for what
    /// [`Watch::set`] put there.
    pub fn changed(&mut self) -> Option<Copied> {
        if self.reading.is_none() && number() == self.seen {
            return None;
        }
        // Usually the text is there at once. If the program that copied it hangs, a later call returns it.
        let patience = if self.reading.is_none() { Duration::from_millis(20) } else { Duration::ZERO };
        let reading = self.reading.take().unwrap_or_else(|| aside(read));
        match reading.recv_timeout(patience) {
            Ok(Some(Content { number, what })) => {
                self.seen = number;
                Some(what)
            }
            // Another program did not let go of the clipboard, so the next call starts again.
            Ok(None) | Err(RecvTimeoutError::Disconnected) => None,
            Err(RecvTimeoutError::Timeout) => {
                self.reading = Some(reading);
                None
            }
        }
    }

    pub fn set(&mut self, text: &str) -> Result<(), String> {
        let text = text.replace('\0', "").replace("\r\n", "\n").replace('\n', "\r\n");
        let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let done = aside(move || write(&units)).recv_timeout(Duration::from_millis(300));
        done.ok().flatten().ok_or("Another program is using the clipboard.".into())
    }
}

impl Default for Watch {
    fn default() -> Self {
        Self::new()
    }
}

/// Changes whenever something is copied.
fn number() -> u32 {
    // SAFETY: only reads a number.
    unsafe { GetClipboardSequenceNumber() }
}

/// On a thread of its own, because Windows asks the program that copied something, and that one may hang.
fn aside<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (tell, told) = sync_channel(1);
    std::thread::Builder::new().name("nodedesk-clipboard".into()).spawn(move || tell.send(work())).ok();
    told
}

/// Closed when dropped.
struct Clipboard {
    window: HWND,
}

impl Clipboard {
    /// Only one program at a time can open the clipboard, usually for a moment.
    fn open(patience: Duration) -> Option<Self> {
        let begun = Instant::now();
        // SAFETY: a window of a class that always exists. It is invisible and never needs a message. Without one,
        // Windows would take the clipboard away from a program that is just copying.
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                None,
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        };
        let window = window.ok()?;
        // SAFETY: the window is ours. `drop` closes the clipboard on this thread.
        while unsafe { OpenClipboard(Some(window)) }.is_err() {
            if begun.elapsed() > patience {
                // SAFETY: made above.
                unsafe { DestroyWindow(window) }.ok();
                return None;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        Some(Self { window })
    }

    /// The bytes of a format, if there is one.
    fn data<T>(&self, format: u32, look: impl FnOnce(&[u8]) -> T) -> Option<T> {
        // SAFETY: the memory belongs to the clipboard, which stays open meanwhile. Windows says how large it is.
        unsafe {
            let block = HGLOBAL(GetClipboardData(format).ok()?.0);
            let start = GlobalLock(block);
            if start.is_null() {
                return None;
            }
            let result = look(std::slice::from_raw_parts(start.cast(), GlobalSize(block)));
            GlobalUnlock(block).ok();
            Some(result)
        }
    }

    fn put(&self, format: u32, units: &[u16]) -> Option<()> {
        // SAFETY: the block is as large as what is copied into it. On success it belongs to Windows.
        unsafe {
            let block = GlobalAlloc(GMEM_MOVEABLE, size_of_val(units)).ok()?;
            let start = GlobalLock(block);
            if !start.is_null() {
                start.cast::<u16>().copy_from_nonoverlapping(units.as_ptr(), units.len());
                GlobalUnlock(block).ok();
                if SetClipboardData(format, Some(HANDLE(block.0))).is_ok() {
                    return Some(());
                }
            }
            GlobalFree(Some(block)).ok();
            None
        }
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        // SAFETY: opened by this thread, with this window. What was put there stays after the window is gone.
        unsafe {
            CloseClipboard().ok();
            DestroyWindow(self.window).ok();
        }
    }
}

/// With this mark, Windows and others keep text out of their history and off other devices. It also tells our own
/// text from that of other programs.
const EXCLUDE: PCWSTR = w!("ExcludeClipboardContentFromMonitorProcessing");

/// The text with a zero at the end.
fn write(text: &[u16]) -> Option<()> {
    let clipboard = Clipboard::open(Duration::from_millis(250))?;
    // SAFETY: the clipboard is open.
    unsafe { EmptyClipboard() }.ok()?;
    clipboard.put(format(EXCLUDE), &[0, 0])?;
    clipboard.put(CF_UNICODETEXT.0.into(), text)
}

fn read() -> Option<Content> {
    let clipboard = Clipboard::open(Duration::from_secs(1))?;
    Some(Content { what: look(&clipboard), number: number() })
}

fn look(clipboard: &Clipboard) -> Copied {
    if is_private(clipboard) {
        return Copied::Other;
    }
    if let Some(paths) = clipboard.data(CF_HDROP.0.into(), paths).filter(|paths| !paths.is_empty()) {
        return Copied::Files(paths);
    }
    let text = clipboard.data(CF_UNICODETEXT.0.into(), decode).filter(|text| !text.is_empty());
    text.map_or(Copied::Other, Copied::Text)
}

/// The list of files as Windows writes it: where the list begins, 12 bytes that do not matter here, and whether it
/// has two bytes for a letter. Every path ends with a zero, and an empty one ends the list.
fn paths(bytes: &[u8]) -> Vec<PathBuf> {
    let number = |at: usize| bytes.get(at..at + 4).and_then(|four| Some(u32::from_ne_bytes(four.try_into().ok()?)));
    let (Some(begin), Some(1..)) = (number(0), number(16)) else { return vec![] };
    let list = bytes.get(begin as usize..).unwrap_or_default();
    let units: Vec<u16> = list.chunks_exact(2).map(|unit| u16::from_ne_bytes([unit[0], unit[1]])).collect();
    let paths = units.split(|unit| *unit == 0).take_while(|path| !path.is_empty());
    paths.map(|path| std::ffi::OsString::from_wide(path).into()).collect()
}

/// Text in the clipboard ends at the first zero.
fn decode(bytes: &[u8]) -> String {
    let units = bytes.chunks_exact(2).map(|unit| u16::from_ne_bytes([unit[0], unit[1]])).take_while(|unit| *unit != 0);
    // Twice as much as may be sent, because every other character may belong to a line end. With one more, a text
    // that does not end here is always too long, so nobody takes its beginning for all of it.
    char::decode_utf16(units.take(MAX_CLIPBOARD * 2 + 1))
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect::<String>()
        .replace("\r\n", "\n")
}

/// Programs mark passwords in one of these ways.
fn is_private(clipboard: &Clipboard) -> bool {
    let marked = |name| {
        let mark = format(name);
        // SAFETY: only asks whether it is there.
        unsafe { IsClipboardFormatAvailable(mark) }.is_ok().then_some(mark)
    };
    let forbidden = |mark| clipboard.data(mark, |bytes| bytes.iter().take(4).all(|byte| *byte == 0)).unwrap_or(true);
    marked(EXCLUDE).is_some()
        || marked(w!("Clipboard Viewer Ignore")).is_some()
        || marked(w!("CanIncludeInClipboardHistory")).is_some_and(forbidden)
        || marked(w!("CanUploadToCloudClipboard")).is_some_and(forbidden)
}

fn format(name: PCWSTR) -> u32 {
    // SAFETY: looks up a name, or makes it known.
    unsafe { RegisterClipboardFormatW(name) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_ne_bytes).collect()
    }

    #[test]
    fn text_ends_at_the_first_zero_and_has_plain_line_ends() {
        assert_eq!(decode(&bytes("Işık\r\n漢字 👋\n\0rest")), "Işık\n漢字 👋\n");
        assert_eq!(decode(&bytes("no zero")), "no zero");
        assert_eq!(decode(&[]), "");
        assert_eq!(decode(&[65]), "");
        assert_eq!(decode(&[0x3d, 0xd8, 65, 0]), "\u{fffd}A");
    }

    #[test]
    fn copied_files_are_found() {
        let list = |wide: u32, text: &str| [&[20u32, 0, 0, 0, wide].map(u32::to_ne_bytes).concat(), &bytes(text)[..]].concat();
        let found = paths(&list(1, "C:\\a b.txt\0D:\\Işık\0\0rest"));
        assert_eq!(found, [PathBuf::from("C:\\a b.txt"), PathBuf::from("D:\\Işık")]);
        assert_eq!(paths(&list(1, "C:\\cut")), [PathBuf::from("C:\\cut")]);
        for damaged in [&list(1, "\0")[..], &list(0, "ab"), &[9; 20], &[255; 24], &[], &[1, 2, 3]] {
            assert!(paths(damaged).is_empty(), "{damaged:?}");
        }
    }

    #[test]
    fn text_that_fits_is_complete_and_huge_text_stays_too_long() {
        let lines = |count| decode(&bytes(&"\r\n".repeat(count))).len();
        assert_eq!(lines(MAX_CLIPBOARD), MAX_CLIPBOARD);
        assert_eq!(lines(MAX_CLIPBOARD * 2), MAX_CLIPBOARD + 1);
    }
}
