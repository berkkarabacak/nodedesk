//! Turns speech into text on this PC, with a program of its own: `nodedesk-speech.exe`, see `crates/speech`.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

/// What the files that come with NodeDesk know.
const LANGUAGES: [&str; 4] = ["en", "es", "it", "pt"];
const FILES: [&str; 3] = [PROGRAM, "languages.tzf", "voices.onnx"];
const PROGRAM: &str = "nodedesk-speech.exe";
/// No sentence is as long as this, in bytes.
const LINE: u64 = 64 << 10;

/// What the program has understood.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// It listens. What was said before counts too.
    Ready,
    /// It may still change. The next one takes its place.
    Perhaps(String),
    /// It stays. The next one goes behind it.
    Sure(String),
    /// Nothing more comes. If that is not because of [`Speech::finish`], it is why, without anything that was said.
    End(Option<String>),
}

/// The languages that can be turned into text with the files in `folder`, with two letters each.
pub fn languages(folder: &Path) -> Vec<String> {
    let all = FILES.iter().all(|name| folder.join(name).is_file());
    if all { LANGUAGES.map(String::from).to_vec() } else { vec![] }
}

/// The program ends at once when this is dropped, and `heard` is called no more than one last time.
pub struct Speech {
    sound: Option<Sender<Vec<u8>>>,
    program: Arc<Mutex<Child>>,
}

impl Speech {
    /// `heard` is called on another thread.
    pub fn begin(folder: &Path, language: &str, heard: impl Fn(Heard) + Send + 'static) -> Result<Self, String> {
        let mut program = Command::new(folder.join(PROGRAM))
            .arg(language)
            .creation_flags(CREATE_NO_WINDOW.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("The program for speech does not start: {:?}", error.kind()))?;
        let (ears, mouth) = (program.stdin.take(), program.stdout.take());
        let program = Arc::new(Mutex::new(program));
        let mut this = Self { sound: None, program: program.clone() };
        let (Some(mut ears), Some(mouth)) = (ears, mouth) else { return Err("The program for speech is deaf".into()) };
        let (sound, pieces) = channel::<Vec<u8>>();
        // It takes everything quickly, but if it hangs nobody else may wait for it.
        std::thread::spawn(move || {
            for piece in pieces {
                if ears.write_all(&piece).is_err() {
                    return;
                }
            }
        });
        std::thread::spawn(move || {
            let whole = read(BufReader::new(mouth), &heard);
            let mut program = program.lock().unwrap_or_else(PoisonError::into_inner);
            // Whoever says too much or nonsense is not waited for.
            program.kill().ok();
            let code = program.wait().ok().and_then(|status| status.code());
            drop(program);
            heard(Heard::End((!whole).then(|| format!("The program for speech ended with {:#x}", code.unwrap_or_default()))));
        });
        this.sound = Some(sound);
        Ok(this)
    }

    /// The next samples of one channel, 16 000 a second. Returns at once.
    pub fn hear(&mut self, samples: &[i16]) {
        if let Some(sound) = &self.sound {
            sound.send(samples.iter().flat_map(|sample| sample.to_le_bytes()).collect()).ok();
        }
    }

    /// Nothing more is said. The last words come soon.
    pub fn finish(&mut self) {
        self.sound = None;
    }
}

impl Drop for Speech {
    fn drop(&mut self) {
        self.program.lock().unwrap_or_else(PoisonError::into_inner).kill().ok();
    }
}

/// True if the program came to its end.
fn read(mut lines: impl BufRead, heard: &impl Fn(Heard)) -> bool {
    loop {
        let mut line = vec![];
        if (&mut lines).take(LINE).read_until(b'\n', &mut line).is_err() || line.pop() != Some(b'\n') {
            return false;
        }
        let Ok(line) = String::from_utf8(line) else { return false };
        match line.split_at_checked(2) {
            _ if line == "+" => heard(Heard::Ready),
            _ if line == "." => return true,
            Some(("? ", text)) => heard(Heard::Perhaps(text.into())),
            Some(("! ", text)) => heard(Heard::Sure(text.into())),
            _ => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn all(lines: &str) -> (Vec<Heard>, bool) {
        let heard = RefCell::new(vec![]);
        let whole = read(lines.as_bytes(), &|news| heard.borrow_mut().push(news));
        (heard.into_inner(), whole)
    }

    #[test]
    fn the_lines_of_the_program_are_understood() {
        let (heard, whole) = all("+\n? Good\n? \n! Good morning, Zoë.\n.\n");
        let perhaps = |text: &str| Heard::Perhaps(text.into());
        assert_eq!(heard, [Heard::Ready, perhaps("Good"), perhaps(""), Heard::Sure("Good morning, Zoë.".into())]);
        assert!(whole);
    }

    #[test]
    fn an_end_too_early_and_nonsense_are_noticed() {
        assert_eq!(all("+\n? Goo"), (vec![Heard::Ready], false));
        assert_eq!(all("hello\n+\n"), (vec![], false));
        assert_eq!(all(""), (vec![], false));
        assert_eq!(all(&"? long ".repeat(20_000)), (vec![], false));
    }

    #[test]
    fn without_the_files_there_are_no_languages() {
        assert!(languages(Path::new("nowhere")).is_empty());
        assert!(Speech::begin(Path::new("nowhere"), "en", |_| ()).is_err());
    }
}
