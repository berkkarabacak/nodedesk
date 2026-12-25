//! The account of this device, the other devices in it, and whether the PCs among them are there.

use crate::{hold, Event, Viewer};
use nodedesk_account::{Account, Device, State, Status};
use nodedesk_wire::End;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;
use tokio::sync::watch;
use tokio::task::JoinSet;
use tokio::time::{sleep, sleep_until, Instant};

/// How often the PCs are asked while somebody looks at the list.
const ROUND: Duration = Duration::from_secs(30);
/// How soon a PC is asked again that does not know this device yet.
const AGAIN: Duration = Duration::from_secs(5);
/// An answer that is older says nothing about now.
const OLD: Duration = Duration::from_secs(60);

/// Whether a PC could be controlled at the moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Here {
    Yes,
    /// Connections are turned off there.
    Off,
    /// It does not answer.
    No,
}

/// Another device of the account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Other {
    #[serde(flatten)]
    pub device: Device,
    /// `None` for a phone, and for a PC while it is not known: it may have to hear of this device first, or this
    /// device has no internet connection.
    pub here: Option<Here>,
}

/// What a list of the devices shows, see [`Event::Account`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Overview {
    #[serde(flatten)]
    pub account: Status,
    /// What the others call this device.
    pub name: String,
    /// The others, last used first.
    pub devices: Vec<Other>,
}

impl Overview {
    /// For the time before there is a [`Viewer`]: nobody has asked the PCs yet.
    pub fn of(account: &Account) -> Self {
        Self::new(account, |_| None)
    }

    fn new(account: &Account, here: impl Fn(&str) -> Option<Here>) -> Self {
        // First the state, so that a device that has just signed in never seems to have no others.
        let status = account.status();
        let devices = account.devices().into_iter().map(|device| {
            let here = if is_pc(&device) { here(&device.id) } else { None };
            Other { device, here }
        });
        Self { account: status, name: account.name(), devices: devices.collect() }
    }
}

fn is_pc(device: &Device) -> bool {
    device.platform == "windows"
}

/// What the [`Viewer`] knows about the PCs.
#[derive(Default)]
pub(crate) struct Watch {
    /// Somebody looks at the list. Told once more when all PCs have to be asked again.
    yes: watch::Sender<bool>,
    answers: Mutex<HashMap<String, (Option<Here>, Instant)>>,
    /// The PC that this device is connected to.
    connected: Mutex<Option<String>>,
    /// Told when [`Watch::here`] may be different.
    news: watch::Sender<()>,
}

impl Watch {
    pub fn look(&self, yes: bool) {
        if self.yes.send_if_modified(|before| std::mem::replace(before, yes) != yes) {
            // The answers of the last time may be too old by now.
            self.news.send_replace(());
        }
    }

    /// This device is on another network, where it may reach others.
    pub fn again(&self) {
        self.yes.send_modify(|_| ());
    }

    fn answer(&self, pc: &str, here: Option<Here>) {
        hold(&self.answers).insert(pc.into(), (here, Instant::now()));
        self.news.send_replace(());
    }

    pub fn connected(&self, pc: Option<&str>) {
        *hold(&self.connected) = pc.map(Into::into);
        self.news.send_replace(());
    }

    fn here(&self, pc: &str) -> Option<Here> {
        if hold(&self.connected).as_deref() == Some(pc) {
            return Some(Here::Yes);
        }
        hold(&self.answers).get(pc).filter(|(_, at)| at.elapsed() < OLD).and_then(|(here, _)| *here)
    }
}

impl Viewer {
    /// The same as in the newest [`Event::Account`].
    pub fn overview(&self) -> Overview {
        Overview::new(&self.0.account, |pc| self.0.watch.here(pc))
    }

    pub(crate) fn signed_in(&self) -> bool {
        self.0.account.status().state == State::In
    }

    /// Tells the stage about every change, always from here, so that the last one it hears is the newest.
    pub(crate) async fn report(self) {
        let (mut changes, mut news) = (self.0.account.changes(), self.0.watch.news.subscribe());
        let mut last = None;
        loop {
            let overview = self.overview();
            if overview.account.state != State::In {
                // A device that is not in the account any more does not go on seeing the others.
                self.disconnect();
            }
            if last.as_ref() != Some(&overview) {
                self.tell(Event::Account(overview.clone()));
                last = Some(overview);
            }
            tokio::select! {
                changed = changes.changed() => match changed {
                    // Whoever waits for something to end must hear of it, also if everything is as it was before.
                    Ok(()) => last = None,
                    Err(_) => return,
                },
                _ = news.changed() => {}
            }
        }
    }

    /// Asks all PCs of the list whether they are there, for as long as somebody looks at it.
    pub(crate) async fn ask(self) {
        let (mut watched, mut changes) = (self.0.watch.yes.subscribe(), self.0.account.changes());
        while watched.wait_for(|yes| *yes).await.is_ok() {
            // Whoever comes into the list meanwhile is asked at once.
            let (mut asked, mut answers) = (HashSet::new(), JoinSet::new());
            let next = Instant::now() + ROUND;
            loop {
                for pc in self.0.account.devices().into_iter().filter(is_pc) {
                    if asked.insert(pc.id.clone()) {
                        answers.spawn(self.clone().ask_one(pc.id));
                    }
                }
                tokio::select! {
                    () = sleep_until(next) => break,
                    _ = watched.changed() => break,
                    changed = changes.changed() => if changed.is_err() { return },
                }
            }
        }
    }

    async fn ask_one(self, pc: String) {
        loop {
            let before = self.0.watch.here(&pc);
            let here = match self.0.link.here(&pc).await {
                Some(End::Closed) => Some(Here::Yes),
                Some(End::Off) => Some(Here::Off),
                // Both are in the same account, so it only has not heard of this device yet.
                Some(_) => None,
                None if self.0.link.has_internet() => Some(Here::No),
                // Then the reason is here, and nobody knows about the PC.
                None => None,
            };
            self.0.watch.answer(&pc, here);
            match here {
                None => sleep(AGAIN).await,
                // Perhaps only the way there was slow to open. So a new "no" is checked at once.
                Some(Here::No) if before != Some(Here::No) => {}
                Some(_) => return,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_answer_does_not_count_and_a_connection_always_does() {
        let (watch, now) = (Watch::default(), Instant::now());
        for (pc, here, at) in [("new", Here::Off, now), ("old", Here::Yes, now - OLD)] {
            hold(&watch.answers).insert(pc.into(), (Some(here), at));
        }
        assert_eq!((watch.here("new"), watch.here("old"), watch.here("never")), (Some(Here::Off), None, None));
        watch.connected(Some("new"));
        assert_eq!(watch.here("new"), Some(Here::Yes));
    }
}
