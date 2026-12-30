//! Copied pictures: how Windows keeps them on the clipboard, and PNG, which goes to other devices. What comes from there
//! is unpacked and packed again here, so no other program ever gets the bytes of another device.

use nodedesk_wire::{MAX_COPIED, MAX_COPIED_PIXELS};
use png::{BitDepth, ColorType, Compression, Decoder, Encoder, Limits, Transformations};
use std::io::Cursor;

/// Every pixel has red, green, blue and how much it covers.
#[derive(Debug, PartialEq, Eq)]
pub struct Pixels {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

fn fits(width: u32, height: u32) -> bool {
    width.checked_mul(height).is_some_and(|all| (1..=MAX_COPIED_PIXELS).contains(&all))
}

/// Only what belongs to the picture. Windows makes the memory a little larger than what was put there.
pub fn png(bytes: &[u8]) -> Option<&[u8]> {
    let number = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") || !fits(number(16)?, number(20)?) {
        return None;
    }
    let mut at = 8usize;
    loop {
        let end = at.checked_add(number(at)? as usize)?.checked_add(12)?;
        if bytes.get(at + 4..at + 8)? == b"IEND" {
            return bytes.get(..end).filter(|png| png.len() <= MAX_COPIED);
        }
        at = end;
    }
}

/// How wide and how high it is. `None` if it is damaged or too large.
pub fn size(bytes: &[u8]) -> Option<(u32, u32)> {
    let number = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    png(bytes).and(number(16).zip(number(20)))
}

/// How one colour lies in the number of a pixel.
struct Part {
    mask: u32,
    most: u32,
}

impl Part {
    fn new(mask: u32) -> Option<Self> {
        let most = mask.checked_shr(mask.trailing_zeros())?;
        // The bits lie side by side.
        (most & most.wrapping_add(1) == 0).then_some(Self { mask, most })
    }

    fn of(&self, pixel: u32) -> u8 {
        (u64::from((pixel & self.mask) >> self.mask.trailing_zeros()) * 255 / u64::from(self.most)) as u8
    }
}

impl Pixels {
    /// From what Windows calls a device-independent bitmap. `None` for old kinds with few colours, and for damaged ones.
    pub fn from_dib(bytes: &[u8]) -> Option<Self> {
        let long = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
        let (head, width, height) = (long(0)? as usize, long(4)?, long(8)? as i32);
        let (bits, packed, colours) = (long(12)? >> 16, long(16)?, long(32)? as usize);
        // Usually the lowest line comes first.
        let (upside_down, height) = (height > 0, height.unsigned_abs());
        if head < 40 || !fits(width, height) {
            return None;
        }
        // In the short form, the masks come after it.
        let masks = match (head, packed) { (40, 3) => 12, (40, 6) => 16, _ => 0 };
        let (red, green, blue) = match (bits, packed) {
            (24 | 32, 0) => (0xff_0000, 0xff00, 0xff),
            (16, 0) => (0x7c00, 0x3e0, 0x1f),
            (16 | 32, 3 | 6) => (long(40)?, long(44)?, long(48)?),
            _ => return None,
        };
        let parts = [Part::new(red)?, Part::new(green)?, Part::new(blue)?];
        let begin = head.checked_add(masks)?.checked_add(colours.checked_mul(4)?)?;
        let (wide, step) = (width as usize * bits as usize / 8, bits as usize / 8);
        let line = wide.next_multiple_of(4);
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        for y in 0..height as usize {
            let from = begin.checked_add(line * if upside_down { height as usize - 1 - y } else { y })?;
            for pixel in bytes.get(from..from.checked_add(wide)?)?.chunks_exact(step) {
                let number = pixel.iter().rev().fold(0, |number, byte| number << 8 | u32::from(*byte));
                rgba.extend([parts[0].of(number), parts[1].of(number), parts[2].of(number), 255]);
            }
        }
        Some(Self { width, height, rgba })
    }

    /// 24 bits for each pixel, which every program understands. What shines through becomes white.
    pub fn dib(&self) -> Vec<u8> {
        let wide = self.width as usize * 3;
        let line = wide.next_multiple_of(4);
        let mut out = Vec::with_capacity(40 + line * self.height as usize);
        for number in [40, self.width, self.height, 24 << 16 | 1, 0, (line * self.height as usize) as u32, 0, 0, 0, 0] {
            out.extend(number.to_le_bytes());
        }
        for row in self.rgba.rchunks_exact(self.width as usize * 4) {
            for pixel in row.as_chunks::<4>().0 {
                let [red, green, blue, cover] = pixel.map(u32::from);
                out.extend([blue, green, red].map(|colour| ((colour * cover + 255 * (255 - cover) + 127) / 255) as u8));
            }
            out.resize(out.len() + line - wide, 0);
        }
        out
    }

