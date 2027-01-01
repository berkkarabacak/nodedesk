//! One batch on its way out. It fills only what pictures and clicks leave free, see [`Window`].

use crate::queue::Order;
use crate::read::Body;
use crate::talk::{Line, ANSWER, GREETING, LAST_WORD};
use crate::walk::{Item, Plan};
use crate::Inner;
use nodedesk_link::Gone;
use nodedesk_wire::post::{piece, Head, Miss, Offer, Part, Post, Start, Tail, Why, BLOCK, MAX_PIECE};
use nodedesk_wire::window::Window;
use nodedesk_wire::{frame, FILES};
use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc::{channel, Sender};
use tokio::task::spawn_blocking;
use tokio::time::{sleep_until, timeout, Instant};

/// Small records go together until there are so many bytes.
const TOGETHER: usize = 64 << 10;
/// But none of them waits longer than this for a slow disk.
const FLUSH: Duration = Duration::from_millis(50);
/// Two devices often begin over a forwarding server and find the direct way a moment later. They get so long.
const DETOUR: Duration = Duration::from_secs(20);
/// After so long, the person can read why it waits.
const HINT: Duration = Duration::from_secs(3);

/// How an offer ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Given {
    /// The taker has everything, except for these.
    Over { done: u32, failed: Vec<Miss>, same: u32 },
    /// The taker ended it.
    Stopped(Why),
    /// The taker breaks a rule, or the plan is damaged.
    Broken,
    /// The person here does not want it any more.
    Cancelled,
    /// The person here wants it to wait.
    Held,
    /// There is no direct way for so much.
    Far,
    /// The connection is of no use any more.
    Lost,
}

/// The file in which a connection broke. It knows the checksum of what it has read.
pub struct Kept {
    batch: String,
    n: u32,
    body: Box<Body>,
}

/// Where the stream is.
#[derive(Debug, Clone, Copy, Default)]
struct Mark {
    /// Everything before this item is in the stream.
    next: u32,
    /// Files that have begun.
    nth: u32,
    bytes: u64,
}

enum Bit {
    Data(Vec<u8>, Mark),
    /// This was the last item.
    End,
}

/// What a journey was like, for the log. It is the only way to see what held a file back in somebody's home.
#[derive(Default)]
struct Journey {
    answers: u32,
    trips: Duration,
    longest: Duration,
    /// Answers at which as much was on its way as NodeDesk allows itself.
    full: u32,
    /// Answers while nobody looked at a screen.
    alone: u32,
}

impl Journey {
    fn saw(&mut self, trip: Duration, full: bool, alone: bool) {
        self.answers += 1;
        self.trips += trip;
        self.longest = self.longest.max(trip);
        self.full += u32::from(full);
        self.alone += u32::from(alone);
    }

    /// Nothing for the few files that are there at once. `packets`: all, and those that got lost.
    fn line(&self, packets: (u64, u64)) -> Option<String> {
        let part = |some: u32| u64::from(some) * 100 / u64::from(self.answers.max(1));
        (self.answers >= 100).then(|| {
            format!(
                "Files: {:.2} % of the packets lost, trip {} ms (at worst {}), as much as allowed on its way for {} % of the time, nobody looked for {} %",
                packets.1 as f64 * 100.0 / packets.0.max(1) as f64, (self.trips / self.answers).as_millis(), self.longest.as_millis(),
                part(self.full), part(self.alone),
            )
        })
    }
}

/// What both threads look at.
struct Shared {
    stop: AtomicBool,
    /// The taker cannot use these.
    skip: Mutex<HashSet<u32>>,
}

