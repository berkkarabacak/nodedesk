//! Newer versions of NodeDesk: which one the published list offers, whether this project signed it, and its file.
//!
//! Nothing from the internet is believed without a proof. The list as a whole is not signed. Of an offer only the
//! version is certain, and only after [`named`] said yes. Its address has to lead to this project. The size and
//! the level of Android are there to be shown, and to spare people a download that is of no use to them.
//!
//! [`Source`] puts these steps in the right order, so that nobody can forget one. For now only the phone uses
//! this. The app on the PC has the same rules in its own `update.rs`.

// A release of the phone app ends at the first panic, and everything in here comes from outside.
#![cfg_attr(not(test), deny(clippy::expect_used, clippy::indexing_slicing, clippy::panic, clippy::unwrap_used))]

mod sign;
mod web;

pub use sign::{check, named};
pub use web::{fetch, Web};

use reqwest::Url;
pub use semver::Version;
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::fmt::{Display, Formatter};
use std::fs;
use std::path::{Path, PathBuf};
use tokio::sync::Mutex;
use tokio::task::spawn_blocking;

/// Names the newest version. The PCs read the same list.
pub const NEWS: &str = "https://github.com/berkkarabacak/nodedesk/releases/download/updates/latest.json";
/// The files of every version are in a folder of their own in here.
pub const HOME: &str = "https://github.com/berkkarabacak/nodedesk/releases/download/";
/// Only what was signed with the other half of this key counts. The PCs have the same one, from the same file.
pub const KEY: &str = include_str!("../../../apps/desktop/src-tauri/update.pub");
/// More than any version of NodeDesk. A mistake must not fill the disk.
pub const LARGEST: u64 = 300 << 20;
/// The list has less than two thousand bytes.
const LONGEST: usize = 64 << 10;
/// Two at a time would write into the same file, also when one of them has already said that it is right.
static ALONE: Mutex<()> = Mutex::const_new(());

/// A newer version, as the list describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub version: Version,
    pub url: String,
    pub signature: String,
    /// In bytes. Nobody has signed it, so it is only good for showing.
    pub size: Option<u64>,
    /// The oldest level of Android that can run it.
    pub sdk: Option<u32>,
}

impl Offer {
    /// Whether it can run on a phone with this level of Android. If the list does not say, Android decides.
    pub fn fits(&self, sdk: u32) -> bool {
        self.sdk.is_none_or(|oldest| oldest <= sdk)
    }
}

/// Why there is no newer version, or no file. The text is for the log and never holds an address.
#[derive(Debug)]
pub enum Trouble {
    /// No connection, or it broke off. What was loaded stays, and the next try goes on there.
    Net(String),
    Disk(std::io::Error),
    /// More came than may come. Nothing of it is left.
    Large,
    /// There is no such file, or not any more.
    Gone(u16),
    /// Any other answer, also one that leads to a place that has nothing to do with this project.
    Answer(u16),
    /// It cannot be read, or it is not what this project has signed. Nothing of it is left.
    Damaged,
}

impl Display for Trouble {
    fn fmt(&self, to: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Net(why) => to.write_str(why),
            Self::Disk(why) => write!(to, "it could not be kept: {why}"),
            Self::Large => to.write_str("it is larger than it may be"),
            Self::Gone(status) => write!(to, "it is not there any more ({status})"),
            Self::Answer(status) => write!(to, "the answer was {status}"),
            Self::Damaged => to.write_str("it is damaged, or somebody else made it"),
        }
    }
}

impl From<std::io::Error> for Trouble {
    fn from(error: std::io::Error) -> Self {
        Self::Disk(error)
    }
}

/// What is newer than `mine`. Reads only the entry of `platform`, so a mistake in another one does no harm.
/// Nothing in the offer is proved yet.
pub fn newer(list: &[u8], platform: &str, mine: &Version) -> Result<Option<Offer>, Trouble> {
    #[derive(Deserialize)]
    struct List {
        version: String,
        platforms: HashMap<String, Value>,
    }
    #[derive(Deserialize)]
    struct Entry {
        url: String,
        signature: String,
        size: Option<u64>,
        sdk: Option<u32>,
    }
    if list.len() > LONGEST {
        return Err(Trouble::Large);
    }
    let mut list: List = serde_json::from_slice(list).map_err(|_| Trouble::Damaged)?;
    let version = Version::parse(&list.version).map_err(|_| Trouble::Damaged)?;
    let Some(entry) = list.platforms.remove(platform).filter(|_| version > *mine) else { return Ok(None) };
    let Entry { url, signature, size, sdk } = serde_json::from_value(entry).map_err(|_| Trouble::Damaged)?;
    // Whoever multiplies it to know how much space is needed must not get nonsense.
    let size = size.filter(|size| *size <= LARGEST);
    Ok(Some(Offer { version, url, signature, size, sdk }))
}

