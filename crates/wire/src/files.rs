//! Files on their way to another device: where they come from, which name they
//! may have here, and how they get onto the disk. Names and sizes come from the
//! other side, so nothing here trusts them.

use crate::Trouble;
use std::fs::{self, File};
use std::io::{Error, ErrorKind, Read, Result, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex, PoisonError};
#[cfg(not(target_family = "wasm"))]
use std::time::SystemTime;
#[cfg(target_family = "wasm")]
use web_time::SystemTime;

/// The longest name, in bytes. Windows and Android allow 255, and " (2)" has to fit as well.
const LONGEST: usize = 180;
/// A longer end than this is no file type.
const LONGEST_TYPE: usize = 20;
/// Whoever has so many files of the same name gets no other one.
const SAME: u32 = 1000;

/// A place for a received file. One that is dropped before [`Target::finish`] leaves nothing behind.
pub trait Target: Send {
    fn write(&mut self, data: &[u8]) -> Result<()>;
    /// The file is complete. Returns the name that it got.
    fn finish(self: Box<Self>) -> Result<String>;
}

/// Keeps in memory what arrives. Every clone is the same place.
#[derive(Clone, Default)]
pub struct Memory(Arc<Mutex<Vec<u8>>>);

impl Memory {
    /// Everything so far.
    pub fn take(&self) -> Vec<u8> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl Target for Memory {
    fn write(&mut self, data: &[u8]) -> Result<()> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).extend_from_slice(data);
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<String> {
        Ok(String::new())
    }
}

/// A file to be sent, or something else that comes as bytes.
pub struct Source {
    pub name: String,
    pub size: u64,
    pub open: Box<dyn FnOnce() -> Result<Box<dyn Read + Send>> + Send>,
}

impl Source {
    /// Opens the file only when its turn comes. Fails for a folder.
    pub fn at(path: &Path) -> Result<Self> {
        let about = fs::metadata(path)?;
        if !about.is_file() {
            return Err(if about.is_dir() { ErrorKind::IsADirectory } else { ErrorKind::Unsupported }.into());
        }
        let (path, size) = (path.to_path_buf(), about.len());
        let name = clean(&path.file_name().unwrap_or_default().to_string_lossy());
        let open = move || {
            let file = File::open(path)?;
            // It has to be what was announced.
            if file.metadata()?.len() == size { Ok(Box::new(file) as _) } else { Err(ErrorKind::InvalidData.into()) }
        };
        Ok(Self { name, size, open: Box::new(open) })
    }
}

impl From<Error> for Trouble {
    fn from(error: Error) -> Self {
        match error.kind() {
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => Self::Full,
            ErrorKind::NotFound => Self::Gone,
            ErrorKind::InvalidData => Self::Changed,
            _ => Self::Failed,
        }
    }
}

/// A file in a folder. It has a temporary name until it is complete, and never takes the place of another one.
pub struct Landing {
    folder: PathBuf,
    name: String,
    /// `None` when it is complete.
    part: Option<PathBuf>,
    file: Option<File>,
}

impl Landing {
    /// `name` may be anything. Takes the whole `size` at once where the disk can do that, so that a file that does
    /// not fit fails now.
    pub fn begin(folder: &Path, name: &str, size: u64) -> Result<Self> {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        fs::create_dir_all(folder)?;
        let time = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_micros();
        let mut tries = 0;
        let (part, file) = loop {
            let part = folder.join(format!("NodeDesk {time:x}-{:x}.part", NUMBER.fetch_add(1, Relaxed)));
            match File::options().write(true).create_new(true).open(&part) {
                Ok(file) => break (part, file),
                Err(error) if error.kind() == ErrorKind::AlreadyExists && tries < 20 => tries += 1,
                Err(error) => return Err(error),
            }
        };
        // From here on, dropping it cleans up.
        let landing = Self { folder: folder.into(), name: clean(name), part: Some(part), file: Some(file) };
        if let (Some(file), Some(part)) = (&landing.file, &landing.part) {
            file.set_len(size)?;
            mark(part);
        }
        Ok(landing)
    }
}

impl Target for Landing {
    fn write(&mut self, data: &[u8]) -> Result<()> {
        self.file.as_mut().ok_or(ErrorKind::NotFound)?.write_all(data)
    }

