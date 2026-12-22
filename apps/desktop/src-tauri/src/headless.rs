//! Windows host display recovery. A Windows driver package alone is not a
//! display. Only an attached output with a current mode counts as active.

use serde::Serialize;

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct HeadlessStatus {
    pub supported: bool,
    pub vdd_installed: bool,
    pub virtual_active: bool,
    pub display_count: u32,
    pub recovery_error: Option<String>,
}

#[cfg(any(windows, test))]
impl HeadlessStatus {
    fn should_activate(&self) -> bool {
        self.display_count == 0 && self.vdd_installed && !self.virtual_active
    }
}

#[cfg(not(windows))]
pub fn status() -> HeadlessStatus {
    HeadlessStatus::default()
}

#[cfg(windows)]
pub use windows::{start_monitor, status};

#[cfg(windows)]
mod windows {
    use super::HeadlessStatus;
    use crate::state::AppState;
    use std::mem::size_of;
    use std::ptr::null;
    use std::sync::Mutex;
    use std::time::Duration;
    use tauri::Manager;
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::System::Power::*;

    static RECOVERY_ERROR: Mutex<Option<String>> = Mutex::new(None);

    fn name(buf: &[u16]) -> String {
        let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    }

    fn mode(device: &[u16; 32], index: u32) -> Option<DEVMODEW> {
        let mut mode = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        // SAFETY: DeviceName is a terminated Win32 buffer, dmSize matches the output.
        let ok = unsafe { EnumDisplaySettingsW(device.as_ptr(), index, &mut mode) };
        (ok != 0 && mode.dmPelsWidth > 0 && mode.dmPelsHeight > 0).then_some(mode)
    }

    fn inspect() -> (HeadlessStatus, Option<[u16; 32]>) {
        let mut status = HeadlessStatus { supported: true, ..Default::default() };
        let mut inactive = None;
        for index in 0.. {
            let mut device = DISPLAY_DEVICEW {
                cb: size_of::<DISPLAY_DEVICEW>() as u32,
                ..Default::default()
            };
            // SAFETY: null enumerates adapters, cb matches the allocated structure.
            if unsafe { EnumDisplayDevicesW(null(), index, &mut device, 0) } == 0 {
                break;
            }
            if device.StateFlags & DISPLAY_DEVICE_MIRRORING_DRIVER != 0 {
                continue;
            }
            let virtual_output = name(&device.DeviceString).eq_ignore_ascii_case("Virtual Display Driver")
                || name(&device.DeviceID).to_ascii_lowercase().starts_with(r"root\mttvdd");
            let active = device.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP != 0
                && mode(&device.DeviceName, ENUM_CURRENT_SETTINGS).is_some();
            status.display_count += u32::from(active);
            if virtual_output {
                status.vdd_installed = true;
                status.virtual_active |= active;
                if !active {
                    inactive = Some(device.DeviceName);
                }
            }
        }
        (status, inactive)
    }

    pub fn status() -> HeadlessStatus {
        let (mut status, _) = inspect();
        if status.display_count == 0 {
            status.recovery_error = RECOVERY_ERROR.lock().ok().and_then(|last| last.clone());
        }
        status
    }

    fn activate(device: &[u16; 32]) -> Result<(), String> {
        let mut desired = mode(device, ENUM_REGISTRY_SETTINGS)
            .or_else(|| mode(device, 0))
            .ok_or("Virtual display has no usable modes. Check Virtual Driver Control.")?;
        desired.dmFields = DM_POSITION | DM_PELSWIDTH | DM_PELSHEIGHT;
        desired.Anonymous1.Anonymous2.dmPosition = Default::default();
        for flags in [CDS_TEST, 0] {
            // Recheck after the test in case a physical display just came back.
            let (current, candidate) = inspect();
            if !current.should_activate() || candidate.as_ref() != Some(device) {
                return Ok(());
            }
            // SAFETY: local, validated VDD name and driver-reported mode. No registry update.
            let result = unsafe {
                ChangeDisplaySettingsExW(device.as_ptr(), &desired, std::ptr::null_mut(), flags, null())
            };
            if result != DISP_CHANGE_SUCCESSFUL {
                return Err(format!("Windows rejected virtual display activation ({result})."));
            }
        }
        std::thread::sleep(Duration::from_millis(900));
        if inspect().0.display_count == 0 {
            return Err("Virtual display is still inactive. Check Windows Display settings.".into());
        }
        Ok(())
    }

    fn plugged_in() -> bool {
        let mut power = SYSTEM_POWER_STATUS::default();
        // SAFETY: power is a writable SYSTEM_POWER_STATUS.
        unsafe { GetSystemPowerStatus(&mut power) != 0 && power.ACLineStatus == 1 }
    }

    pub fn start_monitor(app: tauri::AppHandle) {
        // Execution state belongs to the calling OS thread. Keep it on one
        // thread and clear it on battery power or when the option is disabled.
        std::thread::spawn(move || {
            let mut awake = false;
            let mut missing = 0;
            loop {
                let state = app.state::<AppState>();
                let enabled = state.settings.read().is_ok_and(|s| {
                    s.auto_headless && (!s.personal_host.is_empty()
                        || (s.onboarded && matches!(s.mode.as_str(), "host" | "both")))
                });
                let keep_awake = enabled && plugged_in();
                if awake != keep_awake {
                    let flags = if keep_awake { ES_CONTINUOUS | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS };
                    // SAFETY: sets only this thread's idle-sleep request.
                    if unsafe { SetThreadExecutionState(flags) } != 0 {
                        awake = keep_awake;
                    }
                }
                let mut retry = false;
                if enabled {
                    let (status, candidate) = inspect();
                    if let Some(device) = candidate.filter(|_| status.should_activate()) {
                        missing += 1;
                        if missing >= 2 {
                            let result = activate(&device);
                            retry = result.is_err();
                            if let Ok(mut last) = RECOVERY_ERROR.lock() {
                                *last = result.err();
                            }
                            missing = 0;
                        }
                    } else {
                        missing = 0;
                    }
                } else {
                    missing = 0;
                }
                std::thread::sleep(Duration::from_secs(if retry { 15 } else { 2 }));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_recover_an_inactive_virtual_adapter_without_an_active_display() {
        let mut status = HeadlessStatus::default();
        assert!(!status.should_activate());
        status.vdd_installed = true;
        assert!(status.should_activate());
        status.display_count = 1;
        assert!(!status.should_activate());
        status.virtual_active = true;
        assert!(!status.should_activate());
    }
}
