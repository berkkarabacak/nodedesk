//! The video encoders that Windows offers: one picture in, one picture out.

use crate::header;
use nodedesk_wire::h264;
use std::mem::ManuallyDrop;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use windows::core::{implement, Error, IUnknownImpl, Interface, Ref, Result, GUID, HRESULT};
use windows::Win32::Foundation::{E_FAIL, E_NOTIMPL, LUID};
use windows::Win32::Graphics::Direct3D11::ID3D11Device;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Variant::VARIANT;

/// An encoder that takes longer than this has failed. On a PC with too much to do even a good one may need a second.
const PATIENCE: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// The video hardware of the graphics card that shows the screen. The picture stays on the card.
    Own,
    /// Any video hardware. The picture goes through ordinary memory.
    Other,
    /// The encoder that comes with Windows.
    Windows,
}

impl Way {
    pub const ALL: [Self; 3] = [Self::Own, Self::Other, Self::Windows];

    pub fn name(self) -> &'static str {
        match self {
            Self::Own => "hardware",
            Self::Other => "hardware, by way of memory",
            Self::Windows => "without hardware",
        }
    }
}

pub struct Encoder {
    transform: IMFTransform,
    settings: ICodecAPI,
    /// Hardware works in the background and says when it wants or has a picture.
    events: Option<Arc<Events>>,
    /// Where the result goes, if the encoder does not bring its own memory.
    result: Option<IMFSample>,
    count: i64,
    duration: i64,
    /// The stream headers, in case a key picture comes without them.
    headers: Vec<u8>,
}

/// The encoders to try, the best one first.
pub fn encoders(way: Way, card: LUID) -> Vec<IMFActivate> {
    let hardware = MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER;
    match way {
        Way::Own => list(hardware, Some(card)),
        Way::Other => {
            let id = |e: &IMFActivate| unsafe { e.GetGUID(&MFT_TRANSFORM_CLSID_Attribute) }.unwrap_or_default();
            let own: Vec<GUID> = list(hardware, Some(card)).iter().map(id).collect();
            let mut all = list(hardware, None);
            all.sort_by_key(|e| own.contains(&id(e)));
            all
        }
        Way::Windows => list(MFT_ENUM_FLAG_SYNCMFT | MFT_ENUM_FLAG_SORTANDFILTER, None),
    }
}

fn list(kind: MFT_ENUM_FLAG, card: Option<LUID>) -> Vec<IMFActivate> {
    let h264 = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: MFVideoFormat_H264 };
    let mut found = vec![];
    unsafe {
        let mut filter = None;
        if let Some(card) = card {
            let bytes = std::slice::from_raw_parts(&card as *const LUID as *const u8, size_of::<LUID>());
            let set = MFCreateAttributes(&mut filter, 1)
                .and_then(|()| filter.as_ref().ok_or(E_FAIL.into()).and_then(|f| f.SetBlob(&MFT_ENUM_ADAPTER_LUID, bytes)));
            if set.is_err() {
                return found;
            }
        }
        let (mut first, mut count) = (std::ptr::null_mut(), 0);
        let category = MFT_CATEGORY_VIDEO_ENCODER;
        if MFTEnum2(category, kind, None, Some(&h264), filter.as_ref(), &mut first, &mut count).is_ok() && !first.is_null() {
            for i in 0..count as usize {
                found.extend(std::ptr::read(first.add(i)));
            }
            CoTaskMemFree(Some(first as *const _));
        }
    }
    found
}

impl Encoder {
    /// With `card` the pictures stay on it. `quality` is meant for the first picture.
    pub fn open(which: &IMFActivate, card: Option<&ID3D11Device>, size: (u32, u32), fps: u32, quality: u8) -> Result<Self> {
        // Only a hint, because every picture brings its own quality. Some encoders refuse a large picture with more.
        let fps = fps.min(60);
        unsafe {
            let transform: IMFTransform = which.ActivateObject()?;
            let guard = Guard(&transform);
            let attributes = transform.GetAttributes().ok();
            let works_alone = attributes.as_ref().and_then(|a| a.GetUINT32(&MF_TRANSFORM_ASYNC).ok()) == Some(1);
            if let (true, Some(attributes)) = (works_alone, &attributes) {
                attributes.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)?;
            }
            if let Some(card) = card {
                let (mut token, mut manager) = (0, None);
                MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
                let manager = manager.ok_or(E_FAIL)?;
                manager.ResetDevice(card, token)?;
                // The encoder keeps it.
                transform.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, manager.as_raw() as usize)?;
            }
            let settings: ICodecAPI = transform.cast()?;
            let set = |what: &GUID, value: VARIANT| settings.SetValue(what, &value);
            // Every picture brings its own quality, see `budget`.
            set(&CODECAPI_AVEncCommonRateControlMode, (eAVEncCommonRateControlMode_Quality.0 as u32).into())?;
            set(&CODECAPI_AVEncVideoEncodeQP, u64::from(quality).into())?;
            // Not every encoder knows all of these. Without them the pictures only get a little larger or later.
            let _ = set(&CODECAPI_AVLowLatencyMode, true.into());
            let _ = set(&CODECAPI_AVEncMPVDefaultBPictureCount, 0u32.into());
            let _ = set(&CODECAPI_AVEncH264CABACEnable, true.into());
            // A key picture only when somebody asks for one.
            let _ = set(&CODECAPI_AVEncMPVGOPSize, u32::MAX.into());
            if works_alone {
                // Measured with text that scrolls: 90 takes 2 to 4 ms longer and the pictures are not smaller, 10 is
                // another 3 to 4 ms faster and key pictures are a quarter larger.
                let _ = set(&CODECAPI_AVEncCommonQualityVsSpeed, 50u32.into());
            }

