//! The way from NodeDesk to the program with more rights.
//!
//! NodeDesk sends how many events follow, then the events. The answer is one byte: 1 if Windows took all of them.

use crate::place;
use crate::rights::person;
use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};
use windows::core::{Owned, HSTRING, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows::Win32::Security::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Pipes::*;
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// The program greets with this. It stays on a PC when NodeDesk gets a new version, so this changes only if both
/// would misunderstand each other.
const HELLO: u8 = 1;
/// More events at once are a mistake.
const MANY: usize = 4096;
/// The size of one event on the way.
const EVENT: usize = 20;
/// Windows starts the program within this time, as a rule.
const START: Duration = Duration::from_secs(10);

/// Leads to the program with more rights. It ends when this is dropped.
pub struct Door(File);

impl Door {
    /// Starts the program, which takes a moment. `None` if it is turned off or does not come.
    pub fn open() -> Option<Self> {
        if !place::is_on() || !place::start() {
            return None;
        }
        let (name, begun) = (name()?, Instant::now());
        while begun.elapsed() < START {
            if let Ok(door) = Self::at(&name) {
                return door.is_real().then_some(door);
            }
            thread::sleep(Duration::from_millis(50));
        }
        None
    }

    /// To a program that already waits there.
    pub fn at(name: &str) -> io::Result<Self> {
        // The other side may know who this is, but not act as this person.
        let mut way = OpenOptions::new().read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION.0).open(name)?;
        let mut hello = [0];
        way.read_exact(&mut hello)?;
        if hello[0] == HELLO { Ok(Self(way)) } else { Err(ErrorKind::Unsupported.into()) }
    }

    /// Another program could wait there and read along. Only an administrator can put one where the real one lies.
    fn is_real(&self) -> bool {
        let mut path = [0u16; 1024];
        let mut length = path.len() as u32;
        // SAFETY: the handle of the process is closed when it goes away, and at most `length` is written.
        let found = unsafe {
            let mut program = 0;
            GetNamedPipeServerProcessId(HANDLE(self.0.as_raw_handle()), &mut program)
                .and_then(|()| OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, program))
                .map(|process| Owned::new(process))
                .and_then(|process| {
                    QueryFullProcessImageNameW(*process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length)
                })
        };
        let path = PathBuf::from(String::from_utf16_lossy(&path[..length as usize]));
        found.is_ok() && place::program().is_some_and(|program| program == path)
    }

    /// Whether Windows took all of it. After an error nothing works here any more.
    pub fn send(&mut self, events: &[INPUT]) -> io::Result<bool> {
        for some in events.chunks(MANY) {
            if !self.ask(some)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Whether the program is still there. Changes nothing.
    pub fn answers(&mut self) -> bool {
        self.ask(&[]).unwrap_or(false)
    }

    fn ask(&mut self, events: &[INPUT]) -> io::Result<bool> {
        let mut all = Vec::with_capacity(4 + events.len() * EVENT);
        all.extend((events.len() as u32).to_le_bytes());
        all.extend(events.iter().flat_map(pack));
        self.0.write_all(&all)?;
        let mut taken = [0];
        self.0.read_exact(&mut taken)?;
        Ok(taken[0] == 1)
    }
}

/// What the program does: waits for NodeDesk, passes on what comes, and ends with it.
pub fn serve() {
    // Nobody came. The task may have been started by hand.
    thread::spawn(|| {
        thread::sleep(START);
        if !BUSY.load(std::sync::atomic::Ordering::Relaxed) {
            std::process::exit(0);
        }
    });
    let (Some(name), Some(person)) = (name(), person()) else { return };
    // Read and write for this person, and nothing for programs with few rights, such as a page in a browser.
    serve_at(&name, &format!("D:P(A;;GRGW;;;{person})S:(ML;;NWNR;;;ME)")).ok();
}

static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `rules` says who may come, in the language that Windows has for this.
pub fn serve_at(name: &str, rules: &str) -> io::Result<()> {
    let begun = Instant::now();
    let mut way = loop {
        match wait_at(name, rules) {
            // The one for the connection before this one is just leaving.
            Err(_) if begun.elapsed() < START / 2 => thread::sleep(Duration::from_millis(50)),
            way => break way?,
        }
    };
    BUSY.store(true, std::sync::atomic::Ordering::Relaxed);
    way.write_all(&[HELLO])?;
    loop {
        let mut count = [0; 4];
        way.read_exact(&mut count)?;
        let count = u32::from_le_bytes(count) as usize;
        if count > MANY {
            return Err(ErrorKind::InvalidData.into());
        }
        let mut all = vec![0; count * EVENT];
        way.read_exact(&mut all)?;
        let events: Vec<INPUT> = all.as_chunks::<EVENT>().0.iter().map(unpack).collect();
        // SAFETY: the size is that of one event.
        let taken = events.is_empty() || unsafe { SendInput(&events, size_of::<INPUT>() as i32) } as usize == count;
        way.write_all(&[taken.into()])?;
    }
}

/// Makes the door and waits until somebody comes through.
fn wait_at(name: &str, rules: &str) -> io::Result<File> {
    let mut who = PSECURITY_DESCRIPTOR::default();
    // SAFETY: the rules live until the door is made. The handle belongs to the file from then on.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(&HSTRING::from(rules), SDDL_REVISION_1, &mut who, None)?;
        let security = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: who.0,
            bInheritHandle: false.into(),
        };
        let how = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
        // The first and only one, so nobody else can wait here at the same time.
        let open = PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE;
        let pipe = CreateNamedPipeW(&HSTRING::from(name), open, how, 1, 65_536, 65_536, 0, Some(&security));
        let problem = io::Error::last_os_error();
        LocalFree(Some(HLOCAL(who.0)));
        if pipe.is_invalid() {
            return Err(problem);
        }
        let way = File::from_raw_handle(pipe.0);
        match ConnectNamedPipe(pipe, None) {
            Err(error) if error.code() != ERROR_PIPE_CONNECTED.to_hresult() => Err(error.into()),
            _ => Ok(way),
        }
    }
}

