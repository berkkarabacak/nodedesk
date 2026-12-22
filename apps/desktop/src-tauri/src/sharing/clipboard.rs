//! Windows clipboard for one explicitly approved session. No background
//! subscription, initial clipboard read, contents in errors or retained text.
use std::ptr::{null, null_mut};
use std::time::Duration;
use windows_sys::Win32::Foundation::{GlobalFree, HGLOBAL, HWND};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE};

const MAX_BYTES: usize = super::wire::TEXT_LIMIT;
const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;
const CF_BITMAP: u32 = 2;
const CF_DIB: u32 = 8;
const CF_DIBV5: u32 = 17;
const FAILED: &str = "Windows clipboard access failed.";

fn sequence() -> Result<u32, String> {
    // SAFETY: this reads a counter for the calling window station.
    match unsafe { GetClipboardSequenceNumber() } {
        0 => Err(FAILED.into()),
        n => Ok(n),
    }
}

fn register(name: &str) -> Result<u32, String> {
    let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
    // SAFETY: wide is NUL-terminated and lives through the call.
    match unsafe { RegisterClipboardFormatW(wide.as_ptr()) } {
        0 => Err(FAILED.into()),
        format => Ok(format),
    }
}

fn available(format: u32) -> bool {
    // SAFETY: format is a standard or registered clipboard format ID.
    unsafe { IsClipboardFormatAvailable(format) != 0 }
}

fn valid(text: &str) -> bool {
    !text.is_empty() && text.len() <= MAX_BYTES && !text.contains('\0')
}

// EmptyClipboard needs an actual window owner for SetClipboardData. Create a
// short-lived message-only window on the calling thread. All formats are
// rendered immediately, so no message loop or permanent handle is needed.
struct Owner(HWND);

impl Owner {
    fn new() -> Result<Self, String> {
        // SAFETY: STATIC is a built-in Windows class. No application callback
        // or other external data is installed on this message-only window.
        let hwnd = unsafe {
            CreateWindowExW(
                0, windows_sys::w!("STATIC"), null(), 0, 0, 0, 0, 0,
                HWND_MESSAGE, null_mut(), null_mut(), null(),
            )
        };
        if hwnd.is_null() { Err(FAILED.into()) } else { Ok(Self(hwnd)) }
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        // SAFETY: the owner cannot cross threads and is destroyed once.
        unsafe { DestroyWindow(self.0); }
    }
}

struct Open;

impl Open {
    fn acquire(owner: Option<&Owner>) -> Option<Self> {
        let hwnd = owner.map_or(null_mut(), |window| window.0);
        for attempt in 0..5 {
            if attempt != 0 {
                std::thread::sleep(Duration::from_millis(4));
            }
            // SAFETY: the caller keeps the owner alive until CloseClipboard.
            if unsafe { OpenClipboard(hwnd) } != 0 {
                return Some(Self);
            }
        }
        None
    }

    fn read_text(&self) -> Option<String> {
        // SAFETY: the clipboard stays open until after the global handle is
        // unlocked. Limit reads to the allocation and one bounded text record.
        unsafe {
            let handle = GetClipboardData(CF_UNICODETEXT);
            if handle.is_null() { return None; }
            let count = (GlobalSize(handle) / 2).min(MAX_BYTES + 1);
            if count == 0 { return None; }
            let ptr = GlobalLock(handle).cast::<u16>();
            if ptr.is_null() { return None; }
            let mut units = Vec::new();
            for index in 0..count {
                let unit = ptr.add(index).read_unaligned();
                if unit == 0 { break; }
                units.push(unit);
            }
            GlobalUnlock(handle);
            if units.len() == count { return None; } // unterminated or oversize
            String::from_utf16(&units).ok().filter(|s| valid(s))
        }
    }

    fn write(&self, format: u32, allocation: Allocation) -> Result<(), String> {
        // SAFETY: the allocation is movable, initialized and unlocked.
        if unsafe { SetClipboardData(format, allocation.0) }.is_null() {
            return Err(FAILED.into());
        }
        std::mem::forget(allocation); // Windows now owns the allocation.
        Ok(())
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: each successful OpenClipboard is matched on this thread.
        unsafe { CloseClipboard(); }
    }
}

