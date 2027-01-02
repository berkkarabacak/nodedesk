//! Turning the guard on and off. This runs with the rights of an administrator, after an approval of Windows.

use crate::{driver, secret};
use crate::service::NAME;
use nodedesk_admin::{clear, level, person, ADMIN};
use nodedesk_night::glass::{program, SCREEN};
use nodedesk_night::talk::VERSION;
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{fs, io, thread};
use windows::core::{w, Owned, HSTRING};
use windows::Win32::System::Services::*;

/// How long Windows may take to end the service.
const PATIENCE: Duration = Duration::from_secs(10);

/// The people for whom it is on, by the names that Windows gives them.
pub fn people() -> Vec<String> {
    let list = list().and_then(|list| fs::read_to_string(list).ok()).unwrap_or_default();
    list.lines().filter(|line| is_person(line)).map(String::from).collect()
}

/// Where everything of the guard is. Only an administrator can change something there.
pub fn folder() -> Option<PathBuf> {
    Some(program()?.parent()?.into())
}

fn list() -> Option<PathBuf> {
    Some(program()?.with_file_name("people.txt"))
}

/// This gets into the rules of the door, so nothing else may be in it.
fn is_person(text: &str) -> bool {
    text.strip_prefix("S-1-").is_some_and(|rest| rest.split('-').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit())))
}

pub fn turn_on(person: &str) -> io::Result<()> {
    if !is_person(person) || level(std::process::id()).is_none_or(|level| level < ADMIN) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let program = program().ok_or(io::ErrorKind::NotFound)?;
    let folder = program.parent().ok_or(io::ErrorKind::NotFound)?;
    let mut people = people();
    people.retain(|one| one != person);
    stop()?;
    // Anew, so that nothing old or strange stays in it. Only what it keeps for somebody else does.
    if people.is_empty() {
        clear(folder)?;
    }
    people.push(person.into());
    fs::create_dir_all(folder)?;
    fs::copy(std::env::current_exe()?, &program)?;
    fs::write(program.with_file_name("version.txt"), VERSION.to_string())?;
    fs::write(program.with_file_name("people.txt"), people.join("\n"))?;
    // The lock screen works without it. Whoever needs the virtual screen finds out here why there is none.
    let problem = driver::set_up(folder).err().map(|error| error.to_string());
    fs::write(program.with_file_name(SCREEN), problem.unwrap_or_default())?;
    let made = make(&program);
    if made.is_err() {
        remove(folder).ok();
    }
    made
}

/// The same together with the part for programs that run as administrator, so that Windows asks only once. That part
/// lies beside this program.
pub fn turn_all_on(person: &str) -> io::Result<()> {
    if !is_person(person) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let admin = std::env::current_exe()?.with_file_name("nodedesk-admin.exe");
    let admin = std::process::Command::new(admin).args(["on", person]).status();
    turn_on(person)?;
    if admin?.success() { Ok(()) } else { Err(io::ErrorKind::Other.into()) }
}

/// NodeDesk is being uninstalled for the person this runs for. Asks Windows for the rights to remove what needs them,
/// once for everything.
pub fn leave() -> io::Result<()> {
    let person = person().ok_or(io::ErrorKind::NotFound)?;
    let words = format!("gone {person}");
    nodedesk_admin::run(&std::env::current_exe()?, &words).map_err(|_| io::ErrorKind::PermissionDenied.into())
}

/// The rest of [`leave`]. The approval may have come with the password of somebody else, so this says who is meant.
pub fn gone(person: &str) -> io::Result<()> {
    if !is_person(person) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let admin = nodedesk_admin::turn_off_for(person);
    turn_off(person)?;
    admin.map_err(|_| io::ErrorKind::Other.into())
}

/// It stays as long as it is on for somebody else.
pub fn turn_off(person: &str) -> io::Result<()> {
    let program = program().ok_or(io::ErrorKind::NotFound)?;
    let folder = program.parent().ok_or(io::ErrorKind::NotFound)?;
    let others: Vec<String> = people().into_iter().filter(|one| one != person).collect();
    if others.is_empty() {
        return remove(folder);
    }
    stop()?;
    let data = folder.join("data");
    if secret::owner(&data).is_some_and(|owner| owner == person) {
        clear(&data)?;
    }
    fs::write(program.with_file_name("people.txt"), others.join("\n"))?;
    start()
}

