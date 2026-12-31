//! Sets up the virtual microphone: a virtual sound cable that others have made and that comes with NodeDesk, unchanged.
//!
//! Its setup program needs the rights of an administrator, but NodeDesk lies where every program of the person can
//! change it. So its files are first copied to where only an administrator can change them, and compared there.

use crate::place::{clear, programs, Trouble};
use crate::rights::{level, ADMIN};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use std::{fs, io, thread};

/// What the setup program needs on the versions of Windows that NodeDesk runs on, and the SHA-256 of each.
const FILES: [(&str, &str); 7] = [
    (SETUP, "734c35dfa6d98f48782a451633ceb471166ec70d60482fd89a1123d0ee3c4f41"),
    ("vbMmeCable64_win10.inf", "cecf9181b6c85842d707330efc594824a749a1d9e01db46eba0e60e72f0a66ee"),
    ("vbaudio_cable64_win10.sys", "7ebcbbe7004d185f7b29613cd27fdc2dd71c1712224b767a74d2f66bdc33a7ef"), // names-ok: a file of the cable
    ("vbaudio_cable64_win10.cat", "5d24c17858b49ad83bb856c66c24c5c2aecdb89cbaae2f8179c15d351124fa9f"), // names-ok: a file of the cable
    ("VBCABLE_ControlPanel.exe", "057d0965a633924acbb6bf6f74f3920e7abc65920f56976bb1d8d1e9fb8c43a1"), // names-ok: a file of the cable
    ("pin_in.ico", "934865449455103c1c5997d8220acd160c3891f8a870f8e745b743d12681ac42"),
    ("pin_out.ico", "e8728a811e1f1af7d2ba31f77e47d449d5bba091e3e89a0df325ac7a3e67652c"),
];
const SETUP: &str = "VBCABLE_Setup_x64.exe"; // names-ok: a file of the cable
/// Windows needs a few seconds. After this the program hangs, or it waits for an answer that nobody can see.
const PATIENCE: Duration = Duration::from_secs(120);

/// The folder beside this program where the files lie, as they came.
pub const FOLDER: &str = "Cable";

/// Whether everything is there that [`set_up`] needs. `program` is `nodedesk-admin.exe` as it came with NodeDesk.
pub fn there(program: &Path) -> bool {
    let from = program.with_file_name(FOLDER);
    program.is_file() && FILES.iter().all(|(name, _)| from.join(name).is_file())
}

/// Runs with the rights of an administrator. Windows may still need a restart afterwards.
pub fn set_up() -> Result<(), Trouble> {
    if level(std::process::id()).is_none_or(|level| level < ADMIN) {
        return Err(Trouble::Account);
    }
    let programs = programs().ok_or(Trouble::Other)?;
    // Where the setup program puts itself, for removing the cable later.
    let done = programs.join("VB").join("CABLE").join(SETUP);
    if done.is_file() {
        return Ok(());
    }
    let from = std::env::current_exe().map_err(|_| Trouble::Other)?.with_file_name(FOLDER);
    let safe = programs.join("NodeDesk Cable");
    clear(&safe).map_err(|_| Trouble::Other)?;
    let ran = copy(&from, &safe).and_then(|()| run(&safe));
    clear(&safe).ok();
    ran.map_err(|_| Trouble::Other)?;
    if done.is_file() { Ok(()) } else { Err(Trouble::Other) }
}

/// Only files that are exactly as they should be get there.
fn copy(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir(to)?;
    for (name, sum) in FILES {
        let bytes = fs::read(from.join(name))?;
        if format!("{:x}", Sha256::digest(&bytes)) != sum {
            return Err(io::ErrorKind::InvalidData.into());
        }
        fs::write(to.join(name), bytes)?;
    }
    Ok(())
}

/// `-i` sets it up, and `-h` does so without a window.
fn run(folder: &Path) -> io::Result<()> {
    let mut setup = Command::new(folder.join(SETUP))
        .args(["-i", "-h"])
        .current_dir(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let begun = Instant::now();
    while setup.try_wait()?.is_none() {
        if begun.elapsed() > PATIENCE {
            setup.kill()?;
            setup.wait()?;
            return Err(io::ErrorKind::TimedOut.into());
        }
        thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_somebody_changed_goes_nowhere() {
        let folder = std::env::temp_dir().join(format!("nodedesk-cable-{}", std::process::id()));
        fs::create_dir_all(folder.join(FOLDER)).unwrap();
        for (name, _) in FILES {
            fs::write(folder.join(FOLDER).join(name), "something else").unwrap();
        }
        let safe = folder.join("safe");
        assert_eq!(copy(&folder.join(FOLDER), &safe).unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert_eq!(fs::read_dir(&safe).unwrap().count(), 0);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn nothing_happens_without_the_rights() {
        // The tests may run as administrator on a build server, and there it would really happen.
        if level(std::process::id()).is_some_and(|level| level < ADMIN) {
            assert_eq!(set_up(), Err(Trouble::Account));
        }
    }

    #[test]
    fn it_is_only_there_with_all_its_files() {
        assert!(!there(Path::new("nowhere").join("nodedesk-admin.exe").as_path()));
    }

    /// `NODEDESK_CABLE` is the folder with the files as they came.
    #[test]
    fn the_real_files_are_the_right_ones() {
        let Some(from) = std::env::var_os("NODEDESK_CABLE") else { return };
        let to = std::env::temp_dir().join(format!("nodedesk-cable-real-{}", std::process::id()));
        copy(Path::new(&from), &to).unwrap();
        assert_eq!(fs::read_dir(&to).unwrap().count(), FILES.len());
        fs::remove_dir_all(to).unwrap();
    }
}
