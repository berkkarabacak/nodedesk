//! Turns speech into text. It is a program of its own, so that NodeDesk goes on if it fails and has the memory back
//! afterwards. Nothing is written to a file, and nothing leaves this PC.
//!
//!   nodedesk-speech <language>
//!
//! It reads samples with 16 bits, one channel and 16 000 a second, until there are no more. It writes lines: `+` when
//! it listens, `? text` for what may still change, `! text` for what is certain, and `.` at the end. It ends with 2 if a
//! file is damaged or not there, and with 3 if something else is wrong.

#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

use sha2::{Digest, Sha256};
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver};
use tinyasr::{Event, Files, Models, Options, Session, Word};

/// The files with what it knows about languages, beside this program. A damaged one could be read without an error.
const LANGUAGES: (&str, &str) = ("languages.tzf", "93d31b5893148bc52012611ad0075fd84d1b51eee5b32bac8fca39fa1c8afdf3");
const VOICES: (&str, &str) = ("voices.onnx", "f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31");

const DAMAGED: &str = "is damaged";
/// More are hardly quicker, and other programs need the PC too.
const THREADS: usize = 2;
/// So much sound is worked on at once, in samples, if there is more than that. A tenth of a second.
const PIECE: usize = 1600;

fn main() {
    let language = std::env::args().nth(1).unwrap_or_default();
    let folder = std::env::current_exe().ok().and_then(|program| program.parent().map(Path::to_path_buf));
    let done = folder.ok_or_else(|| "The folder is not known".to_string()).and_then(|folder| write(&folder, &language, ears(), |line| {
        let mut out = io::stdout().lock();
        writeln!(out, "{line}").and_then(|()| out.flush()).is_ok()
    }));
    if let Err(why) = done {
        eprintln!("{why}");
        // Whoever looks for the reason only gets this number.
        std::process::exit(if why.ends_with(DAMAGED) || why.ends_with("NotFound") { 2 } else { 3 });
    }
}

/// Always takes what comes, so that nobody has to wait for the work here.
fn ears() -> Receiver<Vec<f32>> {
    let (out, sound) = channel();
    std::thread::spawn(move || {
        let (mut from, mut bytes, mut odd) = (io::stdin().lock(), [0; 4096], None);
        while let Ok(count @ 1..) = from.read(&mut bytes) {
            if out.send(samples(&mut odd, &bytes[..count])).is_err() {
                return;
            }
        }
    });
    sound
}

/// `odd` is the first half of a sample whose other half has not come yet.
fn samples(odd: &mut Option<u8>, bytes: &[u8]) -> Vec<f32> {
    let mut all = Vec::with_capacity(bytes.len() / 2 + 1);
    for &byte in bytes {
        match odd.take() {
            None => *odd = Some(byte),
            Some(low) => all.push(f32::from(i16::from_le_bytes([low, byte])) / 32768.0),
        }
    }
    all
}

fn file(folder: &Path, (name, sum): (&str, &str)) -> Result<Vec<u8>, String> {
    let bytes = std::fs::read(folder.join(name)).map_err(|error| format!("{name}: {:?}", error.kind()))?;
    if format!("{:x}", Sha256::digest(&bytes)) == sum { Ok(bytes) } else { Err(format!("{name} {DAMAGED}")) }
}

/// `say` gets every line and returns false if nobody listens any more.
fn write(folder: &Path, language: &str, sound: Receiver<Vec<f32>>, mut say: impl FnMut(&str) -> bool) -> Result<(), String> {
    let (languages, voices) = (file(folder, LANGUAGES)?, file(folder, VOICES)?);
    let mut models = Models::load(Files { asr: &languages, vad: &voices })?;
    drop((languages, voices));
    models.set_threads(THREADS);
    let mut session = Session::new(&models, language, Options::default())?;
    if !say("+") {
        return Ok(());
    }
    let mut shown = String::new();
    let mut waiting = vec![];
    while let Ok(next) = sound.recv() {
        waiting.extend(next);
        // Whatever came meanwhile.
        sound.try_iter().for_each(|more| waiting.extend(more));
        let whole = waiting.len() / PIECE * PIECE;
        let piece: Vec<f32> = waiting.drain(..whole).collect();
        if !tell(session.push(&piece), &mut shown, &mut say) {
            return Ok(());
        }
    }
    let mut last = session.push(&waiting);
    last.extend(session.finish());
    if tell(last, &mut shown, &mut say) {
        say(".");
    }
    Ok(())
}

fn tell(events: Vec<Event>, shown: &mut String, say: &mut impl FnMut(&str) -> bool) -> bool {
    // Only the newest of what may still change is worth a line.
    let last = events.iter().rposition(|event| !matches!(event, Event::Eou { .. }));
    for (n, event) in events.into_iter().enumerate() {
        let line = match event {
            Event::Commit(words) => {
                shown.clear();
                text(&words).map(|text| format!("! {text}"))
            }
            Event::Partial { open, tail } if Some(n) == last => {
                let now = text(&[open, tail].concat()).unwrap_or_default();
                (now != *shown).then(|| {
                    shown.clone_from(&now);
                    format!("? {now}")
                })
            }
            // The last one only comes with files that we do not have.
            Event::Partial { .. } | Event::Eou { .. } | Event::Replace(_) => None,
        };
        if line.is_some_and(|line| !say(&line)) {
            return false;
        }
    }
    true
}

/// In one line, or `None` if there is nothing.
fn text(words: &[Word]) -> Option<String> {
    let mut text = String::new();
    for word in words {
        if !text.is_empty() && !word.join {
            text.push(' ');
        }
        text.extend(word.text.chars().filter(|c| !c.is_control()));
    }
    let text = text.trim();
    (!text.is_empty()).then(|| text.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, join: bool) -> Word {
        Word { text: text.into(), start: 0.0, end: 0.0, join }
    }

    #[test]
    fn a_sample_can_come_in_two_halves() {
        let mut odd = None;
        assert_eq!(samples(&mut odd, &[0, 0x40, 0]), [0.5]);
        assert_eq!(samples(&mut odd, &[0xc0]), [-0.5]);
        assert_eq!((samples(&mut odd, &[]), odd), (vec![], None));
    }

    #[test]
    fn words_become_one_line() {
        assert_eq!(text(&[word("Good", false), word("morn\ning", false), word(".", true)]).unwrap(), "Good morning.");
        assert_eq!(text(&[word(" ", false)]), None);
    }

    #[test]
    fn only_news_is_told() {
        let mut lines = vec![];
        let mut shown = String::new();
        let mut say = |line: &str| {
            lines.push(line.to_string());
            true
        };
        let open = |text: &str| Event::Partial { open: vec![word(text, false)], tail: vec![] };
        assert!(tell(vec![open("Goo"), open("Good")], &mut shown, &mut say));
        assert!(tell(vec![open("Good")], &mut shown, &mut say));
        assert!(tell(vec![Event::Commit(vec![word("Good.", false)]), Event::Partial { open: vec![], tail: vec![] }], &mut shown, &mut say));
        assert!(tell(vec![Event::Commit(vec![])], &mut shown, &mut say));
        assert_eq!(lines, ["? Good", "! Good."]);
    }

    #[test]
    fn a_damaged_file_is_not_used() {
        let folder = std::env::temp_dir().join(format!("nodedesk-speech-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(LANGUAGES.0), "damaged").unwrap();
        let (_, sound) = channel();
        assert_eq!(write(&folder, "en", sound, |_| true).unwrap_err(), "languages.tzf is damaged");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
