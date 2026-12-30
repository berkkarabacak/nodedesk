//! What waits to be sent, for each device in its order, and when to try again. It is kept in `files/out.json`, and the
//! [`Plan`](crate::walk::Plan) of each batch in a file beside it.

use crate::give::{self, Given, Kept as Open};
use crate::past::{Outcome, Over, Reason};
use crate::talk::{self, Line, Missed};
use crate::walk::Plan;
use crate::{closed, Cancel, Inner, With};
use nodedesk_wire::post::{Miss, Why};
use nodedesk_wire::End;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;
use tokio::time::{sleep, sleep_until, Instant};

/// The caller leaves after so long with nothing to do.
const IDLE: Duration = Duration::from_secs(10);
/// The first pauses between two tries, in seconds. Then every minute for an hour, then every 5 minutes.
const PAUSES: [u64; 6] = [1, 2, 4, 8, 15, 30];
const MINUTES: usize = 60;
const RARELY: Duration = Duration::from_secs(300);
/// Whoever says all the time that the device is there must not make this one call all the time.
const LEAST: Duration = Duration::from_millis(500);
/// Then a batch is over, in seconds.
pub(crate) const TOO_LATE: u64 = 7 * 24 * 60 * 60;

/// A batch that is not over, in either direction.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: String,
    /// This device is the one that sends.
    pub out: bool,
    pub with: With,
    pub state: Stage,
    /// Only for [`Stage::Waiting`]. `None` there: another batch is before it, or this device is just calling.
    pub why: Option<Wait>,
    /// The one file or folder that is sent. `None` if there are several.
    pub name: Option<String>,
    /// Without folders.
    pub files: u32,
    /// The present one, counted from 1. 0 before the first.
    pub nth: u32,
    /// While it is read again: so many of them were.
    pub bytes: u64,
    pub size: u64,
    /// The seconds that it still needs. `None` for the first 3 seconds and while nothing moves.
    pub left: Option<u64>,
    /// No forwarding server in between. `None` without a connection.
    pub direct: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    Waiting,
    /// Walks through the folders.
    Looking,
    /// Reads again what the other side has already, after a restart.
    Checking,
    Moving,
    /// Everything is there, and the taker reads it again.
    Reading,
}

/// What a batch waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Wait {
    Away,
    /// This device has no internet connection.
    NoInternet,
    /// Connections are turned off there.
    Off,
    /// NodeDesk there is older and has no door for files.
    Older,
    /// There is no direct way, and this is too much for a forwarding server.
    Far,
    /// The person wants it to wait.
    Paused,
}

/// One batch that waits or goes out. Cheap to clone.
#[derive(Debug, Clone)]
pub(crate) struct Order {
    pub id: String,
    pub with: With,
    pub name: Option<String>,
    pub files: u32,
    pub folders: u32,
    pub size: u64,
    pub links: u32,
    /// When something of it moved last, in seconds since 1970, or when it was chosen.
    pub since: u64,
    pub after: Option<String>,
    /// What the person chose, until it was looked through.
    pub paths: Option<Vec<String>>,
    /// The plan is in its file.
    pub listed: bool,
    /// Somebody works on the plan.
    pub looking: bool,
    pub plan: Option<Arc<Plan>>,
    /// The other device has heard of it, so it has to hear of the end too.
    pub known: bool,
    pub cancel: Cancel,
    /// The person wants it to wait, and `halt` says so to whoever sends it.
    pub paused: bool,
    pub halt: Cancel,
    /// The person wants it also without a direct way.
    pub anyway: bool,
    pub now: Moving,
}

/// Where a batch is, in either direction.
#[derive(Debug, Clone, Default)]
pub(crate) struct Moving {
    /// Something of it is on its way at the moment, or could be.
    pub on: bool,
    pub checking: bool,
    /// Something arrived since it began.
    pub moved: bool,
    /// Everything before this item is settled.
    pub next: u32,
    pub nth: u32,
    pub bytes: u64,
    /// After a restart, nobody here knows how much is there already. The first answer says it.
    pub unsure: bool,
    /// Everything is there, and since then so many bytes of it were read again.
    pub reading: Option<(Instant, u64)>,
    /// The bytes of everything before item `next`. Only for what comes in.
    pub before: u64,
    pub direct: Option<bool>,
    pub speed: Speed,
    /// Since when it has been on its way without a break, and what was there already.
    pub begun: Option<(Instant, u64)>,
}

impl Moving {
    pub fn begin(&mut self, direct: bool) {
        (self.on, self.checking, self.moved, self.direct) = (true, false, false, Some(direct));
        self.reading = None;
        self.speed = Speed::default();
        self.begun = Some((Instant::now(), self.bytes));
    }

