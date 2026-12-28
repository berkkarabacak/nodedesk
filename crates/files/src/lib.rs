//! Sends files and folders to the PCs of the account and takes them from its devices, without a screen. "The second
//! door" in docs/one-app.md has the rules, and `post` in `crates/wire` the messages.
//!
//! Two halves work together and share only the types that are named here:
//! - the disk: [`walk`] makes a [`Plan`](walk::Plan) of what the person chose, [`read`] reads its files, [`nest`]
//!   decides what comes in, [`basket`] puts it into Downloads, with the names from [`names`];
//! - the talk: `talk` begins a connection, `give` sends a batch, `take` receives one, `queue` keeps what waits and
//!   tries again, `past` remembers what is over.
//!
//! The disk half may wait for the disk, so the talk half calls it in `spawn_blocking`.
//!
//! For now this is only the form. Nothing is sent, and whoever comes is turned away.

// A release ends at the first panic, and much in here comes from outside.
#![cfg_attr(not(test), deny(clippy::expect_used, clippy::indexing_slicing, clippy::panic, clippy::unwrap_used))]

pub mod basket;
pub mod check;
pub mod names;
pub mod nest;
pub mod read;
pub mod walk;

mod give;
mod past;
mod queue;
mod take;
mod talk;

pub use past::{First, Outcome, Over, Past, Reason};
pub use queue::{Job, Stage, Wait};

use nodedesk_account::Account;
use nodedesk_link::{Link, Reader, Session, Writer};
use nodedesk_wire::End;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Sends and receives files without a screen. Cheap to clone.
#[derive(Clone)]
pub struct Files(Arc<Inner>);

#[expect(dead_code, reason = "nothing is sent yet")]
struct Inner {
    link: Link,
    account: Account,
    /// The folder `files` in here has the notes.
    data: PathBuf,
    place: Arc<dyn Place>,
    log: Box<dyn Fn(&str) + Send + Sync>,
}

/// Something that a person wants to send.
#[derive(Debug)]
pub enum Thing {
    /// A file or a folder on the disk.
    At(PathBuf),
    /// An open file. Only while the app runs.
    Open { name: String, size: u64, file: File },
}

/// Why nothing was taken into the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// The device is not in the account.
    Unknown,
    /// A phone takes no files yet.
    Phone,
    /// More than [`MAX_ITEMS`](nodedesk_wire::post::MAX_ITEMS). What is in the folders is counted later, and then the
    /// batch fails with [`Why::Many`](nodedesk_wire::post::Why::Many).
    Many,
    /// [`MAX_WAITING`](nodedesk_wire::post::MAX_WAITING) batches wait for this device already.
    Busy,
}

/// What the device has to do for it. Called on any thread.
pub trait Place: Send + Sync + 'static {
    /// Where files land. `None`: this device cannot take any yet.
    fn downloads(&self) -> Option<PathBuf>;
    /// The free bytes of the disk with this folder, or `None` if nobody knows.
    fn free(&self, folder: &Path) -> Option<u64>;
    /// People should not see this folder.
    fn hide(&self, folder: &Path);
    /// Files are on their way, so this device must not fall asleep. `false` comes 60 seconds after the last byte.
    fn busy(&self, on: bool);
    /// Something is different in [`Files::now`]. Comes often while files move.
    fn changed(&self);
    /// A batch is over, for the message of Windows.
    fn over(&self, past: &Past);
}

/// Everything that a page shows.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Now {
    pub jobs: Vec<Job>,
    /// The newest first, 30 at most.
    pub past: Vec<Past>,
    /// The ids of PCs whose NodeDesk is older and has no door for files.
    pub older: Vec<String>,
}

/// The device on the other side.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct With {
    pub id: String,
    /// The name on the person's list.
    pub name: String,
}

