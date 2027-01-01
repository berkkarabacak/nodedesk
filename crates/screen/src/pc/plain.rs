//! Copies the pictures of one screen with the oldest way that Windows has. It is slower than the other one, but it
//! also works where the other one does not: on the lock screen, for a program that Windows itself has started.

use super::displays::Monitor;
use std::ffi::c_void;
use windows::core::{Error, Result};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Gdi::*;

pub struct Plain {
    screen: HDC,
    memory: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    /// The pixels of `bitmap`. It is as large as the screen and has four bytes for each.
    pixels: *const c_void,
    at: (i32, i32),
    size: (u32, u32),
    context: ID3D11DeviceContext,
    texture: ID3D11Texture2D,
}

impl Plain {
    pub fn start(device: &ID3D11Device, monitor: &Monitor) -> Result<Self> {
        let size = monitor.size;
        let (width, height) = (size.0.cast_signed(), size.1.cast_signed());
        let about = D3D11_TEXTURE2D_DESC {
            Width: size.0,
            Height: size.1,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0.cast_unsigned(),
            ..Default::default()
        };
        // From top to bottom, as the graphics card wants it.
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        // SAFETY: everything that is made here goes away in `drop`, or right here if something fails.
        unsafe {
            let mut place = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            GetMonitorInfoW(monitor.handle, &mut place).ok()?;
            let (mut texture, context) = (None, device.GetImmediateContext()?);
            device.CreateTexture2D(&about, None, Some(&mut texture))?;
            let texture = texture.ok_or_else(Error::from_thread)?;
            let screen = GetDC(None);
            let memory = CreateCompatibleDC(Some(screen));
            let mut pixels = std::ptr::null_mut();
            let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
            let bitmap = match CreateDIBSection(Some(memory), &info, DIB_RGB_COLORS, &mut pixels, None, 0) {
                Ok(bitmap) if !pixels.is_null() => bitmap,
                made => {
                    let _ = DeleteDC(memory);
                    ReleaseDC(None, screen);
                    return Err(made.err().unwrap_or_else(Error::from_thread));
                }
            };
            let before = SelectObject(memory, bitmap.into());
            let at = (place.rcMonitor.left, place.rcMonitor.top);
            Ok(Self { screen, memory, bitmap, before, pixels, at, size, context, texture })
        }
    }

    /// Copies what the screen shows now.
    pub fn copy(&self) -> Result<ID3D11Texture2D> {
        let (width, height) = (self.size.0.cast_signed(), self.size.1.cast_signed());
        // SAFETY: the bitmap is as large as the texture, and Windows has finished it after `GdiFlush`.
        unsafe {
            BitBlt(self.memory, 0, 0, width, height, Some(self.screen), self.at.0, self.at.1, SRCCOPY)?;
            let _ = GdiFlush();
            self.context.UpdateSubresource(&self.texture, 0, None, self.pixels, self.size.0 * 4, 0);
        }
        Ok(self.texture.clone())
    }
}

impl Drop for Plain {
    fn drop(&mut self) {
        // SAFETY: each was made in `start` and goes away once.
        unsafe {
            SelectObject(self.memory, self.before);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.memory);
            ReleaseDC(None, self.screen);
        }
    }
}
