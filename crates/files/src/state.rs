//! What is on its way, what waits and what is over. It is kept in memory and saved after every change that matters.

use crate::basket::Landed;
use crate::past::{self, First, Kept, Outcome, Over, Past, Reason, Retry};
use crate::queue::{
    self, Cancelled, Ended, Job, Moving, Next, Order, Saved, SavedOrder, Stage, Wait, MOST_CANCELLED, TOO_LATE,
};
use crate::take::Progress;
use crate::walk::{walk_beside, Plan};
use crate::{blocking, now, Cancel, Inner, Now, Thing, With};
use nodedesk_wire::post::{Miss, Offer, Why};
use nodedesk_wire::store::Store;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tokio::sync::Notify;
use tokio::time::Instant;

/// An older PC is remembered for so long. A little more than the pause between two tries, so that it does not
/// flicker on the page.
const OLDER: Duration = Duration::from_secs(330);
/// The page hears of moving bytes no more often than this.
const SHOWN: Duration = Duration::from_millis(100);

#[derive(Default)]
pub(crate) struct State {
    pub email: Option<String>,
    pub orders: Vec<Order>,
    pub comes: Vec<Coming>,
    /// Cancelled here between two connections, as device and batch, until the notes say so too.
    pub unwanted: Vec<(String, String)>,
    /// The newest first.
    pub past: Vec<Kept>,
    pub cancelled: Vec<Cancelled>,
    pub from: Vec<String>,
    /// Who sends to which device, and how to wake it.
    pub runners: HashMap<String, Arc<Notify>>,
    /// Why nothing goes to a device.
    pub waits: HashMap<String, Wait>,
    pub older: HashMap<String, Instant>,
    pub shown: Option<Instant>,
}

/// A batch on its way in. It stays in the list after a break, so that the person can cancel it.
pub(crate) struct Coming {
    with: With,
    offer: Offer,
    name: Option<String>,
    cancel: Cancel,
    now: Moving,
    /// When something of it came last, in seconds since 1970.
    since: u64,
}

/// Where a plan comes from.
pub(crate) enum Source {
    Things(Vec<Thing>),
    /// The file of this batch.
    List,
    /// What did not arrive of an earlier batch.
    Rest { id: String, plan: Option<Arc<Plan>>, retry: Retry },
}

impl State {
    /// Everything for the page.
    pub fn show(&self, with: impl Fn(&With) -> With) -> Now {
        let time = Instant::now();
        let mut seen: Vec<&str> = vec![];
        let out = self.orders.iter().map(|order| {
            let first = !order.paused && !seen.contains(&order.with.id.as_str());
            if first {
                seen.push(&order.with.id);
            }
            let state = match &order.now {
                _ if order.looking => Stage::Looking,
                _ if order.paused => Stage::Waiting,
                _ if order.now.is_reading().is_some() => Stage::Reading,
                Moving { checking: true, .. } => Stage::Checking,
                Moving { on: true, .. } => Stage::Moving,
                _ => Stage::Waiting,
            };
            let why = self.waits.get(&order.with.id).copied().filter(|_| first);
            let why = if order.paused { Some(Wait::Paused) } else { why }.filter(|_| state == Stage::Waiting);
            Job {
                id: order.id.clone(), out: true, with: with(&order.with), state, why, name: order.name.clone(),
                files: order.files, nth: order.now.nth.min(order.files),
                bytes: order.now.is_reading().unwrap_or(order.now.bytes).min(order.size),
                size: order.size, left: order.now.speed.left(order.size, time), direct: order.now.direct,
            }
        });
        let mut jobs: Vec<_> = out.collect();
        jobs.extend(self.comes.iter().map(|coming| {
            let Offer { batch, files, bytes: size, .. } = &coming.offer;
            let on = coming.now.on;
            let state = match coming.now.is_reading() {
                _ if !on => Stage::Waiting,
                Some(_) => Stage::Reading,
                None => Stage::Moving,
            };
            Job {
                id: batch.clone(), out: false, with: with(&coming.with),
                state, why: (!on).then_some(Wait::Away),
                name: coming.name.clone(), files: *files, nth: coming.now.nth.min(*files),
                bytes: coming.now.is_reading().unwrap_or(coming.now.bytes).min(*size), size: *size, left: coming.now.speed.left(*size, time),
                direct: coming.now.direct,
            }
        }));
        let past = self.past.iter().map(|kept| Past { with: with(&kept.past.with), ..kept.past.clone() }).collect();
        let older = self.older.iter().filter(|(_, at)| at.elapsed() < OLDER).map(|(id, _)| id.clone()).collect();
        Now { jobs, past, older }
    }