    pub fn rest(&mut self) {
        (self.on, self.checking, self.direct, self.begun) = (false, false, None, None);
        self.reading = None;
        self.speed = Speed::default();
    }

    pub fn is_at(&mut self, bytes: u64) {
        (self.bytes, self.unsure) = (bytes, false);
        self.speed.note(bytes, Instant::now());
    }

    pub fn is_read(&mut self, bytes: u64) {
        let now = Instant::now();
        if self.reading.is_none() {
            self.speed = Speed::default();
        }
        self.reading = Some((self.reading.map_or(now, |(since, _)| since), bytes));
        self.speed.note(bytes, now);
    }

    /// So many bytes were read again, if it takes long enough for somebody to read about it.
    pub fn is_reading(&self) -> Option<u64> {
        self.reading.filter(|(since, _)| since.elapsed() >= Duration::from_secs(1)).map(|(_, bytes)| bytes)
    }
}

/// How fast it goes, worked out from the last ten seconds.
#[derive(Debug, Clone, Default)]
pub(crate) struct Speed(VecDeque<(Instant, u64)>);

impl Speed {
    const MEMORY: Duration = Duration::from_secs(10);
    const LEAST: Duration = Duration::from_secs(3);
    const APART: Duration = Duration::from_millis(200);

    fn note(&mut self, bytes: u64, now: Instant) {
        // A file that comes once more begins at a smaller number.
        if self.0.back().is_some_and(|(_, last)| *last > bytes) {
            self.0.clear();
        }
        if self.0.back().is_none_or(|(at, last)| now - *at >= Self::APART && *last < bytes) {
            self.0.push_back((now, bytes));
        }
        while self.0.front().is_some_and(|(at, _)| now - *at > Self::MEMORY) {
            self.0.pop_front();
        }
    }

    /// The seconds until the end.
    pub fn left(&self, size: u64, now: Instant) -> Option<u64> {
        let (last, bytes) = self.0.back()?;
        let (first, before) = self.0.iter().find(|(at, _)| now.saturating_duration_since(*at) <= Self::MEMORY)?;
        let time = now.saturating_duration_since(*first);
        if time < Self::LEAST || now.saturating_duration_since(*last) > Self::LEAST || bytes <= before {
            return None;
        }
        let rate = (bytes - before) as f64 / time.as_secs_f64();
        Some((size.saturating_sub(*bytes) as f64 / rate).ceil() as u64)
    }
}

/// The file `out.json`. Damaged or missing, nothing waits.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Saved {
    /// Another account must not go on with what this one began.
    pub email: Option<String>,
    pub orders: Vec<SavedOrder>,
    pub cancelled: Vec<Cancelled>,
    /// The devices that brought something. When one of them is removed, its unfinished files have to go.
    pub from: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SavedOrder {
    pub id: String,
    pub with: With,
    pub name: Option<String>,
    pub files: u32,
    pub folders: u32,
    pub size: u64,
    pub links: u32,
    pub since: u64,
    pub after: Option<String>,
    pub paths: Option<Vec<String>>,
    pub listed: bool,
    pub known: bool,
    #[serde(default)]
    pub paused: bool,
    #[serde(default)]
    pub anyway: bool,
    /// So many were there when this was saved.
    #[serde(default)]
    pub bytes: u64,
}

/// The taker has not heard yet that nobody wants this batch any more.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Cancelled {
    pub to: String,
    pub batch: String,
    pub at: u64,
}

/// So many of them for each device.
pub(crate) const MOST_CANCELLED: usize = 20;

impl From<&Order> for SavedOrder {
    fn from(order: &Order) -> Self {
        let Order {
            id, with, name, files, folders, size, links, since, after, paths, listed, known, paused, anyway, now, ..
        } = order.clone();
        let bytes = now.bytes;
        Self { id, with, name, files, folders, size, links, since, after, paths, listed, known, paused, anyway, bytes }
    }
}

impl From<SavedOrder> for Order {
    fn from(saved: SavedOrder) -> Self {
        let SavedOrder {
            id, with, name, files, folders, size, links, since, after, paths, listed, known, paused, anyway, bytes,
        } = saved;
        let (plan, looking, cancel) = Default::default();
        let now = Moving { bytes, unsure: known, ..Moving::default() };
        let halt = Cancel::default();
        if paused {
            halt.want();
        }
        Self {
            id, with, name, files, folders, size, links, since, after, paths, listed, looking, plan, known, cancel, paused, halt,
            anyway, now,
        }
    }
}

