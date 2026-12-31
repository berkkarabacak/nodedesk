//! Sends files and folders to the devices of the account and takes them from there, without a screen. "The second
//! door" in docs/one-app.md has the rules, and `post` in `crates/wire` the messages.
//!
//! Two halves work together and share only the types that are named here:
//! - the disk: [`walk`] makes a [`Plan`](walk::Plan) of what the person chose, [`read`] reads its files, [`nest`]
//!   decides what comes in, [`basket`] puts it into Downloads, with the names from [`names`];
//! - the talk: `talk` begins a connection, `give` sends a batch, `take` receives one, `queue` keeps what waits and
//!   tries again, `past` remembers what is over.
//!
//! The disk half may wait for the disk, so the talk half calls it in `spawn_blocking`.

// A release ends at the first panic, and much in here comes from outside.
#![cfg_attr(not(test), deny(clippy::expect_used, clippy::indexing_slicing, clippy::panic, clippy::unwrap_used))]

pub mod basket;
pub mod check;
pub mod look;
pub mod names;
pub mod nest;
pub mod read;
pub mod walk;

mod give;
mod past;
mod queue;
mod state;
mod take;
mod talk;

pub use look::{Blind, Folder, Root};
pub use past::{First, Outcome, Over, Past, Reason};
pub use queue::{Job, Stage, Wait};

use nest::Nest;
use nodedesk_account::{Account, Device, State as Signed};
use nodedesk_link::{Link, Reader, Session, Writer};
use nodedesk_wire::post::{Miss, Why, MAX_ITEMS, MAX_WAITING};
use nodedesk_wire::store::Store;
use nodedesk_wire::End;
use past::Kept;
use queue::{Order, Saved};
use serde::{Deserialize, Serialize};
use state::{Source, State};
use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::runtime::Handle;
use tokio::sync::{watch, Notify};
use tokio::time::{sleep, sleep_until, timeout, timeout_at, Instant};

/// This device stays awake for so long after the last byte.
const AWAKE: Duration = Duration::from_secs(60);
/// Everything old is looked at so long after the start, and then once a day.
const FIRST_SWEEP: Duration = Duration::from_secs(30);
const SWEEP: Duration = Duration::from_secs(24 * 60 * 60);
/// [`Files::stop`] takes no longer. Most of it is for the notes of what comes in.
const GOODBYE: Duration = Duration::from_millis(800);
const LETTING_GO: Duration = Duration::from_millis(500);
/// While more than this is still to come, a batch waits for a direct way.
const FAR: u64 = 10_000_000_000;

/// Sends and receives files without a screen. Cheap to clone.
#[derive(Clone)]
pub struct Files(Arc<Inner>);

struct Inner {
    link: Link,
    account: Account,
    /// The folder `files` with the notes of the giver.
    notes: PathBuf,
    place: Arc<dyn Place>,
    log: Box<dyn Fn(&str) + Send + Sync>,
    nest: Nest,
    state: Mutex<State>,
    /// `out.json` and `past.json`, as soon as they were read.
    saved: OnceLock<(Store<Saved>, Store<Vec<Kept>>)>,
    /// Something has to be saved.
    dirty: Notify,
    /// Held while something is saved, so that nothing old comes after something new.
    saving: Mutex<()>,
    /// One batch at a time comes from each device.
    turns: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// Every open connection, with a number and the device.
    guests: Mutex<Vec<(u64, String, Session)>>,
    /// Counts them, so that somebody can wait for the last one.
    open: watch::Sender<u64>,
    closing: watch::Sender<bool>,
    /// When the last byte moved, and whether this device was asked to stay awake.
    awake: Mutex<(Option<Instant>, bool)>,
    stirred: Notify,
    /// See [`Files::far_from`].
    far: AtomicU64,
    /// The connections for looking into the folders of other PCs, by their ids.
    looks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<Option<look::Line>>>>>,
    runtime: Handle,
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
    /// The device is not in the account, or it is something that only a newer version knows.
    Unknown,
    /// More than [`MAX_ITEMS`](nodedesk_wire::post::MAX_ITEMS). What is in the folders is counted later, and then the
    /// batch fails with [`Why::Many`](nodedesk_wire::post::Why::Many).
    Many,
    /// [`MAX_WAITING`](nodedesk_wire::post::MAX_WAITING) batches wait for this device already.
    Busy,
}

