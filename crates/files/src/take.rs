//! One batch on its way in. It reads the bytes of the stream as they come and cuts the records itself, because
//! `Reader::next` would keep records of up to 8 MiB in memory.

use crate::basket::{Basket, Landed};
use crate::names::is_path;
use crate::nest::Reply;
use crate::past::{Outcome, Reason};
use crate::queue::Ended;
use crate::talk::{Line, ANSWER, GREETING, LAST_WORD};
use crate::{blocking, Cancel, Inner, With};
use nodedesk_link::{Gone, Reader};
use nodedesk_wire::post::{
    is_batch, Head, Offer, Post, Start, Tail, Why, MAX_HEAD, MAX_ITEMS, MAX_MISSES, MAX_PIECE, MAX_SIZE,
};
use nodedesk_wire::{files, parse, FILES};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::{channel, unbounded_channel, Receiver, UnboundedSender};
use tokio::task::spawn_blocking;
use tokio::time::{sleep_until, timeout, timeout_at, Instant};

/// So often the giver hears how much is here.
const EVERY: Duration = Duration::from_millis(10);
/// And so often, how much was read again.
const AGAIN: Duration = Duration::from_millis(500);
/// So much is read at once, and so many of these may wait for the disk. Together that is as much as an honest giver
/// has on its way at most.
const CHUNK: usize = 64 << 10;
const CHUNKS: usize = 16;

/// Answers an offer and takes the batch. An error means that the connection is of no use any more.
pub async fn take(inner: &Arc<Inner>, with: &With, line: &mut Line, offer: Offer) -> Result<(), Gone> {
    let batch = offer.batch.clone();
    if !is_fine(&offer) {
        return line.stop(&batch, Why::Failed).await;
    }
    inner.comes_from(&with.id);
    let (there, device, asked) = (inner.clone(), with.id.clone(), offer.clone());
    let basket = match blocking(move || there.nest.basket(&device, &asked)).await {
        Some(Ok(basket)) => basket,
        Some(Err(Reply::Over { done, failed, same })) => {
            inner.let_go(&batch);
            return line.say(&Post::Over { batch, done, failed, same }).await;
        }
        Some(Err(Reply::Stop(why))) => {
            if why == Why::Full {
                inner.comes(with, &offer, 0, 0);
                inner.over_in(&batch, Ended::failed(why), Landed::default());
                inner.say("Files: in, stopped: Full");
            } else {
                inner.let_go(&batch);
            }
            return line.stop(&batch, why).await;
        }
        // The giver comes back by itself.
        Some(Err(Reply::Later)) => {
            inner.say("Files: in, another program holds the notes");
            return Err(Gone);
        }
        None => return line.stop(&batch, Why::Failed).await,
    };
    let (next, part) = basket.next();
    let has = part.as_ref().map_or(0, |part| part.bytes);
    let (cancel, before) = inner.comes(with, &offer, next, has);
    if next > 0 || has > 0 {
        inner.say(&format!("Files: in, go on with item {}, {} MB of it are there", next + 1, has >> 20));
    }
    let intake = Intake::new(basket, &offer, has, before);
    let end = receive(inner, line, &batch, intake, next, part, &cancel).await;
    close(inner, with, line, &batch, &cancel, end).await
}

/// It may lie about everything, so nothing is done for an offer that cannot be right.
fn is_fine(offer: &Offer) -> bool {
    is_batch(&offer.batch)
        && offer.after.as_deref().is_none_or(is_batch)
        && offer.files.checked_add(offer.folders).is_some_and(|items| items <= MAX_ITEMS)
        && offer.bytes <= MAX_SIZE
}

/// The giver does not want it any more, and said so when nothing of it was on its way.
pub async fn cancelled_there(inner: &Arc<Inner>, with: &With, batch: &str) {
    if is_batch(batch) {
        forget(inner, with, batch).await;
        inner.over_in(batch, Ended::cancelled_there(), Landed::default());
    }
}

async fn forget(inner: &Arc<Inner>, with: &With, batch: &str) {
    let (there, device, batch) = (inner.clone(), with.id.clone(), batch.to_string());
    blocking(move || there.nest.cancel(&device, &batch)).await;
}

