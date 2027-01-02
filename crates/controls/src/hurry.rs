//! On a PC with a lot to do, pictures and clicks wait behind other programs, sometimes for a second.

use windows::Win32::System::Threading::{
    GetCurrentProcess, ProcessPowerThrottling, SetPriorityClass, SetProcessInformation, HIGH_PRIORITY_CLASS,
    NORMAL_PRIORITY_CLASS, PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
    PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION, PROCESS_POWER_THROTTLING_STATE,
};

/// While nobody sits at the PC, Windows runs programs without an open window with a small part of the speed to save
/// power. A device that connects then would have to wait. This says no to that for NodeDesk, which needs next to
/// nothing until somebody connects.
pub(crate) fn never_doze() {
    let power = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        // The second one: otherwise it also ignores that somebody needs precise timers, see `quick.rs`.
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
        StateMask: 0,
    };
    let size = size_of_val(&power) as u32;
    // SAFETY: changes only this process, and the size is that of the structure. Without it NodeDesk is only slower.
    let _ = unsafe {
        SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, (&raw const power).cast(), size)
    };
}

/// Whether NodeDesk goes before other programs. It needs little, so they hardly notice.
pub(crate) fn hurry(on: bool) {
    let class = if on { HIGH_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS };
    // SAFETY: changes only this process. Without it NodeDesk is only slower.
    let _ = unsafe { SetPriorityClass(GetCurrentProcess(), class) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Threading::{GetPriorityClass, GetProcessInformation};

    #[test]
    fn never_dozes_and_goes_first_only_for_as_long_as_it_was_asked_to() {
        // SAFETY: both read settings of this process, and the size is that of the structure.
        let class = || unsafe { GetPriorityClass(GetCurrentProcess()) };
        let decided = || unsafe {
            let mut power =
                PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ..Default::default() };
            let size = size_of_val(&power) as u32;
            GetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, (&raw mut power).cast(), size).unwrap();
            (power.ControlMask & PROCESS_POWER_THROTTLING_EXECUTION_SPEED != 0, power.StateMask)
        };
        never_doze();
        hurry(true);
        assert_eq!((class(), decided()), (HIGH_PRIORITY_CLASS.0, (true, 0)));
        hurry(false);
        assert_eq!((class(), decided()), (NORMAL_PRIORITY_CLASS.0, (true, 0)));
    }
}
