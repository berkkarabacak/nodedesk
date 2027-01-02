//! The secrets of this PC: its permanent key, what keeps it signed in, and the person's keys for the helper.

use nodedesk_account::Safe;
use std::io::{Error, ErrorKind, Result};
use std::path::PathBuf;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::ERROR_NOT_FOUND;
use windows_sys::Win32::Security::Credentials::{
    CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
};

// The setup knows these names too, see `installer/windows/hooks.nsh`.
pub const KEY: &str = "device-key.dev.nodedesk.app";
pub const SIGN_IN: &str = "google-sign-in.dev.nodedesk.app";
/// The key for Anthropic. The ones for the other services came later.
pub const HELPER: &str = "helper-key.dev.nodedesk.app";
pub const HELPER_OPENAI: &str = "helper-key-openai.dev.nodedesk.app";
pub const HELPER_GOOGLE: &str = "helper-key-google.dev.nodedesk.app";
/// With the address of the computer that the person rents for it.
pub const HELPER_SKYCUA: &str = "helper-key-skycua.dev.nodedesk.app";

/// One entry in the credential store of Windows. It stays on this PC, also where
/// a company lets such entries follow a person to other PCs.
pub struct Vault(pub String);

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// The last error of Windows. `Ok` if it only said that there is no such entry.
fn missing() -> Result<()> {
    let error = Error::last_os_error();
    if error.raw_os_error() == Some(ERROR_NOT_FOUND as i32) { Ok(()) } else { Err(error) }
}

impl Safe for Vault {
    fn read(&self) -> Result<Option<String>> {
        let mut found: *mut CREDENTIALW = null_mut();
        // SAFETY: the name ends with a zero. What Windows found is valid until `CredFree`.
        unsafe {
            if CredReadW(wide(&self.0).as_ptr(), CRED_TYPE_GENERIC, 0, &mut found) == 0 {
                return missing().map(|()| None);
            }
            let (bytes, length) = ((*found).CredentialBlob, (*found).CredentialBlobSize as usize);
            let bytes = if bytes.is_null() { &[] } else { std::slice::from_raw_parts(bytes, length) };
            let secret = String::from_utf8_lossy(bytes).into_owned();
            CredFree(found.cast());
            Ok(Some(secret))
        }
    }

    fn write(&self, secret: &str) -> Result<()> {
        let (mut name, mut bytes) = (wide(&self.0), secret.as_bytes().to_vec());
        let entry = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: name.as_mut_ptr(),
            CredentialBlobSize: bytes.len() as u32,
            CredentialBlob: bytes.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        // SAFETY: `name` and `bytes` live until the call is over.
        match unsafe { CredWriteW(&entry, 0) } {
            0 => Err(Error::last_os_error()),
            _ => Ok(()),
        }
    }

    fn clear(&self) -> Result<()> {
        // SAFETY: the name ends with a zero.
        match unsafe { CredDeleteW(wide(&self.0).as_ptr(), CRED_TYPE_GENERIC, 0) } {
            0 => missing(),
            _ => Ok(()),
        }
    }
}

/// A file does the same for a copy of NodeDesk that is only tried out.
pub struct Paper(pub PathBuf);

impl Safe for Paper {
    fn read(&self) -> Result<Option<String>> {
        match std::fs::read_to_string(&self.0) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            read => read.map(Some),
        }
    }

    fn write(&self, secret: &str) -> Result<()> {
        std::fs::write(&self.0, secret)
    }

    fn clear(&self) -> Result<()> {
        match std::fs::remove_file(&self.0) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// An entry that leaves nothing behind, even if the test fails.
    pub struct Throwaway(pub Vault);

    impl Throwaway {
        pub fn new(name: &str) -> Self {
            Self(Vault(format!("nodedesk-test-{name}-{}", std::process::id())))
        }
    }

    impl Drop for Throwaway {
        fn drop(&mut self) {
            self.0.clear().ok();
        }
    }

    #[test]
    fn a_secret_is_there_until_it_is_cleared() {
        let entry = Throwaway::new("vault");
        let paper = Paper(std::env::temp_dir().join(format!("nodedesk-paper-{}", std::process::id())));
        for safe in [&entry.0 as &dyn Safe, &paper] {
            assert_eq!(safe.read().unwrap(), None);
            safe.clear().unwrap();
            // Google allows 512 bytes for what keeps a PC signed in.
            for secret in ["first", "ş".repeat(256).as_str()] {
                safe.write(secret).unwrap();
                assert_eq!(safe.read().unwrap().as_deref(), Some(secret));
            }
            safe.clear().unwrap();
            assert_eq!(safe.read().unwrap(), None);
        }
    }
}
