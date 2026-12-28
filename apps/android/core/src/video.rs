//! Decides what happens to every picture between the network and the screen:
//! which ones the decoder gets, when the decoder starts over, and when the PC
//! must send a key picture, which is one that needs no earlier picture.

use crate::log::say;
use nodedesk_wire::{h264, Picture};
use std::collections::VecDeque;
use std::fmt::{Display, Formatter};
use std::iter::once;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender};
use std::time::{Duration, Instant};

/// How long to wait for a finished picture before looking for new ones.
const TICK: Duration = Duration::from_millis(2);
/// Some decoders keep the last pictures until more come, but on a still screen the PC sends no more before it has an
/// answer. So these pictures are answered when the decoder did nothing for this long, although nobody sees them yet.
const HELD: Duration = Duration::from_millis(60);
/// But a slow decoder looks the same, and early answers would bring it more pictures than it can work on. So the
/// first time they come only after more time than a phone should ever need for one picture.
const SLOW: Duration = Duration::from_millis(250);
/// For how long it counts how many a decoder kept then. A slow one that got stuck for a moment seems to keep some too.
const KNOWN: Duration = Duration::from_secs(5);
/// A decoder that works keeps at most this many.
const KEPT: usize = 6;
/// How often to ask a decoder that keeps pictures whether one comes out after all: at first and after a while.
const NAP: Duration = Duration::from_millis(20);
const LONG_NAP: Duration = Duration::from_millis(250);
/// The shortest time between two requests for a key picture.
const SECOND: Duration = Duration::from_secs(1);
/// A decoder that has work and finishes nothing for this long is stuck.
const STUCK: Duration = Duration::from_secs(2);
/// The PC has at most 24 pictures under way, and as many again after a change of the screen. Small ones that show
/// nothing new come on top, up to 64 in all when a distant network stood still.
const MOST: usize = 70;
/// A decoder that finished this many pictures works on this phone.
const PROVEN: u32 = 30;
/// How often there may be a line in the log about a decoder that works.
const REPORT: Duration = Duration::from_secs(30);

/// The stream headers SPS and PPS, each with its start code.
pub type Headers = (Vec<u8>, Vec<u8>);

/// The decoder failed and cannot go on.
#[derive(Debug)]
pub struct Broken;

pub trait Decoder: Sized {
    type Surface: PartialEq;
    /// How many ways there are to start a decoder. The first is the best one.
    const WAYS: usize;
    fn open(surface: &Self::Surface, headers: &Headers, way: usize) -> Result<Self, Broken>;
    /// What the phone calls it, for the log.
    fn name(&self) -> String;
    /// Returns false if there is no room at the moment.
    fn put(&mut self, picture: &Picture) -> Result<bool, Broken>;
    /// Puts the newest finished picture on the screen and returns its id.
    fn show(&mut self, wait: Duration) -> Result<Option<u32>, Broken>;
}

pub enum Order<S> {
    /// A new connection. It begins with a key picture.
    Restart,
    /// A picture and when it arrived.
    Picture(Picture, Instant),
    /// The answer comes when the surface before is no longer used.
    Surface(Option<S>, SyncSender<()>),
    /// The connection is over.
    Stop,
}

/// What the PC must be told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tell {
    /// This picture was shown or dropped, or it comes out of the decoder only after the next one has gone in.
    Shown(u32),
    NeedKey,
}