/// Where the list is, where its files may be, and whose signature counts.
#[derive(Clone, Debug)]
pub struct Source {
    list: String,
    key: String,
    /// Only a pretended one has it: all files are in this folder.
    folder: Option<String>,
}

/// How far [`Source::load`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// So many bytes are there. Comes after every piece, so often many times a second.
    Moving(u64),
    /// All bytes are there. This takes a moment on a slow phone.
    Checking,
}

impl Source {
    /// The one of this project. Published copies know no other.
    pub fn real() -> Self {
        Self { list: NEWS.into(), key: KEY.into(), folder: None }
    }

    /// A pretended one, for tests.
    pub fn at(list: &str, key: &str) -> Self {
        let folder = Url::parse(list).and_then(|list| list.join(".")).map_or_else(|_| list.into(), String::from);
        Self { list: list.into(), key: key.into(), folder: Some(folder) }
    }

    /// Reads the list and returns what is newer than `mine`, proved without its file. `kind` is what the file
    /// ends with, ".apk" for a phone.
    pub async fn find(&self, web: &Web, platform: &str, kind: &str, mine: &Version) -> Result<Option<Offer>, Trouble> {
        self.choose(&web.list(&self.list, LONGEST).await?, platform, kind, mine)
    }

    fn choose(&self, list: &[u8], platform: &str, kind: &str, mine: &Version) -> Result<Option<Offer>, Trouble> {
        let offer = newer(list, platform, mine)?;
        let right = offer.as_ref().is_none_or(|offer| self.trusts(offer, kind));
        right.then_some(offer).ok_or(Trouble::Damaged)
    }

    fn trusts(&self, offer: &Offer, kind: &str) -> bool {
        let place = self.folder.clone().unwrap_or_else(|| format!("{HOME}v{}/", offer.version));
        offer.url.strip_prefix(&place).is_some_and(plain) && named(offer, kind, &self.key)
    }

    /// Loads the file of an offer into `folder`, checks it and says where it is. Goes on where an earlier call
    /// stopped. If the file is there already, it is only checked again, without the internet.
    ///
    /// Whoever drops this stops it. What is loaded stays then. A second call waits until the first one has ended,
    /// and says nothing before that. The files of other versions are removed.
    pub async fn load(
        &self, web: &Web, offer: &Offer, kind: &str, folder: &Path, mut tell: impl FnMut(Step),
    ) -> Result<PathBuf, Trouble> {
        if !self.trusts(offer, kind) {
            return Err(Trouble::Damaged);
        }
        let _alone = ALONE.lock().await;
        let name = |end: &str| format!("NodeDesk-{}{end}", offer.version);
        let (whole, part) = (folder.join(name(kind)), folder.join(name(".part")));
        let there = whole.exists();
        let file = if there { &whole } else { &part };
        fs::create_dir_all(folder)?;
        tidy(folder, file);
        if !there {
            fetch(web, &offer.url, file, LARGEST, |bytes| tell(Step::Moving(bytes))).await?;
        }
        tell(Step::Checking);
        if !self.signed(file, offer, kind).await? {
            // Android may have emptied the folder just now. Then nobody has damaged anything.
            fs::remove_file(file)?;
            return Err(Trouble::Damaged);
        }
        if !there {
            fs::rename(&part, &whole)?;
        }
        Ok(whole)
    }

    async fn signed(&self, file: &Path, offer: &Offer, kind: &str) -> Result<bool, Trouble> {
        let (file, offer, kind, key) = (file.to_owned(), offer.clone(), kind.to_owned(), self.key.clone());
        let checked = spawn_blocking(move || check(&file, &offer.version, &kind, &offer.signature, &key).is_some());
        // Without an answer nobody knows whether the file is right, so it is no reason to delete it.
        checked.await.map_err(|error| Trouble::Disk(error.into()))
    }
}

/// Whether this can only be the name of a file, perhaps in a folder. Dots or signs could lead out of the place again.
fn plain(path: &str) -> bool {
    let letter = |b: u8| b.is_ascii_alphanumeric() || b"-_.+".contains(&b);
    path.split('/').all(|name| !name.is_empty() && !name.starts_with('.') && name.bytes().all(letter))
}

/// Removes everything that [`Source::load`] has put into this folder. Whoever loads into it has to stop first.
pub fn forget(folder: &Path) {
    remove(folder, |_| true);
}

/// Removes all versions but this one. Each one would keep its space until somebody notices.
fn tidy(folder: &Path, keep: &Path) {
    remove(folder, |file| file != keep);
}

fn remove(folder: &Path, which: impl Fn(&Path) -> bool) {
    for file in fs::read_dir(folder).into_iter().flatten().flatten() {
        let ours = file.file_name().to_string_lossy().starts_with("NodeDesk-");
        if ours && which(&file.path()) {
            fs::remove_file(file.path()).ok();
        }
    }
}

#[cfg(test)]
mod tests;
