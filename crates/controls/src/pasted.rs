//! Files and folders on the clipboard that are still on another device. Windows asks for what is in them when somebody
//! pastes them, and shows how far it is.

use nodedesk_wire::files::Target;
use nodedesk_wire::Entry;
use std::ffi::c_void;
use std::io::ErrorKind;
use std::mem::{offset_of, size_of, ManuallyDrop};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::{implement, w, Error, IUnknownImpl, Interface, Owned, Ref, Result as Answer, BOOL, HRESULT, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT};
use windows::Win32::System::Ole::{OleInitialize, OleSetClipboard, OleUninitialize, DROPEFFECT_COPY};
use windows::Win32::System::Threading::{CreateEventW, GetCurrentThreadId, SetEvent};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Brings the content of the file with this number into the place.
pub type Fetch = Box<dyn Fn(u32, Box<dyn Target>) + Send + Sync>;

/// The files can be pasted while this exists. Afterwards the clipboard is empty, unless something else is on it by then.
pub struct Promise {
    thread: u32,
}

/// Nobody can fetch the files any more.
const OVER: u32 = WM_APP;
/// No other program has anything of ours any more.
const ALONE: u32 = WM_APP + 1;
/// A path on the clipboard has no more than these, with the zero at the end.
const LONGEST: usize = 260;
/// What waits for the program that pastes, in pieces of a file.
const WAITING: usize = 8;

impl Promise {
    /// Puts the files on the clipboard. `None` if there are none, if a path is too long for Windows, or if another
    /// program does not let go of the clipboard.
    pub fn make(files: Vec<Entry>, fetch: Fetch) -> Option<Self> {
        if files.is_empty() || files.iter().any(|file| file.name.encode_utf16().count() >= LONGEST) {
            return None;
        }
        let (ready, there) = sync_channel(1);
        std::thread::Builder::new().name("nodedesk-pasted".into()).spawn(move || keep(files, fetch, &ready)).ok()?;
        Some(Self { thread: there.recv().ok()?? })
    }
}

impl Drop for Promise {
    fn drop(&mut self) {
        // SAFETY: only a message. The thread may be gone already.
        unsafe { PostThreadMessageW(self.thread, OVER, WPARAM(0), LPARAM(0)) }.ok();
    }
}

/// Answers the programs that paste. Windows calls the thread that filled the clipboard, so that one has to stay.
fn keep(files: Vec<Entry>, fetch: Fetch, ready: &SyncSender<Option<u32>>) {
    // SAFETY: everything that belongs to this thread is made and given back here, in this order. Before anybody knows
    // the thread, it has a place for messages.
    unsafe {
        if OleInitialize(None).is_err() {
            return;
        }
        let (thread, mut message) = (GetCurrentThreadId(), MSG::default());
        _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
        let kinds = Kinds { list: kind(CFSTR_FILEDESCRIPTORW), content: kind(CFSTR_FILECONTENTS), copy: kind(CFSTR_PREFERREDDROPEFFECT), private: kind(PRIVATE) };
        let object: IDataObject = Files { files, fetch, kinds, busy: AtomicBool::new(false), held: Arc::new(Held(thread)) }.into();
        // Only one program at a time can open the clipboard, usually for a moment.
        let put = (0..40).any(|_| {
            OleSetClipboard(&object).is_ok() || {
                std::thread::sleep(Duration::from_millis(10));
                false
            }
        });
        ready.send(put.then_some(thread)).ok();
        let mut object = put.then_some(object);
        if put {
            SetTimer(None, 0, 1000, None);
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                match message.message {
                    ALONE if message.hwnd.is_invalid() => break,
                    OVER if message.hwnd.is_invalid() => {
                        if object.take().is_some_and(|object| on_the_clipboard(&object)) {
                            OleSetClipboard(None).ok();
                        }
                    }
                    // Something else was copied. Somebody may still be pasting.
                    WM_TIMER if message.hwnd.is_invalid() => object = object.filter(on_the_clipboard),
                    _ => _ = DispatchMessageW(&message),
                }
            }
        }
        drop(object);
        OleUninitialize();
    }
}

