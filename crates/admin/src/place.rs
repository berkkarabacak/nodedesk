//! Where the program lies, and the task that starts it.

use crate::rights::{level, person, ADMIN};
use std::ffi::OsStr;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use std::{fs, io, thread};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::Shell::{FOLDERID_ProgramFiles, SHGetKnownFolderPath, KF_FLAG_DEFAULT};

/// Why this PC stayed as it was. The number is how the program ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// The person did not approve.
    Refused = 2,
    /// The account of this person is not one of an administrator.
    Account = 3,
    Other = 4,
}

/// Somebody has turned it on for the person this program runs for.
pub fn is_on() -> bool {
    person().is_some_and(|person| is_on_for(&person))
}

pub fn is_on_for(person: &str) -> bool {
    folder(person).is_some_and(|folder| folder.join("nodedesk-admin.exe").is_file())
}

/// Copies this program and makes the task. `wanted` is the person that asked. It is somebody else if the approval came
/// with the password of another account, and that one could not click in the windows of this one.
pub fn turn_on(wanted: &str) -> Result<(), Trouble> {
    let person = person().ok_or(Trouble::Other)?;
    if person != wanted || level(std::process::id()).is_none_or(|level| level < ADMIN) {
        return Err(Trouble::Account);
    }
    remove(&person).map_err(|_| Trouble::Other)?;
    let made = make(&person);
    if made.is_err() {
        remove(&person).ok();
    }
    made.map_err(|_| Trouble::Other)
}

pub fn turn_off() -> Result<(), Trouble> {
    turn_off_for(&person().ok_or(Trouble::Other)?)
}

/// The same for somebody else, whose name Windows gave. An approval may come with the password of another account.
pub fn turn_off_for(person: &str) -> Result<(), Trouble> {
    remove(person).map_err(|_| Trouble::Other)
}

/// Asks Windows to start the program with its rights.
pub fn start() -> bool {
    person().is_some_and(|person| tasks(["/Run", "/TN", &task(&person)]).is_ok())
}

/// `None` if Windows does not say where programs are.
pub fn program() -> Option<PathBuf> {
    Some(folder(&person()?)?.join("nodedesk-admin.exe"))
}

fn folder(person: &str) -> Option<PathBuf> {
    Some(programs()?.join("NodeDesk Admin").join(person))
}

/// Where Windows has its programs. Only an administrator can change something there.
pub fn programs() -> Option<PathBuf> {
    // The settings of the person could name another folder, so Windows itself is asked.
    // SAFETY: the text is copied before it goes away.
    unsafe {
        let text = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None::<HANDLE>).ok()?;
        let programs = text.to_string().ok();
        CoTaskMemFree(Some(text.0.cast()));
        Some(PathBuf::from(programs?))
    }
}

fn task(person: &str) -> String {
    format!("NodeDesk Admin {person}")
}

fn make(person: &str) -> io::Result<()> {
    let folder = folder(person).ok_or(io::ErrorKind::NotFound)?;
    fs::create_dir_all(&folder)?;
    let program = folder.join("nodedesk-admin.exe");
    fs::copy(std::env::current_exe()?, &program)?;
    // Here nobody else can change it before Windows reads it.
    let file = folder.join("task.xml");
    let text = describe(person, &program);
    fs::write(&file, text.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>())?;
    let task = task(person);
    let words = ["/Create".as_ref(), "/F".as_ref(), "/TN".as_ref(), task.as_ref(), "/XML".as_ref(), file.as_os_str()];
    let made = tasks::<6>(words);
    fs::remove_file(&file)?;
    made
}

/// What Windows should do, begun with the mark that such files have.
fn describe(person: &str, program: &Path) -> String {
    let program = program.display().to_string().replace('&', "&amp;").replace('<', "&lt;");
    // Only an administrator may change the task, and only this person may start it.
    format!(
        r#"{mark}<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Author>NodeDesk</Author>
    <Description>Lets your devices click and type in programs that run as administrator. NodeDesk starts this while one of them is connected.</Description>
    <SecurityDescriptor>D:P(A;;FA;;;BA)(A;;FA;;;SY)(A;;FRFX;;;{person})</SecurityDescriptor>
  </RegistrationInfo>
  <Principals>
    <Principal id="Author"><UserId>{person}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>{program}</Command></Exec></Actions>
</Task>
"#,
        mark = '\u{feff}'
    )
}

fn remove(person: &str) -> io::Result<()> {
    // Both fail if there is none.
    tasks(["/End", "/TN", &task(person)]).ok();
    tasks(["/Delete", "/F", "/TN", &task(person)]).ok();
    let folder = folder(person).ok_or(io::ErrorKind::NotFound)?;
    clear(&folder)?;
    // Stays if somebody else on this PC uses it.
    folder.parent().map(fs::remove_dir);
    Ok(())
}

/// Removes the folder with everything in it, if it is there.
pub fn clear(folder: &Path) -> io::Result<()> {
    let mut tries = 0;
    while let Err(error) = fs::remove_dir_all(folder) {
        if error.kind() == io::ErrorKind::NotFound {
            break;
        }
        // A program that was just ended lets go of its file a moment later.
        tries += 1;
        if tries == 50 {
            return Err(error);
        }
        thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

fn tasks<const N: usize>(words: [impl AsRef<OsStr>; N]) -> io::Result<()> {
    let mut path = [0u16; 260];
    // SAFETY: writes at most as much as there is room for.
    let length = unsafe { GetSystemDirectoryW(Some(&mut path)) } as usize;
    let system = path.get(..length).filter(|path| !path.is_empty()).ok_or(io::ErrorKind::NotFound)?;
    let done = Command::new(PathBuf::from(String::from_utf16_lossy(system)).join("schtasks.exe"))
        .args(words)
        .creation_flags(CREATE_NO_WINDOW.0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if done.success() { Ok(()) } else { Err(io::ErrorKind::Other.into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_task_is_for_one_person_and_starts_one_file() {
        let text = describe("S-1-5-21-7", Path::new(r"C:\Programs & more\nodedesk-admin.exe"));
        assert!(text.starts_with("\u{feff}<?xml"));
        assert!(text.contains(r"<Command>C:\Programs &amp; more\nodedesk-admin.exe</Command>"));
        assert_eq!(text.matches("S-1-5-21-7").count(), 2);
        assert!(!text.contains("<Triggers>"), "only NodeDesk starts it");
    }

    #[test]
    fn nobody_else_can_be_given_the_rights() {
        // Also what happens after an approval with the password of another account. Nothing was changed before.
        assert_eq!(turn_on("S-1-5-21-1-2-3-4"), Err(Trouble::Account));
    }

    #[test]
    fn it_lies_where_only_an_administrator_can_change_it() {
        let program = program().unwrap();
        assert!(program.starts_with(std::env::var("ProgramFiles").unwrap()), "{}", program.display());
    }
}