impl Files {
    /// Has to be called in a tokio runtime. Notes are in `data`, and `log` gets no names and no paths.
    pub fn start(
        link: Link, account: Account, data: &Path, place: Arc<dyn Place>, log: impl Fn(&str) + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(Inner { link, account, data: data.into(), place, log: Box::new(log) }))
    }

    /// A device that the door of this PC has let in.
    pub fn came(&self, session: Session, out: Writer, inn: Reader) {
        // As long as nobody takes files, they should come again later.
        session.end(End::Closing);
        drop((out, inn));
    }

    /// Takes everything into the list and returns at once, with the id of the job.
    pub fn send(&self, to: &str, things: Vec<Thing>) -> Result<String, Refused> {
        let devices = self.0.account.devices();
        let device = devices.iter().find(|device| device.id == to).ok_or(Refused::Unknown)?;
        if device.platform != "windows" {
            return Err(Refused::Phone);
        }
        drop(things);
        Err(Refused::Busy)
    }

    pub fn cancel(&self, _id: &str) {}

    /// Only what failed, or a batch that did not fit on the disk.
    pub fn again(&self, _id: &str) {}

    /// Empties the list of what is over. The received files stay.
    pub fn clear(&self) {}

    /// What arrived with this batch and is still there, to be marked in Explorer.
    pub fn arrived(&self, _id: &str) -> Vec<PathBuf> {
        vec![]
    }

    pub fn now(&self) -> Now {
        Now::default()
    }

    /// Bytes moved in the last minute.
    pub fn moving(&self) -> bool {
        false
    }

    /// This device can be reached now, or somebody looks. `None`: anything may be different.
    pub fn there(&self, _device: Option<&str>) {}

    /// Saves the notes and says goodbye. Takes at most 800 ms.
    pub async fn stop(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use nodedesk_wire::post::Why;
    use serde_json::{from_value, json, to_value};

    /// The pages of both apps read exactly this, see "Contract: PC window" in docs/one-app.md.
    #[test]
    fn the_pages_get_what_the_contract_says() {
        let laptop = With { id: "b1".into(), name: "Laptop".into() };
        let moving = Job {
            id: "0123456789abcdef0123456789abcdef".into(), out: true, with: laptop.clone(), state: Stage::Moving, why: None,
            name: Some("Photos".into()), files: 12, nth: 3, bytes: 734_003_200, size: 2_147_483_648, left: Some(130),
            direct: Some(true),
        };
        let waiting = Job {
            id: "00112233445566778899aabbccddeeff".into(), state: Stage::Waiting, why: Some(Wait::Off), name: None, files: 4,
            nth: 0, bytes: 0, size: 52_000, left: None, direct: None, ..moving.clone()
        };
        let past = Past {
            id: "ffeeddccbbaa99887766554433221100".into(), out: false, with: With { id: "c2".into(), name: "Phone".into() },
            at: 1_766_880_000, state: Outcome::Done, why: None, name: Some("report.pdf".into()), files: 1, size: 52_000,
            failed: 0, first: None, left: 0, again: false, open: true,
        };
        let now = Now { jobs: vec![moving, waiting], past: vec![past], older: vec!["d3".into()] };
        assert_eq!(to_value(&now).unwrap(), json!({
            "jobs": [
                {"id": "0123456789abcdef0123456789abcdef", "out": true, "with": {"id": "b1", "name": "Laptop"},
                 "state": "moving", "why": null, "name": "Photos", "files": 12, "nth": 3,
                 "bytes": 734003200, "size": 2147483648_u32, "left": 130, "direct": true},
                {"id": "00112233445566778899aabbccddeeff", "out": true, "with": {"id": "b1", "name": "Laptop"},
                 "state": "waiting", "why": "off", "name": null, "files": 4, "nth": 0,
                 "bytes": 0, "size": 52000, "left": null, "direct": null}
            ],
            "past": [
                {"id": "ffeeddccbbaa99887766554433221100", "out": false, "with": {"id": "c2", "name": "Phone"},
                 "at": 1766880000, "state": "done", "why": null, "name": "report.pdf", "files": 1, "size": 52000,
                 "failed": 0, "first": null, "left": 0, "again": false, "open": true}
            ],
            "older": ["d3"]
        }));
        assert_eq!(to_value([Wait::Away, Wait::NoInternet, Wait::Off, Wait::Older]).unwrap(), json!(["away", "noInternet", "off", "older"]));
    }

    #[test]
    fn a_reason_comes_back_from_the_notes() {
        for (reason, word) in [
            (Reason::Batch(Over::Removed), "removed"), (Reason::Batch(Over::Late), "late"), (Reason::Batch(Over::Closed), "closed"),
            (Reason::Item(Why::Full), "full"), (Reason::Item(Why::InUse), "inUse"), (Reason::Item(Why::Failed), "failed"),
        ] {
            assert_eq!(to_value(reason).unwrap(), json!(word));
            assert_eq!(from_value::<Reason>(json!(word)).unwrap(), reason);
        }
        // From a newer version that was here before.
        assert_eq!(from_value::<Reason>(json!("tired")).unwrap(), Reason::Item(Why::Failed));
    }
}
