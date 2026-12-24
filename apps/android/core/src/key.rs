//! The permanent key of this phone. The PCs know the phone by it.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Result, Write};
use std::path::Path;

/// Reads the key, or makes one the first time.
///
/// If the file is there but cannot be read, that is an error. With a new key
/// this phone would be a stranger, and the person would have to sign in again.
pub fn load(folder: &Path) -> Result<[u8; 32]> {
    let file = folder.join("key");
    match std::fs::read(&file) {
        Ok(bytes) => {
            if let Ok(key) = bytes.try_into() {
                return Ok(key);
            }
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let key = nodedesk_link::new_key();
    std::fs::create_dir_all(folder)?;
    let fresh = folder.join("key.new");
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut out = options.open(&fresh)?;
    out.write_all(&key)?;
    out.sync_all()?;
    drop(out);
    std::fs::rename(&fresh, &file)?;
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_is_made_once() {
        let folder = std::env::temp_dir().join(format!("nodedesk-key-{}", std::process::id()));
        std::fs::remove_dir_all(&folder).ok();
        let key = load(&folder).unwrap();
        assert_eq!(load(&folder).unwrap(), key);
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        // A sudden stop left half a key.
        std::fs::write(folder.join("key"), [1; 16]).unwrap();
        let again = load(&folder).unwrap();
        assert_ne!(again, key);
        assert_eq!(load(&folder).unwrap(), again);
        // Something in the way must not lead to another key.
        std::fs::remove_file(folder.join("key")).unwrap();
        std::fs::create_dir(folder.join("key")).unwrap();
        assert!(load(&folder).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
