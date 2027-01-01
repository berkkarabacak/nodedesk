//! A single picture of a screen, for somebody who does not watch it.

use super::capture::News;
use super::paint::photo;
use super::{begin, displays::Monitor, failed, trouble, Priority, Steps, FIRST};
use crate::{Checks, Part, ScreenError, Still};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows::core::{w, Result, PWSTR};
use windows::Win32::Foundation::{E_FAIL, HGLOBAL};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, PROPBAG2};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

const LARGEST: (u32, u32) = (1920, 1080);
/// A small part is shown at most this much larger than on the screen.
const LARGER: f64 = 3.0;
/// Small text stays readable with this, and a picture is still sent within a second.
const QUALITY: f32 = 0.8;

pub fn still(display: u32, part: Option<Part>) -> std::result::Result<Still, ScreenError> {
    let _priority = Priority::raise();
    let (monitor, card, capture) = begin(display, 60, &Checks { find_changes: true, ..Checks::default() }, true, &mut Steps::default())?;
    let mut waited = FIRST;
    let mut last = None;
    // The very first picture can be empty. If the next one does not come soon, the screen really is black.
    while let News::Frame(frame) = capture.wait(Instant::now() + waited) {
        let area = part.map_or([0, 0, capture.size().0, capture.size().1], |part| pixels(part, capture.size()));
        let size = size(area, usual(&monitor, capture.size()), part.is_some());
        let picture = frame.texture().and_then(|screen| photo(&card, &screen, area, size, monitor.white));
        let picture = picture.map_err(|e| trouble(&card, "paint", e))?;
        let empty = picture.as_chunks::<4>().0.iter().all(|pixel| pixel[..3] == [0; 3]);
        last = Some((picture, size));
        if !empty {
            break;
        }
        waited = Duration::from_millis(300);
    }
    let (picture, size) = last.ok_or(ScreenError::Off)?;
    Ok(Still { size, jpeg: jpeg(&picture, size).map_err(|e| failed("photo", e))? })
}

/// The size of a picture of the whole screen.
fn usual(monitor: &Monitor, screen: (u32, u32)) -> (u32, u32) {
    let (mut across, mut down) = (96, 96);
    // SAFETY: fills in the two numbers.
    let _ = unsafe { GetDpiForMonitor(monitor.handle, MDT_EFFECTIVE_DPI, &mut across, &mut down) };
    fitted(screen, LARGEST, 96.0 / f64::from(across.max(96)))
}

fn size([left, top, right, bottom]: [u32; 4], usual: (u32, u32), part: bool) -> (u32, u32) {
    if part { fitted((right - left, bottom - top), usual, LARGER) } else { usual }
}

/// As large as `limit` allows, but at most `most` times the real size.
fn fitted((w, h): (u32, u32), limit: (u32, u32), most: f64) -> (u32, u32) {
    let (w, h) = (f64::from(w.max(1)), f64::from(h.max(1)));
    let scale = most.min(f64::from(limit.0) / w).min(f64::from(limit.1) / h);
    ((w * scale).round().max(1.0) as u32, (h * scale).round().max(1.0) as u32)
}

/// Left, top, right and bottom of the part in pixels of the screen, at least some of them in both directions.
fn pixels(part: Part, screen: (u32, u32)) -> [u32; 4] {
    let edge = |a: u16, b: u16, size: u32| {
        let at = |step: u16| (u64::from(step) * u64::from(size) / 65_535) as u32;
        let first = at(a.min(b)).min(size.saturating_sub(16));
        (first, at(a.max(b)).clamp((first + 16).min(size), size))
    };
    let (left, right) = edge(part.from.0, part.to.0, screen.0);
    let (top, bottom) = edge(part.from.1, part.to.1, screen.1);
    [left, top, right, bottom]
}

