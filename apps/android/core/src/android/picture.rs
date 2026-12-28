//! Decodes pictures straight onto the surface of the app.

use super::codec::{Codec, Finished, Format, Piece, Window};
use crate::size::size;
use crate::video::{Broken, Decoder, Headers};
use nodedesk_wire::Picture;
use std::ffi::CStr;
use std::time::Duration;

const H264: &CStr = c"video/avc";

/// The id of a picture travels through the decoder as its time. Decoders guess
/// from the times how busy they will be, so they look like 60 pictures a second.
const STEP: u64 = 16_667;

/// Asks for every picture as soon as possible. A decoder ignores what it does not know.
const FAST: [(&CStr, i32); 10] = [
    (c"low-latency", 1),
    (c"priority", 0),
    (c"operating-rate", 120),
    // The same wish in the words of several chips, from before Android had one of its own.
    (c"vendor.qti-ext-dec-low-latency.enable", 1),
    (c"vendor.qti-ext-dec-picture-order.enable", 1),
    (c"vendor.rtc-ext-dec-low-latency.enable", 1),
    (c"vendor.low-latency.enable", 1),
    (c"vendor.hisi-ext-low-latency-video-dec.video-scene-for-low-latency-req", 1),
    (c"vendor.hisi-ext-low-latency-video-dec.video-scene-for-low-latency-rdy", -1),
    (c"vdec-lowlatency", 1),
];

/// The colours of a PC's picture, for streams that do not name them.
const COLOURS: [(&CStr, i32); 3] = [(c"color-standard", 1), (c"color-range", 2), (c"color-transfer", 3)];

pub struct PictureDecoder(Codec);

impl PictureDecoder {
    fn next(&mut self, wait: Duration) -> Result<Option<Piece>, Broken> {
        loop {
            match self.0.finished(wait)? {
                Finished::Piece(piece) => return Ok(Some(piece)),
                Finished::Nothing => return Ok(None),
                Finished::Format(_) => {}
            }
        }
    }
}

impl Decoder for PictureDecoder {
    type Surface = Window;
    /// The phone's own decoder as fast as possible, the same one without
    /// special wishes, and Android's decoder that works without a chip.
    const WAYS: usize = 3;

    fn open(window: &Window, headers: &Headers, way: usize) -> Result<Self, Broken> {
        // If the size is unknown, the decoder finds it out from the headers.
        let (width, height) = size(&headers.0).unwrap_or((1920, 1088));
        let mut format = Format::new(H264)?;
        format.number(c"width", width as i32);
        format.number(c"height", height as i32);
        // Room for a picture that can hardly be compressed.
        format.number(c"max-input-size", (width * height * 3 / 4).clamp(1 << 20, 8 << 20) as i32);
        format.bytes(c"csd-0", &headers.0);
        format.bytes(c"csd-1", &headers.1);
        for (key, value) in COLOURS.iter().chain(if way == 0 { &FAST[..] } else { &[] }) {
            format.number(key, *value);
        }
        let start = |name| Codec::start(H264, name, &format, Some(window));
        let codec = if way < 2 {
            start(None)
        } else {
            // The second name is the one on Android 9.
            start(Some(c"c2.android.avc.decoder")).or_else(|_| start(Some(c"OMX.google.h264.decoder")))
        };
        codec.map(Self)
    }

    fn name(&self) -> String {
        self.0.name()
    }

    fn put(&mut self, picture: &Picture) -> Result<bool, Broken> {
        self.0.put(&picture.data, u64::from(picture.id) * STEP)
    }

    fn show(&mut self, wait: Duration) -> Result<Option<u32>, Broken> {
        let Some(mut newest) = self.next(wait)? else {
            return Ok(None);
        };
        while let Some(newer) = self.next(Duration::ZERO)? {
            self.0.drop_piece(std::mem::replace(&mut newest, newer))?;
        }
        let id = (newest.time + STEP / 2) / STEP;
        self.0.show_piece(newest)?;
        Ok(Some(id as u32))
    }
}