            let output = |profile: eAVEncH264VProfile| -> Result<()> {
                let kind = media_type(MFVideoFormat_H264, size, fps)?;
                kind.SetUINT32(&MF_MT_MPEG2_PROFILE, profile.0 as u32)?;
                // Without meaning here, but encoders ask for it.
                kind.SetUINT32(&MF_MT_AVG_BITRATE, 10_000_000)?;
                transform.SetOutputType(0, &kind, 0)
            };
            output(eAVEncH264VProfile_High).or_else(|_| output(eAVEncH264VProfile_Main))?;
            transform.SetInputType(0, &media_type(MFVideoFormat_NV12, size, fps)?, 0)?;

            let info = transform.GetOutputStreamInfo(0)?;
            let brings_memory = (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0) as u32;
            let result = if info.dwFlags & brings_memory == 0 {
                let sample = MFCreateSample()?;
                sample.AddBuffer(&MFCreateMemoryBuffer(info.cbSize.max(size.0 * size.1 * 3 / 2))?)?;
                Some(sample)
            } else {
                None
            };
            let events = if works_alone { Some(Events::listen(&transform)?) } else { None };
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            std::mem::forget(guard);
            Ok(Self { transform, settings, events, result, count: 0, duration: 10_000_000 / i64::from(fps.max(1)), headers: vec![] })
        }
    }

    /// Encodes one picture. `quality` goes from 0, perfect, to 51.
    pub fn encode(&mut self, picture: &IMFMediaBuffer, key: bool, quality: u8) -> Result<Vec<u8>> {
        unsafe {
            self.settings.SetValue(&CODECAPI_AVEncVideoEncodeQP, &u64::from(quality).into())?;
            if key {
                self.settings.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &1u32.into())?;
            }
            let sample = MFCreateSample()?;
            sample.AddBuffer(picture)?;
            sample.SetSampleTime(self.count.wrapping_mul(self.duration))?;
            sample.SetSampleDuration(self.duration)?;
            self.count += 1;
            self.wait(|n| &mut n.wants)?;
            self.transform.ProcessInput(0, &sample, 0)?;
            let data = self.finished()?;
            Ok(self.complete(&data))
        }
    }

    unsafe fn finished(&mut self) -> Result<Vec<u8>> {
        // The first answer may be that the output has a slightly different type now.
        for _ in 0..3 {
            self.wait(|n| &mut n.has)?;
            if let Some(memory) = self.result.as_ref().and_then(|r| r.GetBufferByIndex(0).ok()) {
                memory.SetCurrentLength(0)?;
            }
            let mut output =
                [MFT_OUTPUT_DATA_BUFFER { pSample: ManuallyDrop::new(self.result.clone()), ..Default::default() }];
            let mut status = 0;
            let answer = self.transform.ProcessOutput(0, &mut output, &mut status);
            let [output] = output;
            drop(ManuallyDrop::into_inner(output.pEvents));
            let sample = ManuallyDrop::into_inner(output.pSample);
            match answer {
                Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                    self.transform.SetOutputType(0, &self.transform.GetOutputAvailableType(0, 0)?, 0)?;
                }
                Err(e) => return Err(e),
                Ok(()) => return bytes(&sample.ok_or(E_FAIL)?.ConvertToContiguousBuffer()?),
            }
        }
        Err(E_FAIL.into())
    }

    fn wait(&self, which: fn(&mut News) -> &mut u32) -> Result<()> {
        self.events.as_ref().map_or(Ok(()), |events| events.wait(which))
    }

    /// Keeps what a decoder needs, and makes sure that a key picture can stand alone.
    fn complete(&mut self, data: &[u8]) -> Vec<u8> {
        const SLICE: u8 = 1;
        const KEY_SLICE: u8 = 5;
        let kind = |unit: &&[u8]| unit.first().map_or(0, |b| b & 0x1f);
        let units: Vec<&[u8]> = h264::units(data).into_iter().filter(|u| matches!(kind(u), SLICE | KEY_SLICE | 7 | 8)).collect();
        let mut out = Vec::with_capacity(data.len() + 64);
        match h264::headers(data) {
            Some((sequence, picture)) => self.headers = [sequence, picture].concat(),
            None if units.iter().any(|u| kind(u) == KEY_SLICE) => out.extend_from_slice(&self.headers),
            None => {}
        }
        for unit in units {
            out.extend_from_slice(&[0, 0, 0, 1]);
            out.extend_from_slice(unit);
        }
        header::complete(h264::show_at_once(out))
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        drop(Guard(&self.transform));
    }
}

