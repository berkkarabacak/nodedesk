//! A small picture of what is in a file, as the Explorer shows it: photos, films, PDF files.

use crate::picture::Pixels;
use std::os::windows::fs::MetadataExt;
use std::path::Path;
use windows::core::HSTRING;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_THUMBNAILONLY};

/// The file is only in the cloud. Looking into it would load it.
const ELSEWHERE: u32 = 0x1000 | 0x4_0000 | 0x40_0000;

/// As PNG, not larger than this. `None` if Windows has none for this kind of file. It can take a moment.
pub fn preview(path: &Path, limit: (u32, u32)) -> Option<Vec<u8>> {
    let about = path.metadata().ok()?;
    if !about.is_file() || about.file_attributes() & ELSEWHERE != 0 {
        return None;
    }
    // SAFETY: what was begun on this thread ends on it, after everything that needs it.
    unsafe {
        let begun = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok();
        let pixels = image(path, limit);
        if begun {
            CoUninitialize();
        }
        pixels?.within(limit).png()
    }
}

/// # Safety
/// COM is there on this thread.
unsafe fn image(path: &Path, (width, height): (u32, u32)) -> Option<Pixels> {
    let factory: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
    let bitmap = factory.GetImage(SIZE { cx: width as i32, cy: height as i32 }, SIIGBF_THUMBNAILONLY).ok()?;
    let pixels = pixels(bitmap);
    _ = DeleteObject(bitmap.into());
    pixels
}

/// # Safety
/// It is a bitmap that nobody else changes.
unsafe fn pixels(bitmap: HBITMAP) -> Option<Pixels> {
    const HEAD: usize = size_of::<BITMAPINFOHEADER>();
    let mut about = BITMAP::default();
    if GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some((&raw mut about).cast())) == 0 {
        return None;
    }
    let (wide, high) = (usize::try_from(about.bmWidth).ok()?, usize::try_from(about.bmHeight).ok()?);
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: HEAD as u32, biWidth: about.bmWidth, biHeight: about.bmHeight, biPlanes: 1, biBitCount: 24, ..Default::default()
        },
        ..Default::default()
    };
    let mut all = vec![0u8; HEAD + (wide * 3).next_multiple_of(4) * high];
    let screen = GetDC(None);
    let lines = GetDIBits(screen, bitmap, 0, high as u32, Some(all[HEAD..].as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
    ReleaseDC(None, screen);
    // The size of the packed form is not needed, and Windows may have filled in more than the picture says about itself.
    let numbers = [HEAD as u32, about.bmWidth as u32, about.bmHeight as u32, 24 << 16 | 1, 0, 0, 0, 0, 0, 0];
    all[..HEAD].copy_from_slice(&numbers.map(u32::to_le_bytes).concat());
    (lines as usize == high).then(|| Pixels::from_dib(&all)).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_has_one_and_a_text_and_a_folder_have_none() {
        let folder = std::env::temp_dir().join(format!("nodedesk-preview-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut dib: Vec<u8> = [40u32, 400, 200, 24 << 16 | 1, 0, 0, 0, 0, 0, 0].iter().flat_map(|n| n.to_le_bytes()).collect();
        dib.extend([200, 100, 50].repeat(400 * 200));
        std::fs::write(folder.join("a.png"), Pixels::from_dib(&dib).unwrap().png().unwrap()).unwrap();
        std::fs::write(folder.join("a.txt"), "Hello").unwrap();
        let png = preview(&folder.join("a.png"), (100, 100)).unwrap();
        let (width, height) = crate::picture::size(&png).unwrap();
        assert!(width == 100 && (45..=55).contains(&height), "{width} x {height}");
        assert_eq!(preview(&folder.join("a.txt"), (100, 100)), None);
        assert_eq!(preview(&folder, (100, 100)), None);
        assert_eq!(preview(&folder.join("gone.png"), (100, 100)), None);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