/// Offers a batch and sends what the taker wants of it.
pub async fn give(
    inner: &Arc<Inner>, line: &mut Line, order: &Order, plan: &Arc<Plan>, kept: &mut Option<Kept>,
) -> Given {
    let (batch, counts) = (order.id.as_str(), plan.counts());
    let mut detour = Detour::new(inner, order, counts.bytes);
    if !order.now.unsure {
        if let Err(end) = finds_a_way(inner, line, order, &mut detour).await {
            return end;
        }
    }
    let offer = Offer {
        batch: batch.into(), files: counts.files, folders: counts.folders, bytes: counts.bytes, after: order.after.clone(),
    };
    if line.say(&Post::Offer(offer)).await.is_err() {
        return Given::Lost;
    }
    let (next, part) = match answer(line, order).await {
        Ok(take) => take,
        Err(end) => return end,
    };
    let items = counts.files.saturating_add(counts.folders);
    if next > items || part.as_ref().is_some_and(|part| next == items || !is_part(part)) {
        line.stop(batch, Why::Failed).await.ok();
        return Given::Broken;
    }
    if next > 0 || part.is_some() {
        let has = part.as_ref().map_or(0, |part| part.bytes >> 20);
        inner.say(&format!("Files: go on with item {}, {has} MB are there", next + 1));
    }
    inner.goes(batch, line.session.way().direct);
    let old = kept.take().filter(|kept| kept.batch == batch && kept.n == next).map(|kept| kept.body);
    let end = send(inner, line, order, plan, Begin { items, next, part, old }, detour).await;
    let (given, body) = end;
    *kept = body.map(|(n, body)| Kept { batch: batch.into(), n, body });
    given
}

fn is_part(part: &Part) -> bool {
    part.bytes > 0 && part.bytes.is_multiple_of(BLOCK)
}

/// Whether so much goes a detour for too long.
struct Detour {
    /// The bytes that may go one, and all that there are.
    most: u64,
    all: u64,
    since: Option<Instant>,
}

impl Detour {
    fn new(inner: &Inner, order: &Order, all: u64) -> Self {
        Self { most: if order.anyway { u64::MAX } else { inner.far.load(Relaxed) }, all, since: None }
    }

    /// `there`: so much is on the other side already.
    fn is_too_far(&mut self, direct: bool, there: u64, now: Instant) -> bool {
        if direct || self.all.saturating_sub(there) <= self.most {
            self.since = None;
            return false;
        }
        now.duration_since(*self.since.get_or_insert(now)) >= DETOUR
    }

    fn is_one(&self) -> bool {
        self.since.is_some()
    }

    fn takes_long(&self, now: Instant) -> bool {
        self.since.is_some_and(|since| now.duration_since(since) >= HINT)
    }
}

/// Waits for a direct way if there is too much for a forwarding server.
async fn finds_a_way(
    inner: &Arc<Inner>, line: &mut Line, order: &Order, detour: &mut Detour,
) -> Result<(), Given> {
    loop {
        if detour.is_too_far(line.session.way().direct, order.now.bytes, Instant::now()) {
            return Err(Given::Far);
        }
        if !detour.is_one() {
            return Ok(());
        }
        if detour.takes_long(Instant::now()) {
            inner.is_far(&order.with.id);
        }
        let soon = Instant::now() + Duration::from_millis(200);
        tokio::select! {
            () = order.cancel.wanted() => return Err(cancelled(line, &order.id).await),
            () = order.halt.wanted() => return Err(Given::Held),
            () = sleep_until(soon) => {}
            said = line.hear() => match said {
                Ok(said) => refuse(line, said).await.map_err(|Gone| Given::Lost)?,
                Err(Gone) => return Err(Given::Lost),
            }
        }
    }
}

/// What the taker says to the offer.
async fn answer(line: &mut Line, order: &Order) -> Result<(u32, Option<Part>), Given> {
    let batch = order.id.as_str();
    let until = Instant::now() + ANSWER;
    loop {
        let said = tokio::select! {
            () = order.cancel.wanted() => return Err(cancelled(line, batch).await),
            () = order.halt.wanted() => return Err(Given::Held),
            () = sleep_until(until) => return Err(Given::Lost),
            said = line.hear() => said.map_err(|Gone| Given::Lost)?,
        };
        match said {
            Post::Take { batch: which, next, part } if which == batch => return Ok((next, part)),
            Post::Over { batch: which, done, failed, same } if which == batch => {
                return Err(Given::Over { done, failed, same });
            }
            Post::Stop { batch: which, why } if which == batch => return Err(Given::Stopped(why)),
            other => refuse(line, other).await.map_err(|Gone| Given::Lost)?,
        }
    }
}

/// Who was called takes. An offer from there would be a way to push files to somebody who only wanted to send some.
pub async fn refuse(line: &mut Line, said: Post) -> Result<(), Gone> {
    match said {
        Post::Offer(offer) => line.stop(&offer.batch, Why::Failed).await,
        _ => Ok(()),
    }
}