fn remove(folder: &Path) -> io::Result<()> {
    stop()?;
    // SAFETY: the handles are closed once.
    unsafe {
        let windows = Owned::new(OpenSCManagerW(None, None, SC_MANAGER_CONNECT)?);
        if let Ok(service) = OpenServiceW(*windows, NAME, DELETE).map(|service| Owned::new(service)) {
            DeleteService(*service)?;
        }
    }
    driver::remove();
    clear(folder)
}

const DELETE: u32 = 0x0001_0000;

fn make(program: &Path) -> io::Result<()> {
    let path = HSTRING::from(format!("\"{}\"", program.display()));
    // SAFETY: every text and structure lives until Windows has read it, and the handles are closed once.
    unsafe {
        let windows = Owned::new(OpenSCManagerW(None, None, SC_MANAGER_CONNECT | SC_MANAGER_CREATE_SERVICE)?);
        let access = SERVICE_CHANGE_CONFIG | SERVICE_START;
        let service = match OpenServiceW(*windows, NAME, access) {
            Ok(there) => Owned::new(there),
            Err(_) => Owned::new(CreateServiceW(
                *windows, NAME, w!("NodeDesk Guard"), access, SERVICE_WIN32_OWN_PROCESS, SERVICE_AUTO_START,
                SERVICE_ERROR_NORMAL, &path, None, None, None, None, None,
            )?),
        };
        let about = HSTRING::from("Lets your devices use this PC while it is locked. NodeDesk turns this on and off.");
        let about = SERVICE_DESCRIPTIONW { lpDescription: windows::core::PWSTR(about.as_ptr().cast_mut()) };
        ChangeServiceConfig2W(*service, SERVICE_CONFIG_DESCRIPTION, Some((&raw const about).cast()))?;
        let mut again = [SC_ACTION { Type: SC_ACTION_RESTART, Delay: 5000 }; 3];
        let failed = SERVICE_FAILURE_ACTIONSW {
            dwResetPeriod: 86_400,
            cActions: again.len() as u32,
            lpsaActions: again.as_mut_ptr(),
            ..Default::default()
        };
        ChangeServiceConfig2W(*service, SERVICE_CONFIG_FAILURE_ACTIONS, Some((&raw const failed).cast()))?;
    }
    start()
}

fn start() -> io::Result<()> {
    // SAFETY: the handles are closed once.
    unsafe {
        let windows = Owned::new(OpenSCManagerW(None, None, SC_MANAGER_CONNECT)?);
        let service = Owned::new(OpenServiceW(*windows, NAME, SERVICE_START)?);
        Ok(StartServiceW(*service, None)?)
    }
}

/// Waits until it has ended. Nothing happens if there is none.
fn stop() -> io::Result<()> {
    // SAFETY: the handles are closed once, and Windows fills in the state.
    unsafe {
        let windows = Owned::new(OpenSCManagerW(None, None, SC_MANAGER_CONNECT)?);
        let Ok(service) = OpenServiceW(*windows, NAME, SERVICE_STOP | SERVICE_QUERY_STATUS) else { return Ok(()) };
        let service = Owned::new(service);
        let mut state = SERVICE_STATUS::default();
        ControlService(*service, SERVICE_CONTROL_STOP, &mut state).ok();
        for _ in 0..PATIENCE.as_millis() / 100 {
            QueryServiceStatus(*service, &mut state)?;
            if state.dwCurrentState == SERVICE_STOPPED {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
    Err(io::ErrorKind::TimedOut.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_name_of_a_person_gets_into_the_rules() {
        assert!(is_person("S-1-5-21-1-2-3-1001"));
        for bad in ["", "S-1-", "S-1-5-", "WD", "S-1-5)(A;;GA;;;WD", "S-1-5-21-x", "s-1-5"] {
            assert!(!is_person(bad), "{bad}");
        }
    }

    #[test]
    fn without_the_rights_nothing_changes() {
        if level(std::process::id()).unwrap() < ADMIN {
            assert!(turn_on("S-1-5-21-1-2-3-1001").is_err());
        }
    }
}