fn on_the_clipboard(object: &IDataObject) -> bool {
    windows_core::link!("ole32.dll" "system" fn OleIsCurrentClipboard(object: *mut c_void) -> HRESULT);
    // SAFETY: the object exists. The usual form of this function does not tell yes from no.
    unsafe { OleIsCurrentClipboard(object.as_raw()) == S_OK }
}

/// See the clipboard of [`crate::clipboard`]: keeps the files out of the history, and tells us that they are ours.
const PRIVATE: PCWSTR = w!("ExcludeClipboardContentFromMonitorProcessing");

fn kind(name: PCWSTR) -> u16 {
    // SAFETY: looks up a name, or makes it known. These numbers always fit.
    unsafe { RegisterClipboardFormatW(name) as u16 }
}

struct Kinds {
    list: u16,
    content: u16,
    copy: u16,
    private: u16,
}

/// Tells the thread when the last one of these is gone.
struct Held(u32);

impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: only a message.
        unsafe { PostThreadMessageW(self.0, ALONE, WPARAM(0), LPARAM(0)) }.ok();
    }
}

#[implement(IDataObject, IDataObjectAsyncCapability, Agile = false)]
struct Files {
    files: Vec<Entry>,
    fetch: Fetch,
    kinds: Kinds,
    /// Somebody pastes.
    busy: AtomicBool,
    held: Arc<Held>,
}

impl Files {
    /// The list as Windows wants it. Folders come before what is in them.
    fn list(&self) -> Vec<u8> {
        let mut list = vec![0; offset_of!(FILEGROUPDESCRIPTORW, fgd)];
        list[..4].copy_from_slice(&(self.files.len() as u32).to_ne_bytes());
        for file in &self.files {
            let mut about = FILEDESCRIPTORW::default();
            let known = if file.folder { FD_ATTRIBUTES.0 } else { FD_FILESIZE.0 | FD_PROGRESSUI.0 };
            about.dwFlags = (known | FD_UNICODE.0) as u32;
            if file.folder {
                about.dwFileAttributes = FILE_ATTRIBUTE_DIRECTORY;
            }
            (about.nFileSizeHigh, about.nFileSizeLow) = ((file.size >> 32) as u32, file.size as u32);
            let mut name = [0; LONGEST];
            for (to, unit) in name[..LONGEST - 1].iter_mut().zip(file.name.replace('/', "\\").encode_utf16()) {
                *to = unit;
            }
            about.cFileName = name;
            // SAFETY: plain numbers without gaps between them.
            list.extend(unsafe { std::slice::from_raw_parts((&raw const about).cast::<u8>(), size_of::<FILEDESCRIPTORW>()) });
        }
        list
    }

    fn number(&self, asked: i32) -> Option<u32> {
        // Some programs do not say which one if there is only one.
        let number = if asked == -1 && self.files.len() == 1 { 0 } else { usize::try_from(asked).ok()? };
        self.files.get(number).filter(|file| !file.folder).map(|_| number as u32)
    }

    fn offers(&self, asked: &FORMATETC) -> HRESULT {
        let Kinds { list, content, copy, private } = self.kinds;
        let as_what = match asked.cfFormat {
            kind if kind == content => TYMED_ISTREAM,
            kind if [list, copy, private].contains(&kind) => TYMED_HGLOBAL,
            _ => return DV_E_FORMATETC,
        };
        if asked.tymed & as_what.0 as u32 == 0 { DV_E_TYMED } else { S_OK }
    }
}

const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;

fn block(bytes: &[u8]) -> Answer<STGMEDIUM> {
    // SAFETY: the block is as large as what is copied into it. Whoever asked for it frees it.
    unsafe {
        let block = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes.len())?;
        let start = GlobalLock(block);
        if start.is_null() {
            _ = GlobalFree(Some(block));
            return Err(E_OUTOFMEMORY.into());
        }
        start.cast::<u8>().copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
        GlobalUnlock(block).ok();
        Ok(STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: block }, pUnkForRelease: ManuallyDrop::new(None) })
    }
}