    fn order(&mut self, id: &str) -> Option<&mut Order> {
        self.orders.iter_mut().find(|order| order.id == id)
    }

    fn coming(&mut self, id: &str) -> Option<&mut Coming> {
        self.comes.iter_mut().find(|coming| coming.offer.batch == id)
    }

    fn take_order(&mut self, id: &str) -> Option<Order> {
        let at = self.orders.iter().position(|order| order.id == id)?;
        Some(self.orders.remove(at))
    }

    fn take_coming(&mut self, id: &str) -> Option<Coming> {
        let at = self.comes.iter().position(|coming| coming.offer.batch == id)?;
        Some(self.comes.remove(at))
    }

    /// The first of the list. Returns the batches whose plans nobody needs any more.
    fn keep(&mut self, kept: Kept) -> Vec<String> {
        let same = |other: &Kept| other.past.id == kept.past.id && other.past.out == kept.past.out;
        self.past.retain(|other| !same(other));
        self.past.insert(0, kept);
        let gone = self.past.split_off(self.past.len().min(past::MOST));
        gone.into_iter().map(|kept| kept.past.id).collect()
    }

    fn note_cancelled(&mut self, order: &Order) {
        if !order.known {
            return;
        }
        let to = order.with.id.clone();
        while self.cancelled.iter().filter(|other| other.to == to).count() >= MOST_CANCELLED {
            let Some(oldest) = self.cancelled.iter().position(|other| other.to == to) else { break };
            self.cancelled.remove(oldest);
        }
        self.cancelled.push(Cancelled { to, batch: order.id.clone(), at: now() });
    }
}

/// Files, folders and links of the batch are in `order`.
fn past_of(order: &Order, ended: Ended, done: u32, failed: &[Miss]) -> Kept {
    let plan = order.plan.as_deref();
    let item = |n: u32| plan.and_then(|plan| plan.item(n)).filter(|item| !item.head.folder);
    let files: Vec<_> = failed.iter().filter(|miss| item(miss.n).is_some()).collect();
    let first = files.first().and_then(|miss| {
        Some(First { name: item(miss.n)?.head.path.pop()?, why: miss.why })
    });
    let mut ended = ended;
    if let (Outcome::Done, 0, Some(first)) = (ended.state, done, &first) {
        ended = Ended::failed(first.why);
    }
    let retry = match (ended.state, ended.why) {
        _ if plan.is_none() && !order.listed => None,
        _ if !files.is_empty() => Some(Retry::Files(files.iter().map(|miss| miss.n).collect())),
        (Outcome::Failed, Some(Reason::Batch(Over::Removed | Over::Late) | Reason::Item(Why::Full | Why::Folders))) => {
            Some(Retry::Same)
        }
        (Outcome::Failed, Some(Reason::Item(_))) => Some(Retry::From(order.now.next)),
        _ => None,
    };
    let past = Past {
        id: order.id.clone(), out: true, with: order.with.clone(), at: now(), state: ended.state, why: ended.why,
        name: order.name.clone(), files: order.files, size: order.size, failed: files.len() as u32, first,
        same: ended.same, left: order.links, again: retry.is_some(), open: false,
    };
    // A plan that is in its file is read again when somebody needs it.
    let plan = order.plan.clone().filter(|_| !order.listed && retry.is_some());
    Kept { past, paths: vec![], retry, folders: order.folders, plan }
}

/// Batches on their way out.
impl Inner {
    fn list(&self, batch: &str) -> PathBuf {
        self.notes.join(format!("out-{batch}.list"))
    }

