//! Receives the pictures of one screen from Windows.

use super::displays::Monitor;
use super::now;
use super::plain::Plain;
use std::cell::Cell;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use windows::core::{factory, Interface, Ref, Result};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;

/// Windows tells in which pictures nothing changed. This often one of them is looked at all the same.
const DOUBT: Duration = Duration::from_millis(500);
/// The time between two pictures of [`Plain`], which cost the processor a lot.
const SELDOM: Duration = Duration::from_millis(80);

/// Where the pictures come from.
pub enum Capture {
    Usual(Usual),
    /// The lock screen too, for programs that Windows lets look at it. With the time of the last picture.
    Plain(Plain, (u32, u32), Cell<Option<Instant>>),
}

pub struct Usual {
    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
    /// Kept, because it tells when the screen is gone.
    _item: GraphicsCaptureItem,
    size: (u32, u32),
    inbox: Arc<Inbox>,
}

/// The newest picture that nobody has looked at yet.
#[derive(Default)]
struct Inbox {
    state: Mutex<State>,
    news: Condvar,
}

#[derive(Default)]
struct State {
    newest: Option<Frame>,
    /// When the last picture was passed on.
    passed: Option<Instant>,
    gone: bool,
}

/// A picture on the graphics card. Windows reuses its memory after this is dropped.
pub struct Frame {
    source: Source,
    pub at: u64,
}

enum Source {
    Usual(Direct3D11CaptureFrame),
    Plain(ID3D11Texture2D, (u32, u32)),
}

pub enum News {
    Frame(Frame),
    /// The screen was removed.
    Gone,
    Nothing,
}

impl Capture {
    pub fn plain(device: &ID3D11Device, monitor: &Monitor) -> Result<Self> {
        Ok(Self::Plain(Plain::start(device, monitor)?, monitor.size, Cell::new(None)))
    }

    /// The most pictures per second that Windows sends.
    pub fn set_fps(&self, fps: u32) {
        if let Self::Usual(usual) = self {
            usual.set_fps(fps);
        }
    }

    pub fn size(&self) -> (u32, u32) {
        match self {
            Self::Usual(usual) => usual.size,
            Self::Plain(_, size, _) => *size,
        }
    }

    /// Waits for a picture that has not been looked at.
    pub fn wait(&self, until: Instant) -> News {
        let (plain, size, last) = match self {
            Self::Usual(usual) => return usual.wait(until),
            Self::Plain(plain, size, last) => (plain, *size, last),
        };
        let due = last.get().map_or_else(Instant::now, |last| last + SELDOM);
        std::thread::sleep(due.min(until).saturating_duration_since(Instant::now()));
        if due > Instant::now() {
            return News::Nothing;
        }
        last.set(Some(Instant::now()));
        let at = now();
        // While Windows changes from one desktop to the other, there is nothing to copy.
        plain.copy().map_or(News::Nothing, |picture| News::Frame(Frame { source: Source::Plain(picture, size), at }))
    }
}

impl Usual {
    /// `pointer`: the mouse pointer is part of the pictures.
    pub fn start(
        device: &ID3D11Device,
        monitor: &Monitor,
        fps: u32,
        find_changes: bool,
        pointer: bool,
    ) -> Result<Self> {
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        let item: GraphicsCaptureItem = unsafe { interop.CreateForMonitor(monitor.handle)? };
        let size = item.Size()?;
        let device: IDirect3DDevice =
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)? }.cast()?;
        let format = match monitor.white {
            Some(_) => DirectXPixelFormat::R16G16B16A16Float,
            None => DirectXPixelFormat::B8G8R8A8UIntNormalized,
        };
        // One picture is being painted, one waits, and one is free for Windows. With
        // fewer, Windows would pause and the last change could be missing.
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&device, format, 3, size)?;
        let inbox = Arc::new(Inbox::default());
        let sender = inbox.clone();
        pool.FrameArrived(&TypedEventHandler::new(move |pool: Ref<Direct3D11CaptureFramePool>, _| {
            while let Some(frame) = pool.as_ref().and_then(|p| p.TryGetNextFrame().ok()) {
                sender.put(Frame { source: Source::Usual(frame), at: now() }, find_changes);
            }
            Ok(())
        }))?;
        let sender = inbox.clone();
        item.Closed(&TypedEventHandler::new(move |_, _| {
            sender.lock().gone = true;
            sender.news.notify_all();
            Ok(())
        }))?;
        let session = pool.CreateCaptureSession(&item)?;
        // Older Windows versions lack some of these. The picture works without them.
        let _ = session.SetIsBorderRequired(false);
        let _ = session.SetIsCursorCaptureEnabled(pointer);
        let size = (size.Width.max(0) as u32, size.Height.max(0) as u32);
        let capture = Self { session, pool, _item: item, size, inbox };
        capture.set_fps(fps);
        capture.session.StartCapture()?;
        Ok(capture)
    }

    fn set_fps(&self, fps: u32) {
        // A little less than the time of a picture, because the screen has its own rhythm.
        let _ = self.session.SetMinUpdateInterval(TimeSpan { Duration: 7_500_000 / i64::from(fps.max(1)) });
    }

    fn wait(&self, until: Instant) -> News {
        let mut state = self.inbox.lock();
        loop {
            if state.gone {
                return News::Gone;
            }
            if let Some(frame) = state.newest.take() {
                return News::Frame(frame);
            }
            let left = until.saturating_duration_since(Instant::now());
            if left == Duration::ZERO {
                return News::Nothing;
            }
            state = self.inbox.news.wait_timeout(state, left).unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

impl Drop for Usual {
    fn drop(&mut self) {
        let _ = self.session.Close();
        // The pool keeps the inbox alive, and a picture in there keeps the pool and all its memory alive.
        let mut state = self.inbox.lock();
        state.gone = true;
        state.newest = None;
        drop(state);
        let _ = self.pool.Close();
    }
}

impl Inbox {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn put(&self, frame: Frame, find_changes: bool) {
        let mut state = self.lock();
        // If the first picture was still empty, the right one may count as unchanged.
        let sure = !find_changes && state.passed.is_some_and(|at| at.elapsed() < DOUBT);
        if state.gone || sure && frame.is_unchanged() {
            return;
        }
        state.passed = Some(Instant::now());
        state.newest = Some(frame);
        self.news.notify_all();
    }
}

impl Frame {
    pub fn texture(&self) -> Result<ID3D11Texture2D> {
        match &self.source {
            // SAFETY: only asks for another view of the same picture.
            Source::Usual(frame) => unsafe { frame.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface() },
            Source::Plain(picture, _) => Ok(picture.clone()),
        }
    }

    pub fn size(&self) -> Result<(u32, u32)> {
        match &self.source {
            Source::Usual(frame) => {
                let size = frame.ContentSize()?;
                Ok((size.Width.max(0) as u32, size.Height.max(0) as u32))
            }
            Source::Plain(_, size) => Ok(*size),
        }
    }

    /// Only newer Windows versions can tell. Otherwise the picture itself is compared later.
    fn is_unchanged(&self) -> bool {
        let Source::Usual(frame) = &self.source else { return false };
        frame.DirtyRegions().and_then(|regions| regions.Size()).is_ok_and(|count| count == 0)
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        if let Source::Usual(frame) = &self.source {
            let _ = frame.Close();
        }
    }
}