struct Allocation(HGLOBAL);

impl Allocation {
    fn new(units: &[u16]) -> Result<Self, String> {
        // SAFETY: the allocation has room for exactly the copied UTF-16 data.
        // On any failure prior to transfer, Drop releases it.
        unsafe {
            let memory = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, std::mem::size_of_val(units));
            if memory.is_null() { return Err(FAILED.into()); }
            let buffer = Self(memory);
            let ptr = GlobalLock(memory).cast::<u16>();
            if ptr.is_null() { return Err(FAILED.into()); }
            ptr.copy_from_nonoverlapping(units.as_ptr(), units.len());
            GlobalUnlock(memory);
            Ok(buffer)
        }
    }
}

impl Drop for Allocation {
    fn drop(&mut self) {
        // SAFETY: only untransferred handles reach Drop.
        unsafe { GlobalFree(self.0); }
    }
}

pub(super) struct Clipboard {
    seen: u32,
    exclude: u32,
    blocked: Vec<u32>,
}

impl Clipboard {
    pub(super) fn new() -> Result<Self, String> {
        let exclude = register("ExcludeClipboardContentFromMonitorProcessing")?;
        // Conservatively skip even positive history/cloud policy flags. Never
        // need to read a potentially sensitive item to discover its policy.
        let blocked = vec![
            exclude,
            register("CanIncludeInClipboardHistory")?,
            register("CanUploadToCloudClipboard")?,
            register("Clipboard Viewer Ignore")?,
            register("application/x-kde-passwordManagerHint")?,
            register("FileGroupDescriptorW")?,
            register("FileGroupDescriptor")?,
            register("PNG")?,
            CF_HDROP, CF_BITMAP, CF_DIB, CF_DIBV5,
        ];
        Ok(Self { seen: sequence()?, exclude, blocked })
    }

    fn permitted(&self) -> bool {
        available(CF_UNICODETEXT) && !self.blocked.iter().copied().any(available)
    }

    pub(super) fn poll(&mut self) -> Result<Option<String>, String> {
        if sequence()? == self.seen { return Ok(None); }
        let Some(open) = Open::acquire(None) else {
            return Ok(None); // retry this sequence on the next poll
        };
        let text = if self.permitted() { open.read_text() } else { None };
        // Delayed rendering can add formats and advance the counter.
        self.seen = sequence()?;
        Ok(text.filter(|_| self.permitted()))
    }