    /// Makes the plan of a batch, in the background.
    pub fn prepare(self: &Arc<Self>, id: String, source: Source, cancel: Cancel) {
        let inner = self.clone();
        self.runtime.spawn(async move {
            let (there, batch) = (inner.clone(), id.clone());
            let made = blocking(move || {
                let is_new = !matches!(source, Source::List);
                let plan = there.plan(&batch, source, &cancel)?;
                let listed = !is_new || (std::fs::create_dir_all(&there.notes).and_then(|()| plan.save(&there.list(&batch)))).is_ok();
                Ok((plan, listed))
            });
            match made.await.unwrap_or(Err(Ended::failed(Why::Failed))) {
                Ok((plan, listed)) => inner.is_planned(&id, plan, listed),
                Err(ended) => inner.over_out(&id, ended, 0, &[]),
            }
        });
    }

    fn plan(&self, batch: &str, source: Source, cancel: &Cancel) -> Result<Plan, Ended> {
        let closed = Ended::over(Over::Closed);
        match source {
            Source::Things(things) => walk_beside(things, self.place.own().as_deref(), cancel.flag()).map_err(Ended::failed),
            Source::List => Plan::load(&self.list(batch)).ok_or(closed),
            Source::Rest { id, plan, retry } => {
                let list = self.list(&id);
                let plan = plan.or_else(|| Plan::load(&list).map(Arc::new)).ok_or(closed)?;
                std::fs::remove_file(list).ok();
                let counts = plan.counts();
                let files = match retry {
                    Retry::Files(files) => files,
                    Retry::From(next) => (next..counts.files.saturating_add(counts.folders)).collect(),
                    Retry::Same => return Ok(Plan::clone(&plan)),
                };
                Ok(plan.only(&files))
            }
        }
    }

    fn is_planned(self: &Arc<Self>, id: &str, plan: Plan, listed: bool) {
        let counts = plan.counts();
        let mut state = self.state();
        let Some(order) = state.order(id) else {
            // Cancelled meanwhile.
            drop(state);
            self.drop_lists(vec![id.into()]);
            return;
        };
        let is_new = !order.listed;
        (order.files, order.folders, order.size) = (counts.files, counts.folders, counts.bytes);
        (order.links, order.plan, order.paths) = (counts.links, Some(Arc::new(plan)), None);
        (order.listed, order.looking) = (listed, false);
        let to = order.with.id.clone();
        drop(state);
        if is_new {
            let (files, folders) = (counts.files, counts.folders);
            self.say(&format!("Files: {files} files and {folders} folders go out, {} MB", counts.bytes / 1_000_000));
        }
        self.changed();
        self.wake(&to);
    }

    /// Something is different for this device. Begins to send if nobody does yet.
    pub fn wake(self: &Arc<Self>, to: &str) {
        let mut state = self.state();
        if let Some(nudge) = state.runners.get(to) {
            nudge.notify_one();
            return;
        }
        let nudge = Arc::new(Notify::new());
        state.runners.insert(to.into(), nudge.clone());
        drop(state);
        self.runtime.spawn(queue::run(self.clone(), to.into(), nudge));
    }

    pub fn next(self: &Arc<Self>, to: &str) -> Next {
        let mut state = self.state();
        let waits = state.cancelled.iter().any(|cancelled| cancelled.to == to);
        let any = state.orders.iter().any(|order| order.with.id == to);
        let Some(order) = state.orders.iter_mut().find(|order| order.with.id == to && !order.paused) else {
            return if waits { Next::Call } else if any { Next::Later } else { Next::Nothing };
        };
        if order.plan.is_some() {
            return Next::Call;
        }
        if !order.looking {
            // After a restart. Not all of them at once, because they can be long.
            order.looking = true;
            let source = match order.paths.clone() {
                Some(paths) if !order.listed => Source::Things(paths.into_iter().map(|path| Thing::At(path.into())).collect()),
                _ => Source::List,
            };
            let (id, cancel) = (order.id.clone(), order.cancel.clone());
            drop(state);
            self.prepare(id, source, cancel);
        }
        if waits { Next::Call } else { Next::Later }
    }