impl IDataObject_Impl for Files_Impl {
    fn GetData(&self, asked: *const FORMATETC) -> Answer<STGMEDIUM> {
        // SAFETY: Windows hands over a description that is there during the call.
        let asked = unsafe { asked.as_ref() }.ok_or(E_POINTER)?;
        self.offers(asked).ok()?;
        match asked.cfFormat {
            kind if kind == self.kinds.list => block(&self.list()),
            kind if kind == self.kinds.copy => block(&DROPEFFECT_COPY.0.to_ne_bytes()),
            kind if kind == self.kinds.private => block(&[0; 4]),
            _ => {
                let number = self.number(asked.lindex).ok_or(DV_E_LINDEX)?;
                let state = State { files: self.to_object(), number, coming: None, part: vec![], from: 0, at: 0 };
                let size = self.files[number as usize].size;
                let content: IStream = Content { size, state: Mutex::new(state), _held: self.held.clone() }.into();
                let u = STGMEDIUM_0 { pstm: ManuallyDrop::new(Some(content)) };
                Ok(STGMEDIUM { tymed: TYMED_ISTREAM.0 as u32, u, pUnkForRelease: ManuallyDrop::new(None) })
            }
        }
    }

    fn GetDataHere(&self, _: *const FORMATETC, _: *mut STGMEDIUM) -> Answer<()> {
        Err(DV_E_FORMATETC.into())
    }

    fn QueryGetData(&self, asked: *const FORMATETC) -> HRESULT {
        // SAFETY: as above.
        unsafe { asked.as_ref() }.map_or(E_POINTER, |asked| self.offers(asked))
    }

    fn GetCanonicalFormatEtc(&self, _: *const FORMATETC, same: *mut FORMATETC) -> HRESULT {
        // SAFETY: Windows hands over a place for the answer.
        if let Some(same) = unsafe { same.as_mut() } {
            same.ptd = std::ptr::null_mut();
        }
        DATA_S_SAMEFORMATETC
    }

    fn SetData(&self, _: *const FORMATETC, _: *const STGMEDIUM, _: BOOL) -> Answer<()> {
        Err(E_NOTIMPL.into())
    }

    fn EnumFormatEtc(&self, direction: u32) -> Answer<IEnumFORMATETC> {
        if direction != DATADIR_GET.0 as u32 {
            return Err(E_NOTIMPL.into());
        }
        let Kinds { list, content, copy, private } = self.kinds;
        let all = [(list, TYMED_HGLOBAL), (content, TYMED_ISTREAM), (copy, TYMED_HGLOBAL), (private, TYMED_HGLOBAL)].map(|(kind, how)| {
            FORMATETC { cfFormat: kind, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: how.0 as u32 }
        });
        // SAFETY: Windows copies the list.
        unsafe { SHCreateStdEnumFmtEtc(&all) }
    }

    fn DAdvise(&self, _: *const FORMATETC, _: u32, _: Ref<IAdviseSink>) -> Answer<u32> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }

    fn DUnadvise(&self, _: u32) -> Answer<()> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }

    fn EnumDAdvise(&self) -> Answer<IEnumSTATDATA> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }
}

/// With this, the program that pastes does not stand still meanwhile.
impl IDataObjectAsyncCapability_Impl for Files_Impl {
    fn SetAsyncMode(&self, _: BOOL) -> Answer<()> {
        Ok(())
    }

    fn GetAsyncMode(&self) -> Answer<BOOL> {
        Ok(true.into())
    }

    fn StartOperation(&self, _: Ref<IBindCtx>) -> Answer<()> {
        self.busy.store(true, SeqCst);
        Ok(())
    }

    fn InOperation(&self) -> Answer<BOOL> {
        Ok(self.busy.load(SeqCst).into())
    }

    fn EndOperation(&self, _: HRESULT, _: Ref<IBindCtx>, _: u32) -> Answer<()> {
        self.busy.store(false, SeqCst);
        Ok(())
    }
}

/// What is in one file. Nothing is fetched before somebody reads.
#[implement(IStream, Agile = false)]
struct Content {
    size: u64,
    state: Mutex<State>,
    _held: Arc<Held>,
}