    /// `None` for one that is damaged or too large.
    pub fn from_png(bytes: &[u8]) -> Option<Self> {
        // Its size is known before anything is unpacked.
        let png = png(bytes)?;
        let mut decoder = Decoder::new_with_limits(Cursor::new(png), Limits { bytes: MAX_COPIED_PIXELS as usize * 8 });
        decoder.set_transformations(Transformations::normalize_to_color8() | Transformations::ALPHA);
        let mut reader = decoder.read_info().ok()?;
        let mut data = vec![0; reader.output_buffer_size()?];
        let frame = reader.next_frame(&mut data).ok()?;
        data.truncate(frame.buffer_size());
        let rgba = match frame.color_type {
            ColorType::Rgba => data,
            ColorType::GrayscaleAlpha => data.as_chunks::<2>().0.iter().flat_map(|[grey, cover]| [*grey, *grey, *grey, *cover]).collect(),
            _ => return None,
        };
        let whole = rgba.len() == frame.width as usize * frame.height as usize * 4;
        (whole && fits(frame.width, frame.height)).then_some(Self { width: frame.width, height: frame.height, rgba })
    }

    /// The same picture, not larger than this and with the same form.
    pub fn within(self, limit: (u32, u32)) -> Self {
        let (wide, high) = nodedesk_wire::fit((self.width, self.height), limit);
        let (wide, high) = (wide.clamp(1, self.width), high.clamp(1, self.height));
        if (wide, high) == (self.width, self.height) {
            return self;
        }
        // Which pixels become one. The next one begins where they end.
        let part = |n: u32, small: u32, large: u32| {
            let at = |n: u32| (u64::from(n) * u64::from(large) / u64::from(small)) as usize;
            at(n)..at(n + 1)
        };
        let mut rgba = Vec::with_capacity(wide as usize * high as usize * 4);
        for (y, x) in (0..high).flat_map(|y| (0..wide).map(move |x| (y, x))) {
            let mut sum = [0u32; 4];
            let mut count = 0;
            for line in part(y, high, self.height) {
                let line = &self.rgba[line * self.width as usize * 4..][..self.width as usize * 4];
                for pixel in line.as_chunks::<4>().0[part(x, wide, self.width)].iter() {
                    sum.iter_mut().zip(pixel).for_each(|(sum, colour)| *sum += u32::from(*colour));
                    count += 1;
                }
            }
            rgba.extend(sum.map(|sum| (sum / count.max(1)) as u8));
        }
        Self { width: wide, height: high, rgba }
    }