async fn cancelled(line: &mut Line, batch: &str) -> Given {
    line.stop(batch, Why::Cancelled).await.ok();
    Given::Cancelled
}

struct Begin {
    items: u32,
    next: u32,
    part: Option<Part>,
    old: Option<Box<Body>>,
}

async fn send(
    inner: &Arc<Inner>, line: &mut Line, order: &Order, plan: &Arc<Plan>, begin: Begin, mut detour: Detour,
) -> (Given, Option<(u32, Box<Body>)>) {
    let batch = order.id.as_str();
    let Ok(Ok(mut stream)) = timeout(GREETING, line.session.open(FILES)).await else { return (Given::Lost, None) };
    let shared = Arc::new(Shared { stop: AtomicBool::new(false), skip: Mutex::default() });
    let (bits, mut inbox) = channel(2);
    let (first, items) = (begin.next, begin.items);
    let source = Source {
        plan: plan.clone(), shared: shared.clone(), bits, buffer: vec![], since: std::time::Instant::now(),
        mark: Mark::default(),
        checking: { let (inner, batch) = (inner.clone(), batch.to_string()); Box::new(move |yes| inner.checks(&batch, yes)) },
    };
    let work = spawn_blocking(move || source.run(begin));

    let (mut rest, mut from) = (frame(&Start { batch: batch.into() }), 0);
    let mut mark = Mark { next: first, ..Mark::default() };
    let (start, mut window) = (Instant::now(), Window::new());
    // Where pieces of the stream end, and what is complete there.
    let mut flying = VecDeque::<(u64, Mark)>::new();
    let (mut position, mut got, mut heard) = (0u64, 0u64, Instant::now());
    let (mut ended, mut closed) = (false, None);
    // So much of the batch has arrived.
    let mut there = order.now.bytes;
    let mut journey = Journey::default();
    let given = loop {
        let now = rest.get(from..).unwrap_or_default();
        let now = now.get(..now.len().min(window.room())).unwrap_or_default();
        let empty = from >= rest.len();
        // Nothing has to be answered while the disk here is busy.
        let waits = position > got || ended;
        tokio::select! {
            () = order.cancel.wanted() => break cancelled(line, batch).await,
            () = order.halt.wanted() => break Given::Held,
            said = line.hear() => match said {
                Ok(Post::Got { batch: which, bytes, held, next, alone }) if which == batch => {
                    if bytes > position || next > mark.next.saturating_add(1).min(items) {
                        break broken(line, batch).await;
                    }
                    if bytes <= got {
                        continue;
                    }
                    (got, heard) = (bytes, Instant::now());
                    let (way, alone) = (line.session.way(), alone && inner.place.alone());
                    journey.saw(way.trip, window.room() == 0, alone);
                    window.alone(alone);
                    window.answered(bytes, Duration::from_millis(held.into()), start.elapsed());
                    let mut here = None;
                    while let Some((_, mark)) = flying.pop_front_if(|(end, _)| *end <= bytes) {
                        here = Some(mark);
                    }
                    inner.moved();
                    inner.went(batch, next, here.map(|mark| (mark.nth, mark.bytes)), way.direct);
                    there = here.map_or(there, |mark| mark.bytes);
                    if detour.is_too_far(way.direct, there, Instant::now()) {
                        break Given::Far;
                    }
                }
                Ok(Post::Failed { batch: which, n, .. }) if which == batch => {
                    // Otherwise the taker could fill the memory here.
                    if n < items {
                        crate::hold(&shared.skip).insert(n);
                    }
                }
                Ok(Post::Reads { batch: which, bytes }) if which == batch && ended && empty => {
                    heard = Instant::now();
                    inner.moved();
                    inner.reads(batch, bytes);
                }
                Ok(Post::Over { batch: which, done, failed, same }) if which == batch => {
                    if !(ended && empty) {
                        break broken(line, batch).await;
                    }
                    break Given::Over { done, failed, same };
                }
                Ok(Post::Stop { batch: which, why }) if which == batch => break Given::Stopped(why),
                Ok(other) => if refuse(line, other).await.is_err() {
                    break Given::Lost;
                },
                Err(Gone) => break Given::Lost,
            },
            bit = inbox.recv(), if empty && !ended => match bit {
                Some(Bit::Data(data, here)) => (rest, from, mark) = (data, 0, here),
                Some(Bit::End) => {
                    stream.finish();
                    (ended, heard) = (true, Instant::now());
                }
                None => break broken(line, batch).await,
            },
            sent = stream.some(now), if !now.is_empty() && closed.is_none() => match sent {
                Ok(sent) => {
                    if position == got {
                        heard = Instant::now();
                    }
                    position += sent as u64;
                    from += sent;
                    window.sent(sent, start.elapsed());
                    if from >= rest.len() {
                        flying.push_back((position, mark));
                    }
                }
                // The taker does not want more. It says why in the other stream.
                Err(Gone) => closed = Some(Instant::now() + LAST_WORD),
            },
            () = sleep_until(closed.unwrap_or(heard + ANSWER)), if waits || closed.is_some() => break Given::Lost,
        }
    };
    shared.stop.store(true, Relaxed);
    if let Some(said) = journey.line(line.session.losses()) {
        inner.say(&said);
    }
    if !matches!(given, Given::Over { .. }) {
        // Otherwise it would look complete.
        stream.break_off();
    }
    drop(inbox);
    // A file on a network drive can hold its thread for a long time. Nobody waits for that.
    let body = match given {
        Given::Lost | Given::Held | Given::Far => timeout(LAST_WORD, work).await.ok().and_then(Result::ok).flatten(),
        _ => None,
    };
    (given, body)
}

