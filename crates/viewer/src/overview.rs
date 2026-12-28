//! The account of this device, the other devices in it, and whether the PCs among them are there.

use crate::memory::{now, Last, Memory, Past};
use crate::{hold, Event, State as Going, Viewer, Why};
use nodedesk_account::{Account, Device, State, Status};
use nodedesk_wire::End;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;
use tokio::sync::watch;
use tokio::task::JoinSet;
use tokio::time::{sleep, sleep_until, timeout, Instant};

/// How often the PCs are asked while somebody looks at the list.
const ROUND: Duration = Duration::from_secs(30);
/// How soon a PC is asked again that does not know this device yet.
const AGAIN: Duration = Duration::from_secs(5);
/// An answer that is older says nothing about now.
const OLD: Duration = Duration::from_secs(60);
/// The longest time that [`Overview::asking`] is true. A PC that is not there is asked twice, six seconds each.
const LOUD: Duration = Duration::from_secs(13);
/// How often it is saved that a PC is still there.
const SAVE: Duration = Duration::from_secs(300);

/// Whether a PC could be controlled at the moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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
    /// The last answer that was proven, also from before a restart. A "no" gets here only when the second
    /// question had no answer either.
    pub last: Option<Last>,
    /// When it could be reached last, in seconds since 1970.
    pub seen: Option<u64>,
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
    /// The list was opened or refreshed just now, and not all PCs have answered yet.
    pub asking: bool,
}

impl Overview {
    /// For the time before there is a [`Viewer`]: nobody has asked the PCs yet.
    pub fn of(account: &Account, memory: &Memory) -> Self {
        Self::new(account, memory, &Watch::default())
    }

    fn new(account: &Account, memory: &Memory, watch: &Watch) -> Self {
        // First the state, so that a device that has just signed in never seems to have no others.
        let status = account.status();
        let mut past = memory.of(&status);
        let waiting = watch.waiting();
        let mut asking = false;
        let devices = account.devices().into_iter().map(|device| {
            if !is_pc(&device) {
                return Other { device, here: None, last: None, seen: None };
            }
            asking |= waiting.contains(&device.id);
            let here = watch.here(&device.id);
            let (last, seen) = past.remove(&device.id).map_or((None, None), |Past { last, seen }| (Some(last), seen));
            Other { device, here, last, seen }
        });
        let devices = devices.collect();
        Self { account: status, name: account.name(), devices, asking }
    }

    /// Whether both say the same, apart from the times. Those go on with every answer.
    fn like(&self, other: &Self) -> bool {
        let timeless = |overview: &Self| {
            let mut overview = overview.clone();
            for other in &mut overview.devices {
                other.last = other.last.map(|last| Last { at: 0, ..last });
                other.seen = other.seen.map(|_| 0);
            }
            overview
        };
        timeless(self) == timeless(other)
    }
}

fn is_pc(device: &Device) -> bool {
    device.platform == "windows"
}

/// The questions that are on their way.
#[derive(Default)]
struct Round {
    asked: HashSet<String>,
    /// The PCs that the person waits for, and until when.
    waiting: HashSet<String>,
    until: Option<Instant>,
}

impl Round {
    fn wait_for(&mut self, pcs: Vec<String>) {
        (self.waiting, self.until) = (pcs.into_iter().collect(), Some(Instant::now() + LOUD));
    }

    fn is_loud(&self) -> bool {
        self.until.is_some_and(|until| until > Instant::now())
    }
}

/// What a PC said, or how it kept silent.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Answer {
    Sure(Here),
    /// It will be asked again at once.
    PerhapsNot,
    /// Nobody knows, and it will be asked again soon.
    Unknown,
}

/// What a PC said, and when it was on both clocks. The first one stands still while a phone sleeps, and the second
/// one can be set.
type Said = (Option<Here>, Instant, u64);