/// How a batch ended, for the list of what is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Ended {
    pub state: Outcome,
    pub why: Option<Reason>,
    /// So many files were read again there and are the same.
    pub same: u32,
}

impl Ended {
    pub fn over(why: Over) -> Self {
        Self { state: Outcome::Failed, why: Some(Reason::Batch(why)), same: 0 }
    }

    pub fn cancelled_here() -> Self {
        Self { state: Outcome::Cancelled, why: None, same: 0 }
    }
}

/// What a device needs next.
pub(crate) enum Next {
    Nothing,
    /// The first batch is still looked through.
    Later,
    Call,
}

/// How long to wait before the next try, after so many that did not work.
fn pause(tries: usize, why: Wait) -> Duration {
    match PAUSES.get(tries) {
        _ if why == Wait::Older => RARELY,
        Some(seconds) => Duration::from_secs(*seconds),
        None if tries < PAUSES.len() + MINUTES => Duration::from_secs(60),
        None => RARELY,
    }
}

/// Sends everything that waits for one device, and ends when there is nothing more. There is one for each device.
pub(crate) async fn run(inner: Arc<Inner>, to: String, nudge: Arc<Notify>) {
    let (mut tries, mut said, mut open) = (0, None, None);
    let mut closing = inner.closing.subscribe();
    loop {
        if *closing.borrow() {
            return;
        }
        // Until then every device seems to be removed.
        if !inner.is_signed_in() {
            tokio::select! {
                () = sleep(Duration::from_secs(1)) => {}
                () = closed(&mut closing) => {}
            }
            if inner.leave_if_empty(&to) {
                return;
            }
            continue;
        }
        match inner.next(&to) {
            Next::Nothing if inner.leave_if_empty(&to) => return,
            Next::Nothing => continue,
            Next::Later => {
                tokio::select! {
                    () = nudge.notified() => {}
                    () = closed(&mut closing) => {}
                }
                continue;
            }
            Next::Call => {}
        }
        if !inner.account.knows(&to) {
            inner.lose(&to, Over::Removed);
            continue;
        }
        let tried = Instant::now();
        let met = |session: &nodedesk_link::Session| inner.guest(&to, session);
        let phone = inner.account.devices().iter().any(|device| device.id == to && crate::is_phone(device));
        let missed = match talk::call(&inner.link, &to, phone, met).await {
            Ok((mut line, _guest)) => {
                inner.is_there(&to);
                let (moved, missed) = deliver(&inner, &to, &mut line, &nudge, &mut open).await;
                if moved {
                    (tries, said) = (0, None);
                }
                missed
            }
            Err(missed) => Some(missed),
        };
        let why = match missed {
            None => continue,
            Some(Missed::Removed) => {
                inner.say("Files: out, over: Removed");
                inner.lose(&to, Over::Removed);
                continue;
            }
            Some(Missed::Wait(why)) => why,
        };
        if *closing.borrow() {
            return;
        }
        inner.waits(&to, why);
        if said != Some(why) {
            inner.say(&format!("Files: out, waiting: {why:?}"));
            said = Some(why);
        }
        let until = tried + pause(tries, why);
        tries += 1;
        loop {
            tokio::select! {
                () = sleep_until(until) => break,
                () = nudge.notified() => {
                    tries = 0;
                    sleep_until(tried + LEAST).await;
                    break;
                }
                () = sleep(Duration::from_secs(1)), if why == Wait::NoInternet => if inner.link.has_internet() {
                    break;
                },
                () = closed(&mut closing) => return,
            }
        }
    }
}

