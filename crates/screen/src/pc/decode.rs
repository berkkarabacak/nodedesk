//! Turns encoded pictures back into pixels, as a viewer does. Only the tests need this.

use windows::core::{Interface, Result};
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

/// The decoder that comes with Windows.
pub struct Decoder {
    transform: IMFTransform,
    room: u32,
    count: i64,
}

impl Decoder {
    /// Both sides of `size` have to be multiples of 16, so that nothing is added to the picture.
    pub fn open(size: (u32, u32)) -> Result<Self> {
        unsafe {
            let transform: IMFTransform = CoCreateInstance(&CLSID_MSH264DecoderMFT, None, CLSCTX_INPROC_SERVER)?;
            transform.GetAttributes()?.SetUINT32(&CODECAPI_AVLowLatencyMode, 1)?;
            let kind = MFCreateMediaType()?;
            kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            kind.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            kind.SetUINT64(&MF_MT_FRAME_SIZE, u64::from(size.0) << 32 | u64::from(size.1))?;
            transform.SetInputType(0, &kind, 0)?;
            let mut decoder = Self { transform, room: size.0 * size.1 * 3 / 2, count: 0 };
            decoder.choose()?;
            decoder.transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            decoder.transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            Ok(decoder)
        }
    }

    /// Brightness for every pixel, then colour for every four. Fails if the picture does not come out at once.
    pub fn decode(&mut self, data: &[u8]) -> Result<Vec<u8>> {
        unsafe {
            let sample = sample(data.len() as u32)?;
            let buffer = sample.GetBufferByIndex(0)?;
            let mut to = std::ptr::null_mut();
            buffer.Lock(&mut to, None, None)?;
            std::ptr::copy_nonoverlapping(data.as_ptr(), to, data.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(data.len() as u32)?;
            sample.SetSampleTime(self.count * 166_667)?;
            sample.SetSampleDuration(166_667)?;
            self.count += 1;
            self.transform.ProcessInput(0, &sample, 0)?;
            for _ in 0..3 {
                let result = self::sample(self.room)?;
                let mut output = [MFT_OUTPUT_DATA_BUFFER {
                    pSample: std::mem::ManuallyDrop::new(Some(result.clone())),
                    ..Default::default()
                }];
                let answer = self.transform.ProcessOutput(0, &mut output, &mut 0);
                let [output] = output;
                drop((std::mem::ManuallyDrop::into_inner(output.pSample), std::mem::ManuallyDrop::into_inner(output.pEvents)));
                match answer {
                    // The first picture says how large all of them are.
                    Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => self.choose()?,
                    Err(e) => return Err(e),
                    Ok(()) => {
                        let buffer = result.ConvertToContiguousBuffer()?;
                        let (mut from, mut length) = (std::ptr::null_mut(), 0);
                        buffer.Lock(&mut from, None, Some(&mut length))?;
                        let pixels = std::slice::from_raw_parts(from, length as usize).to_vec();
                        buffer.Unlock()?;
                        return Ok(pixels);
                    }
                }
            }
            Err(E_FAIL.into())
        }
    }

    unsafe fn choose(&mut self) -> Result<()> {
        for i in 0.. {
            let kind = self.transform.GetOutputAvailableType(0, i)?;
            if kind.GetGUID(&MF_MT_SUBTYPE)? == MFVideoFormat_NV12 {
                self.transform.SetOutputType(0, &kind, 0)?;
                self.room = self.room.max(self.transform.GetOutputStreamInfo(0)?.cbSize);
                break;
            }
        }
        Ok(())
    }
}

unsafe fn sample(room: u32) -> Result<IMFSample> {
    let sample = MFCreateSample()?;
    sample.AddBuffer(&MFCreateMemoryBuffer(room)?.cast::<IMFMediaBuffer>()?)?;
    Ok(sample)
}