/// Encoders hold on to threads and memory of the graphics card until they are told to stop.
struct Guard<'a>(&'a IMFTransform);

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
            if let Ok(encoder) = self.0.cast::<IMFShutdown>() {
                let _ = encoder.Shutdown();
            }
        }
    }
}

unsafe fn media_type(kind: GUID, (width, height): (u32, u32), fps: u32) -> Result<IMFMediaType> {
    let pair = |a: u32, b: u32| u64::from(a) << 32 | u64::from(b);
    let t = MFCreateMediaType()?;
    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
    t.SetGUID(&MF_MT_SUBTYPE, &kind)?;
    t.SetUINT64(&MF_MT_FRAME_SIZE, pair(width, height))?;
    t.SetUINT64(&MF_MT_FRAME_RATE, pair(fps.max(1), 1))?;
    t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
    t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
    t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
    t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
    t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
    t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
    Ok(t)
}

unsafe fn bytes(buffer: &IMFMediaBuffer) -> Result<Vec<u8>> {
    let (mut start, mut length) = (std::ptr::null_mut(), 0);
    buffer.Lock(&mut start, None, Some(&mut length))?;
    let bytes = if start.is_null() { vec![] } else { std::slice::from_raw_parts(start, length as usize).to_vec() };
    buffer.Unlock()?;
    Ok(bytes)
}

#[derive(Default)]
struct News {
    /// Pictures that the encoder asked for and did not get yet.
    wants: u32,
    /// Encoded pictures that nobody fetched yet.
    has: u32,
    failed: Option<HRESULT>,
}

#[derive(Default)]
struct Events {
    news: Mutex<News>,
    arrived: Condvar,
}

#[implement(IMFAsyncCallback)]
struct Listener {
    source: IMFMediaEventGenerator,
    events: Arc<Events>,
}

impl Events {
    fn listen(transform: &IMFTransform) -> Result<Arc<Self>> {
        let events = Arc::new(Self::default());
        let source: IMFMediaEventGenerator = transform.cast()?;
        let listener: IMFAsyncCallback = Listener { source: source.clone(), events: events.clone() }.into();
        unsafe { source.BeginGetEvent(&listener, None)? };
        Ok(events)
    }

    fn lock(&self) -> MutexGuard<'_, News> {
        self.news.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait(&self, which: fn(&mut News) -> &mut u32) -> Result<()> {
        let nothing = |news: &mut News| news.failed.is_none() && *which(news) == 0;
        let (mut news, _) =
            self.arrived.wait_timeout_while(self.lock(), PATIENCE, nothing).unwrap_or_else(PoisonError::into_inner);
        if let Some(code) = news.failed {
            return Err(code.into());
        }
        let count = which(&mut news);
        *count = count.checked_sub(1).ok_or(Error::from(MF_E_NOT_AVAILABLE))?;
        Ok(())
    }
}

impl IMFAsyncCallback_Impl for Listener_Impl {
    fn GetParameters(&self, _: *mut u32, _: *mut u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn Invoke(&self, result: Ref<IMFAsyncResult>) -> Result<()> {
        const WANTS: u32 = METransformNeedInput.0 as u32;
        const HAS: u32 = METransformHaveOutput.0 as u32;
        const FAILED: u32 = MEError.0 as u32;
        unsafe {
            let event = self.source.EndGetEvent(result.as_ref());
            let kind = event.as_ref().map_err(Error::clone).and_then(|e| e.GetType());
            let mut news = self.events.lock();
            match kind {
                Ok(WANTS) => news.wants += 1,
                Ok(HAS) => news.has += 1,
                Ok(FAILED) => news.failed = Some(event.and_then(|e| e.GetStatus()).unwrap_or(E_FAIL)),
                Ok(_) => {}
                Err(e) => news.failed = Some(e.code()),
            }
            let go_on = news.failed.is_none();
            drop(news);
            self.events.arrived.notify_all();
            if go_on {
                self.source.BeginGetEvent(&self.to_interface::<IMFAsyncCallback>(), None)?;
            }
        }
        Ok(())
    }
}