/// What the [`Viewer`] knows about the PCs.
#[derive(Default)]
pub(crate) struct Watch {
    /// Somebody looks at the list. Told once more when all PCs have to be asked again on another way.
    yes: watch::Sender<bool>,
    /// Told when the person wants to know it now.
    refreshed: watch::Sender<()>,
    round: Mutex<Round>,
    answers: Mutex<HashMap<String, Said>>,
    /// The PC that this device is connected to.
    connected: Mutex<Option<String>>,
    /// Told when [`Watch::here`] may be different.
    news: watch::Sender<()>,
}

impl Watch {
    fn look(&self, yes: bool, pcs: Vec<String>) {
        let changed = self.yes.send_if_modified(|before| {
            if *before == yes {
                return false;
            }
            *before = yes;
            // Without anybody who looks, nobody asks and nobody waits.
            hold(&self.round).wait_for(if yes { pcs } else { vec![] });
            true
        });
        if changed {
            // The answers of the last time may be too old by now.
            self.news.send_replace(());
        }
    }

    fn refresh(&self, pcs: Vec<String>) {
        if *self.yes.borrow() {
            hold(&self.round).wait_for(pcs);
        }
        self.refreshed.send_replace(());
    }

    /// This device is on another network, where it may reach others.
    pub fn again(&self) {
        self.yes.send_modify(|_| ());
    }

    /// Whether this PC has to be asked. It has not if that is under way.
    fn begin(&self, pc: &str) -> bool {
        let unknown = self.here(pc).is_none();
        let mut round = hold(&self.round);
        let waits = unknown && round.is_loud() && round.waiting.insert(pc.into());
        let ask = round.asked.insert(pc.into());
        drop(round);
        if waits {
            self.news.send_replace(());
        }
        ask
    }

    fn note(&self, pc: &str, here: Option<Here>) {
        hold(&self.answers).insert(pc.into(), (here, Instant::now(), now()));
    }

    fn answer(&self, pc: &str, answer: Answer) {
        let here = match answer {
            Answer::Sure(here) => Some(here),
            Answer::PerhapsNot => Some(Here::No),
            Answer::Unknown => None,
        };
        self.note(pc, here);
        {
            // Both at once: whoever refreshes in between would wait for a question that is over.
            let mut round = hold(&self.round);
            if answer != Answer::PerhapsNot {
                round.waiting.remove(pc);
            }
            if let Answer::Sure(_) = answer {
                round.asked.remove(pc);
            }
        }
        self.news.send_replace(());
    }

    /// The PCs that the person waits for.
    fn waiting(&self) -> HashSet<String> {
        let round = hold(&self.round);
        if round.is_loud() { round.waiting.clone() } else { HashSet::new() }
    }

    /// When the person stops waiting, whatever happens.
    fn patience(&self) -> Option<Instant> {
        let round = hold(&self.round);
        round.until.filter(|_| round.is_loud() && !round.waiting.is_empty())
    }

    fn here(&self, pc: &str) -> Option<Here> {
        if hold(&self.connected).as_deref() == Some(pc) {
            return Some(Here::Yes);
        }
        let new = |(_, at, time): &&Said| {
            at.elapsed() < OLD && now().checked_sub(*time).is_some_and(|age| age < OLD.as_secs())
        };
        hold(&self.answers).get(pc).filter(new).and_then(|(here, ..)| *here)
    }
}

impl Viewer {
    /// The same as in the newest [`Event::Account`].
    pub fn overview(&self) -> Overview {
        Overview::new(&self.0.account, &self.0.memory, &self.0.watch)
    }

    /// Somebody looks at the list of devices, or does not any more.
    pub fn watched(&self, yes: bool) {
        self.0.account.watched(yes);
        self.0.watch.look(yes, self.pcs());
        if !yes {
            // The phone may stop the app at any time from now on.
            self.0.memory.save_soon();
        }
    }

    /// Reads the list again and asks every PC in it again. An [`Event::Account`] follows in any case. The
    /// questions that are on their way go on.
    pub fn refresh(&self) {
        self.0.account.refresh();
        self.0.watch.refresh(self.pcs());
    }