    fn finish(mut self: Box<Self>) -> Result<String> {
        self.file = None;
        let part = self.part.clone().ok_or(ErrorKind::NotFound)?;
        for number in 1..SAME {
            let name = numbered(&self.name, number);
            let path = self.folder.join(&name);
            if path.symlink_metadata().is_ok() {
                continue;
            }
            // An empty file of our own holds the name, so that moving over it cannot hit the file of somebody else.
            match File::options().write(true).create_new(true).open(&path) {
                Ok(_) => {}
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
            if let Err(error) = fs::rename(&part, &path) {
                fs::remove_file(&path).ok();
                return Err(error);
            }
            self.part = None;
            return Ok(name);
        }
        Err(ErrorKind::AlreadyExists.into())
    }
}

impl Drop for Landing {
    fn drop(&mut self) {
        // Windows deletes no open file.
        self.file = None;
        if let Some(part) = self.part.take() {
            fs::remove_file(part).ok();
        }
    }
}

/// Tells Windows that the file comes from another computer, so that it warns before it starts a program. Some
/// disks cannot remember that.
#[cfg(windows)]
pub fn mark(path: &Path) {
    let mut mark = path.as_os_str().to_owned();
    mark.push(":Zone.Identifier");
    fs::write(mark, "[ZoneTransfer]\r\nZoneId=3\r\n").ok();
}

#[cfg(not(windows))]
pub fn mark(_: &Path) {}

/// The name for the first, second and so on file with this name.
pub fn numbered(name: &str, number: u32) -> String {
    if number < 2 {
        return name.into();
    }
    let (stem, kind) = split(name);
    format!("{stem} ({number}){kind}")
}

/// Cuts off the file type, with its dot. A name that only begins with a dot has none.
fn split(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(at) if at > 0 && name.len() - at <= LONGEST_TYPE => name.split_at(at),
        _ => (name, ""),
    }
}

/// Makes a name that is safe in every folder of Windows and Android. It has no path, and no folder or device of
/// Windows has it.
pub fn clean(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let allowed: String = last
        .chars()
        .filter(|c| !c.is_control() && !turns_around(*c))
        .map(|c| if matches!(c, ':' | '<' | '>' | '"' | '|' | '?' | '*') { '_' } else { c })
        .collect();
    // Windows takes dots and spaces off the end by itself, and then it would be another name.
    let ends = |name: &str| name.trim_start().trim_end_matches(|c: char| c == '.' || c.is_whitespace()).to_string();
    let mut name = ends(&allowed);
    if name.len() > LONGEST {
        let (stem, kind) = split(&name);
        name = format!("{}{kind}", ends(crate::cut(stem, LONGEST - kind.len())));
    }
    if name.is_empty() {
        return "file".into();
    }
    if reserved(&name) { format!("_{name}") } else { name }
}

/// These change the direction of the text around them, so that a program can look like a picture.
fn turns_around(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{61c}' | '\u{feff}')
}