async fn broken(line: &mut Line, batch: &str) -> Given {
    line.stop(batch, Why::Failed).await.ok();
    Given::Broken
}

/// The half that waits for the disk, on a thread of its own.
struct Source {
    plan: Arc<Plan>,
    shared: Arc<Shared>,
    bits: Sender<Bit>,
    buffer: Vec<u8>,
    since: std::time::Instant,
    mark: Mark,
    checking: Box<dyn Fn(bool) + Send>,
}

/// Nobody listens any more.
struct Stopped;

impl Source {
    /// Returns the open file if it is stopped in the middle of one.
    fn run(mut self, begin: Begin) -> Option<(u32, Box<Body>)> {
        let Begin { items, next, mut part, mut old } = begin;
        for item in (0..next).map_while(|n| self.plan.item(n)).filter(|item| !item.head.folder) {
            self.mark.nth = self.mark.nth.saturating_add(1);
            self.mark.bytes = self.mark.bytes.saturating_add(item.head.size);
        }
        self.mark.next = next;
        for n in next..items {
            let item = self.plan.item(n)?;
            if item.head.folder {
                self.mark.next = n + 1;
                self.put(&frame(&item.head)).ok()?;
                continue;
            }
            self.mark.nth = self.mark.nth.saturating_add(1);
            match self.file(&item, part.take(), old.take()) {
                Ok(()) => {}
                Err(body) => return body.map(|body| (n, body)),
            }
        }
        self.flush().ok()?;
        self.bits.blocking_send(Bit::End).ok();
        None
    }

    fn put(&mut self, record: &[u8]) -> Result<(), Stopped> {
        self.buffer.extend_from_slice(record);
        if self.buffer.len() >= TOGETHER || self.since.elapsed() >= FLUSH { self.flush() } else { Ok(()) }
    }

    fn flush(&mut self) -> Result<(), Stopped> {
        self.since = std::time::Instant::now();
        if !self.buffer.is_empty() {
            let bit = Bit::Data(std::mem::take(&mut self.buffer), self.mark);
            self.bits.blocking_send(bit).map_err(|_| Stopped)?;
        }
        if self.shared.stop.load(Relaxed) { Err(Stopped) } else { Ok(()) }
    }