/// What the device has to do for it. Called on any thread.
pub trait Place: Send + Sync + 'static {
    /// Where files land. `None`: this device cannot take any yet. May wait for the disk, like [`Place::free`].
    fn downloads(&self) -> Option<PathBuf>;
    /// The free bytes of the disk with this folder, or `None` if nobody knows.
    fn free(&self, folder: &Path) -> Option<u64>;
    /// People should not see this folder.
    fn hide(&self, folder: &Path);
    /// Files are on their way, so this device must not fall asleep. `false` comes 60 seconds after the last byte.
    fn busy(&self, on: bool);
    /// Nobody looks at the screen of another device here, and nobody at the one of this device, so files may take the
    /// whole network. Asked often while files move.
    fn alone(&self) -> bool;
    /// Something is different in [`Files::now`]. Comes often while files move.
    fn changed(&self);
    /// A batch is over, for the message of Windows.
    fn over(&self, past: &Past);
    /// Where other devices can begin to look into the folders of this one. Without any, they see nothing. May wait for
    /// the disk.
    fn roots(&self) -> Vec<Root> {
        vec![]
    }
    /// What somebody has marked here, in the window in front or on the desktop. May wait for Windows.
    fn marked(&self) -> Vec<PathBuf> {
        vec![]
    }
    /// Nobody can see the screen of this device now, and nobody may look into its folders either.
    fn locked(&self) -> bool {
        false
    }
    /// The folder with the data of NodeDesk. Others do not see it, and it stays behind when a folder around it is sent.
    fn own(&self) -> Option<PathBuf> {
        None
    }
}

/// Everything that a page shows.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Now {
    pub jobs: Vec<Job>,
    /// The newest first, 30 at most.
    pub past: Vec<Past>,
    /// The ids of devices whose NodeDesk is older and has no door for files.
    pub older: Vec<String>,
}

/// The device on the other side.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct With {
    pub id: String,
    /// The name on the person's list.
    pub name: String,
    /// It is a phone. It can only take files while NodeDesk is open there, so the pages say something else.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub phone: bool,
}

impl From<Device> for With {
    fn from(device: Device) -> Self {
        Self { phone: is_phone(&device), id: device.id, name: device.name }
    }
}

fn is_phone(device: &Device) -> bool {
    device.platform == "android"
}

impl Files {
    /// Has to be called in a tokio runtime. Notes are in `data`, and `log` gets no names and no paths.
    pub fn start(
        link: Link, account: Account, data: &Path, place: Arc<dyn Place>, log: impl Fn(&str) + Send + Sync + 'static,
    ) -> Self {
        let inner = Arc::new(Inner {
            link,
            account,
            notes: data.join("files"),
            nest: Nest::open(data, place.clone()),
            place,
            log: Box::new(log),
            state: Mutex::default(),
            saved: OnceLock::new(),
            dirty: Notify::new(),
            saving: Mutex::default(),
            turns: Mutex::default(),
            guests: Mutex::default(),
            open: watch::Sender::new(0),
            closing: watch::Sender::new(false),
            awake: Mutex::default(),
            stirred: Notify::new(),
            far: AtomicU64::new(FAR),
            looks: Mutex::default(),
            runtime: Handle::current(),
        });
        tokio::spawn(inner.clone().look_after());
        tokio::spawn(inner.clone().stay_awake());
        Self(inner)
    }

