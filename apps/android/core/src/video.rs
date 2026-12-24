//! Decides what happens to every picture between the network and the screen:
//! which ones the decoder gets, when the decoder starts over, and when the PC
//! must send a key picture, which is one that needs no earlier picture.

use crate::log::say;
use nodedesk_wire::{h264, Picture};
use std::collections::VecDeque;
use std::iter::once;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender};
use std::time::{Duration, Instant};

/// How long to wait for a finished picture before looking for new ones.
const TICK: Duration = Duration::from_millis(2);
/// The shortest time between two requests for a key picture.
const SECOND: Duration = Duration::from_secs(1);
/// A decoder that has work and finishes nothing for this long is stuck.
const STUCK: Duration = Duration::from_secs(2);
/// The PC has at most 24 pictures under way, and as many again after a change of the screen.
const MOST: usize = 50;
/// A decoder that finished this many pictures works on this phone.
const PROVEN: u32 = 30;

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
    /// This picture was shown or dropped.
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
    connected: bool,
    /// When the PC was last asked for a key picture, and when to ask it again if none comes.
    asked: Option<Instant>,
    ask: Option<Instant>,
}

struct Running<D> {
    decoder: D,
    headers: Headers,
    /// How long it may work on a picture.
    patience: Duration,
    /// The newest picture that was taken.
    newest: u32,
    /// Not yet in the decoder, with the time of arrival.
    waiting: VecDeque<(Picture, Instant)>,
    inside: VecDeque<(u32, Instant)>,
    /// Since when there is work and nothing was finished.
    since: Option<Instant>,
    shown: u32,
    /// From arrival to display.
    total: Duration,
    longest: Duration,
}

impl<D: Decoder, T: Fn(Tell)> Player<D, T> {
    fn new(tell: T) -> Self {
        Self { tell, surface: None, running: None, failed: 0, connected: false, asked: None, ask: None }
    }

    /// How long nothing happens without a new order. `None` means for ever.
    fn patience(&self, now: Instant) -> Option<Duration> {
        if self.running.as_ref().is_some_and(Running::busy) {
            return Some(Duration::ZERO);
        }
        self.ask.map(|at| at.saturating_duration_since(now))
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
                        running.report();
                    }
                    self.connected = true;
                    self.failed = 0;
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
                    self.open(headers);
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

    fn open(&mut self, headers: Headers) {
        let Some(surface) = &self.surface else { return };
        for _ in 0..D::WAYS {
            let way = self.failed % D::WAYS;
            if let Ok(decoder) = D::open(surface, &headers, way) {
                say(&format!("Video decoder {} started", way + 1));
                // A phone that is very busy is slow with all of them, so in the next round they get more time.
                let round = (self.failed / D::WAYS).min(2) as u32;
                self.running = Some(Running::new(decoder, headers, STUCK * 2u32.pow(round)));
                return;
            }
            say(&format!("Video decoder {} does not start", way + 1));
            self.failed += 1;
        }
    }

    /// Stops the decoder. What it still had to do counts as dropped.
    fn close(&mut self) {
        if let Some(running) = self.running.take() {
            running.report();
            let Running { decoder, waiting, inside, .. } = running;
            drop(decoder);
            let left = inside.iter().map(|(id, _)| *id).chain(waiting.iter().map(|(picture, _)| picture.id));
            left.for_each(|id| (self.tell)(Tell::Shown(id)));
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
            if running.shown < PROVEN {
                self.failed += 1;
            }
            self.close();
            self.want_key(now);
        }
    }
}

impl<D: Decoder> Running<D> {
    fn new(decoder: D, headers: Headers, patience: Duration) -> Self {
        let (waiting, inside) = (VecDeque::new(), VecDeque::new());
        let (total, longest) = (Duration::ZERO, Duration::ZERO);
        Self { decoder, headers, patience, newest: 0, waiting, inside, since: None, shown: 0, total, longest }
    }

    fn busy(&self) -> bool {
        !self.waiting.is_empty() || !self.inside.is_empty()
    }

    fn work(&mut self, tell: &impl Fn(Tell), now: Instant) -> Result<(), Broken> {
        while let Some((picture, at)) = self.waiting.front() {
            if !self.decoder.put(picture)? {
                break;
            }
            self.inside.push_back((picture.id, *at));
            self.waiting.pop_front();
        }
        if !self.busy() {
            return Ok(());
        }
        let since = *self.since.get_or_insert(now);
        if let Some(newest) = self.decoder.show(TICK)? {
            self.since = None;
            while let Some((id, at)) = self.inside.front().copied().filter(|(id, _)| *id <= newest) {
                self.inside.pop_front();
                self.shown += 1;
                self.total += at.elapsed();
                self.longest = self.longest.max(at.elapsed());
                tell(Tell::Shown(id));
            }
        } else if now.saturating_duration_since(since) >= self.patience || self.waiting.len() + self.inside.len() > MOST
        {
            return Err(Broken);
        }
        Ok(())
    }

    fn report(&self) {
        let average = self.total / self.shown.max(1);
        say(&format!(
            "Video decoder stopped after {} pictures, from arrival to display {:.1} ms on average, {:.1} ms at most",
            self.shown,
            average.as_secs_f64() * 1000.0,
            self.longest.as_secs_f64() * 1000.0
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        opened: Vec<usize>,
        open: usize,
        /// The pictures it got.
        got: Vec<u32>,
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
        inside: Vec<u32>,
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
            Ok(Self { script: surface.1.clone(), way, inside: vec![] })
        }

        fn put(&mut self, picture: &Picture) -> Result<bool, Broken> {
            let mut script = self.script.lock().unwrap();
            if std::mem::take(&mut script.fails) {
                return Err(Broken);
            }
            let fits = self.inside.len() < script.room;
            if fits {
                script.got.push(picture.id);
                self.inside.push(picture.id);
            }
            Ok(fits)
        }

        fn show(&mut self, _: Duration) -> Result<Option<u32>, Broken> {
            if self.script.lock().unwrap().swallows.contains(&self.way) {
                return Ok(None);
            }
            let newest = self.inside.last().copied();
            self.inside.clear();
            Ok(newest)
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
            self.id += 1;
            let data =
                size.map_or(vec![0, 0, 1, 0x41, 1], |n| vec![0, 0, 1, 0x67, n, 0, 0, 1, 0x68, n, 0, 0, 1, 0x65, 1]);
            Order::Picture(Picture { id: self.id, key: size.is_some(), at: 0, data }, self.now)
        }

        fn wait(&mut self, ms: u64) {
            self.now += Duration::from_millis(ms);
            self.player.work(self.now);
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
        assert_eq!(test.said(), []);
        test.wait(200);
        test.wait(0);
        assert_eq!(test.said(), [Shown(id), NeedKey]);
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
}
