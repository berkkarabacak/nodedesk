//! Signing in with Google, as far as this PC has to do with it: who this PC is,
//! the browser of the person, and the place for what keeps it signed in.

use crate::home::Home;
use crate::vault::{Paper, Vault, SIGN_IN};
use crate::{log, window};
use nodedesk_night::talk::Keep;
use nodedesk_account::{Account, Browser, Client, Google, Me, Problem, Safe, State};
use nodedesk_viewer::Memory;
use std::path::Path;
use std::sync::Arc;
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

/// What NodeDesk is registered with at Google, see `google/README.md`.
const CLIENT: (&str, &str) = (env!("GOOGLE_ID"), env!("GOOGLE_SECRET"));

/// The address of a pretended Google. Published versions know only the real one.
fn pretended() -> Option<String> {
    let address = std::env::var("NODEDESK_GOOGLE").ok();
    address.filter(|address| cfg!(feature = "pretend") && !address.is_empty())
}

/// This PC in the account of the person.
pub struct Membership {
    pub account: Account,
    /// What the other PCs answered last.
    pub memory: Memory,
    browser: Arc<Browser>,
}

impl Membership {
    /// `id` is the public half of the key of this PC. Must be called inside the runtime, and needs no network:
    /// what this PC knew last is saved in its folder.
    pub fn open(home: &Home, id: String) -> Self {
        let safe: Box<dyn Safe> =
            if home.test { Box::new(Paper(home.data.join("sign-in"))) } else { Box::new(Vault(SIGN_IN.into())) };
        match pretended() {
            Some(address) => Self::at(Google::at(&address), ("pretended", ""), safe, &home.data, id),
            None => Self::at(Google::real(), CLIENT, safe, &home.data, id),
        }
    }

    fn at(google: Google, (client, secret): (&str, &str), safe: Box<dyn Safe>, folder: &Path, id: String) -> Self {
        let client = Client { id: client.into(), secret: secret.into() };
        let browser = Arc::new(Browser::new(google.clone(), client, safe, log::say));
        Self { account: Account::open(folder, me(folder, id), google, browser.clone(), log::say), memory: Memory::open(folder), browser }
    }

    /// Opens the page of Google, or shows it once more while it is open.
    pub fn sign_in(&self) {
        self.sign_in_with(browse);
    }

    fn sign_in_with(&self, open: fn(&str) -> bool) {
        match (self.browser.page(), self.account.status().state) {
            (Some(page), _) => _ = open(&page),
            // The person is done, and Google is asked for the list.
            (None, State::Opening) => {}
            (None, _) => {
                let browser = self.browser.clone();
                self.account.sign_in(async move { browser.ask(open).await });
            }
        }
    }
}

fn browse(page: &str) -> bool {
    #[cfg(feature = "pretend")]
    if pretended().is_some() {
        let page = page.to_string();
        tauri::async_runtime::spawn(async move { nodedesk_account::pretend::allow(&page).await });
        return true;
    }
    window::browse(page)
}

/// How this PC describes itself to the other devices.
fn me(folder: &Path, id: String) -> Me {
    // Another person at the same PC has a folder of their own.
    let machine = Me::machine(&format!("{}|{}", windows_id(), folder.to_string_lossy().to_lowercase()));
    Me { id, name: pc_name(), platform: "windows".into(), version: env!("CARGO_PKG_VERSION").into(), machine }
}

/// What the guard needs to be this PC while nobody is signed in to Windows, see `guard.rs`. `None` if something cannot
/// be read at the moment.
pub fn keep(home: &Home, key: [u8; 32]) -> Option<Keep> {
    let access = nodedesk_host::access(&home.data)?;
    let sign_in = if access { Vault(SIGN_IN.into()).read().ok()? } else { None };
    let list = std::fs::read_to_string(home.data.join("account.json")).ok();
    let Me { name, version, machine, .. } = me(&home.data, String::new());
    Some(Keep { key, sign_in, client: (CLIENT.0.into(), CLIENT.1.into()), name, version, machine, list })
}