    pub(super) fn apply(&mut self, text: &str) -> Result<(), String> {
        if !valid(text) { return Err("Invalid shared text.".into()); }
        // Allocate before clearing the previous clipboard. Opt received
        // content out of history and cloud sync, also preventing an echo.
        let marker = Allocation::new(&[1, 0])?;
        let wide: Vec<_> = text.encode_utf16().chain([0]).collect();
        let data = Allocation::new(&wide)?;
        let owner = Owner::new()?;
        let open = Open::acquire(Some(&owner)).ok_or("Windows clipboard is busy. Copy again.")?;
        // An unprocessed local copy wins over an incoming write.
        if self.seen != sequence()? { return Ok(()); }
        // SAFETY: the clipboard is exclusively open with a valid window.
        if unsafe { EmptyClipboard() } == 0 { return Err(FAILED.into()); }
        open.write(self.exclude, marker)?;
        open.write(CF_UNICODETEXT, data)?;
        self.seen = sequence()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_text_is_bounded_in_utf8_and_rejects_embedded_nuls() {
        assert!(valid(&"é".repeat(MAX_BYTES / 2)));
        assert!(!valid(&"é".repeat(MAX_BYTES / 2 + 1)));
        assert!(!valid("a\0b"));
        assert!(!valid(""));
    }

    fn copy(sample: &str, private: bool) {
        let owner = Owner::new().unwrap();
        let open = Open::acquire(Some(&owner)).unwrap();
        // SAFETY: the test holds exclusive clipboard access on the runner.
        assert_ne!(unsafe { EmptyClipboard() }, 0);
        if private {
            let format = register("CanIncludeInClipboardHistory").unwrap();
            open.write(format, Allocation::new(&[0, 0]).unwrap()).unwrap();
        }
        let units: Vec<_> = sample.encode_utf16().chain([0]).collect();
        open.write(CF_UNICODETEXT, Allocation::new(&units).unwrap()).unwrap();
    }

    #[test]
    #[ignore = "replaces the clipboard on a disposable GitHub-hosted Windows runner"]
    fn disposable_windows_clipboard_roundtrip() {
        assert_eq!(std::env::var("GITHUB_ACTIONS").as_deref(), Ok("true"));
        assert_eq!(std::env::var("RUNNER_ENVIRONMENT").as_deref(), Ok("github-hosted"));
        let sample = "İstanbul 🖥\r\n東京";
        let copy = |private| copy(sample, private);
        copy(false);
        let mut clipboard = Clipboard::new().unwrap();
        assert_eq!(clipboard.poll().unwrap(), None);
        copy(true);
        assert_eq!(clipboard.poll().unwrap(), None);
        copy(false);
        clipboard.apply("stale remote copy").unwrap();
        assert_eq!(clipboard.poll().unwrap().as_deref(), Some(sample));
        assert_eq!(clipboard.poll().unwrap(), None);
        clipboard.apply("remote ✓").unwrap();
        assert_eq!(clipboard.poll().unwrap(), None);
        let open = Open::acquire(None).unwrap();
        assert!(available(clipboard.exclude));
        assert_eq!(open.read_text().unwrap(), "remote ✓");
    }

    #[tokio::test]
    #[ignore = "uses the Windows clipboard on a disposable GitHub-hosted runner"]
    async fn disposable_windows_encrypted_clipboard_session() {
        use super::super::{devices, wire::{Channel, Data, Features}};
        use tokio::{net::{TcpListener, TcpStream}, sync::mpsc, time::{sleep, timeout}};
        assert_eq!(std::env::var("GITHUB_ACTIONS").as_deref(), Ok("true"));
        assert_eq!(std::env::var("RUNNER_ENVIRONMENT").as_deref(), Ok("github-hosted"));
        timeout(Duration::from_secs(10), async {
            let features = Features { clipboard: true, microphone: false };
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let mut client = TcpStream::connect(listener.local_addr().unwrap()).await.unwrap();
            let (mut host, _) = listener.accept().await.unwrap();
            let (a, b) = tokio::join!(
                Channel::negotiate(&mut client, Some(features)),
                Channel::negotiate(&mut host, None)
            );
            let (a, b) = (a.unwrap(), b.unwrap());
            assert_eq!(a.code, b.code);
            let host_channel = b.approved(&mut host).await.unwrap();
            let client_channel = a.approved(&mut client).await.unwrap();
            let (remote, out) = mpsc::channel(8);
            let (incoming, mut observed) = mpsc::channel(8);
            let (tx, outgoing) = mpsc::channel(8);
            let (received, rx) = mpsc::channel(8);
            copy("pre-existing", false);
            let worker = tokio::task::spawn_blocking(move || devices(false, features, tx, rx));
            let one = tokio::spawn(client_channel.pump(client, out, incoming));
            let two = tokio::spawn(host_channel.pump(host, outgoing, received));
            remote.send(Data::Text("incoming ✓".into())).await.unwrap();
            loop {
                let text = Open::acquire(None).and_then(|open| open.read_text());
                if text.as_deref() == Some("incoming ✓") { break; }
                sleep(Duration::from_millis(20)).await;
            }
            sleep(Duration::from_millis(200)).await;
            assert!(observed.try_recv().is_err(), "initial text or echo");
            copy("return 東京", false);
            assert!(matches!(observed.recv().await, Some(Data::Text(t)) if t == "return 東京"));
            drop(remote);
            assert!(one.await.unwrap().is_err());
            assert!(two.await.unwrap().is_err());
            worker.await.unwrap().unwrap();
        }).await.expect("timed out waiting for the encrypted clipboard session");
    }
}
