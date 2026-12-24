//! What several parts need from Windows.

use std::ffi::c_void;
use windows::core::{BOOL, GUID};
use windows::Win32::Foundation::{HANDLE, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW};
use windows::Win32::System::Power::{
    PowerSettingRegisterNotification, PowerSettingUnregisterNotification, DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS,
    HPOWERNOTIFY, POWERBROADCAST_SETTING,
};
use windows::Win32::UI::HiDpi::{
    SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::DEVICE_NOTIFY_CALLBACK;

/// While it lives, Windows tells this thread real pixels, whatever the rest of the program asked for.
pub struct RealPixels(DPI_AWARENESS_CONTEXT);

impl RealPixels {
    pub fn here() -> Self {
        // SAFETY: changes only how Windows counts pixels for this thread.
        Self(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) })
    }
}

impl Drop for RealPixels {
    fn drop(&mut self) {
        // SAFETY: the value came from Windows.
        unsafe { SetThreadDpiAwarenessContext(self.0) };
    }
}

/// Where a display is on the desktop, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Area {
    /// The pixel at a position from 0 to 65535: 0 is the first pixel and 65535 the last.
    pub fn pixel(&self, x: u16, y: u16) -> (i32, i32) {
        let along = |at: u16, size: i32| ((i64::from(at) * i64::from(size - 1) + 32_767) / 65_535) as i32;
        (self.x + along(x, self.width), self.y + along(y, self.height))
    }

    /// The other way round. `None` for a pixel outside.
    pub fn position(&self, (x, y): (i32, i32)) -> Option<(u16, u16)> {
        let along = |at: i32, size: i32| {
            let last = i64::from(size - 1).max(1);
            (0..size).contains(&at).then(|| ((i64::from(at) * 65_535 + last / 2) / last).min(65_535) as u16)
        };
        Some((along(x.saturating_sub(self.x), self.width)?, along(y.saturating_sub(self.y), self.height)?))
    }

    /// The nearest pixel inside.
    pub fn nearest(&self, (x, y): (i32, i32)) -> (i32, i32) {
        (x.clamp(self.x, self.x + self.width - 1), y.clamp(self.y, self.y + self.height - 1))
    }
}

/// A display by the number in its Windows name, `\\.\DISPLAYn`.
pub struct Screen {
    name: Vec<u16>,
    /// The handle from the last time, as a number so that this can move between threads.
    handle: isize,
}

impl Screen {
    pub fn new(id: u32) -> Self {
        Self { name: format!(r"\\.\DISPLAY{id}").encode_utf16().chain([0]).collect(), handle: 0 }
    }

    /// Always as it is now. `None` while there is no such display. Needs [`RealPixels`].
    pub fn area(&mut self) -> Option<Area> {
        if let Some(area) = self.area_of(HMONITOR(self.handle as _)) {
            return Some(area);
        }
        let (handle, area) = monitors().into_iter().find_map(|m| Some((m.0 as isize, self.area_of(m)?)))?;
        self.handle = handle;
        Some(area)
    }

    fn area_of(&self, monitor: HMONITOR) -> Option<Area> {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        // SAFETY: the size says how much may be written. Windows checks the handle.
        let known = unsafe { GetMonitorInfoW(monitor, &raw mut info.monitorInfo) }.as_bool();
        let RECT { left, top, right, bottom } = info.monitorInfo.rcMonitor;
        let area = Area { x: left, y: top, width: right - left, height: bottom - top };
        (known && info.szDevice.starts_with(&self.name) && area.width > 0 && area.height > 0).then_some(area)
    }
}

fn monitors() -> Vec<HMONITOR> {
    unsafe extern "system" fn note(monitor: HMONITOR, _: HDC, _: *mut RECT, all: LPARAM) -> BOOL {
        // SAFETY: `all` is the list below, which nobody else uses during the call.
        unsafe { (*(all.0 as *mut Vec<HMONITOR>)).push(monitor) };
        true.into()
    }
    let mut all: Vec<HMONITOR> = vec![];
    // SAFETY: `note` runs only during this call.
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(note), LPARAM(&raw mut all as isize)) };
    all
}

type Tell = Box<dyn Fn(u32) + Send + Sync>;

/// Tells the value of a power setting now and after every change, until it is dropped.
pub struct Notice(isize);

impl Notice {
    pub fn new(setting: &GUID, tell: impl Fn(u32) + Send + Sync + 'static) -> Self {
        // Never freed, because a last call may still be running when the notice ends.
        let tell: Tell = Box::new(tell);
        let tell = Box::into_raw(Box::new(tell));
        let how = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS { Callback: Some(notify), Context: tell.cast() };
        let mut handle = std::ptr::null_mut();
        // SAFETY: Windows copies `how`, and `tell` lives forever.
        let result = unsafe {
            PowerSettingRegisterNotification(
                setting,
                DEVICE_NOTIFY_CALLBACK,
                HANDLE((&raw const how).cast_mut().cast()),
                &mut handle,
            )
        };
        Self(if result.is_ok() { handle as isize } else { 0 })
    }
}

impl Drop for Notice {
    fn drop(&mut self) {
        if self.0 != 0 {
            // SAFETY: ends the notice that `new` began, once.
            let _ = unsafe { PowerSettingUnregisterNotification(HPOWERNOTIFY(self.0)) };
        }
    }
}

unsafe extern "system" fn notify(tell: *const c_void, _: u32, setting: *const c_void) -> u32 {
    // SAFETY: `tell` is the one from `Notice::new`. Windows says how many bytes the value has.
    unsafe {
        if let Some(setting) = setting.cast::<POWERBROADCAST_SETTING>().as_ref().filter(|s| s.DataLength == 4) {
            (*tell.cast::<Tell>())((&raw const setting.Data).cast::<u32>().read_unaligned());
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pixel_has_a_position_that_leads_back_to_it() {
        for (x, width) in [(0, 2880), (-1920, 1920), (5760, 1), (-7, 3), (0, 1366), (-15360, 15360)] {
            let area = Area { x, y: -x, width, height: width };
            for pixel in (x..x + width).map(|x| (x, x - area.x + area.y)) {
                let (px, py) = area.position(pixel).unwrap();
                assert_eq!(area.pixel(px, py), pixel, "{width}");
            }
            assert_eq!(area.pixel(0, 0), (area.x, area.y));
            assert_eq!(area.pixel(65535, 65535), (area.x + width - 1, area.y + width - 1));
        }
    }

    #[test]
    fn a_pixel_outside_has_no_position() {
        let area = Area { x: -1920, y: 100, width: 1920, height: 1080 };
        assert_eq!(area.position((0, 100)), None);
        assert_eq!(area.position((-1921, 100)), None);
        assert_eq!(area.position((-1920, 99)), None);
        assert_eq!(area.position((i32::MAX, i32::MIN)), None);
        assert_eq!(area.position((-1920, 100)), Some((0, 0)));
        assert_eq!(area.position((-1, 1179)), Some((65535, 65535)));
        assert_eq!(area.nearest((i32::MAX, i32::MIN)), (-1, 100));
    }

    #[test]
    fn a_display_that_does_not_exist_has_no_area() {
        let _pixels = RealPixels::here();
        assert_eq!(Screen::new(4711).area(), None);
    }
}