/// Windows makes it when it is installed.
fn windows_id() -> String {
    let key = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Microsoft\Cryptography");
    key.and_then(|key| key.get_value("MachineGuid")).unwrap_or_else(|_| pc_name())
}

/// As the person wrote it, not in capitals.
fn pc_name() -> String {
    use windows_sys::Win32::System::SystemInformation::{ComputerNamePhysicalDnsHostname, GetComputerNameExW};
    let mut name = [0; 256];
    let mut length = name.len() as u32;
    // SAFETY: `length` is the size of `name`, and Windows writes no more than that.
    let found = unsafe { GetComputerNameExW(ComputerNamePhysicalDnsHostname, name.as_mut_ptr(), &mut length) } != 0;
    let name = name.get(..length as usize).filter(|name| found && !name.is_empty());
    name.map_or_else(|| "Windows PC".into(), String::from_utf16_lossy)
}

/// What the person reads when a change in the list of devices did not work.
pub fn sentence(problem: Problem) -> String {
    match problem {
        Problem::NoInternet => "This PC has no internet connection.",
        Problem::Full => "Your Google account has no space left. Free some up there and try again.",
        Problem::Ended => "Google asks you to sign in again.",
        Problem::Removed => "This PC was removed from your devices. Sign in to add it again.",
        Problem::Cancelled | Problem::Unavailable | Problem::Leaving | Problem::Failed => "That did not work. Try again in a moment.",
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nodedesk_account::pretend::{allow, Server};

    #[test]
    fn this_pc_has_a_name_and_every_folder_is_a_machine_of_its_own() {
        assert!(!pc_name().is_empty() && !pc_name().contains('\0'));
        assert!(windows_id().len() > 8, "{}", windows_id());
        let of = |folder: &str| me(Path::new(folder), "a".into()).machine;
        assert_eq!(of(r"C:\Users\Ann"), of(r"c:\users\ann"));
        assert_ne!(of(r"C:\Users\Ann"), of(r"C:\Users\Bob"));
    }

    #[test]
    fn every_problem_is_a_finished_sentence() {
        use Problem::*;
        for text in [NoInternet, Cancelled, Ended, Removed, Unavailable, Full, Leaving, Failed].map(sentence) {
            assert!(text.ends_with('.') && text.starts_with(char::is_uppercase), "{text}");
        }
    }

    #[test]
    fn a_published_version_knows_only_the_real_google() {
        assert!(cfg!(feature = "pretend") || pretended().is_none());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_pc_signs_in_and_stays_signed_in() {
        let folder = std::env::temp_dir().join(format!("nodedesk-member-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let google = Server::start(0).await.unwrap();
        let id = "5e".repeat(32);
        let open = || {
            let safe = Box::new(Paper(folder.join("sign-in")));
            Membership::at(google.google(), ("test", ""), safe, &folder, id.clone())
        };
        {
            let pc = open();
            assert_eq!(pc.account.status().state, State::Out);
            let mut changes = pc.account.changes();
            pc.sign_in_with(|page| {
                let page = page.to_string();
                tokio::spawn(async move { allow(&page).await });
                true
            });
            // An impatient second click opens no second page.
            pc.sign_in_with(|_| false);
            while pc.account.status().state != State::In {
                changes.changed().await.unwrap();
            }
        }
        let entry = &google.entries("ann@example.com")[0];
        assert_eq!((entry["id"].as_str(), entry["name"].as_str()), (Some(&*id), Some(&*pc_name())));
        let again = open().account;
        assert_eq!(again.status().email.as_deref(), Some("ann@example.com"));
        assert_eq!(again.rename(&id, "Desk").await, Ok(()));
        assert_eq!(again.name(), "Desk");
        std::fs::remove_dir_all(&folder).ok();
    }
}