/// How a batch came to its end.
#[derive(Debug)]
enum Exit {
    Over(Landed),
    /// The giver ended it.
    Stopped(Why),
    /// The person here ended it.
    Cancelled,
    Halt(Halt),
    /// It goes on another time.
    Lost,
}

async fn close(
    inner: &Arc<Inner>, with: &With, line: &mut Line, batch: &str, cancel: &Cancel, end: Exit,
) -> Result<(), Gone> {
    match end {
        Exit::Over(landed) => {
            let (done, same) = (landed.done, landed.same);
            let post = Post::Over { batch: batch.into(), done, failed: landed.failed.clone(), same };
            inner.say(&format!("Files: in, over: {done} done, {same} read again{}", crate::reasons(&landed.failed)));
            inner.over_in(batch, Ended { same, ..Ended::done() }, landed);
            line.say(&post).await
        }
        // Also if the connection broke at the same moment. The next offer of it hears that.
        _ if cancel.is_wanted() => {
            forget(inner, with, batch).await;
            inner.say("Files: in, cancelled here");
            let said = line.stop(batch, Why::Cancelled).await;
            if matches!(end, Exit::Lost) { Err(Gone) } else { said }
        }
        Exit::Stopped(why) => {
            forget(inner, with, batch).await;
            inner.say(&format!("Files: in, stopped there: {why:?}"));
            let ended = if why == Why::Cancelled { Ended::cancelled_there() } else { Ended::failed(why) };
            inner.over_in(batch, ended, Landed::default());
            Ok(())
        }
        Exit::Halt(Halt::Full) => {
            inner.say("Files: in, stopped: Full");
            inner.over_in(batch, Ended::failed(Why::Full), Landed::default());
            line.stop(batch, Why::Full).await
        }
        Exit::Halt(Halt::Broken) => {
            forget(inner, with, batch).await;
            inner.say("Files: in, stopped: Failed");
            inner.over_in(batch, Ended::failed(Why::Failed), Landed::default());
            line.stop(batch, Why::Failed).await
        }
        Exit::Cancelled | Exit::Lost => {
            inner.rests(batch);
            // Whoever cancelled it before this line thought that somebody here still looks.
            if cancel.is_wanted() {
                forget(inner, with, batch).await;
            }
            inner.say("Files: in, the connection broke");
            Err(Gone)
        }
    }
}

enum Did {
    Stored(Stored),
    /// Everything is here, and so many bytes of it were read again.
    Read(u64),
}

/// What the disk has done with one piece of the stream.
struct Stored {
    /// So much of the stream is done with, and when the last of it came in.
    bytes: u64,
    came: Instant,
    next: u32,
    /// The bytes of everything before item `next`.
    before: u64,
    now: Progress,
    failed: Vec<(u32, Why)>,
}

enum Bit {
    Data(Vec<u8>, Instant),
    /// The giver has ended the stream as it should.
    End,
}