/// Windows brings along what makes a JPEG file.
fn jpeg(picture: &[u8], (width, height): (u32, u32)) -> Result<Vec<u8>> {
    let pixels = picture.as_chunks::<4>().0.iter();
    let colours: Vec<u8> = pixels.flat_map(|pixel| [pixel[0], pixel[1], pixel[2]]).collect();
    // SAFETY: every pointer belongs to something that lives until the call is over.
    unsafe {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let file = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatJpeg, null())?;
        encoder.Initialize(&file, WICBitmapEncoderNoCache)?;
        let (mut frame, mut options) = (None, None);
        encoder.CreateNewFrame(&mut frame, &mut options)?;
        let (frame, options) = (frame.ok_or(E_FAIL)?, options.ok_or(E_FAIL)?);
        let name = PROPBAG2 { pstrName: PWSTR(w!("ImageQuality").as_ptr().cast_mut()), ..Default::default() };
        options.Write(1, &name, &QUALITY.into())?;
        // Coloured text would be blurred with fewer colours than pixels.
        let name = PROPBAG2 { pstrName: PWSTR(w!("JpegYCrCbSubsampling").as_ptr().cast_mut()), ..Default::default() };
        options.Write(1, &name, &(WICJpegYCrCbSubsampling444.0 as u8).into())?;
        frame.Initialize(&options)?;
        frame.SetSize(width, height)?;
        let mut format = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut format)?;
        if format != GUID_WICPixelFormat24bppBGR {
            return Err(E_FAIL.into());
        }
        frame.WritePixels(height, width * 3, &colours)?;
        frame.Commit()?;
        encoder.Commit()?;
        let mut about = STATSTG::default();
        file.Stat(&mut about, STATFLAG_NONAME)?;
        file.Seek(0, STREAM_SEEK_SET, None)?;
        let mut bytes = vec![0; about.cbSize as usize];
        file.Read(bytes.as_mut_ptr().cast(), bytes.len() as u32, Some(null_mut())).ok()?;
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_as_large_as_needed_and_keeps_its_shape() {
        // A screen where Windows enlarges everything twice, an ordinary one, and a very large one.
        assert_eq!(fitted((2880, 1800), LARGEST, 0.5), (1440, 900));
        assert_eq!(fitted((1920, 1080), LARGEST, 1.0), (1920, 1080));
        assert_eq!(fitted((3840, 2160), LARGEST, 1.0), (1920, 1080));
        assert_eq!(fitted((1080, 1920), LARGEST, 1.0), (608, 1080));
        // Parts of the first one.
        assert_eq!(size([0, 0, 2880, 1800], (1440, 900), true), (1440, 900));
        assert_eq!(size([100, 100, 400, 200], (1440, 900), true), (900, 300));
        assert_eq!(size([0, 0, 2880, 100], (1440, 900), true), (1440, 50));
    }

    #[test]
    fn a_part_lies_within_the_screen() {
        let part = |from, to| pixels(Part { from, to }, (2880, 1800));
        assert_eq!(part((0, 0), (65_535, 65_535)), [0, 0, 2880, 1800]);
        assert_eq!(part((65_535, 32_768), (32_768, 0)), [1440, 0, 2880, 900]);
        assert_eq!(part((65_535, 65_535), (65_535, 65_535)), [2864, 1784, 2880, 1800]);
        assert_eq!(part((0, 0), (0, 0)), [0, 0, 16, 16]);
    }

    #[test]
    fn windows_makes_a_file_out_of_it() {
        super::super::prepare().unwrap();
        let size = (320, 200);
        let picture: Vec<u8> = (0..size.0 * size.1).flat_map(|i| [i as u8, (i / 320) as u8, 90, 0]).collect();
        let file = jpeg(&picture, size).unwrap();
        assert_eq!((&file[..2], &file[file.len() - 2..]), (&[0xff, 0xd8][..], &[0xff, 0xd9][..]));
        // The part that names the size: 8 bits, 200 lines of 320 pixels, three colours of the same size.
        let head = [8, 0, 200, 1, 64, 3, 1, 0x11];
        assert!(file.windows(head.len()).any(|bytes| bytes == head), "{} bytes", file.len());
        assert!(file.len() < 60_000, "{} bytes", file.len());
    }
}