    /// A device that the door of this PC has let in. Returns at once.
    pub fn came(&self, session: Session, out: Writer, inn: Reader) {
        let inner = self.0.clone();
        if *inner.closing.borrow() {
            session.end(End::Closing);
            return;
        }
        let devices = inner.account.devices();
        let Some(device) = devices.into_iter().find(|device| device.id == session.id()) else {
            session.end(End::Removed);
            return;
        };
        let with = With::from(device);
        let guest = inner.guest(&with.id, &session);
        let there = inner.clone();
        inner.runtime.spawn(async move {
            let place = there.place.clone();
            // The folder can be on a network drive that does not answer.
            if blocking(move || place.downloads().is_some()).await == Some(true) {
                talk::serve(&there, with, session, out, inn).await;
            } else {
                session.end(End::Closing);
            }
            drop(guest);
        });
    }

    /// Takes everything into the list and returns at once, with the id of the job.
    pub fn send(&self, to: &str, things: Vec<Thing>) -> Result<String, Refused> {
        let devices = self.0.account.devices();
        let device = devices.into_iter().find(|device| device.id == to).ok_or(Refused::Unknown)?;
        if device.platform != "windows" && !is_phone(&device) {
            return Err(Refused::Unknown);
        }
        if things.len() > MAX_ITEMS as usize {
            return Err(Refused::Many);
        }
        let name = match things.as_slice() {
            [Thing::At(path)] => path.file_name().map(|name| name.to_string_lossy().into_owned()),
            [Thing::Open { name, .. }] => Some(name.clone()),
            _ => None,
        };
        // Enough to look again after a restart. What Android has opened is gone then.
        let paths = things.iter().map(|thing| match thing {
            Thing::At(path) => std::path::absolute(path).ok()?.to_str().map(String::from),
            Thing::Open { .. } => None,
        });
        let paths = paths.collect::<Option<Vec<_>>>();
        let order = Order {
            id: new_batch(), with: device.into(), name, files: things.len() as u32, folders: 0,
            size: 0, links: 0, since: now(), after: None, paths, listed: false, looking: true, plan: None, known: false,
            cancel: Cancel::default(), paused: false, halt: Cancel::default(), anyway: false, now: queue::Moving::default(),
        };
        let (id, cancel) = (order.id.clone(), order.cancel.clone());
        {
            let mut state = self.0.state();
            if state.orders.iter().filter(|order| order.with.id == to).count() >= MAX_WAITING {
                return Err(Refused::Busy);
            }
            state.orders.push(order);
        }
        self.0.prepare(id.clone(), Source::Things(things), cancel);
        self.0.changed();
        self.0.wake(to);
        Ok(id)
    }

    /// Ends a batch in either direction. Complete files stay.
    pub fn cancel(&self, id: &str) {
        self.0.cancel_out(id);
        self.0.cancel_in(id);
    }

    /// Lets a batch on its way out wait until it is said to go on. Also after a restart.
    pub fn pause(&self, id: &str, on: bool) {
        self.0.pause(id, on);
    }

    /// Sends a very large batch also if there is no direct way, see [`Wait::Far`].
    pub fn anyway(&self, id: &str) {
        self.0.anyway(id);
    }

    /// Batches with more than this wait for a direct way. For tests, because 10 GB take long.
    #[doc(hidden)]
    pub fn far_from(&self, bytes: u64) {
        self.0.far.store(bytes, Relaxed);
    }

    /// Only what failed, or a batch that did not fit on the disk.
    pub fn again(&self, id: &str) {
        self.0.again(id);
    }

    /// Empties the list of what is over. The received files stay.
    pub fn clear(&self) {
        let gone = std::mem::take(&mut self.0.state().past);
        self.0.drop_lists(gone.into_iter().map(|kept| kept.past.id).collect());
        self.0.changed();
    }

    /// What arrived with this batch and is still there, to be marked in Explorer.
    pub fn arrived(&self, id: &str) -> Vec<PathBuf> {
        let state = self.0.state();
        let kept = state.past.iter().find(|kept| kept.past.id == id && !kept.past.out);
        let paths: Vec<PathBuf> = kept.map(|kept| kept.paths.iter().map(PathBuf::from).collect()).unwrap_or_default();
        drop(state);
        paths.into_iter().filter(|path| path.symlink_metadata().is_ok()).collect()
    }