async fn receive(
    inner: &Arc<Inner>, line: &mut Line, batch: &str, intake: Intake, next: u32,
    part: Option<nodedesk_wire::post::Part>, cancel: &Cancel,
) -> Exit {
    if line.say(&Post::Take { batch: batch.into(), next, part }).await.is_err() {
        blocking(move || drop(intake)).await;
        return Exit::Lost;
    }
    inner.moved();
    let begun = tokio::select! {
        begun = begin(line, batch) => begun,
        () = cancel.wanted() => Err(Exit::Cancelled),
    };
    let (mut stream, read) = match begun {
        Ok(begun) => begun,
        Err(end) => {
            blocking(move || drop(intake)).await;
            return end;
        }
    };
    let (bits, inbox) = channel(CHUNKS);
    let (says, mut dids) = unbounded_channel();
    let stop = Arc::new(AtomicBool::new(false));
    let work = { let (stop, reads) = (stop.clone(), line.reads); spawn_blocking(move || store(intake, inbox, &says, read, reads.then_some(&*stop))) };
    // Dropping this tells the disk that nothing more comes.
    let mut bits = Some(bits);
    let (mut buffer, mut told, mut due) = (vec![0; CHUNK], read, Instant::now());
    let mut newest: Option<(u64, Instant, u32)> = None;
    let mut told_again = None::<Instant>;
    let end = loop {
        let more = async {
            // Reads only what the disk can take.
            let place = match &bits {
                Some(bits) => bits.reserve().await.ok(),
                None => None,
            };
            let Some(place) = place else { return std::future::pending().await };
            let count = stream.raw(&mut buffer).await?;
            place.send(match count {
                Some(count) => Bit::Data(buffer.get(..count).unwrap_or_default().to_vec(), Instant::now()),
                None => Bit::End,
            });
            Ok(count)
        };
        let untold = newest.is_some_and(|(bytes, ..)| bytes > told);
        tokio::select! {
            () = cancel.wanted() => break Exit::Cancelled,
            said = line.hear() => match said {
                Ok(Post::Stop { batch: which, why }) if which == batch => break Exit::Stopped(why),
                Ok(Post::Offer(other)) if other.batch != batch => {
                    // One after the other.
                    if line.stop(&other.batch, Why::Failed).await.is_err() {
                        break Exit::Lost;
                    }
                }
                Ok(_) => {}
                Err(Gone) => break Exit::Lost,
            },
            came = more => match came {
                Ok(Some(_)) => {}
                Ok(None) => bits = None,
                Err(Gone) => break last_word(line, batch).await,
            },
            did = dids.recv() => {
                // The disk is done with everything, or it cannot go on.
                let Stored { bytes, came, next, before, now, failed } = match did {
                    Some(Did::Stored(stored)) => stored,
                    Some(Did::Read(bytes)) => {
                        inner.moved();
                        inner.reads(batch, bytes);
                        if told_again.is_none_or(|told| told.elapsed() >= AGAIN) {
                            told_again = Some(Instant::now());
                            if line.say(&Post::Reads { batch: batch.into(), bytes }).await.is_err() {
                                break Exit::Lost;
                            }
                        }
                        continue;
                    }
                    None => break Exit::Lost,
                };
                newest = Some((bytes, came, next));
                inner.moved();
                inner.came_in(batch, next, before, now, line.session.way().direct);
                let mut lost = false;
                for (n, why) in failed {
                    lost |= line.say(&Post::Failed { batch: batch.into(), n, why }).await.is_err();
                }
                if lost {
                    break Exit::Lost;
                }
            },
            () = sleep_until(due), if untold => {
                if tell(inner, line, batch, newest).await.is_err() {
                    break Exit::Lost;
                }
                told = newest.map_or(told, |(bytes, ..)| bytes);
                due = Instant::now() + EVERY;
            }
        }
    };
    drop((bits, stream));
    stop.store(true, Relaxed);
    let done = work.await.unwrap_or(Exit::Halt(Halt::Broken));
    match done {
        // What is complete is complete, however it ended here.
        Exit::Over(_) => {
            if newest.is_some_and(|(bytes, ..)| bytes > told) {
                tell(inner, line, batch, newest).await.ok();
            }
            done
        }
        Exit::Halt(_) if matches!(end, Exit::Lost) => done,
        _ => end,
    }
}

async fn tell(inner: &Inner, line: &mut Line, batch: &str, newest: Option<(u64, Instant, u32)>) -> Result<(), Gone> {
    let Some((bytes, came, next)) = newest else { return Ok(()) };
    // The time that it waited for the disk here says nothing about the network.
    let held = u32::try_from(came.elapsed().as_millis()).unwrap_or(u32::MAX);
    line.say(&Post::Got { batch: batch.into(), bytes, held, next, alone: inner.place.alone() }).await
}

/// The stream broke off while the connection may still be there. Then the reason is on its way.
async fn last_word(line: &mut Line, batch: &str) -> Exit {
    let said = async {
        loop {
            match line.hear().await {
                Ok(Post::Stop { batch: which, why }) if which == batch => return Exit::Stopped(why),
                Ok(_) => {}
                Err(Gone) => return Exit::Lost,
            }
        }
    };
    timeout(LAST_WORD, said).await.unwrap_or(Exit::Lost)
}