struct State {
    files: windows::core::ComObject<Files>,
    number: u32,
    coming: Option<Outlet>,
    /// The present piece, and how much of it is read.
    part: Vec<u8>,
    from: usize,
    /// How much of the file is read.
    at: u64,
}

impl Content {
    /// Fills the place, except at the end of the file.
    fn read(&self, place: &mut [u8]) -> Answer<usize> {
        // It is asked for something else while it waits. That may be another file, but never the same one.
        let mut state = self.state.try_lock().map_err(|_| Error::from(STG_E_INUSE))?;
        let State { files, number, coming, part, from, at } = &mut *state;
        let wanted = place.len().min(usize::try_from(self.size - *at).unwrap_or(usize::MAX));
        let mut done = 0;
        while done < wanted {
            if *from == part.len() {
                let outlet = coming.get_or_insert_with(|| {
                    let (inlet, outlet) = pipe();
                    (files.fetch)(*number, Box::new(inlet));
                    outlet
                });
                (*part, *from) = (outlet.next()?, 0);
                continue;
            }
            let next = (part.len() - *from).min(wanted - done);
            place[done..done + next].copy_from_slice(&part[*from..*from + next]);
            (done, *from, *at) = (done + next, *from + next, *at + next as u64);
        }
        Ok(done)
    }
}

impl ISequentialStream_Impl for Content_Impl {
    fn Read(&self, place: *mut c_void, room: u32, read: *mut u32) -> HRESULT {
        if place.is_null() {
            return STG_E_INVALIDPOINTER;
        }
        // SAFETY: the program that reads says how much room there is.
        let place = unsafe {
            place.cast::<u8>().write_bytes(0, room as usize);
            std::slice::from_raw_parts_mut(place.cast::<u8>(), room as usize)
        };
        let (count, answer) = match self.read(place) {
            Ok(count) if count < room as usize => (count, S_FALSE),
            Ok(count) => (count, S_OK),
            Err(error) => (0, error.code()),
        };
        // SAFETY: a place for the answer, or none.
        if let Some(read) = unsafe { read.as_mut() } {
            *read = count as u32;
        }
        answer
    }

    fn Write(&self, _: *const c_void, _: u32, _: *mut u32) -> HRESULT {
        STG_E_ACCESSDENIED
    }
}

impl IStream_Impl for Content_Impl {
    /// Only to where it is already. Programs ask that way.
    fn Seek(&self, by: i64, from: STREAM_SEEK, now: *mut u64) -> Answer<()> {
        let at = self.state.try_lock().map_err(|_| Error::from(STG_E_INUSE))?.at;
        let begin = match from {
            STREAM_SEEK_SET => 0,
            STREAM_SEEK_CUR => at,
            _ => self.size,
        };
        if begin.checked_add_signed(by) != Some(at) {
            return Err(STG_E_INVALIDFUNCTION.into());
        }
        // SAFETY: a place for the answer, or none.
        if let Some(now) = unsafe { now.as_mut() } {
            *now = at;
        }
        Ok(())
    }

    fn SetSize(&self, _: u64) -> Answer<()> {
        Err(STG_E_ACCESSDENIED.into())
    }

    fn CopyTo(&self, to: Ref<IStream>, count: u64, read: *mut u64, written: *mut u64) -> Answer<()> {
        let to = to.ok()?;
        let (mut part, mut total) = (vec![0; 128 << 10], 0u64);
        while total < count {
            let room = part.len().min(usize::try_from(count - total).unwrap_or(usize::MAX));
            let length = self.read(&mut part[..room])?;
            if length == 0 {
                break;
            }
            // SAFETY: so much of it is filled.
            unsafe { to.Write(part.as_ptr().cast(), length as u32, None) }.ok()?;
            total += length as u64;
        }
        for place in [read, written] {
            // SAFETY: places for the answers, or none.
            if let Some(place) = unsafe { place.as_mut() } {
                *place = total;
            }
        }
        Ok(())
    }

    fn Commit(&self, _: &STGC) -> Answer<()> {
        Ok(())
    }

