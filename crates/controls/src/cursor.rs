//! Where the pointer is and what it looks like.

use crate::win::{RealPixels, Screen};
use data_encoding::BASE64;
use nodedesk_wire::ToViewer;
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub struct Watch {
    screen: Screen,
    /// What the viewer knows: the position, whether the pointer is shown, and its picture.
    told: Option<(u16, u16, bool)>,
    picture: Option<Picture>,
    /// The shape that was read last, and when.
    read: Option<(isize, Instant)>,
}

/// Bytes in the order red, green, blue, alpha.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Picture {
    width: usize,
    height: usize,
    hot: (usize, usize),
    rgba: Vec<u8>,
}

/// The longest side of a pointer that is read at all. The largest that Windows offers has 256 pixels.
const LARGEST: i32 = 1024;

impl Watch {
    pub fn new(display: u32) -> Self {
        Self { screen: Screen::new(display), told: None, picture: None, read: None }
    }

    pub fn show(&mut self, display: u32) {
        self.screen = Screen::new(display);
    }

    /// `Cursor` and `CursorShape` messages for what changed since the last call.
    pub fn look(&mut self) -> Vec<ToViewer> {
        let _pixels = RealPixels::here();
        let mut now = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
        // SAFETY: the size says how much may be written.
        if unsafe { GetCursorInfo(&mut now) }.is_err() {
            return vec![]; // the lock screen or a screen saver
        }
        let mut news = vec![];
        let position = self.screen.area().and_then(|area| area.position((now.ptScreenPos.x, now.ptScreenPos.y)));
        if let Some((x, y)) = position.filter(|_| is_shown(&now)) {
            news.extend(self.look_at_shape(now.hCursor));
            news.extend(self.tell(x, y, true));
        } else {
            let (x, y, _) = self.told.unwrap_or_default();
            news.extend(self.tell(x, y, false));
        }
        news
    }

    fn tell(&mut self, x: u16, y: u16, shown: bool) -> Option<ToViewer> {
        let known = self.told.replace((x, y, shown)) == Some((x, y, shown));
        (!known).then_some(ToViewer::Cursor { x, y, shown })
    }

    fn look_at_shape(&mut self, cursor: HCURSOR) -> Option<ToViewer> {
        let id = cursor.0 as isize;
        // Now and then again, because the size changes with the display and with the settings.
        if self.read.is_some_and(|(last, time)| last == id && time.elapsed() < Duration::from_secs(1)) {
            return None;
        }
        self.read = Some((id, Instant::now()));
        let picture = Picture::of(cursor).filter(|new| self.picture.as_ref() != Some(new))?;
        let Picture { width, height, hot: (hot_x, hot_y), .. } = picture;
        let rgba = BASE64.encode(&picture.rgba);
        self.picture = Some(picture);
        let [width, height, hot_x, hot_y] = [width, height, hot_x, hot_y].map(|n| n as u32);
        // A picture that does not fit into a message would end the connection.
        (rgba.len() < nodedesk_wire::MAX_MESSAGE - 1000).then_some(ToViewer::CursorShape {
            width,
            height,
            hot_x,
            hot_y,
            rgba,
        })
    }
}

fn is_shown(now: &CURSORINFO) -> bool {
    // SAFETY: reads a setting. A PC without a mouse hides the pointer, but the person with the viewer needs it.
    let no_mouse = || unsafe { GetSystemMetrics(SM_MOUSEPRESENT) } == 0;
    !now.hCursor.is_invalid() && (now.flags == CURSOR_SHOWING || no_mouse())
}

const BLACK: [u8; 4] = [0, 0, 0, 255];
const WHITE: [u8; 4] = [255; 4];

/// What a pixel of a pointer does to the screen.
#[derive(Clone, Copy, PartialEq)]
enum Dot {
    Clear,
    Color([u8; 4]),
    Invert,
}

