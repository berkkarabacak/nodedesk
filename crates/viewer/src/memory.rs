//! What the PCs answered last, kept over restarts, so that a list never begins with nothing.

use crate::{hold, Here};
use nodedesk_account::{Account, State, Status};
use nodedesk_wire::store::Store;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::Notify;

/// An answer that was proven, and when that was in seconds since 1970.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Last {
    pub here: Here,
    pub at: u64,
}

/// What is known about a PC from before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Past {
    pub last: Last,
    /// When it could be reached last, in seconds since 1970.
    pub seen: Option<u64>,
}

/// The file `seen.json`. Damaged or missing, nothing is known.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// Another account must not see what this one knew.
    email: Option<String>,
    pcs: HashMap<String, Past>,
    /// The network cards that wake a PC, as it said itself.
    wake: HashMap<String, Vec<String>>,
}

/// Cheap to clone. There may be only one for each folder.
#[derive(Clone)]
pub struct Memory(Arc<Inner>);

struct Inner {
    /// Apart from the file, because the phone reads this on its main thread and writing takes a while.
    kept: Mutex<Kept>,
    file: Store<Kept>,
    /// Told when something has to be saved soon.
    wanted: Notify,
}

/// Seconds since 1970.
pub(crate) fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs())
}

impl Memory {
    /// `folder` is the one of the account.
    pub fn open(folder: &Path) -> Self {
        let file = Store::<Kept>::open(&folder.join("seen.json"));
        let kept = Mutex::new(file.read().clone());
        Self(Arc::new(Inner { kept, file, wanted: Notify::new() }))
    }

    /// Everything that somebody with this account may see.
    pub(crate) fn of(&self, account: &Status) -> HashMap<String, Past> {
        let kept = hold(&self.0.kept);
        if account.state != State::In || kept.email != account.email {
            return HashMap::new();
        }
        // The clock may have been wrong.
        let (now, mut pcs) = (now(), kept.pcs.clone());
        for past in pcs.values_mut() {
            past.last.at = past.last.at.min(now);
            past.seen = past.seen.map(|at| at.min(now));
        }
        pcs
    }

    pub(crate) fn note(&self, account: &Status, pc: &str, here: Here) {
        let mut kept = hold(&self.0.kept);
        if kept.email != account.email {
            *kept = Kept { email: account.email.clone(), ..Kept::default() };
        }
        let (at, before) = (now(), kept.pcs.get(pc).copied());
        let seen = if here == Here::No { before.and_then(|past| past.seen) } else { Some(at) };
        kept.pcs.insert(pc.into(), Past { last: Last { here, at }, seen });
        // A newer time alone can wait.
        if before.map(|past| past.last.here) != Some(here) {
            self.save_soon();
        }
    }

    /// What the PC said about waking it. Empty if it cannot be woken.
    pub(crate) fn wakers(&self, account: &Status, pc: &str) -> Vec<String> {
        let kept = hold(&self.0.kept);
        let mine = account.state == State::In && kept.email == account.email;
        kept.wake.get(pc).filter(|_| mine).cloned().unwrap_or_default()
    }

    /// Must come after [`Self::note`], which makes sure that everything here belongs to the account.
    pub(crate) fn note_wakers(&self, pc: &str, cards: Vec<String>) {
        let mut kept = hold(&self.0.kept);
        if !kept.pcs.contains_key(pc) || kept.wake.get(pc).map_or(&[][..], Vec::as_slice) == cards {
            return;
        }
        if cards.is_empty() {
            kept.wake.remove(pc);
        } else {
            kept.wake.insert(pc.into(), cards);
        }
        self.save_soon();
    }

    /// Forgets what does not belong to the account any more.
    pub(crate) fn tidy(&self, account: &Account) {
        if !account.is_read() {
            // Perhaps this device is signed in after all.
            return;
        }
        let (status, devices) = (account.status(), account.devices());
        let mut kept = hold(&self.0.kept);
        let before = kept.pcs.len();
        if status.state != State::In {
            if *kept == Kept::default() {
                return;
            }
            *kept = Kept::default();
        } else if kept.email != status.email {
            *kept = Kept { email: status.email, ..Kept::default() };
        } else {
            kept.pcs.retain(|id, _| devices.iter().any(|device| device.id == *id));
            kept.wake.retain(|id, _| devices.iter().any(|device| device.id == *id));
            if kept.pcs.len() == before {
                return;
            }
        }
        self.save_soon();
    }

    pub(crate) fn save_soon(&self) {
        self.0.wanted.notify_one();
    }

    pub(crate) async fn wanted(&self) {
        self.0.wanted.notified().await;
    }

    /// Writes the file if it says something else, or if that did not work the last time.
    pub(crate) async fn save(&self) {
        let this = self.clone();
        let write = move || {
            let (kept, file) = (hold(&this.0.kept).clone(), &this.0.file);
            let same = *file.read() == kept;
            if same {
                file.settle();
            } else {
                file.change(|before| *before = kept);
            }
        };
        tokio::task::spawn_blocking(write).await.ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signed_in(email: &str) -> Status {
        Status { state: State::In, email: Some(email.into()), problem: None }
    }

    #[test]
    fn only_the_same_account_sees_it_and_a_wrong_clock_does_not_matter() {
        let folder = std::env::temp_dir().join(format!("nodedesk-memory-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (ann, bob) = (signed_in("ann@example.com"), signed_in("bob@example.com"));
        let later = now() + 90_000;
        let text = format!(
            r#"{{"email":"ann@example.com","pcs":{{"a":{{"last":{{"here":"no","at":{later}}},"seen":{later}}}}}}}"#
        );
        std::fs::write(folder.join("seen.json"), text).unwrap();
        let memory = Memory::open(&folder);
        let past = memory.of(&ann)["a"];
        assert!(past.last.here == Here::No && past.last.at <= now() && past.seen <= Some(now()));
        assert!(memory.of(&bob).is_empty());
        assert!(memory.of(&Status { state: State::Out, ..ann.clone() }).is_empty());

        // Being off now says nothing about when it was there.
        memory.note(&ann, "b", Here::Off);
        let seen = memory.of(&ann)["b"].seen;
        assert!(seen.is_some());
        memory.note(&ann, "b", Here::No);
        assert_eq!((memory.of(&ann)["b"].last.here, memory.of(&ann)["b"].seen), (Here::No, seen));
        memory.note(&ann, "c", Here::No);
        assert_eq!(memory.of(&ann)["c"].seen, None);
        memory.note(&bob, "b", Here::Yes);
        assert!(memory.of(&ann).is_empty() && memory.of(&bob).len() == 1);

        // How to wake a PC goes with the PC.
        memory.note_wakers("b", vec!["020304050607".into()]);
        memory.note_wakers("z", vec!["020304050607".into()]);
        assert_eq!(memory.wakers(&bob, "b"), ["020304050607"]);
        assert!(memory.wakers(&ann, "b").is_empty() && memory.wakers(&bob, "z").is_empty());
        memory.note_wakers("b", vec![]);
        assert!(memory.wakers(&bob, "b").is_empty());
        memory.note_wakers("b", vec!["020304050607".into()]);
        memory.note(&ann, "b", Here::Yes);
        assert!(memory.wakers(&ann, "b").is_empty() && memory.wakers(&bob, "b").is_empty(), "another account");

        for damaged in ["", "[broken", r#"{"pcs":{"a":{"last":{"here":"perhaps","at":1}}}}"#] {
            std::fs::write(folder.join("seen.json"), damaged).unwrap();
            assert!(hold(&Memory::open(&folder).0.kept).pcs.is_empty(), "{damaged:?}");
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
