//! Which screens Windows has, and what is special about each.

use nodedesk_wire::Display;
use windows::core::{BOOL, PCWSTR};
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{LPARAM, LUID, RECT, TRUE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;

/// A screen as it is now. Two of these differ if the screen must be opened again.
#[derive(Debug, Clone, PartialEq)]
pub struct Monitor {
    pub handle: HMONITOR,
    pub size: (u32, u32),
    /// The graphics card it is connected to, if Windows says so.
    pub adapter: Option<LUID>,
    /// How bright white is, if the desktop has more than ordinary colours.
    pub white: Option<f32>,
}

/// All screens, the main one first.
pub fn all() -> Vec<Display> {
    let paths = paths();
    let mut all: Vec<Display> = active()
        .into_iter()
        .map(|a| Display {
            id: a.id,
            name: paths.iter().find(|p| p.device == a.device).and_then(Path::name).unwrap_or(format!("Screen {}", a.id)),
            width: a.size.0,
            height: a.size.1,
            primary: a.primary,
        })
        .collect();
    all.sort_by_key(|d| (!d.primary, d.id));
    number_twins(&mut all);
    all
}

/// Tells screens of the same model apart.
fn number_twins(all: &mut [Display]) {
    let names: Vec<String> = all.iter().map(|d| d.name.clone()).collect();
    for (i, display) in all.iter_mut().enumerate() {
        let before = names.iter().take(i).filter(|n| **n == display.name).count();
        if before > 0 {
            display.name = format!("{} ({})", display.name, before + 1);
        }
    }
}

pub fn find(id: u32) -> Option<Monitor> {
    let active = active().into_iter().find(|a| a.id == id)?;
    let path = paths().into_iter().find(|p| p.device == active.device);
    Some(Monitor {
        handle: active.handle,
        size: active.size,
        adapter: path.as_ref().map(|p| p.info.sourceInfo.adapterId),
        white: path.as_ref().and_then(Path::white),
    })
}

pub(super) type Device = [u16; 32];

/// A screen that is part of the desktop. The size is that of the picture on it.
struct Active {
    id: u32,
    handle: HMONITOR,
    device: Device,
    size: (u32, u32),
    primary: bool,
}

fn active() -> Vec<Active> {
    unsafe extern "system" fn add(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        (*(list.0 as *mut Vec<HMONITOR>)).push(monitor);
        TRUE
    }
    let mut handles: Vec<HMONITOR> = vec![];
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(add), LPARAM(&mut handles as *mut _ as isize)) };
    handles.into_iter().filter_map(describe).collect()
}

fn describe(handle: HMONITOR) -> Option<Active> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    unsafe {
        GetMonitorInfoW(handle, &mut info as *mut _ as *mut MONITORINFO).ok().ok()?;
        // The size in the answer above depends on the scaling of the program, this one does not.
        EnumDisplaySettingsW(PCWSTR(info.szDevice.as_ptr()), ENUM_CURRENT_SETTINGS, &mut mode).ok().ok()?;
    }
    Some(Active {
        id: text(&info.szDevice).strip_prefix(r"\\.\DISPLAY")?.parse().ok()?,
        handle,
        device: info.szDevice,
        size: (mode.dmPelsWidth, mode.dmPelsHeight),
        primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
    })
}

pub(super) fn text(wide: &[u16]) -> String {
    String::from_utf16_lossy(wide.split(|c| *c == 0).next().unwrap_or_default())
}

/// The way from a graphics card to a screen.
pub(super) struct Path {
    pub(super) device: Device,
    info: DISPLAYCONFIG_PATH_INFO,
}

pub(super) fn paths() -> Vec<Path> {
    let mut paths = vec![];
    // The arrangement can change between the two questions.
    for _ in 0..3 {
        let (mut path_count, mut mode_count) = (0, 0);
        if unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count) }.is_err() {
            return vec![];
        }
        paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        let answer = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                None,
            )
        };
        paths.truncate(path_count as usize);
        if answer.is_ok() {
            break;
        }
        paths.clear();
    }
    let path = |info: DISPLAYCONFIG_PATH_INFO| {
        let source = (info.sourceInfo.adapterId, info.sourceInfo.id);
        let mut name = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
        ask(&mut name, |n| &mut n.header, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, source)
            .then_some(Path { device: name.viewGdiDeviceName, info })
    };
    paths.into_iter().filter_map(path).collect()
}

/// Asks Windows for one fact about a screen. `header` is the first field of `question`.
pub(super) fn ask<T>(
    question: &mut T,
    header: fn(&mut T) -> &mut DISPLAYCONFIG_DEVICE_INFO_HEADER,
    kind: DISPLAYCONFIG_DEVICE_INFO_TYPE,
    (adapter, id): (LUID, u32),
) -> bool {
    *header(question) =
        DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: kind, size: size_of::<T>() as u32, adapterId: adapter, id };
    unsafe { DisplayConfigGetDeviceInfo(question as *mut T as *mut DISPLAYCONFIG_DEVICE_INFO_HEADER) == 0 }
}

impl Path {
    pub(super) fn target(&self) -> (LUID, u32) {
        (self.info.targetInfo.adapterId, self.info.targetInfo.id)
    }

    fn name(&self) -> Option<String> {
        let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
        if !ask(&mut target, |t| &mut t.header, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, self.target()) {
            return None;
        }
        const BUILT_IN: [DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY; 4] = [
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL,
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS,
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED,
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED,
        ];
        if BUILT_IN.contains(&target.outputTechnology) {
            return Some("Built-in screen".into());
        }
        let name = text(&target.monitorFriendlyDeviceName).trim().to_string();
        (!name.is_empty()).then_some(name)
    }

    /// Windows works with bright and wide colours on this screen if this is set.
    /// Ordinary white then has this value, with 1 for the 80 nits of an ordinary screen.
    fn white(&self) -> Option<f32> {
        let mut colours = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO::default();
        let known = ask(&mut colours, |c| &mut c.header, DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO, self.target());
        const ENABLED: u32 = 1 << 1;
        if !known || unsafe { colours.Anonymous.value } & ENABLED == 0 {
            return None;
        }
        let mut level = DISPLAYCONFIG_SDR_WHITE_LEVEL::default();
        let known = ask(&mut level, |l| &mut l.header, DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL, self.target());
        Some(if known && level.SDRWhiteLevel > 0 { level.SDRWhiteLevel as f32 / 1000.0 } else { 1.0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screens_of_the_same_model_get_numbers() {
        let screen = |id, name: &str| Display { id, name: name.into(), width: 1, height: 1, primary: false };
        let mut all = vec![screen(1, "Built-in screen"), screen(2, "Model A"), screen(3, "Model A"), screen(4, "Model A")];
        number_twins(&mut all);
        let names: Vec<_> = all.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["Built-in screen", "Model A", "Model A (2)", "Model A (3)"]);
    }
}