impl Picture {
    fn of(cursor: HCURSOR) -> Option<Self> {
        let mut info = ICONINFO::default();
        // SAFETY: fills in the structure. The two bitmaps are ours then.
        unsafe { GetIconInfo(cursor.into(), &mut info) }.ok()?;
        let (mask, color) = (Bitmap(info.hbmMask), Bitmap(info.hbmColor));
        let (width, mask) = mask.pixels()?;
        let hot = (info.xHotspot as usize, info.yHotspot as usize);
        Some(match color.pixels() {
            Some((width, color)) => Self::draw(width, &color_dots(&color, &mask), hot),
            // Black and white: the upper half is the mask, and the lower half says what to invert.
            None => {
                let (keep, light) = mask.split_at(mask.len() / 2);
                Self::draw(width, &keep.iter().zip(light).map(|(k, l)| plain_dot(*k, *l)).collect::<Vec<_>>(), hot)
            }
        })
    }

    /// Without the empty space around it.
    fn draw(width: usize, dots: &[Dot], hot: (usize, usize)) -> Self {
        let height = dots.len() / width.max(1);
        // Everything below counts from one pixel further out, to have room for outlines.
        let dot = |x: usize, y: usize| {
            let inside = (1..=width).contains(&x) && (1..=height).contains(&y);
            inside.then(|| dots.get((y - 1) * width + x - 1)).flatten().copied().unwrap_or(Dot::Clear)
        };
        let near = |x: usize, y: usize| {
            let around = (y.saturating_sub(1)..=y + 1).flat_map(|y| (x.saturating_sub(1)..=x + 1).map(move |x| (x, y)));
            around.into_iter().any(|(x, y)| dot(x, y) == Dot::Invert)
        };
        // Black with a white outline can be seen on every background. If the pointer has black lines itself, then
        // the other way round.
        let (fill, edge) = if dots.contains(&Dot::Color(BLACK)) { (WHITE, BLACK) } else { (BLACK, WHITE) };
        let color = |x, y| match dot(x, y) {
            Dot::Color(color) => color,
            Dot::Invert => fill,
            Dot::Clear if near(x, y) => edge,
            Dot::Clear => [0; 4],
        };
        let hot = ((hot.0 + 1).min(width), (hot.1 + 1).min(height));
        let (mut left, mut top, mut right, mut bottom) = (hot.0, hot.1, hot.0, hot.1);
        for y in 0..height + 2 {
            for x in (0..width + 2).filter(|x| color(*x, y)[3] != 0) {
                (left, top, right, bottom) = (left.min(x), top.min(y), right.max(x), bottom.max(y));
            }
        }
        Self {
            width: right - left + 1,
            height: bottom - top + 1,
            hot: (hot.0 - left, hot.1 - top),
            rgba: (top..=bottom).flat_map(|y| (left..=right).flat_map(move |x| color(x, y))).collect(),
        }
    }
}

/// `color` has transparency, or else `mask` says what to keep of the screen.
fn color_dots(color: &[Pixel], mask: &[Pixel]) -> Vec<Dot> {
    let transparent = color.iter().any(|c| c[3] != 0);
    let masks = mask.iter().chain(std::iter::repeat(&[0; 4]));
    let dot = |([b, g, r, a], mask): (&Pixel, &Pixel)| match (transparent, mask[0] != 0) {
        (true, _) if *a == 0 => Dot::Clear,
        (true, _) => Dot::Color([*r, *g, *b, *a]),
        (false, false) => Dot::Color([*r, *g, *b, 255]),
        (false, true) if [*b, *g, *r] == [0; 3] => Dot::Clear,
        (false, true) => Dot::Invert,
    };
    color.iter().zip(masks).map(dot).collect()
}

fn plain_dot(keep: Pixel, light: Pixel) -> Dot {
    match (keep[0] != 0, light[0] != 0) {
        (false, true) => Dot::Color(WHITE),
        (false, false) => Dot::Color(BLACK),
        (true, true) => Dot::Invert,
        (true, false) => Dot::Clear,
    }
}

/// Blue, green, red, alpha.
type Pixel = [u8; 4];

/// Deleted when dropped.
struct Bitmap(HBITMAP);