    /// How it goes with the connection to this PC.
    pub(crate) fn connection(&self, pc: &str, state: Going, why: Option<Why>) {
        let watch = &self.0.watch;
        let off = why == Some(Why::Off);
        // Whether what it answered before says nothing any more.
        let stale = match state {
            Going::Connected => watch.here(pc) != Some(Here::Yes),
            // Only when it breaks. This comes again after every try, and what the PC answers meanwhile counts.
            Going::Reconnecting => hold(&watch.connected).is_some(),
            Going::Connecting | Going::Ended => false,
        };
        if off {
            watch.note(pc, Some(Here::Off));
            self.remember(pc, Here::Off);
        } else if stale {
            hold(&watch.answers).remove(pc);
        }
        let now = (state == Going::Connected).then(|| pc.to_string());
        let before = std::mem::replace(&mut *hold(&watch.connected), now.clone());
        // It was there until now, or is from now on.
        for there in before.iter().chain(&now).filter(|there| !off || *there != pc) {
            self.remember(there, Here::Yes);
        }
        watch.news.send_replace(());
    }

    fn pcs(&self) -> Vec<String> {
        self.0.account.devices().into_iter().filter(is_pc).map(|device| device.id).collect()
    }

    fn remember(&self, pc: &str, here: Here) {
        // An answer may come after somebody has signed out.
        if self.0.account.knows(pc) {
            self.0.memory.note(&self.0.account.status(), pc, here);
        }
    }

    /// Saves what the PCs answered, from one place, so that the newest is always written last.
    pub(crate) async fn keep(self) {
        loop {
            if timeout(SAVE, self.0.memory.wanted()).await.is_err() {
                let connected = hold(&self.0.watch.connected).clone();
                if let Some(pc) = connected {
                    self.remember(&pc, Here::Yes);
                }
            }
            self.0.memory.save().await;
        }
    }

    pub(crate) fn signed_in(&self) -> bool {
        self.0.account.status().state == State::In
    }

