//! NodeDesk's side: the lock screen as a screen like the others, and hands for it.

use crate::talk::{self, hear, hear_picture, say, Answer, Ask, Hello, VERSION};
use nodedesk_screen::{Encoded, ScreenError};
use nodedesk_wire::{Display, Input, ToViewer};
use serde::Serialize;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::time::Duration;
use windows::core::{Owned, PWSTR};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{FILE_GENERIC_READ, FILE_WRITE_DATA, SECURITY_IDENTIFICATION};
use windows::Win32::System::Pipes::GetNamedPipeServerProcessId;
use windows::Win32::System::Threading::*;

/// To the guard, see [`reach`].
pub type Way = File;

/// Where the guard lies. Only an administrator can change something there.
pub fn program() -> Option<PathBuf> {
    Some(nodedesk_admin::programs()?.join("NodeDesk Guard").join("nodedesk-guard.exe"))
}

/// The person of this program has turned the guard on at this PC, and it speaks the same language.
pub fn is_on() -> bool {
    knows() && read("version.txt").is_some_and(|version| version.trim() == VERSION.to_string())
}

/// The same, also if the guard is too old.
pub fn knows() -> bool {
    let person = nodedesk_admin::person();
    person.is_some_and(|person| read("people.txt").is_some_and(|people| people.lines().any(|one| one == person)))
}

fn read(file: &str) -> Option<String> {
    std::fs::read_to_string(program()?.with_file_name(file)).ok()
}

/// A way to the guard of this PC. `None` if there is none or if it is not the real one.
pub fn reach(hello: &Hello) -> Option<Way> {
    let program = program().filter(|program| program.is_file())?;
    let mut way = knock(&talk::door("")).ok()?;
    if !leads_to(&way, &program) {
        return None;
    }
    say(&mut way, hello).ok()?;
    Some(way)
}

/// To whoever waits there.
pub fn knock(door: &Path) -> io::Result<File> {
    // The other side may know who this is, but not act as this person.
    // Only what the door allows: nobody but the guard may make another one with this name.
    let access = FILE_GENERIC_READ.0 | FILE_WRITE_DATA.0;
    OpenOptions::new().access_mode(access).security_qos_flags(SECURITY_IDENTIFICATION.0).open(door)
}

/// Another program could wait behind this door, and it would get the key of this PC.
fn leads_to(way: &File, program: &Path) -> bool {
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    // SAFETY: the handle of the process is closed when it goes away, and at most `length` is written.
    let found = unsafe {
        let mut number = 0;
        GetNamedPipeServerProcessId(HANDLE(way.as_raw_handle()), &mut number)
            .and_then(|()| OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, number))
            .map(|process| Owned::new(process))
            .and_then(|process| {
                QueryFullProcessImageNameW(*process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length)
            })
    };
    found.is_ok() && Path::new(&String::from_utf16_lossy(&path[..length as usize])) == program
}

fn ask(mut way: &File, what: &impl Serialize) -> io::Result<Answer> {
    say(&mut way, what)?;
    hear(&mut way)
}

/// The same for a screen, where a lost guard means that the screen has to be opened again.
fn see(way: &File, what: &Ask) -> Result<Answer, ScreenError> {
    ask(way, what).map_err(|_| ScreenError::Changed)
}

/// The screens as the guard sees them.
pub fn displays(way: Way) -> Vec<Display> {
    match ask(&way, &Ask::Displays) {
        Ok(Answer::Displays(all)) => all,
        _ => vec![],
    }
}

/// An open screen that shows the lock screen.
pub struct Glass {
    way: Way,
    size: (u32, u32),
    steps: String,
    about: String,
}

impl Glass {
    /// `way` comes from [`reach`] with [`Hello::Eye`].
    pub fn open(way: Way, display: u32, limit: (u32, u32), fps: u32, bitrate: u32) -> Result<Self, ScreenError> {
        match see(&way, &Ask::Open { display, limit, fps, bitrate })? {
            Answer::Opened { size, steps, about } => Ok(Self { way, size, steps, about: format!("lock screen, {about}") }),
            other => Err(other.error()),
        }
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn size_within(&self, limit: (u32, u32)) -> (u32, u32) {
        match ask(&self.way, &Ask::Within(limit)) {
            Ok(Answer::Size(size)) => size,
            _ => self.size,
        }
    }

    pub fn next(&mut self, wait: Duration) -> Result<Option<Encoded>, ScreenError> {
        match see(&self.way, &Ask::Next(wait.as_millis() as u64))? {
            Answer::Picture { key, new, at } => {
                let data = hear_picture(&mut self.way).map_err(|_| ScreenError::Changed)?;
                Ok(Some(Encoded { key, new, at, data }))
            }
            Answer::Same => Ok(None),
            other => Err(other.error()),
        }
    }

    pub fn refresh(&mut self, key: bool) {
        self.tell(&Ask::Refresh(key));
    }

    pub fn push(&mut self) {
        self.tell(&Ask::Push);
    }

    pub fn set_bitrate(&mut self, bits_per_second: u32) {
        self.tell(&Ask::Bitrate(bits_per_second));
    }

    pub fn set_fps(&mut self, fps: u32) {
        self.tell(&Ask::Fps(fps));
    }

    pub fn steps(&self) -> String {
        self.steps.clone()
    }

    pub fn describe(&self) -> String {
        self.about.clone()
    }

    /// If it is gone, the next picture says so.
    fn tell(&mut self, what: &Ask) {
        let _ = ask(&self.way, what);
    }
}

/// Pointer and keyboard on the lock screen.
pub struct Hands(Way);

impl Hands {
    /// `way` as in [`Glass::open`].
    pub fn open(way: Way, display: u32) -> Option<Self> {
        matches!(ask(&way, &Ask::Show(display)), Ok(Answer::Done)).then_some(Self(way))
    }

    /// Each of these returns false if the lock screen is gone. Nothing was pressed then.
    pub fn show(&mut self, display: u32) -> bool {
        self.does(&Ask::Show(display))
    }

    pub fn apply(&mut self, input: &Input) -> bool {
        self.does(&Ask::Input(input.clone()))
    }

    pub fn write(&mut self, text: &str) -> bool {
        self.does(&Ask::Write(text.into()))
    }

    pub fn release(&mut self) -> bool {
        self.does(&Ask::Release)
    }

    pub fn look(&mut self) -> Option<Vec<ToViewer>> {
        match ask(&self.0, &Ask::Look) {
            Ok(Answer::News(news)) => Some(news),
            _ => None,
        }
    }

    fn does(&mut self, what: &Ask) -> bool {
        matches!(ask(&self.0, what), Ok(Answer::Done))
    }
}