    pub fn now(&self) -> Now {
        let devices = self.0.account.devices();
        self.0.state().show(|with| match devices.iter().find(|device| device.id == with.id) {
            // It may have got another name.
            Some(device) => device.clone().into(),
            None => with.clone(),
        })
    }

    /// Bytes moved in the last minute.
    pub fn moving(&self) -> bool {
        hold(&self.0.awake).0.is_some_and(|last| last.elapsed() < AWAKE)
    }

    /// This device can be reached now, or somebody looks. `None`: anything may be different.
    pub fn there(&self, device: Option<&str>) {
        for (id, nudge) in &self.0.state().runners {
            if device.is_none_or(|device| device == id) {
                nudge.notify_one();
            }
        }
    }

    /// Saves the notes and says goodbye. Takes at most 800 ms.
    pub async fn stop(&self) {
        let until = Instant::now() + GOODBYE;
        self.0.closing.send_replace(true);
        for (_, _, session) in hold(&self.0.guests).iter() {
            session.end(End::Closing);
        }
        hold(&self.0.looks).clear();
        // Each one saves its notes on its way out.
        timeout(LETTING_GO, self.0.open.subscribe().wait_for(|open| *open == 0)).await.ok();
        let inner = self.0.clone();
        timeout_at(until, blocking(move || inner.save())).await.ok();
    }
}

impl Inner {
    fn state(&self) -> MutexGuard<'_, State> {
        hold(&self.state)
    }

    fn say(&self, line: &str) {
        (self.log)(line);
    }

    /// Something began or ended.
    fn changed(&self) {
        self.dirty.notify_one();
        self.state().shown = Some(Instant::now());
        self.place.changed();
    }

    /// Bytes moved.
    fn moved(&self) {
        let mut awake = hold(&self.awake);
        awake.0 = Some(Instant::now());
        if !awake.1 {
            awake.1 = true;
            self.place.busy(true);
            self.stirred.notify_one();
        }
    }

    async fn stay_awake(self: Arc<Self>) {
        loop {
            self.stirred.notified().await;
            loop {
                let last = hold(&self.awake).0;
                let Some(until) = last.map(|last| last + AWAKE) else { break };
                sleep_until(until).await;
                let mut awake = hold(&self.awake);
                if awake.0 == last {
                    awake.1 = false;
                    self.place.busy(false);
                    break;
                }
            }
        }
    }

    /// Notes an open connection until the answer is dropped.
    fn guest(self: &Arc<Self>, device: &str, session: &Session) -> Guest {
        static NUMBER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let number = NUMBER.fetch_add(1, Relaxed);
        hold(&self.guests).push((number, device.into(), session.clone()));
        self.open.send_modify(|open| *open += 1);
        if *self.closing.borrow() {
            session.end(End::Closing);
        }
        Guest(self.clone(), number)
    }

    /// Ends the connections with this device, or all, in both directions.
    fn end(&self, device: Option<&str>) {
        for (_, id, session) in hold(&self.guests).iter() {
            if device.is_none_or(|device| device == id) {
                session.end(End::Removed);
            }
        }
        hold(&self.looks).retain(|id, _| device.is_some_and(|device| device != id));
    }

    fn turn(&self, device: &str) -> Arc<tokio::sync::Mutex<()>> {
        hold(&self.turns).entry(device.into()).or_default().clone()
    }

    fn is_signed_in(&self) -> bool {
        self.account.is_read() && self.account.status().state == Signed::In
    }

    /// Reads what was saved, and then follows the account.
    async fn look_after(self: Arc<Self>) {
        let mut closing = self.closing.subscribe();
        let there = self.clone();
        blocking(move || there.load()).await;
        tokio::spawn(self.clone().keep());
        let mut changes = self.account.changes();
        let mut sweep = Instant::now() + FIRST_SWEEP;
        loop {
            // Before that, this device only seems to be signed out.
            if self.account.is_read() {
                self.follow().await;
            }
            tokio::select! {
                changed = changes.changed() => if changed.is_err() {
                    return;
                },
                () = sleep_until(sweep) => {
                    sweep = Instant::now() + SWEEP;
                    if self.account.is_read() {
                        let there = self.clone();
                        blocking(move || there.sweep()).await;
                    }
                }
                () = closed(&mut closing) => return,
            }
        }
    }

    /// Saves whatever is new.
    async fn keep(self: Arc<Self>) {
        loop {
            self.dirty.notified().await;
            let there = self.clone();
            if blocking(move || there.save()).await != Some(true) {
                // The disk is full, or another program holds the file.
                sleep(Duration::from_secs(5)).await;
                self.dirty.notify_one();
            }
        }
    }
}