/// The stream of this batch behind its first record, and how long that was.
async fn begin(line: &mut Line, batch: &str) -> Result<(Reader, u64), Exit> {
    let (until, session) = (Instant::now() + ANSWER, line.session.clone());
    loop {
        let opened = async {
            loop {
                match session.next_stream().await {
                    // One that was broken off before anybody saw it belongs to an earlier batch.
                    Err(Gone) if !session.over() => {}
                    other => return other,
                }
            }
        };
        let (kind, mut stream) = tokio::select! {
            opened = timeout_at(until, opened) => opened.map_err(|_| Exit::Lost)?.map_err(|_| Exit::Lost)?,
            why = stopped(line, batch) => return Err(why),
        };
        if kind != FILES {
            continue;
        }
        match timeout(GREETING, first(&mut stream)).await {
            Ok(Ok((start, read))) if start.batch == batch => return Ok((stream, read)),
            // Left over from a batch that was stopped.
            Ok(Ok(_)) => {}
            Ok(Err(Some(halt))) => return Err(Exit::Halt(halt)),
            Ok(Err(None)) if !session.over() => {}
            _ => return Err(Exit::Lost),
        }
    }
}

/// Ends when the giver ends the batch.
async fn stopped(line: &mut Line, batch: &str) -> Exit {
    loop {
        match line.hear().await {
            Ok(Post::Stop { batch: which, why }) if which == batch => return Exit::Stopped(why),
            Ok(_) => {}
            Err(Gone) => return Exit::Lost,
        }
    }
}

/// Reads exactly the first record. The error is `None` if the stream ends before.
async fn first(stream: &mut Reader) -> Result<(Start, u64), Option<Halt>> {
    let length = exactly(stream, 4).await?;
    let length = length.first_chunk::<4>().map_or(0, |length| u32::from_be_bytes(*length) as usize);
    if length > MAX_HEAD {
        return Err(Some(Halt::Broken));
    }
    let start = parse(&exactly(stream, length).await?).ok_or(Some(Halt::Broken))?;
    Ok((start, 4 + length as u64))
}

async fn exactly(stream: &mut Reader, count: usize) -> Result<Vec<u8>, Option<Halt>> {
    let mut all = vec![0; count];
    let mut have = 0;
    while let Some(rest) = all.get_mut(have..).filter(|rest| !rest.is_empty()) {
        have += stream.raw(rest).await.ok().flatten().ok_or(None)?;
    }
    Ok(all)
}

/// The half that waits for the disk, on a thread of its own. It reads everything again at the end, if there is a `stop`
/// for it.
fn store(
    mut intake: Intake, mut inbox: Receiver<Bit>, says: &UnboundedSender<Did>, mut bytes: u64, stop: Option<&AtomicBool>,
) -> Exit {
    while let Some(bit) = inbox.blocking_recv() {
        let Bit::Data(data, came) = bit else {
            if !intake.is_whole() {
                return Exit::Lost;
            }
            let again = stop.map_or(Ok(()), |stop| {
                intake.basket.read_again(|| stop.load(Relaxed), |bytes| drop(says.send(Did::Read(bytes))))
            });
            return match again {
                Ok(()) => Exit::Over(intake.basket.over()),
                Err(Why::Cancelled) => Exit::Lost,
                Err(_) => Exit::Halt(Halt::Broken),
            };
        };
        let fed = intake.feed(&data);
        bytes = bytes.saturating_add(data.len() as u64);
        let failed = std::mem::take(&mut intake.failed);
        // If nobody listens any more, everything that came in is still worth keeping.
        let (next, before) = (intake.basket.next().0, intake.before);
        says.send(Did::Stored(Stored { bytes, came, next, before, now: intake.now.clone(), failed })).ok();
        if let Err(halt) = fed {
            return Exit::Halt(halt);
        }
    }
    Exit::Lost
}

/// Why nothing more of a batch is taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Halt {
    /// The disk is full. The batch can go on later.
    Full,
    /// The giver breaks a rule, or too much failed.
    Broken,
}