    /// Tells the stage about every change, always from here, so that the last one it hears is the newest.
    pub(crate) async fn report(self) {
        let watch = &self.0.watch;
        let (mut changes, mut news) = (self.0.account.changes(), watch.news.subscribe());
        let mut refreshed = watch.refreshed.subscribe();
        let mut last: Option<Overview> = None;
        loop {
            self.0.memory.tidy(&self.0.account);
            // Before the overview, which would otherwise be the last one and still say that somebody waits.
            let patience = watch.patience();
            let overview = self.overview();
            if overview.account.state != State::In {
                // A device that is not in the account any more does not go on seeing the others.
                self.disconnect();
            }
            if !last.as_ref().is_some_and(|last| last.like(&overview)) {
                self.tell(Event::Account(overview.clone()));
                last = Some(overview);
            }
            let over = async {
                match patience {
                    Some(until) => sleep_until(until).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                changed = changes.changed() => match changed {
                    // Whoever waits for something to end must hear of it, also if everything is as it was before.
                    Ok(()) => last = None,
                    Err(_) => return,
                },
                _ = refreshed.changed() => last = None,
                _ = news.changed() => {}
                () = over => {}
            }
        }
    }

    /// Asks all PCs of the list whether they are there, for as long as somebody looks at it.
    pub(crate) async fn ask(self) {
        let watch = &self.0.watch;
        let (mut watched, mut changes) = (watch.yes.subscribe(), self.0.account.changes());
        let mut refreshed = watch.refreshed.subscribe();
        while watched.wait_for(|yes| *yes).await.is_ok() {
            // Whoever comes into the list meanwhile is asked at once.
            let (mut known, mut answers) = (HashSet::new(), JoinSet::new());
            // The questions of the round before ended with it.
            hold(&watch.round).asked.clear();
            let mut next = Instant::now() + ROUND;
            loop {
                while answers.try_join_next().is_some() {}
                for pc in self.pcs() {
                    if known.insert(pc.clone()) && watch.begin(&pc) {
                        answers.spawn(self.clone().ask_one(pc));
                    }
                }
                tokio::select! {
                    () = sleep_until(next) => break,
                    _ = watched.changed() => break,
                    _ = refreshed.changed() => {
                        known.clear();
                        next = Instant::now() + ROUND;
                    }
                    changed = changes.changed() => if changed.is_err() { return },
                }
            }
        }
    }

    async fn ask_one(self, pc: String) {
        let watch = &self.0.watch;
        let mut refreshed = watch.refreshed.subscribe();
        let mut silent = watch.here(&pc) == Some(Here::No);
        loop {
            let answer = match self.0.link.here(&pc).await {
                Some(End::Closed) => Answer::Sure(Here::Yes),
                Some(End::Off) => Answer::Sure(Here::Off),
                // Both are in the same account, so it only has not heard of this device yet.
                Some(_) => Answer::Unknown,
                // Then the reason is here, and nobody knows about the PC.
                None if !self.0.link.has_internet() => Answer::Unknown,
                None if silent => Answer::Sure(Here::No),
                // Perhaps only the way there was slow to open. So a new "no" is checked at once.
                None => Answer::PerhapsNot,
            };
            silent = answer == Answer::PerhapsNot;
            refreshed.mark_unchanged();
            if let Answer::Sure(here) = answer {
                self.remember(&pc, here);
            }
            watch.answer(&pc, answer);
            match answer {
                Answer::Sure(_) => return,
                Answer::PerhapsNot => {}
                Answer::Unknown => tokio::select! {
                    () = sleep(AGAIN) => {}
                    _ = refreshed.changed() => {}
                },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_answer_does_not_count_and_a_connection_always_does() {
        let watch = Watch::default();
        let (at, time) = (Instant::now(), now());
        let answers = [
            ("new", Here::Off, at, time),
            ("old", Here::Yes, at - OLD, time),
            // The phone has slept since then, or its clock was wrong.
            ("slept", Here::Yes, at, time - 61),
            ("future", Here::Yes, at, time + 600),
        ];
        for (pc, here, at, time) in answers {
            hold(&watch.answers).insert(pc.into(), (Some(here), at, time));
        }
        assert_eq!(["new", "old", "slept", "future", "never"].map(|pc| watch.here(pc)), [Some(Here::Off), None, None, None, None]);
        *hold(&watch.connected) = Some("new".into());
        assert_eq!(watch.here("new"), Some(Here::Yes));
    }

    #[test]
    fn somebody_waits_until_the_last_one_has_answered_but_never_for_long() {
        let watch = Watch::default();
        let waiting = || watch.waiting().len();
        watch.refresh(vec!["a".into()]);
        assert_eq!(waiting(), 0, "nobody looks");
        watch.look(true, ["a", "b", "c"].map(Into::into).to_vec());
        assert!(watch.begin("a") && watch.begin("b") && watch.begin("c") && !watch.begin("a"));
        watch.answer("a", Answer::Sure(Here::Yes));
        // It does not know this device yet, which is an answer too.
        watch.answer("b", Answer::Unknown);
        watch.answer("c", Answer::PerhapsNot);
        assert_eq!((waiting(), watch.here("c")), (1, Some(Here::No)));
        // The third question is still under way, and so is the second one, in a way.
        watch.refresh(["a", "b", "c"].map(Into::into).to_vec());
        assert_eq!((waiting(), ["a", "b", "c"].map(|pc| watch.begin(pc))), (3, [true, false, false]));
        for pc in ["a", "b", "c"] {
            watch.answer(pc, Answer::Sure(Here::No));
        }
        assert_eq!((waiting(), watch.patience()), (0, None));
        // Somebody new came into the list meanwhile. That is told, but only once.
        let mut news = watch.news.subscribe();
        assert!(watch.begin("d") && news.has_changed().unwrap());
        assert!(waiting() == 1 && watch.patience().is_some());
        news.mark_unchanged();
        assert!(!watch.begin("d") && !news.has_changed().unwrap());
        hold(&watch.round).until = Some(Instant::now());
        assert_eq!((waiting(), watch.patience()), (0, None));
        // The next questions are silent.
        assert!(watch.begin("e"));
        assert_eq!(waiting(), 0);
    }
}
