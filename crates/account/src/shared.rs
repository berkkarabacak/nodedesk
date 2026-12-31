//! The settings that belong to the person and not to one device. They are the same on all devices of the account.
//!
//! They are in one file in the hidden folder, and "Shared settings" in docs/one-app.md has the rules. Every value
//! comes with the time of its last change, and the newest counts. So it does not matter in which order devices read
//! and write: a change that somebody else has overwritten comes back, because its device still has it.

use crate::google::{File, Trouble};
use crate::{Account, Inner, Problem};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

/// Which file it is, in its properties. Older versions skip it, because it has no `id`.
const WHAT: (&str, &str) = ("what", "settings");
/// All of them together. NodeDesk needs a few thousand bytes.
const LONGEST: usize = 64 << 10;
const LONGEST_NAME: usize = 64;
const MOST: usize = 200;
/// A clock that is far ahead must leave room for later changes.
const LATEST: u64 = 1 << 52;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Entry {
    /// `null`: the person has put it back to what it was at first.
    value: Value,
    /// In milliseconds since 1970.
    at: u64,
}

type Entries = BTreeMap<String, Entry>;

/// The file `shared.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Shared {
    /// This device keeps its settings to itself.
    off: bool,
    /// Those of the account have been read since this device signed in.
    read: bool,
    /// Something was changed here, and the account does not have it yet.
    waiting: bool,
    file: Option<String>,
    /// Of that file, when it was read or written last.
    modified: String,
    all: Entries,
}

impl Shared {
    /// What is left after signing out. Another account has settings of its own.
    pub fn alone(&self) -> Self {
        Self { off: self.off, ..Self::default() }
    }

    fn values(&self) -> BTreeMap<String, Value> {
        self.all.iter().map(|(name, entry)| (name.clone(), entry.value.clone())).collect()
    }

    /// True if anything is new.
    fn change(&mut self, name: String, value: Value, now: u64) -> bool {
        let before = self.all.get(&name);
        let fits = name.len() <= LONGEST_NAME && (before.is_some() || self.all.len() < MOST);
        if !fits || before.is_some_and(|before| before.value == value) {
            return false;
        }
        // It is newer than what it takes the place of, whatever the clocks say.
        let at = before.map_or(now, |before| now.max(before.at + 1)).min(LATEST);
        self.all.insert(name, Entry { value, at });
        true
    }

    /// The newest of each counts, and of two from the same moment the one of the account.
    fn merge(&mut self, theirs: &Entries) {
        for (name, entry) in theirs {
            if self.all.get(name).is_none_or(|own| own.at <= entry.at) {
                self.all.insert(name.clone(), entry.clone());
            }
        }
    }
}

/// Skips what makes no sense. `None` if the file is too large to be one of NodeDesk.
fn read(bytes: &[u8]) -> Option<Entries> {
    if bytes.len() > LONGEST {
        return None;
    }
    let all: Map<String, Value> = serde_json::from_slice(bytes).unwrap_or_default();
    let entry = |(name, entry): (String, Value)| {
        let entry: Entry = serde_json::from_value(entry).ok().filter(|_| name.len() <= LONGEST_NAME)?;
        Some((name, Entry { at: entry.at.min(LATEST), ..entry }))
    };
    Some(all.into_iter().filter_map(entry).take(MOST).collect())
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_millis() as u64)
}

impl Account {
    /// The settings of the person, as far as this device knows. `None` while it is signed out, has not read them
    /// yet, or keeps its own. [`Account::changes`] tells when they are different.
    pub fn settings(&self) -> Option<BTreeMap<String, Value>> {
        let signed_in = self.inner.signed_in();
        let shared = self.inner.shared.read();
        (signed_in && shared.read && !shared.off).then(|| shared.values())
    }

    /// The person has changed these here just now. Does nothing while [`Account::settings`] says `None`.
    pub fn keep(&self, changes: BTreeMap<String, Value>) {
        if self.settings().is_none() {
            return;
        }
        let now = now();
        let mut trial = self.inner.shared.read().clone();
        if changes.into_iter().fold(false, |any, (name, value)| trial.change(name, value, now) || any) {
            // Nothing else changes `all` but a look at Google, and what that brings is as new.
            self.inner.shared.change(|shared| {
                shared.merge(&trial.all);
                shared.waiting = true;
            });
            self.refresh();
        }
    }

    /// Whether this device has the same settings as the others.
    pub fn shares(&self) -> bool {
        !self.inner.shared.read().off
    }

    pub fn share(&self, on: bool) {
        if self.shares() != on {
            // What was changed here meanwhile is not newer than what the others have.
            self.inner.shared.change(|shared| *shared = Shared { off: !on, ..Shared::default() });
            self.inner.tell();
            self.refresh();
        }
    }
}

impl Inner {
    /// Reads and writes the settings after a look at the list. False if that did not work. It never says so to the
    /// person: everything else works without it.
    pub(crate) async fn follow_settings(&self) -> bool {
        let _turn = self.turn.lock().await;
        let Some(files) = self.moment().settings.take() else { return true };
        let off = self.shared.read().off;
        off || !self.signed_in() || self.exchange(files).await.is_ok()
    }