/// For the page.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Progress {
    /// The present file, counted from 1.
    pub nth: u32,
    pub bytes: u64,
    /// The one thing in Downloads. `None` as soon as there are several.
    pub name: Option<String>,
}

/// What comes next in the stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Want {
    Head,
    Data,
    Tail,
}

/// Cuts the stream into records and gives them to the basket. Waits for the disk.
pub(crate) struct Intake {
    basket: Basket,
    items: u32,
    /// The item that may go on in its middle, and where.
    part: Option<(u32, u64)>,
    want: Want,
    /// The length of the present record, as far as it is here, and how much of the record is still to come.
    length: Vec<u8>,
    rest: Option<usize>,
    /// The present record, only for heads and tails.
    record: Vec<u8>,
    n: u32,
    size: u64,
    /// What the present file still needs.
    left: u64,
    /// There was more than its head had said.
    more: bool,
    /// The item is settled already, and the rest of it is thrown away.
    skip: bool,
    /// This item came once more from its beginning.
    anew: Option<u32>,
    misses: usize,
    /// The bytes of everything before the present item.
    before: u64,
    several: bool,
    now: Progress,
    /// What the giver has to hear at once.
    failed: Vec<(u32, Why)>,
}

impl Intake {
    pub fn new(basket: Basket, offer: &Offer, has: u64, now: Progress) -> Self {
        let next = basket.next().0;
        Self {
            basket,
            items: offer.files.saturating_add(offer.folders),
            part: (has > 0).then_some((next, has)),
            want: Want::Head,
            length: vec![],
            rest: None,
            record: vec![],
            n: next,
            size: 0,
            left: 0,
            more: false,
            skip: false,
            anew: None,
            misses: 0,
            before: now.bytes.saturating_sub(has),
            several: false,
            now,
            failed: vec![],
        }
    }

    /// Every item came and was settled.
    pub fn is_whole(&self) -> bool {
        self.want == Want::Head && self.length.is_empty() && self.rest.is_none() && self.basket.next().0 == self.items
    }

    pub fn feed(&mut self, mut data: &[u8]) -> Result<(), Halt> {
        while !data.is_empty() {
            let Some(rest) = self.rest else {
                let (now, later) = data.split_at(data.len().min(4 - self.length.len()));
                self.length.extend_from_slice(now);
                data = later;
                if let Some(length) = self.length.first_chunk::<4>() {
                    let length = u32::from_be_bytes(*length) as usize;
                    self.length.clear();
                    // Before anything of it is kept.
                    if length > if self.want == Want::Data { MAX_PIECE } else { MAX_HEAD } {
                        return Err(Halt::Broken);
                    }
                    self.rest = Some(length);
                    if length == 0 && self.want == Want::Data {
                        (self.rest, self.want) = (None, Want::Tail);
                    } else if length == 0 {
                        // No text at all is no head and no tail.
                        return Err(Halt::Broken);
                    }
                }
                continue;
            };
            let (now, later) = data.split_at(data.len().min(rest));
            data = later;
            self.rest = Some(rest - now.len());
            if self.want == Want::Data {
                self.write(now)?;
            } else {
                self.record.extend_from_slice(now);
            }
            if rest == now.len() {
                self.record_is_over()?;
            }
        }
        Ok(())
    }

    fn record_is_over(&mut self) -> Result<(), Halt> {
        self.rest = None;
        let record = std::mem::take(&mut self.record);
        match self.want {
            Want::Head => self.head(&parse(&record).ok_or(Halt::Broken)?),
            Want::Data => Ok(()),
            Want::Tail => self.tail(parse(&record).ok_or(Halt::Broken)?),
        }
    }