    /// The batch whose turn it is, if its plan is there. From now on the other device may know it.
    pub fn first(self: &Arc<Self>, to: &str) -> Option<(Order, Arc<Plan>)> {
        let mut state = self.state();
        let order = state.orders.iter_mut().find(|order| order.with.id == to && !order.paused)?;
        let Some(plan) = order.plan.clone() else {
            drop(state);
            // Reads the next list while the connection is there.
            self.next(to);
            return None;
        };
        let is_new = !std::mem::replace(&mut order.known, true);
        let order = order.clone();
        drop(state);
        if is_new {
            self.dirty.notify_one();
        }
        Some((order, plan))
    }

    pub fn leave_if_empty(&self, to: &str) -> bool {
        let mut state = self.state();
        let empty = !state.orders.iter().any(|order| order.with.id == to)
            && !state.cancelled.iter().any(|cancelled| cancelled.to == to);
        if empty {
            state.runners.remove(to);
            state.waits.remove(to);
        }
        empty
    }

    pub fn is_there(&self, to: &str) {
        let mut state = self.state();
        // That there is no direct way is still true until something goes.
        let far = state.waits.get(to) == Some(&Wait::Far);
        let old = (!far && state.waits.remove(to).is_some(), state.older.remove(to).is_some());
        drop(state);
        if old != (false, false) {
            self.changed();
        }
    }

    /// The connection is there, but no direct way yet.
    pub fn is_far(&self, to: &str) {
        if self.state().waits.insert(to.into(), Wait::Far) != Some(Wait::Far) {
            self.changed();
        }
    }

    pub fn waits(self: &Arc<Self>, to: &str, why: Wait) {
        let mut state = self.state();
        state.waits.insert(to.into(), why);
        if why == Wait::Older {
            state.older.insert(to.into(), Instant::now());
        } else {
            state.older.remove(to);
        }
        let time = now();
        let late = |since: u64| time.saturating_sub(since) > TOO_LATE;
        let late: Vec<_> =
            state.orders.iter().filter(|order| order.with.id == to && !order.paused && late(order.since)).map(|order| order.id.clone()).collect();
        state.cancelled.retain(|cancelled| time.saturating_sub(cancelled.at) <= TOO_LATE);
        drop(state);
        for id in late {
            self.over_out(&id, Ended::over(Over::Late), 0, &[]);
        }
        self.changed();
    }

    /// Everything for this device is over.
    pub fn lose(self: &Arc<Self>, to: &str, why: Over) {
        let mut state = self.state();
        state.cancelled.retain(|cancelled| cancelled.to != to);
        let ids: Vec<_> = state.orders.iter().filter(|order| order.with.id == to).map(|order| order.id.clone()).collect();
        drop(state);
        for id in ids {
            self.over_out(&id, Ended::over(why), 0, &[]);
        }
        self.dirty.notify_one();
    }

    pub fn cancelled(&self, to: &str) -> Vec<String> {
        self.state().cancelled.iter().filter(|cancelled| cancelled.to == to).map(|cancelled| cancelled.batch.clone()).collect()
    }

    pub fn have_heard(&self, to: &str, batches: &[String]) {
        self.state().cancelled.retain(|cancelled| cancelled.to != to || !batches.contains(&cancelled.batch));
        self.dirty.notify_one();
    }

    /// The taker wants it.
    pub fn goes(&self, id: &str, direct: bool) {
        let mut state = self.state();
        if let Some(to) = state.order(id).map(|order| {
            order.now.begin(direct);
            order.with.id.clone()
        }) {
            state.waits.remove(&to);
        }
        drop(state);
        self.moved();
        self.changed();
    }

    pub fn checks(&self, id: &str, yes: bool) {
        if let Some(order) = self.state().order(id) {
            order.now.checking = yes;
        }
        self.changed();
    }

    /// Everything before item `next` is settled, and `here` says how many files have begun there and how many bytes
    /// that is.
    pub fn went(&self, id: &str, next: u32, here: Option<(u32, u64)>, direct: bool) {
        let mut state = self.state();
        let Some(order) = state.order(id) else { return };
        (order.now.next, order.now.direct, order.now.moved) = (next, Some(direct), true);
        order.since = now();
        if let Some((nth, bytes)) = here {
            order.now.nth = nth;
            order.now.is_at(bytes);
        }
        drop(state);
        self.show_soon();
    }

