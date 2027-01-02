//! The virtual screen of NodeDesk, see `driver/screen.cpp`. The guard makes it, and this arranges it.

use super::displays::{ask, paths, text};
use crate::Own;
use std::io;
use std::time::{Duration, Instant};
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{LUID, POINTL, WIN32_ERROR};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};

/// How the driver introduces the screen to Windows: maker NDK, model 1.
const MODEL: &str = "#NDK0001#";
/// Two words of Windows that the library does not know.
const ACTIVE: u32 = 1;
const NO_MODE: u32 = u32::MAX;

/// How the screen of a laptop is connected.
const BUILT_IN: [DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY; 4] = [
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED,
];
/// Even the quickest monitor needs longer for so many pictures.
const PICTURES: u32 = 3;
const AT_ONCE: Duration = Duration::from_millis(2);

type Paths = (Vec<DISPLAYCONFIG_PATH_INFO>, Vec<DISPLAYCONFIG_MODE_INFO>);

pub fn own() -> io::Result<Own> {
    let (active, _) = query(QDC_ONLY_ACTIVE_PATHS)?;
    Ok(match active.iter().filter(|path| is_own(path)).count() {
        1 if active.len() == 1 => Own::Alone,
        0 if !query(QDC_ALL_PATHS)?.0.iter().any(is_own) => Own::Missing,
        _ => Own::Beside,
    })
}

/// Makes it the only screen of the desktop. Windows does not remember this: as soon as the screen is gone, everything is
/// arranged as before.
pub fn alone() -> io::Result<()> {
    if let Ok((paths, modes)) = query(QDC_ONLY_ACTIVE_PATHS) {
        if let Some(path) = paths.iter().find(|path| is_own(path)) {
            return apply(&mut [*path], &mut moved(path, modes));
        }
    }
    // Windows did not add it to the desktop by itself.
    let (paths, _) = query(QDC_ALL_PATHS)?;
    let mut path = *paths.iter().find(|path| is_own(path)).ok_or(io::ErrorKind::NotFound)?;
    path.flags |= ACTIVE;
    path.sourceInfo.Anonymous.modeInfoIdx = NO_MODE;
    path.targetInfo.Anonymous.modeInfoIdx = NO_MODE;
    apply(&mut [path], &mut [])
}

/// The only screen of a desktop has to begin at its corner.
fn moved(path: &DISPLAYCONFIG_PATH_INFO, mut modes: Vec<DISPLAYCONFIG_MODE_INFO>) -> Vec<DISPLAYCONFIG_MODE_INFO> {
    // SAFETY: both readings of the number are valid, and Windows says which kind of mode each one is.
    unsafe {
        if let Some(mode) = modes.get_mut(path.sourceInfo.Anonymous.modeInfoIdx as usize) {
            if mode.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE {
                mode.Anonymous.sourceMode.position = POINTL::default();
            }
        }
    }
    modes
}

fn apply(paths: &mut [DISPLAYCONFIG_PATH_INFO], modes: &mut [DISPLAYCONFIG_MODE_INFO]) -> io::Result<()> {
    let how = SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES;
    let modes = (!modes.is_empty()).then_some(&*modes);
    // SAFETY: Windows only reads both lists.
    let answer = unsafe { SetDisplayConfig(Some(paths), modes, how) };
    Ok(WIN32_ERROR(answer as u32).ok()?)
}

fn query(what: QUERY_DISPLAY_CONFIG_FLAGS) -> io::Result<Paths> {
    let mut problem = WIN32_ERROR(0);
    // The arrangement can change between the two questions.
    for _ in 0..3 {
        let (mut path_count, mut mode_count) = (0, 0);
        // SAFETY: Windows fills in no more than there is room for.
        unsafe {
            GetDisplayConfigBufferSizes(what, &mut path_count, &mut mode_count).ok()?;
            // Without any screen the next question would be an error.
            if path_count == 0 {
                return Ok(Paths::default());
            }
            let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
            let (to_paths, to_modes) = (paths.as_mut_ptr(), modes.as_mut_ptr());
            problem = QueryDisplayConfig(what, &mut path_count, to_paths, &mut mode_count, to_modes, None);
            if problem.is_ok() {
                paths.truncate(path_count as usize);
                modes.truncate(mode_count as usize);
                return Ok((paths, modes));
            }
        }
    }
    Err(problem.ok().err().map_or(io::ErrorKind::Other.into(), io::Error::from))
}

fn is_own(path: &DISPLAYCONFIG_PATH_INFO) -> bool {
    path.targetInfo.targetAvailable.as_bool() && is_own_target((path.targetInfo.adapterId, path.targetInfo.id))
}

pub(super) fn is_own_target(target: (LUID, u32)) -> bool {
    let mut name = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
    ask(&mut name, |n| &mut n.header, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, target)
        && text(&name.monitorDevicePath).contains(MODEL)
}

/// How many monitors are plugged in, also those that are off or not part of the desktop. The screen of the laptop itself
/// does not count, and neither does the virtual one.
pub fn monitors() -> usize {
    let all = query(QDC_ALL_PATHS).map(|(paths, _)| paths).unwrap_or_default();
    let mut there: Vec<_> = all
        .iter()
        .filter(|path| path.targetInfo.targetAvailable.as_bool() && !is_own(path) && !BUILT_IN.contains(&path.targetInfo.outputTechnology))
        .map(|path| (path.targetInfo.adapterId.HighPart, path.targetInfo.adapterId.LowPart, path.targetInfo.id))
        .collect();
    there.sort_unstable();
    there.dedup();
    there.len()
}

/// Whether another screen than that one is lit. Windows waits for the next picture of a monitor. If the monitor is off or
/// was unplugged behind a closed lid, it does not wait at all.
pub fn lit() -> bool {
    let own: Vec<_> = paths().iter().filter(|path| is_own_target(path.target())).map(|path| path.device).collect();
    // SAFETY: only asks. Every object is released when it is dropped.
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else { return true };
        let cards = (0..).map_while(|card| factory.EnumAdapters(card).ok());
        let mut screens = cards.flat_map(|card| (0..).map_while(move |screen| card.EnumOutputs(screen).ok()));
        screens.any(|screen| {
            let Ok(about) = screen.GetDesc() else { return false };
            if !about.AttachedToDesktop.as_bool() || own.contains(&about.DeviceName) {
                return false;
            }
            let begun = Instant::now();
            // If Windows does not say it, the screen counts as lit, and everything stays as it is.
            (0..PICTURES).any(|_| screen.WaitForVBlank().is_err()) || begun.elapsed() > AT_ONCE
        })
    }
}
