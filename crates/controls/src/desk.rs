//! The state of the PC.

use crate::win::Notice;
use std::sync::atomic::{AtomicI64, Ordering::SeqCst};
use std::sync::OnceLock;
use std::time::Duration;
use windows::core::GUID;
use windows::Win32::Foundation::{LocalFree, ERROR_ACCESS_DISABLED_BY_POLICY, HANDLE, HLOCAL};
use windows::Win32::System::Power::*;
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::System::SystemServices::{
    GUID_LIDCLOSE_ACTION, GUID_LIDSWITCH_STATE_CHANGE, GUID_SYSTEM_BUTTON_SUBGROUP,
};

/// The desktop on which Windows starts a screen saver. Every program may use it, and a key press ends it.
pub(crate) const SCREEN_SAVER: &str = "Screen-saver";

/// Windows shows its lock or permission screen, which other programs cannot see or control.
pub fn locked() -> bool {
    !matches!(input_desktop().as_deref(), Some("Default" | SCREEN_SAVER))
}

/// The name of the desktop that is shown now. `None` if only Windows may use it.
pub(crate) fn input_desktop() -> Option<String> {
    let mut name = [0u16; 64];
    // SAFETY: the size of `name` is given in bytes, and the desktop is closed exactly once.
    unsafe {
        let desktop = OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS).ok()?;
        let known = GetUserObjectInformationW(
            HANDLE(desktop.0),
            UOI_NAME,
            Some(name.as_mut_ptr().cast()),
            size_of_val(&name) as u32,
            None,
        );
        CloseDesktop(desktop).ok();
        known.ok()?;
    }
    String::from_utf16(name.split(|unit| *unit == 0).next()?).ok()
}

/// `None` if this PC has no lid.
pub fn lid_closed() -> Option<bool> {
    static OPEN: AtomicI64 = AtomicI64::new(-1);
    static ASKED: OnceLock<Notice> = OnceLock::new();
    if !has_lid() {
        return None;
    }
    ASKED.get_or_init(|| Notice::new(&GUID_LIDSWITCH_STATE_CHANGE, |open| OPEN.store(open.into(), SeqCst)));
    // The first answer comes a moment after the first question.
    for _ in 0..100 {
        match OPEN.load(SeqCst) {
            -1 => std::thread::sleep(Duration::from_millis(2)),
            open => return Some(open == 0),
        }
    }
    None
}

fn has_lid() -> bool {
    let mut able = SYSTEM_POWER_CAPABILITIES::default();
    // SAFETY: fills in the structure.
    unsafe { GetPwrCapabilities(&mut able) && able.LidPresent }
}

pub fn plugged_in() -> bool {
    let mut power = SYSTEM_POWER_STATUS::default();
    // SAFETY: fills in the structure. 0 means battery, 1 means plugged in, everything else means unknown.
    unsafe { GetSystemPowerStatus(&mut power) }.is_err() || power.ACLineStatus != 0
}

/// Plugged in, closing the lid still puts this PC to sleep. False without a lid.
pub fn lid_sleeps() -> bool {
    has_lid() && active_plan().and_then(|plan| lid_action(&plan)).is_ok_and(|action| action != NOTHING)
}

/// Makes Windows keep running with the lid closed while plugged in. Only after the person asked for it.
pub fn stay_on_with_lid_closed() -> Result<(), String> {
    let plan = active_plan().and_then(|plan| keep_running(&plan).map(|()| plan));
    // SAFETY: the plan exists. Windows notices the new value when the plan is chosen again.
    let done = plan.and_then(|plan| unsafe { PowerSetActiveScheme(None, Some(&plan)) }.ok());
    done.map_err(|error| {
        if error == ERROR_ACCESS_DISABLED_BY_POLICY.into() {
            "The administrator of this PC decides what happens when the lid is closed.".into()
        } else {
            "Windows did not allow this change. Open Control Panel, then Power Options, then \"Choose what closing \
             the lid does\", and pick \"Do nothing\" under \"Plugged in\"."
                .into()
        }
    })
}

/// The value of the lid setting that means "do nothing".
const NOTHING: u32 = 0;

fn active_plan() -> windows::core::Result<GUID> {
    let mut plan = std::ptr::null_mut();
    // SAFETY: Windows returns a copy that is freed once.
    unsafe {
        PowerGetActiveScheme(None, &mut plan).ok()?;
        let copy = *plan;
        LocalFree(Some(HLOCAL(plan.cast())));
        Ok(copy)
    }
}

/// What Windows does when the lid is closed while plugged in.
fn lid_action(plan: &GUID) -> windows::core::Result<u32> {
    let mut action = 0;
    // SAFETY: only reads a setting.
    unsafe {
        PowerReadACValueIndex(
            None,
            Some(plan),
            Some(&GUID_SYSTEM_BUTTON_SUBGROUP),
            Some(&GUID_LIDCLOSE_ACTION),
            &mut action,
        )
    }
    .ok()?;
    Ok(action)
}

fn keep_running(plan: &GUID) -> windows::core::Result<()> {
    // SAFETY: writes one number into this plan.
    unsafe {
        PowerWriteACValueIndex(None, plan, Some(&GUID_SYSTEM_BUTTON_SUBGROUP), Some(&GUID_LIDCLOSE_ACTION), NOTHING)
    }
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A power plan that is deleted again whatever happens.
    struct Plan(GUID);

    impl Drop for Plan {
        fn drop(&mut self) {
            // SAFETY: deletes the plan made below, which was never used.
            unsafe { PowerDeleteScheme(None, &self.0) }.ok().unwrap();
        }
    }

    #[test]
    #[ignore = "creates a power plan for a moment and deletes it again"]
    fn a_plan_can_be_told_to_ignore_the_lid() {
        let active = active_plan().unwrap();
        let before = lid_action(&active);
        // SAFETY: Windows returns the name of the new plan, which is freed once.
        let copy = unsafe {
            let mut copy = std::ptr::null_mut();
            PowerDuplicateScheme(None, &active, &mut copy).ok().unwrap();
            let plan = Plan(*copy);
            LocalFree(Some(HLOCAL(copy.cast())));
            plan
        };
        let sleep = 1;
        // SAFETY: writes into the copy only.
        unsafe {
            PowerWriteACValueIndex(
                None,
                &copy.0,
                Some(&GUID_SYSTEM_BUTTON_SUBGROUP),
                Some(&GUID_LIDCLOSE_ACTION),
                sleep,
            )
        }
        .ok()
        .unwrap();
        assert_eq!(lid_action(&copy.0), Ok(sleep));
        keep_running(&copy.0).unwrap();
        assert_eq!(lid_action(&copy.0), Ok(NOTHING));
        assert_eq!((active_plan().unwrap(), lid_action(&active)), (active, before));
    }
}