/// Gives one batch after the other. Returns whether anything went well, and why it ended unless there is nothing
/// left to do.
async fn deliver(
    inner: &Arc<Inner>, to: &str, line: &mut Line, nudge: &Notify, open: &mut Option<Open>,
) -> (bool, Option<Missed>) {
    let mut moved = false;
    // Said once more on each connection, until one of them came to a good end.
    let mut told: Vec<String> = vec![];
    let mut idle = Instant::now();
    loop {
        for batch in inner.cancelled(to) {
            if !told.contains(&batch) {
                if line.stop(&batch, Why::Cancelled).await.is_err() {
                    return (moved, Some(line.missed().await));
                }
                told.push(batch);
                idle = Instant::now();
            }
        }
        let Some((order, plan)) = inner.first(to) else {
            tokio::select! {
                () = nudge.notified() => {}
                () = sleep_until(idle + IDLE) => {
                    line.session.end(End::Closed);
                    inner.have_heard(to, &told);
                    return (moved, None);
                }
                said = line.hear() => {
                    let fine = match said {
                        Ok(said) => give::refuse(line, said).await,
                        Err(gone) => Err(gone),
                    };
                    if fine.is_err() {
                        return (moved, Some(line.missed().await));
                    }
                }
            }
            continue;
        };
        let id = &order.id;
        if order.folders > 0 && !line.folders {
            inner.over_out(id, Ended::failed(Why::Folders), 0, &[]);
            continue;
        }
        let given = give::give(inner, line, &order, &plan, open).await;
        idle = Instant::now();
        moved |= inner.has_moved(id);
        match given {
            Given::Over { done, failed, same } => {
                moved = true;
                finished(inner, id, done, &failed, same.min(done));
            }
            Given::Stopped(why) => {
                inner.say(&format!("Files: out, stopped there: {why:?}"));
                let ended = if why == Why::Cancelled { Ended::cancelled_there() } else { Ended::failed(why) };
                inner.over_out(id, ended, 0, &[]);
            }
            Given::Broken => {
                inner.say("Files: out, stopped: Failed");
                inner.over_out(id, Ended::failed(Why::Failed), 0, &[]);
            }
            Given::Cancelled => inner.say("Files: out, cancelled here"),
            // The other side hears only that the connection is over, as after a break.
            Given::Held => {
                inner.say("Files: out, paused");
                inner.breaks(id);
                line.session.end(End::Closed);
                return (moved, None);
            }
            Given::Far => {
                inner.breaks(id);
                line.session.end(End::Closed);
                return (moved, Some(Missed::Wait(Wait::Far)));
            }
            Given::Lost => {
                let missed = line.missed().await;
                inner.breaks(id);
                return (moved, Some(missed));
            }
        }
    }
}

fn finished(inner: &Arc<Inner>, id: &str, done: u32, failed: &[Miss], same: u32) {
    if let Some((time, bytes, direct)) = inner.trip(id) {
        let speed = bytes as f64 / 1e6 / time.as_secs_f64().max(0.001);
        let way = if direct { "direct" } else { "forwarded" };
        let failed = crate::reasons(failed);
        inner.say(&format!("Files: out, done after {} s, {speed:.1} MB/s, {way}, {same} read again{failed}", time.as_secs()));
    }
    inner.over_out(id, Ended { same, ..Ended::done() }, done, failed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_tries_often_at_first_and_rarely_later() {
        let pauses: Vec<_> = (0..8).map(|tries| pause(tries, Wait::Away).as_secs()).collect();
        assert_eq!(pauses, [1, 2, 4, 8, 15, 30, 60, 60]);
        assert_eq!(pause(65, Wait::Off), Duration::from_secs(60));
        assert_eq!(pause(66, Wait::Off), RARELY);
        assert_eq!(pause(usize::MAX, Wait::NoInternet), RARELY);
        assert_eq!(pause(0, Wait::Older), RARELY);
    }

    #[test]
    fn the_time_that_is_left_comes_from_the_last_ten_seconds() {
        const MB: u64 = 1_000_000;
        let (mut speed, start) = (Speed::default(), Instant::now());
        let at = |ms: u64| start + Duration::from_millis(ms);
        assert_eq!(speed.left(100 * MB, at(0)), None);
        // One MB per second, then four times as much.
        for n in 0..=50 {
            speed.note(n * MB / 5, at(n * 200));
            if n < 15 {
                assert_eq!(speed.left(100 * MB, at(n * 200)), None, "{n}");
            }
        }
        assert_eq!(speed.left(100 * MB, at(10_000)), Some(90));
        for n in 1..=60 {
            speed.note(10 * MB + n * 4 * MB / 5, at(10_000 + n * 200));
        }
        assert_eq!(speed.left(100 * MB, at(22_000)), Some(11));
        // It stands still.
        assert_eq!(speed.left(100 * MB, at(26_000)), None);
        // The same file once more.
        speed.note(3 * MB, at(26_000));
        assert_eq!(speed.left(100 * MB, at(26_000)), None);
        assert!(speed.0.len() == 1);
    }

    #[test]
    fn a_batch_is_the_same_after_a_restart() {
        let saved = SavedOrder {
            id: "0123456789abcdef0123456789abcdef".into(), with: With { id: "b1".into(), name: "Laptop".into(), phone: false },
            name: None, files: 2, folders: 1, size: 3, links: 0, since: 5, after: None, paths: None, listed: true, known: true,
            paused: true, anyway: true, bytes: 2,
        };
        assert_eq!(SavedOrder::from(&Order::from(saved.clone())), saved);
    }
}