impl Bitmap {
    /// The width and all pixels from the top.
    fn pixels(&self) -> Option<(usize, Vec<Pixel>)> {
        let mut size = BITMAP::default();
        // SAFETY: the size says how much may be written. Without a bitmap this fails.
        unsafe { GetObjectW(self.0.into(), size_of::<BITMAP>() as i32, Some((&raw mut size).cast())) };
        let (width, height) = (size.bmWidth, size.bmHeight);
        if !(1..=LARGEST).contains(&width) || !(1..=LARGEST * 2).contains(&height) {
            return None;
        }
        let mut pixels = vec![[0; 4]; (width * height) as usize];
        let mut format = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: `pixels` has room for all lines of 32-bit pixels.
        let lines = unsafe {
            let paper = CreateCompatibleDC(None);
            let lines = GetDIBits(
                paper,
                self.0,
                0,
                height as u32,
                Some(pixels.as_mut_ptr().cast()),
                &mut format,
                DIB_RGB_COLORS,
            );
            let _ = DeleteDC(paper);
            lines
        };
        (lines == height).then_some((width as usize, pixels))
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        // SAFETY: `GetIconInfo` made this bitmap for us. Black and white pointers have only one.
        let _ = unsafe { DeleteObject(self.0.into()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEEP: Pixel = [255, 255, 255, 0];
    const NONE: Pixel = [0; 4];

    /// `#` black, `.` clear, `o` white, `x` something else.
    fn rows(picture: &Picture) -> Vec<String> {
        let sign = |pixel: &[u8]| match pixel {
            [0, 0, 0, 255] => '#',
            [255, 255, 255, 255] => 'o',
            [_, _, _, 0] => '.',
            _ => 'x',
        };
        picture.rgba.chunks(picture.width * 4).map(|row| row.chunks(4).map(sign).collect()).collect()
    }

    #[test]
    fn inverting_pixels_get_an_outline() {
        // A line of three inverting pixels at the very top of a 3 by 4 pointer.
        let line = |x: usize| if x == 1 { Dot::Invert } else { Dot::Clear };
        let dots: Vec<_> = (0..12).map(|n| if n < 9 { line(n % 3) } else { Dot::Clear }).collect();
        let picture = Picture::draw(3, &dots, (1, 1));
        assert_eq!(rows(&picture), ["ooo", "o#o", "o#o", "o#o", "ooo"]);
        assert_eq!(picture.hot, (1, 2));
        // Inside black lines, black would not be seen on a dark background.
        let dots = [Dot::Color(BLACK), Dot::Invert, Dot::Color(BLACK)];
        assert_eq!(rows(&Picture::draw(3, &dots, (0, 0))), ["###", "#o#", "###"]);
    }

    #[test]
    fn empty_space_goes_but_the_hot_spot_stays_inside() {
        let dots: Vec<_> = (0..25).map(|n| if n == 12 { Dot::Color(BLACK) } else { Dot::Clear }).collect();
        assert_eq!(
            Picture::draw(5, &dots, (2, 2)),
            Picture { width: 1, height: 1, hot: (0, 0), rgba: vec![0, 0, 0, 255] }
        );
        let picture = Picture::draw(5, &dots, (4, 1));
        assert_eq!(rows(&picture), ["...", "#.."]);
        assert_eq!(picture.hot, (2, 0));
        // Nothing to see at all, and a hot spot that is nowhere.
        assert_eq!(
            Picture::draw(5, &[Dot::Clear; 25], (99, 99)),
            Picture { width: 1, height: 1, hot: (0, 0), rgba: vec![0; 4] }
        );
        assert_eq!(Picture::draw(0, &[], (0, 0)).rgba, [0; 4]);
    }

    #[test]
    fn colors_come_with_transparency_or_with_a_mask() {
        let faint = [10, 20, 30, 40];
        let dots = color_dots(&[faint, [9, 9, 9, 0], [1, 2, 3, 255]], &[KEEP; 3]);
        assert!(dots == [Dot::Color([30, 20, 10, 40]), Dot::Clear, Dot::Color([3, 2, 1, 255])]);
        let old = [[1, 2, 3, 0], NONE, NONE, [255, 255, 255, 0]];
        let dots = color_dots(&old, &[NONE, NONE, KEEP, KEEP]);
        assert!(dots == [Dot::Color([3, 2, 1, 255]), Dot::Color(BLACK), Dot::Clear, Dot::Invert]);
        let plain =
            [(NONE, NONE), (NONE, KEEP), (KEEP, NONE), (KEEP, KEEP)].map(|(keep, light)| plain_dot(keep, light));
        assert!(plain == [Dot::Color(BLACK), Dot::Color(WHITE), Dot::Clear, Dot::Invert]);
    }
}