    fn head(&mut self, head: &Head) -> Result<(), Halt> {
        // Every item was settled or announced as coming again, so there is only one number that can come.
        if head.n != self.basket.next().0 || head.n >= self.items || !is_path(&head.path) || head.size > MAX_SIZE {
            return Err(Halt::Broken);
        }
        (self.n, self.size, self.more, self.skip) = (head.n, 0, false, false);
        self.name(head);
        if head.folder {
            let made = self.basket.folder(head);
            return self.settled(made);
        }
        // After a restart nobody knows how many of the items before were folders.
        if self.anew != Some(head.n) {
            self.now.nth = self.now.nth.saturating_add(1);
        }
        if head.why.is_some() {
            // Nothing follows for it.
            self.size = head.size;
            let done = self.basket.file(head);
            return self.settled(done);
        }
        let part = self.part.take().filter(|(n, _)| *n == head.n).map_or(0, |(_, bytes)| bytes);
        if head.from > head.size || (head.from != 0 && head.from != part) {
            return Err(Halt::Broken);
        }
        (self.size, self.left, self.want) = (head.size, head.size - head.from, Want::Data);
        self.now.bytes = self.before.saturating_add(head.from);
        let begun = self.basket.file(head);
        self.goes_on(begun)
    }

    fn write(&mut self, data: &[u8]) -> Result<(), Halt> {
        // Nothing behind the announced end is ever written.
        let fits = usize::try_from(self.left).unwrap_or(usize::MAX).min(data.len());
        self.more |= fits < data.len();
        self.left -= fits as u64;
        if self.skip || fits == 0 {
            return Ok(());
        }
        self.now.bytes = self.now.bytes.saturating_add(fits as u64);
        let written = self.basket.write(data.get(..fits).unwrap_or_default());
        self.goes_on(written)
    }

    fn tail(&mut self, tail: Tail) -> Result<(), Halt> {
        self.want = Want::Head;
        if self.skip {
            return Ok(());
        }
        match tail.check() {
            // Once is an accident. A giver that never comes to an end is none.
            Err(Why::Anew) if self.anew != Some(self.n) => {
                self.anew = Some(self.n);
                self.now.bytes = self.before;
                Ok(())
            }
            Err(Why::Anew) => self.miss(Why::Changed),
            Err(why) => self.miss(why),
            Ok(_) if self.more || self.left > 0 => self.miss(Why::Changed),
            Ok(check) => {
                let ended = self.basket.end(&check);
                self.settled(ended)
            }
        }
    }

    /// A step in the middle of a file.
    fn goes_on(&mut self, done: Result<(), Why>) -> Result<(), Halt> {
        let Err(why) = done else { return Ok(()) };
        self.skip = true;
        self.settled(Err(why))?;
        self.failed.push((self.n, why));
        Ok(())
    }

    fn miss(&mut self, why: Why) -> Result<(), Halt> {
        self.basket.miss(self.n, why);
        self.settled(Err(why))
    }

    /// The item has come to its end, one way or the other.
    fn settled(&mut self, done: Result<(), Why>) -> Result<(), Halt> {
        // The basket goes on to the next item, except when the whole batch cannot go on.
        if self.basket.next().0 != self.n.saturating_add(1) {
            return Err(if done == Err(Why::Full) { Halt::Full } else { Halt::Broken });
        }
        self.before = self.before.saturating_add(self.size);
        self.now.bytes = self.before;
        if done.is_err() {
            self.misses += 1;
            if self.misses >= MAX_MISSES {
                return Err(Halt::Broken);
            }
        }
        Ok(())
    }

    /// Finds out whether everything is in one folder.
    fn name(&mut self, head: &Head) {
        let Some(top) = head.path.first().filter(|_| !self.several) else { return };
        let top = files::clean(top);
        if head.path.len() == 1 && self.now.name.as_ref().is_some_and(|name| *name != top) {
            (self.several, self.now.name) = (true, None);
        } else if self.now.name.is_none() && (self.items == 1 || head.folder || head.path.len() > 1) {
            self.now.name = Some(top);
        } else if self.now.name.is_none() {
            // A file beside others.
            self.several = true;
        }
    }
}

impl Ended {
    pub fn done() -> Self {
        Self { state: Outcome::Done, why: None, same: 0 }
    }

    pub fn failed(why: Why) -> Self {
        Self { state: Outcome::Failed, why: Some(Reason::Item(why)), same: 0 }
    }

    pub fn cancelled_there() -> Self {
        Self { state: Outcome::Cancelled, why: Some(Reason::Item(Why::Cancelled)), same: 0 }
    }
}
