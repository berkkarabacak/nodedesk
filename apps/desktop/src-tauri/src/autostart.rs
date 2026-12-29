//! Starts NodeDesk with Windows, without its window.

use crate::home::Home;
use crate::log;
use std::io::{ErrorKind, Result};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

/// Tells NodeDesk to keep its window closed.
pub const QUIET: &str = "--background";
const NAME: &str = "NodeDesk";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Here Windows notes what the person turned off in the Task Manager.
const SWITCHES: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

/// Tests and unfinished builds leave Windows alone.
pub fn real(home: &Home) -> bool {
    !home.test && !cfg!(debug_assertions)
}

/// A new installation starts with Windows.
fn wanted(home: &Home) -> bool {
    home.settings().start_with_windows.unwrap_or(true)
}

/// Puts the entry in order. Version 1 left one without [`QUIET`], and
/// NodeDesk may have moved to another folder.
pub fn begin(home: &Home) {
    if !real(home) {
        return;
    }
    let user = RegKey::predef(HKEY_CURRENT_USER);
    if home.unsure {
        log::say("The settings could not be read");
        // The entry still shows what the person wanted.
        let on = exists(&user);
        home.change(|settings| settings.start_with_windows = Some(on)).ok();
    }
    if let Err(error) = write(&user, wanted(home)) {
        log::say(&format!("The entry for starting with Windows could not be written: {error}"));
    }
}

pub fn is_on(home: &Home) -> bool {
    wanted(home) && !(real(home) && switched_off(&RegKey::predef(HKEY_CURRENT_USER)))
}

pub fn set(home: &Home, on: bool) -> Result<()> {
    if real(home) {
        let user = RegKey::predef(HKEY_CURRENT_USER);
        write(&user, on)?;
        if on && switched_off(&user) {
            user.create_subkey(SWITCHES)?.0.delete_value(NAME)?;
        }
    }
    home.change(|settings| settings.start_with_windows = Some(on))
}

fn exists(user: &RegKey) -> bool {
    user.open_subkey(RUN).is_ok_and(|run| run.get_raw_value(NAME).is_ok())
}

fn write(user: &RegKey, on: bool) -> Result<()> {
    let (run, _) = user.create_subkey(RUN)?;
    if on {
        return run.set_value(NAME, &format!("\"{}\" {QUIET}", std::env::current_exe()?.display()));
    }
    match run.delete_value(NAME) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// An odd first byte means off.
fn switched_off(user: &RegKey) -> bool {
    let switch = user.open_subkey(SWITCHES).and_then(|key| key.get_raw_value(NAME));
    switch.is_ok_and(|value| value.bytes.first().is_some_and(|first| first % 2 == 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use winreg::enums::REG_BINARY;
    use winreg::RegValue;

    #[test]
    fn the_entry_follows_the_switch_and_replaces_that_of_version_1() {
        // A place of its own stands in for the settings of the person.
        let real_user = RegKey::predef(HKEY_CURRENT_USER);
        let place = format!(r"Software\nodedesk-test-{}", std::process::id());
        let (user, _) = real_user.create_subkey(&place).unwrap();
        let entry = || user.open_subkey(RUN).and_then(|run| run.get_value::<String, _>(NAME));

        write(&user, false).unwrap();
        assert!(entry().is_err() && !exists(&user));
        let exe = std::env::current_exe().unwrap();
        user.open_subkey_with_flags(RUN, winreg::enums::KEY_SET_VALUE)
            .and_then(|run| run.set_value(NAME, &exe.display().to_string()))
            .unwrap();
        assert!(exists(&user));
        write(&user, true).unwrap();
        assert_eq!(entry().unwrap(), format!("\"{}\" --background", exe.display()));

        assert!(!switched_off(&user));
        let (switches, _) = user.create_subkey(SWITCHES).unwrap();
        for (first, off) in [(2, false), (3, true), (6, false), (7, true)] {
            let bytes = [&[first][..], &[0; 11]].concat();
            switches.set_raw_value(NAME, &RegValue { bytes: bytes.into(), vtype: REG_BINARY }).unwrap();
            assert_eq!(switched_off(&user), off, "{first}");
        }

        write(&user, false).unwrap();
        assert!(entry().is_err());
        real_user.delete_subkey_all(&place).unwrap();
    }
}