    /// The error has the open file, if there still is one.
    fn file(&mut self, item: &Item, part: Option<Part>, old: Option<Box<Body>>) -> Result<(), Option<Box<Body>>> {
        let n = item.head.n;
        let before = self.mark.bytes;
        let after = before.saturating_add(item.head.size);
        // Opening one that is only in the cloud can take minutes.
        if self.since.elapsed() >= FLUSH {
            self.flush().map_err(|Stopped| None)?;
        }
        let mut begun = Some((part, old));
        for again in [false, true] {
            let (part, old) = begun.take().unwrap_or_default();
            let (mut body, head) = match self.open(item, part, old) {
                Ok(open) => open,
                Err(why) => {
                    let head = Head { from: 0, why: Some(why), ..item.head.clone() };
                    (self.mark.next, self.mark.bytes) = (n + 1, after);
                    return self.put(&frame(&head)).map_err(|Stopped| None);
                }
            };
            self.mark.bytes = before.saturating_add(head.from);
            if self.put(&frame(&head)).is_err() {
                return Err(Some(body));
            }
            let (mut left, mut data) = (head.size.saturating_sub(head.from), vec![]);
            let read = loop {
                if crate::hold(&self.shared.skip).contains(&n) {
                    break Err(Why::Failed);
                }
                match body.read(&mut data) {
                    Ok(0) if left == 0 => break Ok(()),
                    // It became shorter or longer.
                    Ok(0) => break Err(Why::Anew),
                    Ok(count) if count as u64 > left => break Err(Why::Anew),
                    Ok(count) => {
                        left -= count as u64;
                        self.mark.bytes = self.mark.bytes.saturating_add(count as u64);
                        for data in data.chunks(MAX_PIECE) {
                            if self.put(&piece(data)).is_err() {
                                return Err(Some(body));
                            }
                        }
                    }
                    Err(why) => break Err(why),
                }
            };
            let tail = match read.and_then(|()| body.close()) {
                Ok(end) => Tail { check: Some(end.check), why: None },
                Err(Why::Anew) if again => Tail { check: None, why: Some(Why::Changed) },
                Err(why) => Tail { check: None, why: Some(why) },
            };
            let anew = tail.why == Some(Why::Anew);
            if !anew {
                (self.mark.next, self.mark.bytes) = (n + 1, after);
            }
            self.put(&[piece(&[]), frame(&tail)].concat()).map_err(|Stopped| None)?;
            if !anew {
                break;
            }
        }
        Ok(())
    }

    /// Opens a file where the taker needs it, and says how it is now. That counts, and not how it was when it was
    /// chosen.
    fn open(&mut self, item: &Item, part: Option<Part>, old: Option<Box<Body>>) -> Result<(Box<Body>, Head), Why> {
        let is_new = old.is_none();
        let mut body = match old {
            Some(body) => body,
            None => Box::new(Body::open(item)?),
        };
        let mut from = 0;
        if let Some(part) = part {
            if is_new {
                // This reads everything again that is there already.
                self.flush().map_err(|Stopped| Why::Cancelled)?;
                (self.checking)(true);
            }
            if body.go_on(part.bytes, &part.check, || self.shared.stop.load(Relaxed)) {
                from = part.bytes;
            }
            (self.checking)(false);
        } else if !is_new {
            body.go_on(0, "", || false);
        }
        let head = Head { size: body.size(), time: body.time(), from, why: None, ..item.head.clone() };
        Ok((body, head))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_journey_is_told_if_it_was_not_over_at_once() {
        let mut journey = Journey::default();
        for n in 0..99 {
            journey.saw(Duration::from_millis(10), n % 2 == 0, true);
        }
        assert_eq!(journey.line((1000, 5)), None);
        journey.saw(Duration::from_millis(110), false, false);
        let said = "Files: 0.50 % of the packets lost, trip 11 ms (at worst 110), as much as allowed on its way for 50 % of the time, nobody looked for 99 %";
        assert_eq!(journey.line((1000, 5)).as_deref(), Some(said));
        assert!(journey.line((0, 0)).is_some());
    }

    #[test]
    fn a_detour_is_too_far_only_after_a_while_and_only_for_much() {
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let mut detour = Detour { most: 10, all: 100, since: None };
        assert!(!detour.is_too_far(false, 0, at(0)) && !detour.is_too_far(false, 0, at(19)));
        assert!(detour.is_too_far(false, 0, at(20)));
        // The direct way was there in between.
        assert!(!detour.is_too_far(true, 0, at(21)) && !detour.is_too_far(false, 0, at(22)));
        assert!(!detour.is_too_far(false, 50, at(41)) && detour.is_too_far(false, 50, at(42)));
        // The rest is little enough.
        assert!(!detour.is_too_far(false, 90, at(43)) && !detour.is_too_far(false, 95, at(90)));
        let mut anyway = Detour { most: u64::MAX, all: u64::MAX, since: None };
        assert!(!anyway.is_too_far(false, 0, at(0)) && !anyway.is_too_far(false, 0, at(100)));
    }
}