    /// The other side has everything, and has read so many bytes of it again. In both directions.
    pub fn reads(&self, id: &str, bytes: u64) {
        let mut state = self.state();
        if let Some(order) = state.order(id) {
            order.now.is_read(bytes);
            (order.now.moved, order.since) = (true, now());
        } else if let Some(coming) = state.coming(id) {
            coming.now.is_read(bytes);
            coming.since = now();
        }
        drop(state);
        self.show_soon();
    }

    /// Lets a batch wait until the person wants it to go on, or lets it go on.
    pub fn pause(self: &Arc<Self>, id: &str, on: bool) {
        let mut state = self.state();
        let Some(order) = state.order(id).filter(|order| order.paused != on) else { return };
        order.paused = on;
        if on {
            order.halt.want();
        } else {
            (order.halt, order.since) = (Cancel::default(), now());
        }
        let to = order.with.id.clone();
        drop(state);
        self.changed();
        self.wake(&to);
    }

    /// Sends a batch also without a direct way.
    pub fn anyway(self: &Arc<Self>, id: &str) {
        let mut state = self.state();
        let Some(order) = state.order(id) else { return };
        order.anyway = true;
        let to = order.with.id.clone();
        if state.waits.get(&to) == Some(&Wait::Far) {
            state.waits.remove(&to);
        }
        drop(state);
        self.changed();
        self.wake(&to);
    }

    /// Whether anything arrived since the last [`Inner::goes`].
    pub fn has_moved(&self, id: &str) -> bool {
        self.state().order(id).is_some_and(|order| order.now.moved)
    }

    /// How long it took since the last break, for how many bytes, and whether the way was direct.
    pub fn trip(&self, id: &str) -> Option<(Duration, u64, bool)> {
        let mut state = self.state();
        let order = state.order(id)?;
        let (begun, before) = order.now.begun?;
        Some((begun.elapsed(), order.size.saturating_sub(before), order.now.direct?))
    }

    pub fn breaks(&self, id: &str) {
        if let Some(order) = self.state().order(id) {
            order.now.rest();
        }
        self.changed();
    }

    /// Does nothing if the person has cancelled it meanwhile.
    pub fn over_out(self: &Arc<Self>, id: &str, ended: Ended, done: u32, failed: &[Miss]) {
        let mut state = self.state();
        let Some(order) = state.take_order(id) else { return };
        order.cancel.want();
        if ended == Ended::cancelled_here() {
            state.note_cancelled(&order);
        }
        drop(state);
        // This may look up names in a long plan, so nobody waits for it.
        let kept = past_of(&order, ended, done, failed);
        self.is_over(kept);
        self.wake(&order.with.id);
    }

    fn is_over(self: &Arc<Self>, kept: Kept) {
        let past = kept.past.clone();
        let mut gone = self.state().keep(kept);
        if past.out && !past.again {
            gone.push(past.id.clone());
        }
        self.drop_lists(gone);
        self.changed();
        self.place.over(&past);
    }

    /// Deletes the plans of these batches.
    pub fn drop_lists(self: &Arc<Self>, batches: Vec<String>) {
        if batches.is_empty() {
            return;
        }
        let inner = self.clone();
        self.runtime.spawn(blocking(move || {
            for batch in batches {
                // The same batch may have been taken up again.
                if inner.state().order(&batch).is_none() {
                    std::fs::remove_file(inner.list(&batch)).ok();
                }
            }
        }));
    }

    pub fn cancel_out(self: &Arc<Self>, id: &str) {
        self.over_out(id, Ended::cancelled_here(), 0, &[]);
    }