    async fn exchange(&self, mut files: Vec<File>) -> Result<(), Problem> {
        let before = self.shared.read().clone();
        if let (Some(file), true) = (&before.file, files.is_empty()) {
            // The list can be behind. The file itself tells for sure.
            if self.ask(|token| async move { self.web.exists(&token, file).await }).await? {
                files.push(File { id: file.clone(), modified: before.modified.clone(), ..File::default() });
            }
        }
        // Two devices may have made one at the same time. All of them agree on the one that stays.
        files.sort_by(|a, b| a.id.cmp(&b.id));
        let mut there = files.iter();
        let Some(first) = there.next() else {
            self.settled(&before, |shared| shared.read = true);
            let all = self.shared.read().all.clone();
            if all.is_empty() {
                return Ok(());
            }
            let text = &json!(all).to_string();
            let what = &json!({ WHAT.0: WHAT.1 });
            let made = self.ask(|token| async move { self.web.make(&token, what, text).await }).await?;
            self.sent(&before, &made, &all);
            return Ok(());
        };
        let known = before.file.as_ref() == Some(&first.id) && before.modified == first.modified;
        let mut right = known && !before.waiting && files.len() == 1;
        if !known || files.len() > 1 || !before.read {
            for file in &files {
                let id = &file.id;
                let bytes = self.ask(|token| async move {
                    match self.web.content(&token, id).await {
                        // Somebody else was quicker with a second one.
                        Err(Trouble::Missing) => Ok(vec![]),
                        other => other,
                    }
                });
                let Some(theirs) = read(&bytes.await?) else {
                    self.say("Settings: the file in the account is too large");
                    return Ok(());
                };
                self.settled(&before, |shared| {
                    shared.merge(&theirs);
                    shared.read = true;
                });
                right = files.len() == 1 && self.shared.read().all == theirs;
            }
        }
        if right {
            self.settled(&before, |shared| {
                shared.file = Some(first.id.clone());
                shared.modified = first.modified.clone();
                shared.waiting = false;
            });
            return Ok(());
        }
        let all = self.shared.read().all.clone();
        let (id, text) = (&first.id, &json!(all).to_string());
        let written = self.ask(|token| async move { self.web.write(&token, id, text).await }).await?;
        self.sent(&before, &written, &all);
        for file in there {
            self.drop_file(&file.id).await?;
        }
        Ok(())
    }

    /// The file holds `all` now.
    fn sent(&self, before: &Shared, file: &File, all: &Entries) {
        self.settled(before, |shared| {
            shared.file = Some(file.id.clone());
            shared.modified = file.modified.clone();
            // Something may have been changed here meanwhile.
            shared.waiting = shared.all != *all;
        });
        self.say("Settings: sent to the account");
        if self.shared.read().waiting {
            self.wanted.notify_one();
        }
    }

    /// Saves it if the person has not signed out or turned it off meanwhile, and tells if there are other settings.
    fn settled(&self, before: &Shared, change: impl FnOnce(&mut Shared)) {
        let _moment = self.moment();
        let old = self.shared.read().clone();
        if !self.signed_in() || old.off != before.off {
            return;
        }
        let mut new = old.clone();
        change(&mut new);
        if new == old {
            return;
        }
        let told = new.read != old.read || new.values() != old.values();
        self.shared.change(|shared| *shared = new);
        if told {
            self.say("Settings: new ones from the account");
            self.tell();
        }
    }
}

/// The files with settings among those in the hidden folder.
pub(crate) fn among(files: &[File]) -> Vec<File> {
    files.iter().filter(|file| file.device().is_none() && file.get(WHAT.0) == WHAT.1).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(all: &[(&str, Value, u64)]) -> Shared {
        let entry = |(name, value, at): &(&str, Value, u64)| (name.to_string(), Entry { value: value.clone(), at: *at });
        Shared { all: all.iter().map(entry).collect(), ..Shared::default() }
    }

    #[test]
    fn the_newest_of_each_counts_in_any_order() {
        let one = with(&[("a", json!(1), 5), ("b", json!(1), 9), ("c", json!(1), 1)]);
        let two = with(&[("a", json!(2), 7), ("b", json!(2), 3), ("d", Value::Null, 2)]);
        let (mut left, mut right) = (one.clone(), two.clone());
        left.merge(&two.all);
        right.merge(&one.all);
        assert_eq!(left, right);
        assert_eq!(json!(left.values()), json!({ "a": 2, "b": 1, "c": 1, "d": null }));
        let mut same = with(&[("a", json!(3), 7)]);
        same.merge(&two.all);
        assert_eq!(same.values()["a"], 2, "of two from the same moment the one of the account");
    }

    #[test]
    fn a_change_is_newer_than_what_was_there_although_the_clock_is_behind() {
        let mut all = with(&[("a", json!(1), 1000)]);
        assert!(!all.change("a".into(), json!(1), 2000), "it is the same");
        assert!(all.change("a".into(), json!(2), 10));
        assert_eq!(all.all["a"].at, 1001);
        assert!(all.change("a".into(), Value::Null, 3000) && all.all["a"].at == 3000);
        assert!(!all.change("n".repeat(65), json!(1), 1));
        for n in 0..300 {
            all.change(format!("{n}"), json!(n), 1);
        }
        assert_eq!(all.all.len(), MOST);
        assert!(all.change("a".into(), json!(4), 1), "one that is there can always be changed");
    }

    #[test]
    fn a_damaged_file_costs_nothing_but_what_is_damaged() {
        assert_eq!(read(b""), Some(Entries::new()));
        assert_eq!(read(b"[1]"), Some(Entries::new()));
        let all = read(br#"{"a":{"value":true,"at":3},"b":7,"c":{"value":1,"at":-1},"d":{"value":2,"at":18446744073709551615}}"#);
        let all = all.unwrap();
        assert_eq!(all.keys().collect::<Vec<_>>(), ["a", "d"]);
        let mut all = Shared { all, ..Shared::default() };
        assert!(all.change("d".into(), json!(3), 5), "a clock that is far ahead does not stop later changes");
        assert_eq!(read(&vec![b' '; LONGEST + 1]), None);
    }
}
