//! The permanent key of this PC. Other devices know this PC by it, so a new
//! one would lock all of them out.

use crate::home::replace;
use crate::log;
use nodedesk_account::Safe;
use std::io::{ErrorKind, Result};
use std::path::Path;

/// What the file says while the key itself is in the [`Safe`].
const ELSEWHERE: &str = "Windows keeps the key of this PC.";

fn to_text(key: &[u8; 32]) -> String {
    key.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn from_text(text: &str) -> Option<[u8; 32]> {
    let digits: Vec<u8> = text.trim().chars().map(|c| c.to_digit(16).map(|d| d as u8)).collect::<Option<_>>()?;
    if digits.len() != 64 {
        return None;
    }
    let bytes: Vec<u8> = digits.chunks(2).map(|pair| pair.iter().fold(0, |byte, digit| byte << 4 | digit)).collect();
    bytes.try_into().ok()
}

/// The key of this PC, or a new one on the first start. An error means that
/// there is a key which cannot be read at the moment.
pub fn find(store: Option<&dyn Safe>, file: &Path) -> Result<[u8; 32]> {
    let noted = match std::fs::read(file) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    if let Some(key) = from_text(&noted) {
        return Ok(key);
    }
    match store.map_or(Ok(None), Safe::read) {
        Ok(kept) => {
            if let Some(key) = kept.as_deref().and_then(from_text) {
                if noted.is_empty() {
                    // Without the note the key could be replaced one day.
                    replace(file, ELSEWHERE.as_bytes()).ok();
                }
                return Ok(key);
            }
        }
        // Also without the note there is a key if NodeDesk ran before.
        Err(error) if !noted.is_empty() || file.with_file_name("account.json").exists() => return Err(error),
        Err(_) => {}
    }

    let key = nodedesk_link::new_key();
    let text = to_text(&key);
    let kept = store.is_some_and(|store| {
        store.write(&text).is_ok() && store.read().is_ok_and(|kept| kept.as_ref() == Some(&text))
    });
    if store.is_some() && !kept {
        log::say("Windows did not take the key. It is kept in a file.");
    }
    let note = if kept { ELSEWHERE } else { &text };
    replace(file, note.as_bytes())?;
    log::say("Made a new key for this PC");
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::tests::Throwaway;
    use std::io::Error;
    use std::path::PathBuf;
    use std::sync::Mutex;

    /// `Err` is a store that does not work at the moment, with what is in it.
    struct Pretend(Mutex<std::result::Result<Option<String>, Option<String>>>);

    impl Pretend {
        fn new() -> Self {
            Self(Mutex::new(Ok(None)))
        }

        fn broken(&self, yes: bool) {
            let mut kept = self.0.lock().unwrap();
            let (Ok(key) | Err(key)) = kept.clone();
            *kept = if yes { Err(key) } else { Ok(key) };
        }
    }

    impl Safe for Pretend {
        fn read(&self) -> Result<Option<String>> {
            self.0.lock().unwrap().clone().map_err(|_| Error::other("broken"))
        }

        fn write(&self, key: &str) -> Result<()> {
            let mut kept = self.0.lock().unwrap();
            if kept.is_err() {
                return Err(Error::other("broken"));
            }
            *kept = Ok(Some(key.into()));
            Ok(())
        }

        fn clear(&self) -> Result<()> {
            *self.0.lock().unwrap() = Ok(None);
            Ok(())
        }
    }

    /// Each test has a folder of its own.
    fn file(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("nodedesk-key-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&folder).ok();
        std::fs::create_dir_all(&folder).unwrap();
        folder.join("key")
    }

    fn clean(file: &Path) {
        std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
    }

    #[test]
    fn the_key_stays_the_same_and_is_not_written_to_the_file() {
        let (store, file) = (Pretend::new(), file("kept"));
        let key = find(Some(&store), &file).unwrap();
        assert_eq!(find(Some(&store), &file).unwrap(), key);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), ELSEWHERE);
        // The file is only a note.
        std::fs::remove_file(&file).unwrap();
        assert_eq!(find(Some(&store), &file).unwrap(), key);
        // Without its entry the key is gone for good.
        store.clear().unwrap();
        assert_ne!(find(Some(&store), &file).unwrap(), key);
        clean(&file);
    }

    #[test]
    fn a_key_that_cannot_be_read_right_now_is_never_replaced() {
        let (store, file) = (Pretend::new(), file("waits"));
        let key = find(Some(&store), &file).unwrap();
        store.broken(true);
        assert!(find(Some(&store), &file).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), ELSEWHERE);
        store.broken(false);
        assert_eq!(find(Some(&store), &file).unwrap(), key);
        clean(&file);
    }

    #[test]
    fn a_key_without_its_note_is_not_replaced_either() {
        let (store, file) = (Pretend::new(), file("note"));
        // A folder in the place of the new file is like a full disk.
        let full = file.with_extension("new");
        std::fs::create_dir(&full).unwrap();
        assert!(find(Some(&store), &file).is_err());
        std::fs::remove_dir(&full).unwrap();
        let key = find(Some(&store), &file).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), ELSEWHERE);
        // A power cut can empty it, but the list of devices shows that NodeDesk ran before.
        std::fs::write(&file, "").unwrap();
        std::fs::write(file.with_file_name("account.json"), "{}").unwrap();
        store.broken(true);
        assert!(find(Some(&store), &file).is_err());
        store.broken(false);
        assert_eq!(find(Some(&store), &file).unwrap(), key);
        clean(&file);
    }

    #[test]
    fn without_a_store_the_file_keeps_the_key() {
        let (store, file) = (Pretend::new(), file("fallback"));
        store.broken(true);
        let key = find(Some(&store), &file).unwrap();
        assert_eq!(find(Some(&store), &file).unwrap(), key);
        // It stays there even if the store works later.
        store.broken(false);
        assert_eq!(find(Some(&store), &file).unwrap(), key);
        assert_eq!(find(None, &file).unwrap(), key);
        // A half written file cannot be saved.
        std::fs::write(&file, b"12ab").unwrap();
        assert_ne!(find(None, &file).unwrap(), key);
        clean(&file);
    }

    #[test]
    fn a_store_that_forgets_what_it_took_is_not_trusted() {
        struct Forgets;
        impl Safe for Forgets {
            fn read(&self) -> Result<Option<String>> {
                Ok(None)
            }
            fn write(&self, _: &str) -> Result<()> {
                Ok(())
            }
            fn clear(&self) -> Result<()> {
                Ok(())
            }
        }
        let file = file("forgets");
        let key = find(Some(&Forgets), &file).unwrap();
        assert_eq!(find(Some(&Forgets), &file).unwrap(), key);
        clean(&file);
    }

    #[test]
    fn windows_keeps_the_key_on_this_pc() {
        let (store, file) = (Throwaway::new("key"), file("windows"));
        let key = find(Some(&store.0), &file).unwrap();
        assert_eq!(store.0.read().unwrap(), Some(to_text(&key)));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), ELSEWHERE);
        assert_eq!(find(Some(&store.0), &file).unwrap(), key);
        clean(&file);
    }

    #[test]
    fn keys_are_written_as_64_digits() {
        let key: [u8; 32] = std::array::from_fn(|n| (n * 8) as u8);
        assert_eq!(to_text(&key).len(), 64);
        assert_eq!(from_text(&format!(" {}\n", to_text(&key))), Some(key));
        for text in ["", "00", ELSEWHERE, &"0".repeat(63), &"0".repeat(65), &"g".repeat(64), &"é".repeat(32)] {
            assert_eq!(from_text(text), None, "{text}");
        }
    }
}
