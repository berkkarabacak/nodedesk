//! Where NodeDesk comes in.

use crate::{alone, child, place, screen};
use nodedesk_night::state;
use nodedesk_night::talk::{self, hear, say, Answer, Hello};
use std::fs::File;
use std::io::{self, Read};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::thread;
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Pipes::*;

/// Nobody needs more at once: a picture and the hands for each of a few viewers.
const MOST: usize = 24;
/// The first words have to be there by then.
const PATIENCE: Duration = Duration::from_secs(5);
static INSIDE: AtomicUsize = AtomicUsize::new(0);

/// Lets in whoever may come, until Windows ends the service.
pub fn serve() -> io::Result<()> {
    alone::begin();
    serve_at(&talk::door(""), &rules(&place::people()), |way| _ = receive(way))
}

/// This person may read and write, but not wait here under the same name. Programs with few rights, such as a page in
/// a browser, get nothing.
fn rules(people: &[String]) -> String {
    let access = FILE_GENERIC_READ.0 | FILE_WRITE_DATA.0;
    let people: String = people.iter().map(|person| format!("(A;;{access:#x};;;{person})")).collect();
    format!("D:P(A;;GA;;;SY){people}S:(ML;;NWNR;;;ME)")
}

fn serve_at(door: &Path, rules: &str, receive: fn(File)) -> io::Result<()> {
    // Nobody else waits here already.
    let mut waiting = make(door, rules, FILE_FLAG_FIRST_PIPE_INSTANCE)?;
    loop {
        // SAFETY: the handle belongs to the file, which lives until this is over.
        match unsafe { ConnectNamedPipe(HANDLE(waiting.as_raw_handle()), None) } {
            Err(error) if error.code() != ERROR_PIPE_CONNECTED.to_hresult() => {
                // Somebody came and was gone again at once.
                waiting = make(door, rules, FILE_FLAGS_AND_ATTRIBUTES(0))?;
                continue;
            }
            _ => {}
        }
        // The next one is there before this one is served, so the name always belongs to the guard.
        let way = std::mem::replace(&mut waiting, make(door, rules, FILE_FLAGS_AND_ATTRIBUTES(0))?);
        if INSIDE.fetch_add(1, SeqCst) >= MOST {
            INSIDE.fetch_sub(1, SeqCst);
            continue;
        }
        thread::spawn(move || {
            receive(way);
            INSIDE.fetch_sub(1, SeqCst);
        });
    }
}

/// Two ends of a way inside of this program.
pub fn pair() -> io::Result<(File, File)> {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let door = talk::door(&format!(".own.{}.{}", std::process::id(), COUNT.fetch_add(1, SeqCst)));
    let there = make(&door, &rules(&[]), FILE_FLAG_FIRST_PIPE_INSTANCE)?;
    Ok((nodedesk_night::glass::knock(&door)?, there))
}

fn make(door: &Path, rules: &str, more: FILE_FLAGS_AND_ATTRIBUTES) -> io::Result<File> {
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
        let open = PIPE_ACCESS_DUPLEX | more;
        let most = PIPE_UNLIMITED_INSTANCES;
        let pipe = CreateNamedPipeW(&HSTRING::from(door), open, how, most, 65_536, 65_536, 0, Some(&security));
        let problem = io::Error::last_os_error();
        LocalFree(Some(HLOCAL(who.0)));
        if pipe.is_invalid() { Err(problem) } else { Ok(File::from_raw_handle(pipe.0)) }
    }
}

/// Gives up on somebody who came in and says nothing, because the places are few.
struct Patient<'a> {
    way: &'a mut File,
    until: Instant,
}

impl Read for Patient<'_> {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        let mut there = 0;
        loop {
            // SAFETY: only fills in how much can be read.
            unsafe { PeekNamedPipe(HANDLE(self.way.as_raw_handle()), None, 0, None, Some(&mut there), None)? };
            if there > 0 {
                let most = to.len().min(there as usize);
                return self.way.read(&mut to[..most]);
            }
            if Instant::now() > self.until {
                return Err(io::ErrorKind::TimedOut.into());
            }
            thread::sleep(Duration::from_millis(5));
        }
    }
}

