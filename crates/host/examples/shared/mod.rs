//! What both examples do at the beginning.

use nodedesk_account::pretend::Person;
use nodedesk_account::{Account, Google, Me, State};
use nodedesk_link::{new_key, Link, Net};
use std::path::Path;
use std::sync::Arc;

pub type Fallible<T> = Result<T, Box<dyn std::error::Error>>;

/// Takes an option and its value off the command line.
pub fn take(args: &mut Vec<String>, option: &str) -> Option<String> {
    let at = args.iter().position(|arg| arg == option)?;
    let mut both = args.drain(at..args.len().min(at + 2));
    both.nth(1)
}

/// A file that keeps this device the same one after a restart.
fn key(folder: &Path) -> Fallible<[u8; 32]> {
    let file = folder.join("key");
    if let Ok(bytes) = std::fs::read(&file) {
        return Ok(bytes.as_slice().try_into()?);
    }
    let key = new_key();
    std::fs::write(file, key)?;
    Ok(key)
}

/// Opens the link of the device in this folder and signs in to the pretended Google.
pub async fn enter(args: &mut Vec<String>, folder: &Path, name: &str, platform: &str) -> Fallible<(Link, Account)> {
    let google = take(args, "--google").ok_or("give --google and the address of a pretended Google")?;
    let person = take(args, "--person").ok_or("give --person and an e-mail address")?;
    std::fs::create_dir_all(folder)?;
    let link = Link::open(&key(folder)?, Net::Public).await?;
    let me = Me {
        id: link.id(),
        name: name.into(),
        platform: platform.into(),
        version: env!("CARGO_PKG_VERSION").into(),
        machine: link.id(),
    };
    let tokens = Arc::new(Person(person));
    let account = Account::open(folder, me, Google::at(&google), tokens, |line| println!("{line}"));
    let mut changes = account.changes();
    if account.status().state == State::Out {
        account.sign_in(async { Ok(()) });
    }
    while account.status().state == State::Opening {
        changes.changed().await?;
    }
    match account.status() {
        status if status.state == State::In => Ok((link, account)),
        status => Err(format!("not signed in: {:?}", status.problem).into()),
    }
}