/// Works until the sender of `orders` is dropped.
pub fn run<D: Decoder>(orders: &Receiver<Order<D::Surface>>, tell: impl Fn(Tell)) {
    let mut player = Player::<D, _>::new(tell);
    loop {
        let order = match player.patience(Instant::now()) {
            Some(time) => orders.recv_timeout(time),
            None => orders.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match order {
            Ok(order) => player.take(once(order).chain(orders.try_iter()).collect(), Instant::now()),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        player.work(Instant::now());
    }
}

struct Player<D: Decoder, T: Fn(Tell)> {
    tell: T,
    surface: Option<D::Surface>,
    /// Without a decoder only a key picture is of any use.
    running: Option<Running<D>>,
    /// How many decoders in a row were no good. This says which way comes next.
    failed: usize,
    /// How many decoders of this connection started over, for the log.
    restarts: u32,
    /// The most answered pictures that a decoder of this connection was given up with. The next one may keep as many.
    spare: usize,
    connected: bool,
    /// When the PC was last asked for a key picture, and when to ask it again if none comes.
    asked: Option<Instant>,
    ask: Option<Instant>,
}

struct Running<D> {
    decoder: D,
    /// Which one it is, for the log.
    name: String,
    headers: Headers,
    /// How long it may work on a picture.
    patience: Duration,
    /// The newest picture that was taken.
    newest: u32,
    /// Not yet in the decoder, with the time of arrival.
    waiting: VecDeque<(Picture, Instant)>,
    /// In the decoder, with the time of arrival and whether it is a key picture.
    inside: VecDeque<(u32, Instant, bool)>,
    /// Since when there is work and nothing was finished.
    since: Option<Instant>,
    /// The PC has an answer for every picture up to this one.
    answered: u32,
    /// When a picture last went in or came out.
    moved: Instant,
    /// How many pictures stayed inside although there was time for them, and when that was seen last.
    kept: usize,
    kept_at: Instant,
    /// The fewest that were left inside when one came out. A decoder that keeps some never leaves fewer, except
    /// after a key picture, which may push out everything.
    leaves: Option<usize>,
    spare: usize,
    /// Since the decoder started, and since the last line in the log.
    all: Count,
    lately: Count,
    reported: Instant,
}

/// What the log says about the pictures of a decoder.
#[derive(Default)]
struct Count {
    shown: u32,
    /// Those that came out only after the next one had gone in, and the most that were inside at the same time.
    held: u32,
    most: usize,
    /// From arrival to display, without those.
    total: Duration,
    longest: Duration,
}

impl Count {
    /// `kept` pictures were held back until now, and this is one of them.
    fn pushed_out(&mut self, kept: usize) {
        (self.shown, self.held, self.most) = (self.shown + 1, self.held + 1, self.most.max(kept));
    }

    fn came(&mut self, took: Duration) {
        (self.shown, self.total, self.longest) = (self.shown + 1, self.total + took, self.longest.max(took));
    }
}

impl Display for Count {
    fn fmt(&self, f: &mut Formatter) -> std::fmt::Result {
        let average = self.total / (self.shown - self.held).max(1);
        write!(
            f,
            "{} pictures, from arrival to display {:.1} ms on average, {:.1} ms at most, {} held back, {} at once",
            self.shown,
            average.as_secs_f64() * 1000.0,
            self.longest.as_secs_f64() * 1000.0,
            self.held,
            self.most
        )
    }
}

impl<D: Decoder, T: Fn(Tell)> Player<D, T> {
    fn new(tell: T) -> Self {
        Self {
            tell,
            surface: None,
            running: None,
            failed: 0,
            restarts: 0,
            spare: 0,
            connected: false,
            asked: None,
            ask: None,
        }
    }

    /// How long nothing happens without a new order. `None` means for ever.
    fn patience(&self, now: Instant) -> Option<Duration> {
        let ask = self.ask.map(|at| at.saturating_duration_since(now));
        let nap = self.running.as_ref().filter(|running| running.busy()).map(|running| running.nap(now));
        ask.into_iter().chain(nap).min()
    }

    /// Works on everything that has come in.
    fn take(&mut self, orders: Vec<Order<D::Surface>>, now: Instant) {
        let closes = |order: &Order<D::Surface>| match order {
            Order::Picture(..) => false,
            Order::Surface(surface, _) => *surface != self.surface,
            Order::Restart | Order::Stop => true,
        };
        let last = orders.iter().rposition(closes);
        for (n, order) in orders.into_iter().enumerate() {
            match order {
                Order::Restart => {
                    // The numbers of the pictures start again, so nobody waits for the old ones.
                    if let Some(running) = self.running.take() {
                        running.stopped(self.restarts);
                    }
                    self.connected = true;
                    (self.failed, self.restarts, self.spare) = (0, 0, 0);
                    (self.asked, self.ask) = (Some(now), None);
                }
                Order::Picture(picture, at) => {
                    if self.connected {
                        self.picture(picture, at, now, last.is_some_and(|last| n < last));
                    }
                }
                Order::Surface(surface, done) => {
                    if surface != self.surface {
                        self.close();
                        self.surface = surface;
                        self.ask = (self.connected && self.surface.is_some()).then_some(now);
                    }
                    done.send(()).ok();
                }
                Order::Stop => {
                    self.close();
                    (self.connected, self.ask) = (false, None);
                }
            }
        }
    }

    /// `late` means that a later order closes the decoder anyway. Starting one
    /// takes up to a second on some phones, so then there is no new one.
    fn picture(&mut self, picture: Picture, at: Instant, now: Instant, late: bool) {
        if self.surface.is_none() {
            return (self.tell)(Tell::Shown(picture.id));
        }
        if let Some(headers) = picture.key.then(|| h264::headers(&picture.data)).flatten() {
            if self.running.as_ref().is_none_or(|r| r.headers != headers) {
                self.close();
                if !late {
                    self.open(headers, now);
                }
            }
        }
        match &mut self.running {
            // If one in between is missing, the decoder would show a damaged picture.
            Some(running) if picture.key || picture.id == running.newest.wrapping_add(1) => {
                self.ask = None;
                running.newest = picture.id;
                running.waiting.push_back((picture, at));
            }
            _ => {
                (self.tell)(Tell::Shown(picture.id));
                self.want_key(now);
            }
        }
    }

    fn open(&mut self, headers: Headers, now: Instant) {
        let Some(surface) = &self.surface else { return };
        for _ in 0..D::WAYS {
            let way = self.failed % D::WAYS;
            if let Ok(decoder) = D::open(surface, &headers, way) {
                let name = format!("Video decoder {} ({})", way + 1, decoder.name());
                say(&format!("{name} started"));
                // A phone that is very busy is slow with all of them, so in the next round they get more time.
                let round = (self.failed / D::WAYS).min(2) as u32;
                self.running = Some(Running::new(decoder, name, headers, STUCK * 2u32.pow(round), self.spare, now));
                return;
            }
            say(&format!("Video decoder {} does not start", way + 1));
            self.failed += 1;
        }
    }

    /// Stops the decoder. What it still had to do counts as dropped.
    fn close(&mut self) {
        if let Some(running) = self.running.take() {
            running.stopped(self.restarts);
            let Running { decoder, waiting, inside, answered, .. } = running;
            drop(decoder);
            let left = inside.iter().map(|(id, ..)| *id).filter(|id| *id > answered);
            left.chain(waiting.iter().map(|(picture, _)| picture.id)).for_each(|id| (self.tell)(Tell::Shown(id)));
        }
    }

    fn want_key(&mut self, now: Instant) {
        self.ask.get_or_insert(self.asked.map_or(now, |asked| now.max(asked + SECOND)));
    }

    fn work(&mut self, now: Instant) {
        if self.ask.is_some_and(|at| at <= now) {
            (self.asked, self.ask) = (Some(now), Some(now + SECOND));
            (self.tell)(Tell::NeedKey);
        }
        let Some(running) = &mut self.running else { return };
        if running.work(&self.tell, now).is_err() {
            say("The video decoder starts over");
            if running.all.shown < PROVEN {
                self.failed += 1;
            }
            if running.may_rest() {
                self.spare = self.spare.max(running.inside.len());
            }
            self.restarts += 1;
            self.close();
            self.want_key(now);
        } else {
            running.works(self.restarts, now);
        }
    }
}

impl<D: Decoder> Running<D> {
    fn new(decoder: D, name: String, headers: Headers, patience: Duration, spare: usize, now: Instant) -> Self {
        Self {
            decoder,
            name,
            headers,
            patience,
            newest: 0,
            waiting: VecDeque::new(),
            inside: VecDeque::new(),
            since: None,
            answered: 0,
            moved: now,
            kept: 0,
            kept_at: now,
            leaves: None,
            spare,
            all: Count::default(),
            lately: Count::default(),
            reported: now,
        }
    }

    fn busy(&self) -> bool {
        !self.waiting.is_empty() || !self.inside.is_empty()
    }

    /// Whether the PC waits for nothing that is still in here.
    fn all_answered(&self) -> bool {
        self.waiting.is_empty() && self.inside.back().is_none_or(|(id, ..)| *id <= self.answered)
    }

    /// Whether only the next picture can get something out. One that has never shown anything rather does not work.
    fn may_rest(&self) -> bool {
        self.all.shown > 0 && self.inside.len() <= KEPT && self.all_answered()
    }

    /// One that keeps clearly more than it ever left inside no longer works. On a still screen no other picture comes
    /// that would show it.
    fn rests(&self) -> bool {
        self.may_rest() && self.leaves.is_none_or(|left| self.inside.len() <= (left + 1).max(self.spare))
    }

    /// How long to leave the decoder alone if there is nothing new for it. The longer it rests, the longer.
    fn nap(&self, now: Instant) -> Duration {
        let quiet = now.saturating_duration_since(self.moved);
        if self.rests() {
            (quiet / 8).clamp(NAP, LONG_NAP)
        } else {
            Duration::ZERO
        }
    }

    fn work(&mut self, tell: &impl Fn(Tell), now: Instant) -> Result<(), Broken> {
        while let Some((picture, at)) = self.waiting.front() {
            if !self.decoder.put(picture)? {
                break;
            }
            self.inside.push_back((picture.id, *at, picture.key));
            self.waiting.pop_front();
            self.moved = now;
        }
        if !self.busy() {
            return Ok(());
        }
        if let Some(newest) = self.decoder.show(TICK)? {
            // Nothing went in since the last answer, so this one was not held back. It only took long.
            let slow = self.all_answered();
            let kept = self.inside.iter().filter(|(id, ..)| *id <= self.answered).count();
            let mut last_is_key = true;
            while let Some((id, at, key)) = self.inside.front().copied().filter(|(id, ..)| *id <= newest) {
                self.inside.pop_front();
                last_is_key = key;
                let counts = [&mut self.all, &mut self.lately];
                if id <= self.answered && !slow {
                    counts.into_iter().for_each(|count| count.pushed_out(kept));
                } else {
                    let took = at.elapsed();
                    counts.into_iter().for_each(|count| count.came(took));
                }
                if id > self.answered {
                    self.answered = id;
                    tell(Tell::Shown(id));
                }
            }
            (self.since, self.moved) = (None, now);
            let left = self.inside.len();
            self.kept = self.kept.min(left);
            if !last_is_key {
                self.leaves = Some(self.leaves.map_or(left, |fewest| fewest.min(left)));
            }
            return Ok(());
        }
        self.answer_held(tell, now);
        if self.rests() {
            self.since = None;
            return Ok(());
        }
        let since = *self.since.get_or_insert(now);
        if now.saturating_duration_since(since) >= self.patience || self.waiting.len() + self.inside.len() > MOST {
            return Err(Broken);
        }
        Ok(())
    }

    /// Answers the pictures that come out only after the next one has gone in.
    fn answer_held(&mut self, tell: &impl Fn(Tell), now: Instant) {
        if !self.waiting.is_empty() || self.inside.len() > KEPT {
            return;
        }
        let quiet = now.saturating_duration_since(self.moved);
        if quiet >= SLOW {
            (self.kept, self.kept_at) = (self.inside.len(), now);
        }
        let known = self.inside.len() <= self.kept && now.saturating_duration_since(self.kept_at) < KNOWN;
        if known && quiet >= HELD {
            for (id, ..) in self.inside.iter().filter(|(id, ..)| *id > self.answered) {
                tell(Tell::Shown(*id));
            }
            self.answered = self.inside.back().map_or(self.answered, |(id, ..)| *id);
        }
    }

    /// Writes a line into the log now and then, but not only because time goes by.
    fn works(&mut self, restarts: u32, now: Instant) {
        if self.lately.shown > 0 && now.saturating_duration_since(self.reported) >= REPORT {
            self.reported = now;
            say(&line(&self.name, "showed", &std::mem::take(&mut self.lately), restarts));
        }
    }

    fn stopped(&self, restarts: u32) {
        say(&line(&self.name, "stopped after", &self.all, restarts));
    }
}

fn line(name: &str, did: &str, count: &Count, restarts: u32) -> String {
    format!("{name} {did} {count}, started over {restarts} times")
}

#[cfg(test)]
mod tests {
    use super::*;
    use nodedesk_wire::pacer::Pacer;
    use nodedesk_wire::{Pace, Way};
    use std::cell::RefCell;
    use std::sync::mpsc::sync_channel;
    use std::sync::{Arc, Mutex};

    /// How a pretended decoder behaves, and what became of it.
    #[derive(Default)]
    struct Script {
        /// These ways do not start.
        refuses: Vec<usize>,
        /// These ways take pictures and never finish one.
        swallows: Vec<usize>,
        /// The next step fails.
        fails: bool,
        /// This many pictures fit inside.
        room: usize,
        /// The time for one picture.
        needs: Duration,
        /// This many stay inside until more come. A key picture comes out at once if `keys`, with all before it.
        holds: usize,
        keys: bool,
        /// The clock of the test, for those two.
        now: Duration,
        opened: Vec<usize>,
        open: usize,
        /// The pictures it got.
        got: Vec<u32>,
        /// The picture on the screen, and how many there were in the wrong order.
        seen: u32,
        wrong: usize,
    }

    #[derive(Clone)]
    struct Glass(u32, Arc<Mutex<Script>>);

    impl PartialEq for Glass {
        fn eq(&self, other: &Self) -> bool {
            self.0 == other.0
        }
    }

    struct Pretend {
        script: Arc<Mutex<Script>>,
        way: usize,
        /// The id, when it is finished, and whether it is a key picture.
        inside: Vec<(u32, Duration, bool)>,
        /// When the last one is finished.
        busy: Duration,
    }

    impl Decoder for Pretend {
        type Surface = Glass;
        const WAYS: usize = 3;

        fn open(surface: &Glass, _: &Headers, way: usize) -> Result<Self, Broken> {
            let mut script = surface.1.lock().unwrap();
            script.opened.push(way);
            if script.refuses.contains(&way) {
                return Err(Broken);
            }
            script.open += 1;
            Ok(Self { script: surface.1.clone(), way, inside: vec![], busy: Duration::ZERO })
        }

        fn name(&self) -> String {
            "pretended".into()
        }

        fn put(&mut self, picture: &Picture) -> Result<bool, Broken> {
            let mut script = self.script.lock().unwrap();
            if std::mem::take(&mut script.fails) {
                return Err(Broken);
            }
            let fits = self.inside.len() < script.room;
            if fits {
                script.got.push(picture.id);
                self.busy = self.busy.max(script.now) + script.needs;
                self.inside.push((picture.id, self.busy, picture.key));
            }
            Ok(fits)
        }

        fn show(&mut self, _: Duration) -> Result<Option<u32>, Broken> {
            let mut script = self.script.lock().unwrap();
            if script.swallows.contains(&self.way) {
                return Ok(None);
            }
            let done = self.inside.iter().take_while(|(_, at, _)| *at <= script.now).count();
            let key = self.inside[..done].iter().rposition(|(.., key)| *key && script.keys).map_or(0, |n| n + 1);
            let newest = self.inside.drain(..key.max(done.saturating_sub(script.holds))).next_back();
            if let Some((id, ..)) = newest {
                script.wrong += usize::from(id <= script.seen);
                script.seen = id;
            }
            Ok(newest.map(|(id, ..)| id))
        }
    }

    impl Drop for Pretend {
        fn drop(&mut self) {
            self.script.lock().unwrap().open -= 1;
        }
    }

    /// A player with a clock of its own.
    struct Test<'a> {
        player: Player<Pretend, Box<dyn Fn(Tell) + 'a>>,
        script: Arc<Mutex<Script>>,
        said: &'a RefCell<Vec<Tell>>,
        now: Instant,
        id: u32,
    }

    impl<'a> Test<'a> {
        fn new(said: &'a RefCell<Vec<Tell>>) -> Self {
            let player = Player::new(Box::new(|tell| said.borrow_mut().push(tell)) as Box<dyn Fn(Tell) + 'a>);
            let script = Arc::new(Mutex::new(Script { room: 4, ..Script::default() }));
            Self { player, script, said, now: Instant::now(), id: 0 }
        }

        fn order(&mut self, order: Order<Glass>) {
            self.orders(vec![order]);
        }

        fn orders(&mut self, orders: Vec<Order<Glass>>) {
            self.player.take(orders, self.now);
            self.player.work(self.now);
        }

        fn surface(&mut self, number: Option<u32>) {
            let (done, answer) = sync_channel(1);
            self.order(Order::Surface(number.map(|n| self.glass(n)), done));
            answer.try_recv().expect("the answer comes at once");
        }

        fn glass(&self, number: u32) -> Glass {
            Glass(number, self.script.clone())
        }

        /// Sends a picture. `size` stands for the headers of a key picture.
        fn picture(&mut self, size: Option<u8>) -> u32 {
            let picture = self.next(size);
            self.order(picture);
            self.id
        }

        fn next(&mut self, size: Option<u8>) -> Order<Glass> {
            Order::Picture(self.made(size), self.now)
        }

        fn made(&mut self, size: Option<u8>) -> Picture {
            self.id += 1;
            let data =
                size.map_or(vec![0, 0, 1, 0x41, 1], |n| vec![0, 0, 1, 0x67, n, 0, 0, 1, 0x68, n, 0, 0, 1, 0x65, 1]);
            Picture { id: self.id, key: size.is_some(), at: 0, data }
        }

        fn wait(&mut self, ms: u64) {
            self.pass(ms);
            self.player.work(self.now);
        }

        fn pass(&mut self, ms: u64) {
            self.now += Duration::from_millis(ms);
            self.script.lock().unwrap().now += Duration::from_millis(ms);
        }

        /// What the running decoder did so far.
        fn count(&self) -> &Count {
            &self.player.running.as_ref().expect("a decoder runs").all
        }

        fn said(&self) -> Vec<Tell> {
            std::mem::take(&mut *self.said.borrow_mut())
        }

        fn opened(&self) -> Vec<usize> {
            std::mem::take(&mut self.script.lock().unwrap().opened)
        }

        fn open(&self) -> usize {
            self.script.lock().unwrap().open
        }
    }

    use Tell::{NeedKey, Shown};

    #[test]
    fn every_picture_is_answered_with_and_without_a_surface() {
        let said = RefCell::default();
        let mut test = Test::new(&said);
        test.picture(Some(1));
        assert_eq!(test.said(), [], "nothing is connected");
        test.order(Order::Restart);
        test.id = 0;
        test.picture(Some(1));
        test.picture(None);
        assert_eq!(test.said(), [Shown(1), Shown(2)]);
        assert!(test.opened().is_empty());
        // The surface comes after the first pictures, so another key picture is needed.
        test.surface(Some(1));
        assert_eq!(test.said(), [NeedKey]);
        test.picture(None);
        assert_eq!((test.said(), test.open()), (vec![Shown(3)], 0));
        test.picture(Some(1));
        test.picture(None);
        assert_eq!((test.said(), test.open()), (vec![Shown(4), Shown(5)], 1));
        test.wait(5000);
        assert_eq!(test.said(), [], "no more requests once it runs");
        // The same surface again changes nothing.
        test.surface(Some(1));
        test.picture(None);
        assert_eq!((test.said(), test.opened()), (vec![Shown(6)], vec![0]));
        test.surface(None);
        assert_eq!((test.said(), test.open()), (vec![], 0));
        test.picture(None);
        assert_eq!(test.said(), [Shown(7)]);
        test.order(Order::Stop);
        test.picture(Some(1));
        test.surface(Some(2));
        assert_eq!((test.said(), test.open()), (vec![], 0));
    }

    #[test]
    fn new_headers_and_new_connections_start_a_new_decoder() {
        let said = RefCell::default();
        let mut test = Test::new(&said);
        test.surface(Some(1));
        test.order(Order::Restart);
        assert_eq!(test.said(), [], "the first key picture comes by itself");
        test.picture(Some(1));
        test.picture(Some(1));
        assert_eq!(test.opened(), [0]);
        test.picture(Some(2));
        assert_eq!((test.opened(), test.open()), (vec![0], 1));
        test.order(Order::Restart);
        assert_eq!(test.open(), 0);
        test.picture(Some(2));
        assert_eq!((test.opened(), test.open()), (vec![0], 1));
        assert_eq!(test.said(), [Shown(1), Shown(2), Shown(3), Shown(4)]);
    }

    #[test]
    fn what_is_over_already_starts_no_decoder() {
        let said = RefCell::default();
        let mut test = Test::new(&said);
        test.surface(Some(1));
        let mut orders = vec![];
        for _ in 0..3 {
            test.id = 0;
            orders.extend([Order::Stop, Order::Restart, test.next(Some(1)), test.next(None)]);
        }
        test.orders(orders);
        assert_eq!((test.opened(), test.open()), (vec![0], 1));
        test.said();
        // The same surface again changes nothing, so the picture before it is worth a decoder.
        let (done, answer) = sync_channel(1);
        let orders = vec![Order::Restart, test.next(Some(1)), Order::Surface(Some(test.glass(1)), done.clone())];
        test.orders(orders);
        assert_eq!((test.opened(), test.said()), (vec![0], vec![Shown(3)]));
        let orders = vec![Order::Restart, test.next(Some(1)), Order::Surface(None, done)];
        answer.try_recv().unwrap();
        test.orders(orders);
        answer.try_recv().unwrap();
        assert_eq!((test.opened(), test.open(), test.said()), (vec![], 0, vec![Shown(4)]));
    }

    #[test]
    fn after_a_lost_picture_only_a_key_picture_helps() {
        let said = RefCell::default();
        let mut test = Test::new(&said);
        test.surface(Some(1));
        test.order(Order::Restart);
        test.picture(Some(1));
        test.picture(None);
        test.wait(5000);
        assert_eq!(test.said(), [Shown(1), Shown(2)]);
        test.id += 1; // Number 3 never arrives.
        test.picture(None);
        test.picture(None);
        assert_eq!(test.said(), [Shown(4), NeedKey, Shown(5)]);
        test.wait(999);
        assert_eq!(test.said(), []);
        test.wait(1);
        test.wait(1000);
        assert_eq!(test.said(), [NeedKey, NeedKey], "asked again until one arrives");
        test.picture(Some(1));
        test.picture(None);
        test.wait(5000);
        assert_eq!(test.said(), [Shown(6), Shown(7)]);
        assert_eq!(test.opened(), [0], "the decoder itself is still good");
        assert_eq!(test.script.lock().unwrap().got, [1, 2, 6, 7]);
    }

    #[test]
    fn a_broken_decoder_starts_over_and_asks_at_most_once_a_second() {
        let said = RefCell::default();
        let mut test = Test::new(&said);
        test.surface(Some(1));
        test.order(Order::Restart);
        for _ in 0..PROVEN {
            test.picture(Some(1));
        }
        test.wait(3000);
        test.said();
        test.script.lock().unwrap().fails = true;
        let id = test.picture(None);
        test.wait(0);
        assert_eq!(test.said(), [Shown(id), NeedKey]);
        let id = test.picture(Some(1));
        assert_eq!(test.said(), [Shown(id)]);
        test.script.lock().unwrap().fails = true;
        let id = test.picture(None);
        test.wait(900);
        assert_eq!(test.said(), [Shown(id)], "asked less than a second ago");
        let id = test.picture(None);
        test.wait(100);
        assert_eq!(test.said(), [Shown(id), NeedKey]);
        test.picture(Some(1));
        assert_eq!(test.opened(), [0, 0, 1], "the second one failed before it was proven");
    }

    #[test]
    fn a_decoder_that_shows_nothing_is_replaced_by_the_next_way() {
        let said = RefCell::default();
        let mut test = Test::new(&said);
        {
            let mut script = test.script.lock().unwrap();
            (script.refuses, script.swallows) = (vec![0], vec![1]);
        }
        test.surface(Some(1));
        test.order(Order::Restart);
        test.wait(2000);
        let id = test.picture(Some(1));
        assert_eq!((test.opened(), test.said()), (vec![0, 1], vec![]));
        test.wait(1900);
        assert_eq!(test.said(), [Shown(id)], "perhaps it only needs more pictures");
        test.wait(200);
        test.wait(0);
        assert_eq!(test.said(), [NeedKey]);
        let id = test.picture(Some(1));
        assert_eq!((test.opened(), test.said(), test.open()), (vec![2], vec![Shown(id)], 1));
        // The next connection tries the best way again.
        test.order(Order::Restart);
        test.picture(Some(1));
        assert_eq!(test.opened(), [0, 1]);
    }

    #[test]
    fn a_very_busy_phone_gets_more_and_more_time() {
        let said = RefCell::default();
        let mut test = Test::new(&said);
        test.script.lock().unwrap().swallows = vec![0, 1, 2];
        test.surface(Some(1));
        test.order(Order::Restart);
        let mut took = vec![];
        for _ in 0..10 {
            test.picture(Some(1));
            let begun = test.now;
            while test.open() > 0 {
                test.wait(100);
            }
            took.push((test.now - begun).as_secs());
        }
        assert_eq!(took, [2, 2, 2, 4, 4, 4, 8, 8, 8, 8]);
        assert_eq!(test.opened(), [0, 1, 2, 0, 1, 2, 0, 1, 2, 0]);
        test.order(Order::Restart);
        test.picture(Some(1));
        test.wait(2000);
        assert_eq!(test.open(), 0, "a new connection starts from the beginning");
    }

    #[test]
    fn no_decoder_at_all_is_tried_again_every_second() {
        let said = RefCell::default();
        let mut test = Test::new(&said);
        test.script.lock().unwrap().refuses = vec![0, 1, 2];
        test.surface(Some(1));
        test.order(Order::Restart);
        for _ in 0..3 {
            let id = test.picture(Some(1));
            test.wait(1000);
            assert_eq!(test.said(), [Shown(id), NeedKey]);
        }
        assert_eq!(test.opened(), [0, 1, 2, 0, 1, 2, 0, 1, 2]);
    }

    #[test]
    fn pictures_wait_for_room_and_are_not_lost() {
        let said = RefCell::default();
        let mut test = Test::new(&said);
        test.surface(Some(1));
        test.order(Order::Restart);
        test.script.lock().unwrap().swallows = vec![0];
        for n in 0..10 {
            test.picture((n == 0).then_some(1));
        }
        assert_eq!(test.said(), []);
        test.script.lock().unwrap().swallows.clear();
        (0..3).for_each(|_| test.wait(1));
        assert_eq!(test.said(), (1..=10).map(Shown).collect::<Vec<_>>());
        assert_eq!(test.player.patience(test.now), None);
        // Far too many at once: something is wrong.
        test.script.lock().unwrap().swallows = vec![0];
        for _ in 0..=MOST {
            test.picture(None);
        }
        assert_eq!((test.said().len(), test.open()), (MOST + 1, 0));
    }

    /// From the PC to the phone and back, in milliseconds.
    const TRIP: u64 = 10;

    /// The PC that sends the pictures, on the clock of the test, with its real pacer. It repeats a picture when
    /// nothing moves any more and every picture has an answer, like `crates/host/src/show.rs`.
    struct Pc<'a> {
        test: Test<'a>,
        pacer: Pacer,
        /// After a change it sends three tiny pictures too, which versions before 2.0.0-preview.11 do not.
        pushes: bool,
        /// How often it repeats a picture until nothing gets better any more.
        repeats: u64,
        ms: u64,
        /// Something moves every so many milliseconds.
        moves: Option<u64>,
        /// How often something changed, and what the newest picture shows of it.
        changes: u32,
        sent: u32,
        changed_at: u64,
        next_at: u64,
        pushed: u64,
        repeated: u64,
        key: bool,
        /// What each picture shows, by its id.
        shows: Vec<u32>,
        /// On their way, with the time of arrival.
        pictures: VecDeque<(u64, Picture)>,
        answers: VecDeque<(u64, Tell)>,
        /// When the phone looks at its decoder again without a new picture, and how often it did.
        wake: u64,
        wakes: u32,
        answered: Vec<bool>,
        asked: usize,
        /// The most pictures that were in the phone at the same time.
        most: usize,
    }

    impl<'a> Pc<'a> {
        fn new(said: &'a RefCell<Vec<Tell>>, pushes: bool, script: Script) -> Self {
            let mut test = Test::new(said);
            *test.script.lock().unwrap() = Script { room: 16, ..script };
            test.surface(Some(1));
            test.order(Order::Restart);
            Self {
                test,
                pacer: Pacer::new(Self::WAY, 120_000, 16_000_000, 60),
                pushes,
                repeats: 12,
                ms: 0,
                moves: None,
                changes: 1,
                sent: 0,
                changed_at: 0,
                next_at: 0,
                pushed: 0,
                repeated: 0,
                key: true,
                shows: vec![0],
                pictures: VecDeque::new(),
                answers: VecDeque::new(),
                wake: u64::MAX,
                wakes: 0,
                answered: vec![true],
                asked: 0,
                most: 0,
            }
        }

        const WAY: Way = Way { direct: true, trip: Duration::from_millis(TRIP) };

        fn run(&mut self, ms: u64) {
            (0..ms).for_each(|_| self.step());
        }

        /// One millisecond.
        fn step(&mut self) {
            self.ms += 1;
            self.test.pass(1);
            if self.moves.is_some_and(|every| self.ms.is_multiple_of(every)) {
                self.changes += 1;
            }
            self.phone();
            while let Some((_, news)) = self.answers.pop_front_if(|(at, _)| *at <= self.ms) {
                match news {
                    Shown(id) => self.pacer.answered(id, Self::WAY, Pace::default(), Duration::from_millis(self.ms)),
                    NeedKey => {
                        self.pacer.restart();
                        self.key = true;
                    }
                }
            }
            self.send();
        }

        fn phone(&mut self) {
            let mut orders = vec![];
            while let Some((_, picture)) = self.pictures.pop_front_if(|(at, _)| *at <= self.ms) {
                orders.push(Order::Picture(picture, self.test.now));
            }
            if orders.is_empty() && self.ms < self.wake {
                return;
            }
            self.wakes += u32::from(orders.is_empty());
            self.test.orders(orders);
            // Looking takes a moment too.
            let sleeps = self.test.player.patience(self.test.now).map(|time| (time + TICK).as_millis() as u64);
            self.wake = sleeps.map_or(u64::MAX, |ms| self.ms + ms);
            let running = self.test.player.running.as_ref();
            self.most = self.most.max(running.map_or(0, |r| r.waiting.len() + r.inside.len()));
            for news in self.test.said() {
                match news {
                    Shown(id) => {
                        let twice = std::mem::replace(&mut self.answered[id as usize], true);
                        assert!(!twice, "picture {id} was answered twice");
                    }
                    NeedKey => self.asked += 1,
                }
                self.answers.push_back((self.ms + TRIP / 2, news));
            }
        }

        fn send(&mut self) {
            let now = Duration::from_millis(self.ms);
            if self.ms < self.next_at || self.pacer.wait(now) != Some(Duration::ZERO) {
                return;
            }
            let quiet = self.ms - self.changed_at;
            let bytes = if self.key || self.changes != self.sent {
                (self.changed_at, self.pushed, self.repeated) = (self.ms, 0, 0);
                if self.key {
                    90_000
                } else {
                    12_000
                }
            } else if self.pushes && self.pushed < 3 && quiet >= 25 * (self.pushed + 1) {
                self.pushed += 1;
                100
            } else if self.repeated < self.repeats && quiet >= 90 * (self.repeated + 1) && self.pacer.flying() == 0 {
                self.repeated += 1;
                5_000
            } else {
                return;
            };
            self.sent = self.changes;
            self.next_at = self.ms + 17;
            let picture = self.test.made(std::mem::take(&mut self.key).then_some(1));
            self.shows.push(self.changes);
            self.answered.push(false);
            self.pacer.sent(self.test.id, bytes, now);
            // Reading the screen and packing the picture take a moment.
            self.pictures.push_back((self.ms + 6 + TRIP / 2, picture));
        }

        fn sees_all(&self) -> bool {
            self.shows[self.test.script.lock().unwrap().seen as usize] == self.changes
        }

        /// How long it takes until the phone shows everything that has changed.
        fn catches_up(&mut self) -> u64 {
            let begun = self.ms;
            while !self.sees_all() {
                self.step();
                assert!(self.ms - begun < 20_000, "the phone never shows it");
            }
            self.ms - begun
        }

        /// A click changes something on a screen that was still.
        fn click(&mut self) -> u64 {
            self.changes += 1;
            self.catches_up()
        }

        /// Everything is quiet, and every picture has got its one answer.
        fn all_answered(&self) -> bool {
            self.pictures.is_empty() && self.answered.iter().all(|answered| *answered)
        }
    }

    fn script(needs: u64, holds: usize, keys: bool) -> Script {
        Script { needs: Duration::from_millis(needs), holds, keys, ..Script::default() }
    }

    #[test]
    fn what_a_decoder_keeps_is_answered_and_comes_out_soon() {
        // Decoders that keep so many, and the longest time until a click is seen with an older PC and with a new one.
        for (holds, older, newer) in [(0, 30, 30), (1, 130, 60), (2, 230, 85), (3, 330, 170), (4, 430, 260)] {
            for (keys, pushes) in [(true, false), (true, true), (false, false), (false, true)] {
                let said = RefCell::default();
                let mut pc = Pc::new(&said, pushes, script(8, holds, keys));
                pc.run(3000);
                let mut took = vec![];
                for n in 0..12 {
                    pc.moves = Some(17);
                    pc.run(40 * 17);
                    pc.moves = None;
                    pc.run(900 + n * 53 % 400);
                    assert!(pc.sees_all(), "after scrolling");
                    took.push(pc.click());
                    pc.run(1100 + n * 97 % 700);
                }
                println!("keeps {holds}, keys at once {keys}, pushes {pushes}: {took:?}");
                let most = if pushes { newer } else { older };
                assert!(took.iter().all(|ms| *ms <= most), "{holds} {keys} {pushes}: {took:?}");
                assert_eq!((pc.test.opened(), pc.asked), (vec![0], 0), "nothing starts over");
                assert!(pc.all_answered());
                assert_eq!(pc.test.script.lock().unwrap().wrong, 0);
                assert_eq!(pc.test.count().held > 0, holds > 0);
                assert_eq!(pc.test.count().most, holds);
            }
        }
    }

    /// Something moves all the time for `seconds`. Returns the most pictures that were in the phone meanwhile, and
    /// how much later than the PC it showed everything at the end.
    fn film(pc: &mut Pc, seconds: u64) -> (usize, u64) {
        (pc.moves, pc.most) = (Some(17), 0);
        pc.run(seconds * 1000);
        pc.moves = None;
        (pc.most, pc.catches_up())
    }

    #[test]
    fn a_slow_decoder_is_not_flooded() {
        // What the PC does here with a phone that answers only what it showed. An answer after 60 ms in any case
        // led to 24 and 28 pictures, 1.5 and 3.4 seconds behind.
        for (needs, most, late) in [(80, 9, 400), (150, 13, 2100)] {
            for pushes in [false, true] {
                let said = RefCell::default();
                let mut pc = Pc::new(&said, pushes, script(needs, 0, true));
                for seconds in [10, 20, 1] {
                    let film = film(&mut pc, seconds);
                    assert!(film.0 <= most && film.1 <= late, "{needs} {pushes}: {film:?}");
                    pc.run(3000);
                }
                assert_eq!(pc.test.count().held, 0, "nothing was answered early");
                assert!(pc.click() <= needs + 30);
                pc.run(3000);
                assert_eq!((pc.test.opened(), pc.asked), (vec![0], 0));
                let script = pc.test.script.lock().unwrap();
                assert_eq!((script.wrong, script.seen), (0, pc.test.id), "all in order, up to the last one");
                assert!(pc.all_answered());
            }
        }
    }

    #[test]
    fn a_slow_decoder_that_keeps_one_is_not_flooded_either() {
        for (needs, late) in [(80, 600), (150, 1800)] {
            for pushes in [false, true] {
                let said = RefCell::default();
                let mut pc = Pc::new(&said, pushes, script(needs, 1, true));
                for seconds in [10, 20, 1] {
                    let film = film(&mut pc, seconds);
                    assert!(film.0 <= 14 && film.1 <= late, "{needs} {pushes}: {film:?}");
                    pc.run(3000);
                    assert!(pc.click() <= 2 * needs + 160);
                    pc.run(6000);
                }
                assert_eq!((pc.test.opened(), pc.asked), (vec![0], 0));
                assert!(pc.all_answered());
            }
        }
    }

    #[test]
    fn a_slow_decoder_that_got_stuck_is_not_taken_for_one_that_keeps_pictures() {
        let said = RefCell::default();
        let mut pc = Pc::new(&said, true, script(80, 0, true));
        assert!(film(&mut pc, 5).0 <= 9);
        // While something moves nobody can see the difference at first.
        pc.moves = Some(17);
        pc.test.script.lock().unwrap().needs = Duration::from_millis(600);
        pc.run(150);
        pc.test.script.lock().unwrap().needs = Duration::from_millis(80);
        pc.run(1000 + KNOWN.as_millis() as u64);
        let held = pc.test.count().held;
        assert!(held > 0);
        let film = film(&mut pc, 10);
        assert!(film.0 <= 5 && film.1 <= 400, "{film:?}");
        assert_eq!(pc.test.count().held, held, "it is over");
        assert_eq!((pc.test.opened(), pc.asked), (vec![0], 0));

        // On a still screen the picture comes out by itself, and then it is clear at once.
        let said = RefCell::default();
        let mut test = Test::new(&said);
        test.surface(Some(1));
        test.order(Order::Restart);
        test.picture(Some(1));
        test.script.lock().unwrap().needs = Duration::from_millis(400);
        test.picture(None);
        test.wait(250);
        test.wait(100);
        let kept = |test: &Test| test.player.running.as_ref().map(|r| r.kept);
        assert_eq!(
            (test.said(), test.script.lock().unwrap().seen, kept(&test)),
            (vec![Shown(1), Shown(2)], 1, Some(1))
        );
        test.wait(50);
        assert_eq!((test.said(), test.script.lock().unwrap().seen, kept(&test)), (vec![], 2, Some(0)));
        assert_eq!((test.count().shown, test.count().held), (2, 0));
    }

    #[test]
    fn a_very_slow_decoder_gets_only_a_few_too_many() {
        for needs in [300, 400] {
            let said = RefCell::default();
            let mut pc = Pc::new(&said, false, script(needs, 0, true));
            let film = film(&mut pc, 30);
            assert!(film.0 <= 20, "{film:?}");
            pc.run(3000);
            assert_eq!((pc.test.opened(), pc.asked), (vec![0], 0));
            assert!(pc.all_answered());
        }
    }

    #[test]
    fn a_decoder_that_keeps_pictures_is_asked_less_and_less() {
        let said = RefCell::default();
        let mut pc = Pc::new(&said, false, script(8, 1, true));
        assert!(film(&mut pc, 2).1 <= 300);
        // The last of the repeated pictures.
        pc.run(1500);
        let last = pc.test.id;
        let mut wakes = |ms| {
            pc.wakes = 0;
            pc.run(ms);
            pc.wakes
        };
        let (first, later) = (wakes(1000), wakes(60_000));
        assert!(first <= 40, "{first} times in the first second");
        assert!(later <= 60 * 4, "{later} times in a minute");
        assert_eq!((pc.test.id, pc.test.opened(), pc.asked), (last, vec![0], 0));
        assert_eq!(pc.test.player.running.as_ref().map(|r| r.inside.len()), Some(1));
        assert!(pc.click() <= 130, "it is still known that one stays inside");

        // A request for a key picture does not wait until the nap is over.
        pc.run(60_000);
        pc.test.id += 1;
        pc.shows.push(pc.changes);
        pc.answered.push(true);
        pc.changes += 1;
        pc.run(20);
        assert_eq!(pc.asked, 1, "one was missing");
        assert!(pc.catches_up() <= 60);

        let said = RefCell::default();
        let mut pc = Pc::new(&said, false, script(8, 0, true));
        assert!(film(&mut pc, 2).1 <= 30);
        pc.run(1500);
        assert_eq!((pc.wake, pc.test.player.patience(pc.test.now)), (u64::MAX, None), "nothing is inside");
    }

    #[test]
    fn a_decoder_that_dies_is_replaced_after_a_few_more_pictures() {
        for (holds, pushes) in [(0, false), (0, true), (1, false), (1, true)] {
            let said = RefCell::default();
            let mut pc = Pc::new(&said, pushes, script(8, holds, true));
            assert!(film(&mut pc, 5).1 <= 350);
            pc.run(2000);
            assert_eq!(pc.test.opened(), [0]);
            pc.test.script.lock().unwrap().swallows = vec![0];
            pc.changes += 1;
            let begun = pc.ms;
            while pc.asked == 0 {
                pc.step();
            }
            pc.test.script.lock().unwrap().swallows.clear();
            // Seven pictures that wait for an answer and then two seconds.
            assert!(pc.ms - begun <= 4000, "{holds} {pushes}: {}", pc.ms - begun);
            assert!(pc.catches_up() <= 400);
            pc.run(3000);
            assert_eq!((pc.test.opened(), pc.asked, pc.test.player.restarts), (vec![0], 1, 1));
            assert!(pc.all_answered());

            // One that says that it failed is replaced at once.
            film(&mut pc, 1);
            pc.run(2000);
            pc.test.script.lock().unwrap().fails = true;
            assert!(pc.click() <= 1000);
            assert_eq!((pc.test.opened(), pc.asked, pc.test.player.restarts), (vec![0], 2, 2));
        }
    }

    #[test]
    fn a_decoder_that_dies_on_a_still_screen_does_not_leave_it_frozen() {
        for (holds, keys, pushes) in
            [(0, true, true), (0, true, false), (1, true, true), (1, true, false), (1, false, true), (2, true, true)]
        {
            let said = RefCell::default();
            let mut pc = Pc::new(&said, pushes, script(8, holds, keys));
            // A page of text is sharp after so many.
            pc.repeats = 2;
            film(&mut pc, 5);
            pc.run(5000);
            assert_eq!((pc.test.opened(), pc.asked), (vec![0], 0));
            pc.test.script.lock().unwrap().swallows = vec![0];
            // The person clicks once and then only looks.
            pc.changes += 1;
            pc.run(3000);
            assert_eq!(pc.asked, 1, "keeps {holds}, keys at once {keys}, pushes {pushes}: frozen");
            pc.test.script.lock().unwrap().swallows.clear();
            assert!(pc.catches_up() <= 400);
            pc.run(10_000);
            assert_eq!((pc.test.opened(), pc.asked), (vec![0], 1));
            assert!(pc.all_answered());
        }
    }

    #[test]
    fn a_decoder_that_only_keeps_pictures_never_starts_over() {
        for holds in 0..=4 {
            for (keys, pushes, needs) in [(true, true, 8), (false, true, 8), (true, false, 8), (true, true, 40)] {
                let said = RefCell::default();
                let mut pc = Pc::new(&said, pushes, script(needs, holds, keys));
                pc.repeats = 2;
                for n in 0..6 {
                    pc.moves = Some(17);
                    pc.run(1000);
                    pc.moves = None;
                    pc.run(300 + n * 700);
                    pc.changes += 1;
                    pc.run(30 + n * 40);
                    pc.changes += 1;
                    pc.run(4000);
                    pc.key = n == 3;
                }
                assert_eq!((pc.test.opened(), pc.asked), (vec![0], 0), "{holds} {keys} {pushes} {needs}");
                assert!(pc.all_answered());
            }
        }
    }

    #[test]
    fn a_decoder_that_keeps_more_only_on_a_still_screen_starts_over_once() {
        let said = RefCell::default();
        let mut pc = Pc::new(&said, true, script(8, 0, true));
        pc.repeats = 2;
        for _ in 0..8 {
            pc.test.script.lock().unwrap().holds = 0;
            film(&mut pc, 1);
            pc.changes += 1;
            pc.test.script.lock().unwrap().holds = 3;
            pc.run(6000);
        }
        assert_eq!((pc.asked, pc.test.player.restarts), (1, 1));
        assert!(pc.all_answered());
    }

    /// A decoder that keeps two pictures. They are inside, and both have an answer already.
    fn full<'a>(said: &'a RefCell<Vec<Tell>>) -> Test<'a> {
        let mut test = Test::new(said);
        (*test.script.lock().unwrap()) = Script { room: 16, ..script(0, 2, true) };
        test.surface(Some(1));
        test.order(Order::Restart);
        test.picture(Some(1));
        for _ in 0..3 {
            test.picture(None);
        }
        assert_eq!((test.said(), test.opened()), (vec![Shown(1), Shown(2)], vec![0]));
        test.wait(249);
        assert_eq!(test.said(), []);
        test.wait(1);
        test.wait(5000);
        assert_eq!((test.said(), test.script.lock().unwrap().seen), (vec![Shown(3), Shown(4)], 2));
        test
    }

    #[test]
    fn whatever_happens_to_kept_pictures_no_id_is_told_twice() {
        // The next pictures. They push the others out and then stay inside themselves.
        let said = RefCell::default();
        let mut test = full(&said);
        test.picture(None);
        assert_eq!((test.said(), test.script.lock().unwrap().seen), (vec![], 3));
        test.wait(59);
        assert_eq!(test.said(), []);
        test.wait(1);
        assert_eq!(test.said(), [Shown(5)]);
        // A key picture with the same headers goes into the same decoder and pushes everything out.
        test.picture(None);
        test.picture(Some(1));
        assert_eq!((test.said(), test.script.lock().unwrap().seen), (vec![Shown(6), Shown(7)], 7));
        assert_eq!((test.player.patience(test.now), test.opened()), (None, vec![]));

        // Another size.
        let said = RefCell::default();
        let mut test = full(&said);
        test.picture(None);
        test.picture(Some(2));
        assert_eq!((test.said(), test.opened(), test.open()), (vec![Shown(5), Shown(6)], vec![0], 1));

        // The surface goes away and comes back.
        let said = RefCell::default();
        let mut test = full(&said);
        test.surface(None);
        assert_eq!((test.said(), test.open()), (vec![], 0));
        test.surface(Some(2));
        assert_eq!((test.said(), test.open()), (vec![NeedKey], 0));

        // The connection ends, with one that has no answer yet.
        let said = RefCell::default();
        let mut test = full(&said);
        test.picture(None);
        test.order(Order::Stop);
        assert_eq!((test.said(), test.open(), test.player.patience(test.now)), (vec![Shown(5)], 0, None));

        // Another connection counts from one again. Nothing is known about its decoder.
        let said = RefCell::default();
        let mut test = full(&said);
        test.order(Order::Restart);
        assert_eq!((test.said(), test.open()), (vec![], 0));
        test.id = 0;
        test.script.lock().unwrap().seen = 0;
        test.picture(Some(1));
        test.picture(None);
        assert_eq!(test.said(), [Shown(1)]);
        test.wait(100);
        assert_eq!(test.said(), []);
        test.wait(150);
        assert_eq!((test.said(), test.opened(), test.open()), (vec![Shown(2)], vec![0], 1));

        // One is lost, so the next one cannot be shown. The kept ones have their answer already.
        let said = RefCell::default();
        let mut test = full(&said);
        test.id += 1;
        test.picture(None);
        test.wait(0);
        assert_eq!(test.said(), [Shown(6), NeedKey]);
        test.wait(5000);
        assert_eq!(test.said(), [NeedKey], "nobody is waited for but the PC");
        test.picture(Some(1));
        assert_eq!((test.said(), test.opened()), (vec![Shown(7)], vec![]));
    }

    #[test]
    fn the_log_says_what_a_decoder_kept_and_how_often() {
        let mut count = Count::default();
        assert_eq!(
            line("Video decoder 1 (a.name)", "stopped after", &count, 0),
            "Video decoder 1 (a.name) stopped after 0 pictures, from arrival to display 0.0 ms on average, \
             0.0 ms at most, 0 held back, 0 at once, started over 0 times"
        );
        count.pushed_out(2);
        count.pushed_out(1);
        count.came(Duration::from_millis(10));
        count.came(Duration::from_micros(20_500));
        assert_eq!(
            line("Video decoder 1 (a.name)", "showed", &count, 3),
            "Video decoder 1 (a.name) showed 4 pictures, from arrival to display 15.2 ms on average, \
             20.5 ms at most, 2 held back, 2 at once, started over 3 times"
        );
        // A line comes at most every 30 seconds, and only if there is something new.
        let said = RefCell::default();
        let mut pc = Pc::new(&said, true, script(8, 1, true));
        let lately = |pc: &Pc| pc.test.player.running.as_ref().map_or(0, |running| running.lately.shown);
        pc.moves = Some(100);
        pc.run(29_900);
        let before = lately(&pc);
        assert!(before > 250);
        pc.run(300);
        assert!(lately(&pc) < 10);
        pc.moves = None;
        pc.run(31_000);
        let reported = |pc: &Pc| pc.test.player.running.as_ref().map(|running| running.reported);
        let last = reported(&pc);
        pc.run(200_000);
        assert_eq!((lately(&pc), reported(&pc)), (0, last), "nothing moved since");
        pc.click();
        assert!(reported(&pc) > last);
    }
}