    pub fn again(self: &Arc<Self>, id: &str) {
        let mut state = self.state();
        let Some(at) = state.past.iter().position(|kept| kept.past.id == id && kept.past.out) else { return };
        let Some(kept) = state.past.get_mut(at) else { return };
        let Some(retry) = kept.retry.clone() else { return };
        let Kept { past, folders, plan, .. } = kept.clone();
        let mut order = Order {
            id: past.id.clone(), with: past.with, name: past.name, files: past.files, folders, size: past.size,
            links: past.left, since: now(), after: None, paths: None, listed: plan.is_none(), looking: false, plan,
            known: true, cancel: Cancel::default(), paused: false, halt: Cancel::default(), anyway: false,
            now: Moving::default(),
        };
        let to = order.with.id.clone();
        if retry == Retry::Same {
            state.past.remove(at);
            state.orders.push(order);
            drop(state);
        } else {
            kept.give_up();
            if let (Retry::Files(files), Some(first)) = (&retry, past.first) {
                order.files = files.len() as u32;
                if order.files == 1 {
                    order.name = Some(first.name);
                }
            }
            let source = Source::Rest { id: past.id.clone(), plan: order.plan.take(), retry };
            (order.id, order.after, order.known) = (crate::new_batch(), Some(past.id), false);
            (order.listed, order.looking, order.links) = (false, true, 0);
            let (id, cancel) = (order.id.clone(), order.cancel.clone());
            state.orders.push(order);
            drop(state);
            self.prepare(id, source, cancel);
        }
        self.changed();
        self.wake(&to);
    }

    fn show_soon(&self) {
        let mut state = self.state();
        if state.shown.is_some_and(|last| last.elapsed() < SHOWN) {
            return;
        }
        state.shown = Some(Instant::now());
        drop(state);
        self.place.changed();
    }
}

/// Batches on their way in.
impl Inner {
    /// This device has brought something, so there can be notes about it.
    pub fn comes_from(&self, device: &str) {
        let mut state = self.state();
        if !state.from.iter().any(|from| from == device) {
            state.from.push(device.into());
            drop(state);
            self.dirty.notify_one();
        }
    }

    /// A batch begins or goes on with item `next`, of which `has` bytes are here. Returns what the page knows of it.
    pub fn comes(&self, with: &With, offer: &Offer, next: u32, has: u64) -> (Cancel, Progress) {
        let mut state = self.state();
        if state.unwanted.iter().any(|(device, batch)| *device == with.id && *batch == offer.batch) {
            // While its notes were opened. It ends before anything comes.
            let cancel = Cancel::default();
            cancel.want();
            return (cancel, Progress::default());
        }
        // After a restart nobody here knows how large the items before were.
        let part = u64::from(next) as f64 / f64::from(offer.files.saturating_add(offer.folders).max(1));
        let guess = ((offer.bytes as f64 * part) as u64).saturating_add(has);
        let nth = next.saturating_sub(offer.folders);
        let old = state.take_coming(&offer.batch).filter(|old| old.with.id == with.id);
        let (name, mut now_) = old.map_or_else(|| (None, Moving::default()), |old| (old.name, old.now));
        if now_.next != next || next == 0 {
            (now_.next, now_.nth, now_.bytes) = (next, nth, guess);
        } else {
            // The file that broke is counted again when it goes on.
            now_.nth = now_.nth.saturating_sub(1).max(nth);
            now_.bytes = now_.before.saturating_add(has);
        }
        let progress = Progress { nth: now_.nth, bytes: now_.bytes, name: name.clone() };
        now_.begin(false);
        let coming = Coming {
            with: with.clone(), offer: offer.clone(), name, cancel: Cancel::default(), now: now_, since: now(),
        };
        let cancel = coming.cancel.clone();
        state.comes.push(coming);
        drop(state);
        self.changed();
        (cancel, progress)
    }

    pub fn came_in(&self, batch: &str, next: u32, before: u64, progress: Progress, direct: bool) {
        let mut state = self.state();
        let Some(coming) = state.coming(batch) else { return };
        (coming.now.next, coming.now.before, coming.now.nth) = (next, before, progress.nth);
        coming.now.direct = Some(direct);
        coming.now.is_at(progress.bytes);
        (coming.name, coming.since) = (progress.name, now());
        drop(state);
        self.show_soon();
    }

    /// The connection broke. The giver will come again.
    pub fn rests(&self, batch: &str) {
        if let Some(coming) = self.state().coming(batch) {
            coming.now.rest();
        }
        self.changed();
    }

    /// Nothing is on its way after all, and nobody has to hear of it.
    pub fn let_go(&self, batch: &str) {
        if self.state().take_coming(batch).is_some() {
            self.changed();
        }
    }