    fn Revert(&self) -> Answer<()> {
        Err(E_NOTIMPL.into())
    }

    fn LockRegion(&self, _: u64, _: u64, _: &LOCKTYPE) -> Answer<()> {
        Err(STG_E_INVALIDFUNCTION.into())
    }

    fn UnlockRegion(&self, _: u64, _: u64, _: u32) -> Answer<()> {
        Err(STG_E_INVALIDFUNCTION.into())
    }

    fn Stat(&self, about: *mut STATSTG, _: &STATFLAG) -> Answer<()> {
        // SAFETY: Windows hands over a place for the answer.
        let about = unsafe { about.as_mut() }.ok_or(STG_E_INVALIDPOINTER)?;
        *about = STATSTG { r#type: STGTY_STREAM.0 as u32, cbSize: self.size, ..Default::default() };
        Ok(())
    }

    fn Clone(&self) -> Answer<IStream> {
        Err(E_NOTIMPL.into())
    }
}

/// From the network to the program that pastes. Whoever fills it waits while that one is slower.
fn pipe() -> (Inlet, Outlet) {
    let (parts, coming) = sync_channel(WAITING);
    // SAFETY: a new event. Without one, looking again after a moment does as well.
    let arrived = Arc::new(Event(unsafe { CreateEventW(None, false, false, None).ok().map(|event| Owned::new(event)) }));
    (Inlet { parts: Some(parts), arrived: arrived.clone() }, Outlet { coming, arrived })
}

struct Event(Option<Owned<HANDLE>>);

// SAFETY: an event may be used from everywhere.
unsafe impl Send for Event {}
unsafe impl Sync for Event {}

struct Inlet {
    parts: Option<SyncSender<Vec<u8>>>,
    arrived: Arc<Event>,
}

impl Inlet {
    fn tell(&self) {
        if let Some(event) = &self.arrived.0 {
            // SAFETY: the event exists.
            unsafe { SetEvent(**event) }.ok();
        }
    }
}

impl Target for Inlet {
    fn write(&mut self, data: &[u8]) -> std::io::Result<()> {
        // Nobody reads any more if the person stopped it.
        let there = self.parts.as_ref().is_some_and(|parts| parts.send(data.to_vec()).is_ok());
        self.tell();
        if there { Ok(()) } else { Err(ErrorKind::BrokenPipe.into()) }
    }

    fn finish(self: Box<Self>) -> std::io::Result<String> {
        Ok(String::new())
    }
}

impl Drop for Inlet {
    fn drop(&mut self) {
        self.parts = None;
        self.tell();
    }
}

struct Outlet {
    coming: Receiver<Vec<u8>>,
    arrived: Arc<Event>,
}

impl Outlet {
    /// The next piece. An error if there is none although the file is not complete.
    fn next(&self) -> Answer<Vec<u8>> {
        loop {
            match self.coming.try_recv() {
                Ok(part) => return Ok(part),
                Err(TryRecvError::Disconnected) => return Err(STG_E_READFAULT.into()),
                Err(TryRecvError::Empty) => {}
            }
            // Other programs may look at the clipboard meanwhile, and must not stand still.
            match &self.arrived.0 {
                // SAFETY: the event exists.
                Some(event) => _ = unsafe { CoWaitForMultipleHandles(COWAIT_DISPATCH_CALLS.0 as u32, 500, &[**event]) },
                None => std::thread::sleep(Duration::from_millis(20)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_goes_in_comes_out_and_an_end_that_is_too_early_is_an_error() {
        let (mut inlet, outlet) = pipe();
        let filling = std::thread::spawn(move || {
            for part in 0..40u8 {
                inlet.write(&[part; 3]).unwrap();
            }
            Box::new(inlet).finish().unwrap();
        });
        for part in 0..40u8 {
            assert_eq!(outlet.next().unwrap(), [part; 3]);
        }
        filling.join().unwrap();
        assert_eq!(outlet.next().unwrap_err().code(), STG_E_READFAULT);
        let (mut inlet, outlet) = pipe();
        drop(outlet);
        assert!(inlet.write(&[1]).is_err(), "nobody reads any more");
    }
}