/// Runs until this connection is over.
fn receive(mut way: File) -> io::Result<()> {
    let mut session = 0;
    let pipe = HANDLE(way.as_raw_handle());
    // SAFETY: fills in a number.
    unsafe { GetNamedPipeClientSessionId(pipe, &mut session)? };
    // Somebody else may sit at this PC while this person is signed in too. Their lock screen is none of its business.
    if state::console() != Some(session) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let hello: Hello = hear(&mut Patient { way: &mut way, until: Instant::now() + PATIENCE })?;
    let person = nodedesk_admin::person_at(pipe).ok_or(io::ErrorKind::NotFound)?;
    match hello {
        Hello::Eye => {
            child::start(way, session, nodedesk_admin::is_on_for(&person))
        }
        Hello::Keep(keep) => {
            let answer = match alone::keep(&person, &keep) {
                Ok(()) => Answer::Done,
                Err(error) => Answer::Failed(error.kind().to_string()),
            };
            say(&mut way, &answer)
        }
        Hello::Screen { width, height } => screen::serve(way, (width, height)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nodedesk_night::glass::knock;

    fn here(name: &str) -> std::path::PathBuf {
        talk::door(&format!(".door.{name}.{}", std::process::id()))
    }

    #[test]
    fn one_after_the_other_is_served() {
        fn greet(mut way: File) {
            let _: Hello = hear(&mut way).unwrap();
            say(&mut way, &Answer::Done).unwrap();
            hear::<Hello>(&mut way).unwrap_err();
        }
        let door = here("served");
        let there = door.clone();
        // The test is the guard and the person at the same time, so it needs the rights of both.
        let rules = rules(&[]).replace(";SY)", ";SY)(A;;GA;;;OW)");
        thread::spawn(move || serve_at(&there, &rules, greet));
        thread::sleep(Duration::from_millis(200));
        for _ in 0..3 {
            let mut way = knock(&door).unwrap();
            say(&mut way, &Hello::Eye).unwrap();
            assert_eq!(hear::<Answer>(&mut way).unwrap(), Answer::Done);
        }
        assert!(make(&door, "D:P(A;;GA;;;WD)", FILE_FLAG_FIRST_PIPE_INSTANCE).is_err());
    }

    #[test]
    fn whoever_says_nothing_has_to_go_and_the_others_are_known() {
        let door = here("silent");
        let mut way = make(&door, "D:P(A;;GA;;;OW)", FILE_FLAG_FIRST_PIPE_INSTANCE).unwrap();
        let mut person = knock(&door).unwrap();
        let until = Instant::now() + Duration::from_millis(50);
        let silent = hear::<Hello>(&mut Patient { way: &mut way, until }).unwrap_err();
        assert_eq!(silent.kind(), io::ErrorKind::TimedOut);
        say(&mut person, &Hello::Eye).unwrap();
        let until = Instant::now() + PATIENCE;
        assert_eq!(hear::<Hello>(&mut Patient { way: &mut way, until }).unwrap(), Hello::Eye);
        assert_eq!(nodedesk_admin::person_at(HANDLE(way.as_raw_handle())), nodedesk_admin::person());
    }

    #[test]
    fn only_the_people_get_in_and_even_they_cannot_wait_there() {
        let own = nodedesk_admin::person().unwrap();
        for (name, people, allowed) in [("own", vec![own], true), ("other", vec!["S-1-5-21-1-2-3-1001".into()], false)] {
            let door = here(name);
            let _waiting = make(&door, &rules(&people), FILE_FLAG_FIRST_PIPE_INSTANCE).unwrap();
            assert!(make(&door, "D:P(A;;GA;;;WD)", FILE_FLAGS_AND_ATTRIBUTES(0)).is_err());
            assert_eq!(knock(&door).is_ok(), allowed);
        }
    }
}