    /// Does nothing if the person has cancelled it meanwhile.
    pub fn over_in(self: &Arc<Self>, batch: &str, ended: Ended, landed: Landed) {
        let Some(Coming { with, offer, name, .. }) = self.state().take_coming(batch) else { return };
        let mut ended = ended;
        let failed = if ended.state == Outcome::Done { offer.files.saturating_sub(landed.done) } else { 0 };
        let why = landed.failed.first().map(|miss| miss.why).filter(|_| failed > 0);
        if let (0, Some(why)) = (landed.done, why) {
            ended = Ended::failed(why);
        }
        let first = landed.first.zip(why).map(|(name, why)| First { name, why });
        // The name that it really got.
        let only = match landed.paths.as_slice() {
            [path] => path.file_name().map(|name| name.to_string_lossy().into_owned()),
            _ => None,
        };
        let name = if ended.state == Outcome::Done && failed == 0 { only } else { name };
        let past = Past {
            id: offer.batch, out: false, with, at: now(), state: ended.state, why: ended.why, name, files: offer.files,
            size: offer.bytes, failed, first, same: ended.same, left: 0, again: false, open: !landed.paths.is_empty(),
        };
        let paths = landed.paths.iter().filter_map(|path| path.to_str().map(String::from)).collect();
        self.is_over(Kept { past, paths, retry: None, folders: offer.folders, plan: None });
    }

    pub fn cancel_in(self: &Arc<Self>, id: &str) {
        let mut state = self.state();
        let Some(coming) = state.coming(id) else { return };
        let (on, device) = (coming.now.on, coming.with.id.clone());
        coming.cancel.want();
        if !on {
            state.unwanted.push((device.clone(), id.into()));
        }
        drop(state);
        self.over_in(id, Ended::cancelled_here(), Landed::default());
        if !on {
            // The next offer of it hears that it was cancelled.
            let (inner, batch, turn) = (self.clone(), id.to_string(), self.turn(&device));
            self.runtime.spawn(async move {
                let _turn = turn.lock().await;
                let (there, which) = (inner.clone(), (device, batch));
                let which = blocking(move || {
                    there.nest.cancel(&which.0, &which.1);
                    which
                });
                let which = which.await;
                inner.state().unwanted.retain(|other| Some(other) != which.as_ref());
            });
        }
    }
}