/// Names of devices, with any file type, and of files that tell Windows how to show or start a folder.
fn reserved(name: &str) -> bool {
    let name = name.to_uppercase();
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let numbered = |device| {
        stem.strip_prefix(device).is_some_and(|rest| {
            let mut rest = rest.chars();
            matches!((rest.next(), rest.next()), (Some('0'..='9' | '¹' | '²' | '³'), None))
        })
    };
    matches!(stem, "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$")
        || numbered("COM")
        || numbered("LPT")
        || matches!(name.as_str(), "DESKTOP.INI" | "AUTORUN.INF")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("nodedesk-files-{}-{name}", std::process::id()));
            fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        fn names(&self) -> Vec<String> {
            let mut names: Vec<_> =
                fs::read_dir(&self.0).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            names.sort();
            names
        }

        fn receive(&self, name: &str, data: &[u8]) -> String {
            let mut landing = Box::new(Landing::begin(&self.0, name, data.len() as u64).unwrap());
            landing.write(data).unwrap();
            landing.finish().unwrap()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    #[test]
    fn ordinary_names_stay_as_they_are() {
        for name in ["report.pdf", "Ünïcode 漢字 👨‍👩‍👧.txt", "archive.tar.gz", ".profile", "a", "Console.log", "com10.txt", "comma.csv"] {
            assert_eq!(clean(name), name);
        }
    }

    #[test]
    fn only_the_last_part_of_a_path_counts() {
        for (given, name) in [
            ("../../evil.exe", "evil.exe"),
            ("C:\\Windows\\System32\\evil.dll", "evil.dll"),
            ("\\\\server\\share\\x.txt", "x.txt"),
            ("a/b\\c/d.txt", "d.txt"),
            ("C:evil.exe", "C_evil.exe"),
            ("..", "file"),
            (".", "file"),
            ("folder/", "file"),
            ("..\\..\\", "file"),
            ("", "file"),
        ] {
            assert_eq!(clean(given), name, "{given:?}");
        }
    }

    #[test]
    fn nothing_in_a_name_means_something_to_windows() {
        for (given, name) in [
            ("notes.txt:hidden.exe", "notes.txt_hidden.exe"),
            ("photo.jpg::$DATA", "photo.jpg__$DATA"),
            ("a\0b\r\nc\u{7f}\u{85}.txt", "abc.txt"),
            ("program.exe. . .", "program.exe"),
            ("  report.pdf  ", "report.pdf"),
            ("what?*<>|\".txt", "what______.txt"),
            // Shown as "photoexe.jpg" without this.
            ("photo\u{202e}gpj.exe", "photogpj.exe"),
            ("CON", "_CON"),
            ("nul.txt", "_nul.txt"),
            ("Aux.tar.gz", "_Aux.tar.gz"),
            ("com1", "_com1"),
            ("LPT9.log", "_LPT9.log"),
            ("COM¹.txt", "_COM¹.txt"),
            ("con .txt", "_con .txt"),
            ("CONIN$", "_CONIN$"),
            ("Desktop.ini", "_Desktop.ini"),
            ("autorun.inf.", "_autorun.inf"),
        ] {
            assert_eq!(clean(given), name, "{given:?}");
        }
    }

    #[test]
    fn long_names_are_cut_and_keep_their_type() {
        let name = clean(&format!("{}.pdf", "ä".repeat(400)));
        assert!(name.len() <= LONGEST && name.ends_with("ä.pdf"), "{name}");
        assert_eq!(clean(&format!("a.{}", "b".repeat(400))).len(), LONGEST);
        // What is cut off must not leave a dot at the end.
        assert_eq!(clean(&format!("{}{}{}", "a".repeat(170), ".".repeat(20), "b".repeat(25))), "a".repeat(170));
        for name in ["CON", "x", "", ":", "a.b"].map(|part| clean(&part.repeat(300))) {
            assert_eq!(clean(&name), name, "cleaning twice changes nothing");
        }
    }

    #[test]
    fn a_file_never_takes_the_place_of_another_one() {
        let folder = Folder::new("same");
        fs::write(folder.0.join("a.tar.gz"), "mine").unwrap();
        fs::create_dir(folder.0.join("b")).unwrap();
        assert_eq!(folder.receive("a.tar.gz", b"one"), "a.tar (2).gz");
        assert_eq!(folder.receive("x/a.tar.gz", b"two"), "a.tar (3).gz");
        assert_eq!(folder.receive("b", b""), "b (2)");
        assert_eq!(folder.names(), ["a.tar (2).gz", "a.tar (3).gz", "a.tar.gz", "b", "b (2)"]);
        assert_eq!(fs::read(folder.0.join("a.tar.gz")).unwrap(), b"mine");
        assert_eq!(fs::read(folder.0.join("a.tar (3).gz")).unwrap(), b"two");
    }

    #[test]
    fn a_file_that_does_not_arrive_completely_leaves_nothing() {
        let folder = Folder::new("part");
        let mut landing = Landing::begin(&folder.0, "a.txt", 1000).unwrap();
        landing.write(b"half").unwrap();
        let names = folder.names();
        assert!(names.len() == 1 && names[0].ends_with(".part"), "{names:?}");
        drop(landing);
        assert!(folder.names().is_empty());
        // More than any disk has.
        let Err(error) = Landing::begin(&folder.0, "a.txt", i64::MAX as u64) else { panic!("no disk is so large") };
        println!("{error:?}");
        assert!(folder.names().is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn windows_knows_that_a_file_comes_from_another_computer() {
        let folder = Folder::new("mark");
        let name = folder.receive("setup.exe", b"x");
        let mark = fs::read_to_string(folder.0.join(format!("{name}:Zone.Identifier"))).unwrap();
        assert!(mark.contains("ZoneId=3"), "{mark}");
        assert_eq!(folder.names(), ["setup.exe"]);
    }

    #[test]
    fn a_file_to_send_has_to_be_what_was_announced() {
        let folder = Folder::new("source");
        let path = folder.0.join("a.txt");
        fs::write(&path, "12345").unwrap();
        let source = Source::at(&path).unwrap();
        assert_eq!((source.name.as_str(), source.size), ("a.txt", 5));
        assert!((source.open)().is_ok());
        let why = |source: Source| Trouble::from((source.open)().err().unwrap());
        let source = Source::at(&path).unwrap();
        fs::write(&path, "1234567").unwrap();
        assert_eq!(why(source), Trouble::Changed);
        let source = Source::at(&path).unwrap();
        fs::remove_file(&path).unwrap();
        assert_eq!(why(source), Trouble::Gone);
        assert_eq!(Source::at(&folder.0).err().unwrap().kind(), ErrorKind::IsADirectory);
        assert_eq!(Trouble::from(Error::from(ErrorKind::StorageFull)), Trouble::Full);
    }
}