/// One for each person and each desktop they are signed in to.
fn name() -> Option<String> {
    let mut session = 0;
    // SAFETY: fills in the number.
    unsafe { ProcessIdToSessionId(std::process::id(), &mut session) }.ok()?;
    Some(format!(r"\\.\pipe\NodeDesk.Admin.{}.{session}", person()?))
}

fn pack(event: &INPUT) -> [u8; EVENT] {
    // SAFETY: the type says which of the two it is.
    let numbers = unsafe {
        if event.r#type == INPUT_KEYBOARD {
            let key = event.Anonymous.ki;
            [1, key.wVk.0.into(), key.wScan.into(), 0, key.dwFlags.0]
        } else {
            let mouse = event.Anonymous.mi;
            [0, mouse.dx.cast_unsigned(), mouse.dy.cast_unsigned(), mouse.mouseData, mouse.dwFlags.0]
        }
    };
    let mut all = [0; EVENT];
    for (to, number) in all.as_chunks_mut::<4>().0.iter_mut().zip(numbers) {
        *to = number.to_le_bytes();
    }
    all
}

fn unpack(all: &[u8; EVENT]) -> INPUT {
    let mut numbers = [0; 5];
    for (number, from) in numbers.iter_mut().zip(all.as_chunks::<4>().0) {
        *number = u32::from_le_bytes(*from);
    }
    let [kind, a, b, data, flags] = numbers;
    if kind == 1 {
        let (key, scan) = (VIRTUAL_KEY(a as u16), b as u16);
        let ki = KEYBDINPUT { wVk: key, wScan: scan, dwFlags: KEYBD_EVENT_FLAGS(flags), time: 0, dwExtraInfo: 0 };
        return INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } };
    }
    let (dx, dy) = (a.cast_signed(), b.cast_signed());
    let mi = MOUSEINPUT { dx, dy, mouseData: data, dwFlags: MOUSE_EVENT_FLAGS(flags), time: 0, dwExtraInfo: 0 };
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_stay_the_same_on_the_way() {
        let data = (-120i32).cast_unsigned();
        let mi = MOUSEINPUT { dx: -7, dy: 65_535, mouseData: data, dwFlags: MOUSEEVENTF_WHEEL, ..Default::default() };
        let back = unpack(&pack(&INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }));
        assert_eq!((back.r#type, unsafe { back.Anonymous.mi }), (INPUT_MOUSE, mi));
        let flags = KEYEVENTF_KEYUP | KEYEVENTF_UNICODE;
        let ki = KEYBDINPUT { wVk: VK_DELETE, wScan: 0xd83d, dwFlags: flags, ..Default::default() };
        let back = unpack(&pack(&INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }));
        assert_eq!((back.r#type, unsafe { back.Anonymous.ki }), (INPUT_KEYBOARD, ki));
    }

    #[test]
    fn it_ends_with_nodedesk_and_takes_no_nonsense() {
        let name = format!(r"\\.\pipe\NodeDesk.Admin.test.{}", std::process::id());
        let rules = format!("D:P(A;;GRGW;;;{})S:(ML;;NWNR;;;ME)", person().unwrap());
        let begin = || {
            let (there, rules) = (name.clone(), rules.clone());
            let other = thread::spawn(move || serve_at(&there, &rules));
            let begun = Instant::now();
            loop {
                match Door::at(&name) {
                    Ok(door) => return (other, door),
                    Err(error) if begun.elapsed() > START => panic!("{error}"),
                    Err(_) => thread::sleep(Duration::from_millis(20)),
                }
            }
        };
        let (other, mut door) = begin();
        assert!(door.answers());
        assert!(!door.is_real(), "this test does not lie in the folder for programs");
        assert!(Door::at(&name).is_err(), "there is room for one");
        drop(door);
        assert!(other.join().unwrap().is_err());
        // The next connection finds the next one.
        let (other, mut door) = begin();
        door.0.write_all(&u32::MAX.to_le_bytes()).unwrap();
        assert_eq!(other.join().unwrap().unwrap_err().kind(), ErrorKind::InvalidData);
        assert!(!door.answers());
    }
}