/// An open connection.
struct Guest(Arc<Inner>, u64);

impl Drop for Guest {
    fn drop(&mut self) {
        hold(&self.0.guests).retain(|(number, ..)| *number != self.1);
        self.0.open.send_modify(|open| *open -= 1);
    }
}

/// The person does not want something any more. Cheap to clone.
#[derive(Debug, Clone, Default)]
struct Cancel(Arc<(AtomicBool, Notify)>);

impl Cancel {
    fn want(&self) {
        self.0 .0.store(true, Relaxed);
        self.0 .1.notify_waiters();
    }

    fn is_wanted(&self) -> bool {
        self.0 .0.load(Relaxed)
    }

    fn flag(&self) -> &AtomicBool {
        &self.0 .0
    }

    async fn wanted(&self) {
        let mut told = std::pin::pin!(self.0 .1.notified());
        // From now on, and not only once somebody waits for it.
        told.as_mut().enable();
        if !self.is_wanted() {
            told.await;
        }
    }
}

/// Waits until the app closes.
async fn closed(closing: &mut watch::Receiver<bool>) {
    closing.wait_for(|yes| *yes).await.ok();
}

/// Runs something that waits for the disk. `None` if it could not be done.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    tokio::task::spawn_blocking(work).await.ok()
}

fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Seconds since 1970.
fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs())
}

/// A number that nobody can guess.
fn new_batch() -> String {
    nodedesk_link::new_key().iter().take(16).map(|byte| format!("{byte:02x}")).collect()
}

/// How many items failed for which reason, for the log.
fn reasons(failed: &[Miss]) -> String {
    let mut counts: Vec<(Why, usize)> = vec![];
    for miss in failed {
        match counts.iter_mut().find(|(why, _)| *why == miss.why) {
            Some((_, count)) => *count += 1,
            None => counts.push((miss.why, 1)),
        }
    }
    if counts.is_empty() {
        return String::new();
    }
    let counts: Vec<_> = counts.iter().map(|(why, count)| format!("{count} {why:?}")).collect();
    format!(", {} failed ({})", failed.len(), counts.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nodedesk_wire::post::Why;
    use serde_json::{from_value, json, to_value};

    /// The pages of both apps read exactly this, see "Contract: PC window" in docs/one-app.md.
    #[test]
    fn the_pages_get_what_the_contract_says() {
        let laptop = With { id: "b1".into(), name: "Laptop".into(), phone: false };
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
            id: "ffeeddccbbaa99887766554433221100".into(), out: false, with: With { id: "c2".into(), name: "Phone".into(), phone: true },
            at: 1_766_880_000, state: Outcome::Done, why: None, name: Some("report.pdf".into()), files: 1, size: 52_000,
            failed: 0, first: None, same: 1, left: 0, again: false, open: true,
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
                {"id": "ffeeddccbbaa99887766554433221100", "out": false, "with": {"id": "c2", "name": "Phone", "phone": true},
                 "at": 1766880000, "state": "done", "why": null, "name": "report.pdf", "files": 1, "size": 52000,
                 "failed": 0, "first": null, "same": 1, "left": 0, "again": false, "open": true}
            ],
            "older": ["d3"]
        }));
        let waits = [Wait::Away, Wait::NoInternet, Wait::Off, Wait::Older, Wait::Far, Wait::Paused];
        assert_eq!(to_value(waits).unwrap(), json!(["away", "noInternet", "off", "older", "far", "paused"]));
        assert_eq!(to_value(Stage::Reading).unwrap(), json!("reading"));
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