    /// `None` if it gets too large.
    pub fn png(&self) -> Option<Vec<u8>> {
        // Without the fourth part a screenshot is smaller and quicker.
        let solid = self.rgba.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255);
        let rgb = || self.rgba.as_chunks::<4>().0.iter().flat_map(|[red, green, blue, _]| [*red, *green, *blue]).collect::<Vec<u8>>();
        let mut out = vec![];
        let mut encoder = Encoder::new(&mut out, self.width, self.height);
        encoder.set_color(if solid { ColorType::Rgb } else { ColorType::Rgba });
        encoder.set_depth(BitDepth::Eight);
        encoder.set_compression(Compression::Fast);
        let mut writer = encoder.write_header().ok()?;
        if solid { writer.write_image_data(&rgb()) } else { writer.write_image_data(&self.rgba) }.ok()?;
        writer.finish().ok()?;
        (out.len() <= MAX_COPIED).then_some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: u32, height: u32, cover: impl Fn(u32) -> u8) -> Pixels {
        let pixel = |n: u32| [(n * 7) as u8, (n * 13) as u8, (n * 29) as u8, cover(n)];
        Pixels { width, height, rgba: (0..width * height).flat_map(pixel).collect() }
    }

    fn header(width: i32, height: i32, bits: u32, packed: u32) -> Vec<u8> {
        [40, width as u32, height as u32, bits << 16 | 1, packed, 0, 0, 0, 0, 0].iter().flat_map(|n: &u32| n.to_le_bytes()).collect()
    }

    #[test]
    fn a_picture_is_the_same_after_both_ways() {
        // Lines with every number of bytes that has to be filled up.
        for width in 1..=5 {
            let solid = picture(width, 3, |_| 255);
            assert_eq!(Pixels::from_dib(&solid.dib()).as_ref(), Some(&solid), "{width} wide");
            assert_eq!(Pixels::from_png(&solid.png().unwrap()).as_ref(), Some(&solid));
        }
        let glass = picture(9, 4, |n| (n * 5) as u8);
        assert_eq!(Pixels::from_png(&glass.png().unwrap()).as_ref(), Some(&glass));
    }

    #[test]
    fn what_shines_through_becomes_white() {
        let glass = Pixels { width: 3, height: 1, rgba: vec![0, 0, 0, 0, 0, 0, 0, 128, 10, 20, 30, 255] };
        let paper = Pixels::from_dib(&glass.dib()).unwrap();
        assert_eq!(paper.rgba, [255, 255, 255, 255, 127, 127, 127, 255, 10, 20, 30, 255]);
    }

    #[test]
    fn every_usual_kind_of_windows_is_read() {
        let red_blue = [255, 0, 0, 255, 0, 0, 255, 255];
        // The first line first, and a fourth byte that means nothing.
        let plain = [header(2, -1, 32, 0), vec![0, 0, 255, 0, 255, 0, 0, 9]].concat();
        assert_eq!(Pixels::from_dib(&plain).unwrap().rgba, red_blue);
        // With masks after the header, in another order.
        let masks: Vec<u8> = [0xffu32, 0xff00, 0xff_0000].iter().flat_map(|mask| mask.to_le_bytes()).collect();
        let masked = [header(2, 1, 32, 3), masks, vec![255, 0, 0, 0, 0, 0, 255, 0]].concat();
        assert_eq!(Pixels::from_dib(&masked).unwrap().rgba, red_blue);
        // The long header has them inside.
        let mut long = [header(2, 1, 32, 3), vec![0; 84], vec![0, 0, 255, 0, 255, 0, 0, 0]].concat();
        long[0] = 124;
        long[40..52].copy_from_slice(&[0, 0, 255, 0, 0, 255, 0, 0, 255, 0, 0, 0]);
        assert_eq!(Pixels::from_dib(&long).unwrap().rgba, red_blue);
        // 15 bits.
        let small = [header(2, 1, 16, 0), 0x7c00u16.to_le_bytes().into(), 0x1fu16.to_le_bytes().into()].concat();
        assert_eq!(Pixels::from_dib(&small).unwrap().rgba, red_blue);
    }

    #[test]
    fn damaged_and_huge_ones_are_refused() {
        let good = picture(4, 4, |_| 255);
        let (dib, png_bytes) = (good.dib(), good.png().unwrap());
        for end in 0..dib.len() {
            assert_eq!(Pixels::from_dib(&dib[..end]), None);
        }
        for end in 0..png_bytes.len() {
            assert_eq!(Pixels::from_png(&png_bytes[..end]), None);
        }
        assert_eq!(png(&[&png_bytes[..], &[0; 9]].concat()), Some(&png_bytes[..]), "without what comes after it");
        for (width, height) in [(0, 1), (1, 0), (i32::MAX, 2), (8000, 8000), (-4, 4), (1, i32::MIN)] {
            assert_eq!(Pixels::from_dib(&[header(width, height, 32, 0), vec![0; 64]].concat()), None, "{width} x {height}");
        }
        for (bits, packed) in [(8, 0), (1, 0), (32, 1), (24, 3), (0, 0), (64, 0)] {
            assert_eq!(Pixels::from_dib(&[header(1, 1, bits, packed), vec![0; 64]].concat()), None, "{bits} {packed}");
        }
        let odd = [header(1, 1, 32, 3), vec![0; 12], vec![1; 4]].concat();
        assert_eq!(Pixels::from_dib(&odd), None, "masks without a bit");
        // It says that it is huge. Nothing is unpacked for that.
        let mut huge = png_bytes.clone();
        huge[16..24].copy_from_slice(&[0, 1, 0, 0, 0, 1, 0, 0]);
        assert_eq!(Pixels::from_png(&huge), None);
    }

    #[test]
    fn a_small_one_has_the_same_form_and_colours() {
        let half = |colour: [u8; 4]| colour.repeat(500);
        let screen = Pixels { width: 1000, height: 400, rgba: [half([200, 0, 0, 255]), half([0, 0, 100, 255])].concat().repeat(400) };
        let small = screen.within((100, 100));
        assert_eq!((small.width, small.height), (100, 40));
        assert_eq!((&small.rgba[..4], &small.rgba[396..400]), (&[200, 0, 0, 255][..], &[0, 0, 100, 255][..]));
        // One that fits already stays as it is, and a very thin one does not vanish.
        assert_eq!(picture(9, 4, |_| 255).within((100, 100)), picture(9, 4, |_| 255));
        let thin = picture(3000, 1, |_| 255).within((300, 300));
        assert_eq!((thin.width, thin.height, thin.rgba.len()), (300, 1, 1200));
    }

    #[test]
    fn a_large_screen_fits() {
        let screen = Pixels { width: 3840, height: 2160, rgba: [30, 60, 90, 255].repeat(3840 * 2160) };
        let png = screen.png().unwrap();
        assert!(png.len() < MAX_COPIED / 10, "{}", png.len());
        assert_eq!(Pixels::from_png(&png).unwrap(), screen);
    }
}
