//! Puts back what NodeDesk changes on this PC for a while, also after a crash.
//!
//! What was changed is in a file until it is undone. Another NodeDesk process waits for the end of this one and
//! tidies up if the file is still needed then.

use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};

/// How NodeDesk starts itself to wait for its own end, and what has to be done then with the file.
type Mend = fn(&Path);
const WORDS: [(&str, Mend); 3] =
    [(MICROPHONE, crate::voice::mend), (LOUDSPEAKERS, crate::quiet::mend), (SCREEN, crate::fit::mend)];
pub(crate) const MICROPHONE: &str = "--microphone-back";
pub(crate) const LOUDSPEAKERS: &str = "--loudspeakers-back";
pub(crate) const SCREEN: &str = "--screen-back";
const NO_WINDOW: u32 = 0x0800_0000;

/// Must be the first thing that a program does which uses [`crate::voice::Voice`], [`crate::quiet::Quiet`] or [`crate::fit::Fit`]. True
/// if this process only waits for the end of another one. That is over now, and so this one has to end too.
pub fn keeper() -> bool {
    let mut words = std::env::args_os().skip(1);
    let (Some(first), Some(file)) = (words.next(), words.next()) else { return false };
    let Some((_, mend)) = WORDS.into_iter().find(|(word, _)| first == *word) else { return false };
    // Windows closes the line when the other one ends, however that happens. If all is well it says so first.
    let mut word = vec![];
    std::io::stdin().read_to_end(&mut word).ok();
    if word.is_empty() {
        mend(Path::new(&file));
    }
    true
}

/// Waits next to something that has to be undone.
pub(crate) struct Keeper(Option<Child>);

impl Keeper {
    pub(crate) fn start(word: &str, file: &Path) -> Self {
        let program = std::env::current_exe();
        Self(program.ok().and_then(|program| {
            let mut command = Command::new(program);
            command.arg(word).arg(file).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
            command.creation_flags(NO_WINDOW).spawn().ok()
        }))
    }
}

impl Drop for Keeper {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            // Nobody needs it any more. It must not touch what may have begun since.
            if let Some(mut line) = child.stdin.take() {
                line.write_all(b"done").ok();
            }
            std::thread::spawn(move || child.wait());
        }
    }
}