/// The account and the files with the notes.
impl Inner {
    /// Waits for the disk, also if another program holds the files for a while.
    pub fn load(&self) {
        let out = Store::<Saved>::open(&self.notes.join("out.json"));
        let past = Store::<Vec<Kept>>::open(&self.notes.join("past.json"));
        while !(out.is_read() && past.is_read()) {
            if *self.closing.borrow() {
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
            out.settle();
            past.settle();
        }
        let saved = out.read().clone();
        let mut old = past.read().clone();
        let there = |id: &str| self.list(id).exists();
        for kept in old.iter_mut().filter(|kept| kept.past.again && !there(&kept.past.id)) {
            kept.give_up();
        }
        let mut orders: Vec<_> = saved.orders.into_iter().map(Order::from).collect();
        for order in &mut orders {
            // Also if the app ended before it could note that. The other device may have begun with this list.
            order.listed = there(&order.id);
        }
        let mut state = self.state();
        // Somebody may have sent something already.
        orders.append(&mut state.orders);
        state.past.append(&mut old);
        state.past.truncate(past::MOST);
        (state.orders, state.email) = (orders, saved.email);
        state.cancelled.extend(saved.cancelled);
        state.from.extend(saved.from);
        drop(state);
        self.drop_strays();
        self.saved.set((out, past)).ok();
        self.place.changed();
    }

    /// Lists that nobody needs, for example because the app ended in a bad moment.
    fn drop_strays(&self) {
        for file in std::fs::read_dir(&self.notes).into_iter().flatten().flatten() {
            let name = file.file_name().to_string_lossy().into_owned();
            let Some(batch) = name.strip_prefix("out-").and_then(|name| name.split('.').next()) else { continue };
            let state = self.state();
            let needed = state.orders.iter().any(|order| order.id == batch)
                || state.past.iter().any(|kept| kept.past.id == batch && kept.past.again);
            drop(state);
            if !needed {
                std::fs::remove_file(file.path()).ok();
            }
        }
    }

    /// Writes what is different from the files. False if that has to be tried again.
    pub fn save(&self) -> bool {
        let _saving = crate::hold(&self.saving);
        // Until they were read, the files count.
        let Some((out, past)) = self.saved.get() else { return true };
        let state = self.state();
        let saved = Saved {
            email: state.email.clone(), orders: state.orders.iter().map(SavedOrder::from).collect(),
            cancelled: state.cancelled.clone(), from: state.from.clone(),
        };
        let kept = state.past.clone();
        drop(state);
        let fine = std::fs::create_dir_all(&self.notes).is_ok();
        if *out.read() != saved {
            out.change(|value| *value = saved);
        }
        if *past.read() != kept {
            past.change(|value| *value = kept);
        }
        let (out, past) = (out.settle(), past.settle());
        fine && out && past
    }

    /// Does what follows from the state of the account. Only once it is known.
    pub async fn follow(self: &Arc<Self>) {
        let email = self.account.status().email;
        let strange = {
            let state = self.state();
            state.email.is_some() && email.is_some() && state.email != email
        };
        if !self.is_signed_in() || strange {
            self.forget_everything().await;
        }
        if !self.is_signed_in() {
            return;
        }
        let (gone, mut to) = {
            let mut state = self.state();
            if email.is_some() && state.email != email {
                state.email = email;
                self.dirty.notify_one();
            }
            let gone: Vec<_> = state.from.iter().filter(|id| !self.account.knows(id)).cloned().collect();
            let to = state.orders.iter().map(|order| &order.with.id);
            let to: Vec<_> = to.chain(state.cancelled.iter().map(|cancelled| &cancelled.to)).cloned().collect();
            (gone, to)
        };
        for device in gone {
            self.end(Some(&device));
            let turn = self.turn(&device);
            let _turn = turn.lock().await;
            let (there, id) = (self.clone(), device.clone());
            blocking(move || there.nest.forget(Some(&id))).await;
            let mut state = self.state();
            state.from.retain(|from| *from != device);
            state.comes.retain(|coming| coming.with.id != device);
            drop(state);
            self.changed();
        }
        to.sort();
        to.dedup();
        for device in to {
            if !self.account.knows(&device) {
                self.end(Some(&device));
                self.lose(&device, Over::Removed);
            } else if !self.state().runners.contains_key(&device) {
                // After a restart.
                self.wake(&device);
            }
        }
    }

    /// This device was signed out. Nothing goes from one account to another.
    async fn forget_everything(self: &Arc<Self>) {
        let State { orders, comes, past, from, .. } = {
            let mut state = self.state();
            let runners = std::mem::take(&mut state.runners);
            std::mem::replace(&mut *state, State { runners, ..State::default() })
        };
        for cancel in orders.iter().map(|order| &order.cancel).chain(comes.iter().map(|coming| &coming.cancel)) {
            cancel.want();
        }
        self.end(None);
        let lists = orders.iter().map(|order| order.id.clone()).chain(past.iter().map(|kept| kept.past.id.clone()));
        self.drop_lists(lists.collect());
        // Whoever still writes has to let go first.
        for device in &from {
            drop(self.turn(device).lock().await);
        }
        let there = self.clone();
        blocking(move || there.nest.forget(None)).await;
        // Whoever waits for something that is gone can leave.
        for nudge in self.state().runners.values() {
            nudge.notify_one();
        }
        self.changed();
    }

    pub fn sweep(self: &Arc<Self>) {
        self.nest.sweep(SystemTime::now());
        let time = now();
        let late = |since: u64| time.saturating_sub(since) > TOO_LATE;
        let mut state = self.state();
        state.comes.retain(|coming| coming.now.on || !late(coming.since));
        state.cancelled.retain(|cancelled| !late(cancelled.at));
        let mut gone = vec![];
        for kept in state.past.iter_mut().filter(|kept| kept.past.again && late(kept.past.at)) {
            kept.give_up();
            gone.push(kept.past.id.clone());
        }
        drop(state);
        self.drop_lists(gone);
        self.changed();
    }
}
