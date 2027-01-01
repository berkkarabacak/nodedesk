//! What the guard keeps between two starts of the PC. It belongs to one person, whoever used NodeDesk last. Only Windows
//! itself and administrators get into the folder, and what is in the file can only be read by Windows itself on this PC.

use crate::place;
use nodedesk_night::talk::Keep;
use std::path::{Path, PathBuf};
use std::{fs, io, slice};
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows::Win32::Security::Cryptography::*;
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::CreateDirectoryW;

/// The name that `crates/account` gives the list.
pub const LIST: &str = "account.json";
const OWNER: &str = "owner.txt";

/// It lies where only an administrator can change something, so nobody can have put one there before.
pub fn folder() -> io::Result<PathBuf> {
    let folder = place::folder().ok_or(io::ErrorKind::NotFound)?.join("data");
    if !folder.is_dir() {
        make(&folder)?;
    }
    Ok(folder)
}

fn make(folder: &Path) -> io::Result<()> {
    let mut who = PSECURITY_DESCRIPTOR::default();
    // SAFETY: the rules live until the folder is made, and are freed once.
    unsafe {
        // Whoever turns the guard off is an administrator, and has to be able to delete this.
        let rules = w!("D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)");
        ConvertStringSecurityDescriptorToSecurityDescriptorW(rules, SDDL_REVISION_1, &mut who, None)?;
        let security = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: who.0,
            bInheritHandle: false.into(),
        };
        let made = CreateDirectoryW(&HSTRING::from(folder), Some(&security));
        LocalFree(Some(HLOCAL(who.0)));
        Ok(made?)
    }
}

pub fn read(folder: &Path) -> Option<Keep> {
    serde_json::from_slice(&open(&fs::read(folder.join("keep")).ok()?)?).ok()
}

/// What NodeDesk of this person has left. It takes the place of what somebody else had here.
pub fn take(folder: &Path, person: &str, keep: &Keep) -> io::Result<()> {
    let own = owner(folder).is_none_or(|owner| owner == person);
    if keep.sign_in.is_none() {
        // Nobody signs somebody else out.
        return if own { forget(folder) } else { Ok(()) };
    }
    if !own {
        forget(folder)?;
    }
    // A list from before could still have a device that the person has removed since then.
    match fs::remove_file(folder.join(LIST)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => fs::write(folder.join(OWNER), person)?,
    }
    write(folder, keep)
}

/// Whose it is, by the name that Windows gives this person.
pub fn owner(folder: &Path) -> Option<String> {
    fs::read_to_string(folder.join(OWNER)).ok()
}

/// Nothing stays if there is no sign-in any more.
pub fn write(folder: &Path, keep: &Keep) -> io::Result<()> {
    if keep.sign_in.is_none() {
        return forget(folder);
    }
    if read(folder).as_ref() == Some(keep) {
        return Ok(());
    }
    let (new, file) = (folder.join("keep.new"), folder.join("keep"));
    fs::write(&new, close(&serde_json::to_vec(keep)?)?)?;
    fs::rename(new, file)
}

pub fn forget(folder: &Path) -> io::Result<()> {
    for file in fs::read_dir(folder)?.flatten() {
        fs::remove_file(file.path())?;
    }
    Ok(())
}

fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr().cast_mut() }
}

/// Takes what Windows has allocated.
fn taken(blob: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    // SAFETY: Windows has filled in both, and it is freed once.
    unsafe {
        let bytes = slice::from_raw_parts(blob.pbData, blob.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(blob.pbData.cast())));
        bytes
    }
}

fn close(bytes: &[u8]) -> io::Result<Vec<u8>> {
    let mut closed = CRYPT_INTEGER_BLOB::default();
    // SAFETY: Windows only reads what goes in.
    unsafe { CryptProtectData(&blob(bytes), None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut closed)? };
    Ok(taken(closed))
}

fn open(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut opened = CRYPT_INTEGER_BLOB::default();
    // SAFETY: as above.
    unsafe { CryptUnprotectData(&blob(bytes), None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut opened).ok()? };
    Some(taken(opened))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_closed_on_the_disk_and_gone_after_signing_out() {
        let folder = std::env::temp_dir().join(format!("nodedesk-guard-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let mut keep = Keep {
            key: [7; 32], sign_in: Some("a secret text".into()), client: ("id".into(), "other".into()), name: "PC".into(),
            version: "1".into(), machine: "m".into(), list: Some("{}".into()),
        };
        write(&folder, &keep).unwrap();
        assert!(read(&folder).is_some_and(|read| read == keep));
        let bytes = fs::read(folder.join("keep")).unwrap();
        assert!(!bytes.windows(8).any(|part| part == b"a secret"));
        fs::write(folder.join("account.json"), "{}").unwrap();
        keep.sign_in = None;
        write(&folder, &keep).unwrap();
        assert!(read(&folder).is_none() && fs::read_dir(&folder).unwrap().next().is_none());

        // It is Ann's until Bob uses this PC.
        for (person, name) in [("ann", "A"), ("bob", "B")] {
            fs::write(folder.join(LIST), "old").unwrap();
            fs::write(folder.join("shared.json"), name).unwrap();
            let keep = Keep { sign_in: Some(name.into()), ..keep.clone() };
            take(&folder, person, &keep).unwrap();
            assert!(!folder.join(LIST).exists(), "a list from before never counts again");
            assert_eq!(folder.join("shared.json").exists(), person == "ann", "nothing of Ann gets to Bob");
            assert_eq!((owner(&folder).as_deref(), read(&folder)), (Some(person), Some(keep)));
        }
        take(&folder, "ann", &keep).unwrap();
        assert!(read(&folder).is_some(), "Ann signs out, and Bob stays");
        take(&folder, "bob", &keep).unwrap();
        assert!(read(&folder).is_none() && fs::read_dir(&folder).unwrap().next().is_none());
        fs::remove_dir(&folder).unwrap();
    }
}
