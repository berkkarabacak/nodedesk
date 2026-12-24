//! The thread that sends pictures of the screen.

use crate::desk::{Desk, Screen};
use crate::Log;
use nodedesk_screen::ScreenError;
use nodedesk_wire::pacer::Pacer;
use nodedesk_wire::{Pace, Picture, Quality, ScreenState, ToViewer, Way};
use std::ops::ControlFlow::{self, Break, Continue};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{Sender, UnboundedSender};

const MIN: u32 = 120_000;
/// No picture is made smaller than this, whatever a viewer asks for.
const SMALLEST: u32 = 320;
/// How long to wait for a change on the screen before looking at other things.
const LOOK: Duration = Duration::from_millis(12);
/// How often a screen that cannot be shown is tried again.
const RETRY: Duration = Duration::from_millis(400);
/// After the last change the picture is sent this many times more, each sharper than the one before.
const SHARPEN: u32 = 12;
const SHARPEN_EVERY: Duration = Duration::from_millis(90);
/// A repeated picture this small had nothing left to improve.
const SHARP_ENOUGH: usize = 1500;
/// A link that carries less than this for a while gets a smaller picture,
/// which is there in half the time.
const SLOW: u32 = 900_000;
const SLOW_FOR: Duration = Duration::from_secs(3);
/// One that carries more than this for a while gets the large one again, ...
const QUICK: u32 = 2_000_000;
const QUICK_FOR: Duration = Duration::from_secs(6);
/// ... and this one does not have to wait.
const FAST: u32 = 4_000_000;

#[derive(Debug)]
pub enum Order {
    Ack(u32, Pace),
    NeedKey,
    Size(u32, u32),
    Display(u32),
    Quality(Quality),
    Pause(bool),
}

pub struct Show {
    pub desk: Arc<dyn Desk>,
    pub log: Log,
    /// The session is over when the other end is dropped.
    pub orders: Receiver<Order>,
    pub say: UnboundedSender<ToViewer>,
    pub pictures: Sender<Vec<u8>>,
    pub display: u32,
    pub size: (u32, u32),
    pub fps: u32,
    pub way: Box<dyn Fn() -> Way + Send>,
    pub pulse: Pulse,
}

/// Shows from outside whether a thread hangs. Holds the time of its last sign
/// of life, or nothing while it waits for something that may take long.
#[derive(Clone, Default)]
pub struct Pulse(Arc<Mutex<Option<Instant>>>);

impl Pulse {
    fn set(&self, sign: Option<Instant>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = sign;
    }

    pub fn beat(&self) {
        self.set(Some(Instant::now()));
    }

    pub fn rest(&self) {
        self.set(None);
    }

    pub fn silent_for(&self) -> Duration {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).map_or(Duration::ZERO, |sign| sign.elapsed())
    }
}

/// The largest picture, the highest rate and the most pictures per second.
fn bounds(quality: Quality, small: bool, size: (u32, u32), fps: u32) -> ((u32, u32), u32, u32) {
    let (edge, rate, most) = match quality {
        Quality::Auto => (if small { 1280 } else { 1920 }, 16_000_000, 60),
        Quality::Saver => (1280, 1_500_000, 24),
        Quality::Sharp => (3840, 40_000_000, 60),
    };
    ((size.0.clamp(SMALLEST, edge), size.1.clamp(SMALLEST, edge)), rate, fps.clamp(5, most))
}

struct Run {
    show: Show,
    pacer: Pacer,
    quality: Quality,
    /// The link is too slow for a large picture.
    small: bool,
    /// Since when the link would rather have the other size.
    unfit: Option<Instant>,
    paused: bool,
    /// The last thing the viewer was told about the screen.
    told: Option<ScreenState>,
    begun: Instant,
    last_id: u32,
    /// The last key picture and when it was sent.
    key: Option<(u32, Instant)>,
    answered: u32,
}

/// The screen must be opened again with other values.
struct Reopen;

impl Show {
    pub fn run(self) {
        let quality = Quality::Auto;
        let (_, most, fps) = bounds(quality, false, self.size, self.fps);
        let pacer = Pacer::new((self.way)(), MIN, most, fps);
        let mut run = Run {
            small: pacer.rate() < SLOW,
            unfit: None,
            pacer,
            quality,
            paused: false,
            told: None,
            begun: Instant::now(),
            last_id: 0,
            key: None,
            answered: 0,
            show: self,
        };
        while run.one_screen().is_continue() {}
    }
}

impl Run {
    /// Shows one screen until something about it changes. Breaks when the session is over.
    fn one_screen(&mut self) -> ControlFlow<()> {
        if self.paused {
            self.show.pulse.rest();
            return self.wait(Duration::from_secs(3600)).map_continue(drop);
        }
        self.show.pulse.beat();
        if self.show.desk.locked() {
            return self.unavailable(ScreenState::Locked);
        }
        let (limit, most, fps) = bounds(self.quality, self.small, self.show.size, self.show.fps);
        self.pacer.set_range(MIN, most);
        self.pacer.set_fps(fps);
        let opened = Instant::now();
        let mut screen = match self.show.desk.screen(self.show.display, limit, fps, self.pacer.rate()) {
            Ok(screen) => screen,
            Err(ScreenError::Locked) => return self.unavailable(ScreenState::Locked),
            Err(ScreenError::Changed) => return self.wait(Duration::from_millis(50)).map_continue(drop),
            Err(error) => {
                if self.told != Some(ScreenState::Off) {
                    self.show.log.say(&format!("Screen {} cannot be opened: {error:?}", self.show.display));
                }
                return self.unavailable(ScreenState::Off);
            }
        };
        self.show.log.say(&format!(
            "Screen {} opened in {} ms: {}",
            self.show.display,
            opened.elapsed().as_millis(),
            screen.describe()
        ));
        // Pictures of the earlier screen no longer count.
        self.pacer.restart();
        self.key = None;
        let (width, height) = screen.size();
        self.show.say.send(ToViewer::Picture { width, height }).ok();
        self.tell(ScreenState::Shown);
        let end = self.pictures(&mut *screen, Duration::from_secs(1) / fps);
        match end {
            Break(()) => Break(()),
            Continue(Ok(Reopen) | Err(ScreenError::Changed)) => Continue(()),
            Continue(Err(ScreenError::Locked)) => self.unavailable(ScreenState::Locked),
            Continue(Err(error)) => {
                self.show.log.say(&format!("Screen {} stopped: {error:?}", self.show.display));
                self.wait(Duration::from_millis(100)).map_continue(drop)
            }
        }
    }

    fn pictures(
        &mut self,
        screen: &mut dyn Screen,
        interval: Duration,
    ) -> ControlFlow<(), Result<Reopen, ScreenError>> {
        let mut next_at = Instant::now();
        let mut changed_at = Instant::now();
        let mut looked = Instant::now();
        let mut repeated = SHARPEN;
        let mut repeating = false;
        let mut rate = self.pacer.rate();
        loop {
            self.show.pulse.beat();
            loop {
                match self.show.orders.try_recv() {
                    Ok(order) => {
                        if self.take(order, Some(screen)) {
                            return Continue(Ok(Reopen));
                        }
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return Break(()),
                }
            }
            if self.paused {
                return Continue(Ok(Reopen));
            }
            if looked.elapsed() > Duration::from_millis(500) {
                looked = Instant::now();
                if self.show.desk.locked() {
                    return Continue(Err(ScreenError::Locked));
                }
                if self.resize() {
                    return Continue(Ok(Reopen));
                }
            }
            let wanted = self.pacer.rate();
            if wanted.abs_diff(rate) > rate / 20 {
                rate = wanted;
                screen.set_bitrate(rate);
            }
            let early = next_at.saturating_duration_since(Instant::now());
            let nap = self.pacer.wait(self.begun.elapsed()).unwrap_or(Duration::from_millis(50)).max(early);
            if !nap.is_zero() {
                // Reading the screen later means that the picture is newer.
                if self.wait_with(nap, screen)? {
                    return Continue(Ok(Reopen));
                }
                continue;
            }
            let picture = match screen.next(LOOK) {
                Ok(picture) => picture,
                Err(error) => return Continue(Err(error)),
            };
            let Some(picture) = picture else {
                let quiet = changed_at.elapsed() >= SHARPEN_EVERY * (repeated + 1);
                if repeated < SHARPEN && quiet && self.pacer.flying() == 0 {
                    repeating = true;
                    screen.refresh(false);
                }
                continue;
            };
            if std::mem::take(&mut repeating) {
                repeated = if picture.data.len() < SHARP_ENOUGH { SHARPEN } else { repeated + 1 };
            } else {
                (changed_at, repeated) = (Instant::now(), 0);
            }
            self.last_id = self.last_id.wrapping_add(1);
            let id = self.last_id;
            if picture.key {
                self.key = Some((id, Instant::now()));
            }
            next_at = (next_at + interval).max(Instant::now());
            let record = Picture { id, key: picture.key, at: picture.at, data: picture.data }.to_bytes();
            self.pacer.sent(id, record.len(), self.begun.elapsed());
            // Takes long when the network is gone.
            self.show.pulse.rest();
            if self.show.pictures.blocking_send(record).is_err() {
                return Break(());
            }
        }
    }

    /// Returns true if the picture must have the other size from now on.
    fn resize(&mut self) -> bool {
        let rate = self.pacer.rate();
        let (unfit, time) = match self.small {
            false => (rate < SLOW, SLOW_FOR),
            true if rate > FAST => (true, Duration::from_secs(1)),
            true => (rate > QUICK, QUICK_FOR),
        };
        if !unfit || self.quality != Quality::Auto {
            self.unfit = None;
            return false;
        }
        if self.unfit.get_or_insert_with(Instant::now).elapsed() < time {
            return false;
        }
        self.unfit = None;
        self.small = !self.small;
        true
    }

    /// Returns true if the screen must be opened again.
    fn take(&mut self, order: Order, screen: Option<&mut dyn Screen>) -> bool {
        match order {
            Order::Ack(id, pace) => {
                self.answered = id;
                self.pacer.answered(id, (self.show.way)(), pace, self.begun.elapsed());
                false
            }
            Order::NeedKey => {
                // The viewer answers every picture, even one that it cannot show. A large one takes a while on a
                // slow link, and a second one would only add to that.
                let coming = self.key.is_some_and(|(id, sent)| {
                    self.answered < id && sent.elapsed() < Duration::from_secs(5)
                });
                if let (false, Some(screen)) = (coming, screen) {
                    // The viewer starts over, so it will not answer earlier pictures.
                    self.pacer.restart();
                    screen.refresh(true);
                }
                false
            }
            Order::Size(width, height) => std::mem::replace(&mut self.show.size, (width, height)) != self.show.size,
            Order::Display(id) => std::mem::replace(&mut self.show.display, id) != id,
            Order::Quality(quality) => std::mem::replace(&mut self.quality, quality) != quality,
            Order::Pause(on) => std::mem::replace(&mut self.paused, on) != on,
        }
    }

    fn wait_with(&mut self, time: Duration, screen: &mut dyn Screen) -> ControlFlow<(), bool> {
        match self.show.orders.recv_timeout(time) {
            Ok(order) => Continue(self.take(order, Some(screen))),
            Err(RecvTimeoutError::Timeout) => Continue(false),
            Err(RecvTimeoutError::Disconnected) => Break(()),
        }
    }

    /// Waits without an open screen, at most until the next order.
    fn wait(&mut self, time: Duration) -> ControlFlow<(), bool> {
        match self.show.orders.recv_timeout(time) {
            Ok(order) => Continue(self.take(order, None)),
            Err(RecvTimeoutError::Timeout) => Continue(false),
            Err(RecvTimeoutError::Disconnected) => Break(()),
        }
    }

    fn unavailable(&mut self, state: ScreenState) -> ControlFlow<()> {
        self.tell(state);
        self.wait(RETRY).map_continue(drop)
    }

    fn tell(&mut self, state: ScreenState) {
        if self.told != Some(state) {
            self.told = Some(state);
            self.show.say.send(ToViewer::Screen { state }).ok();
        }
    }
}
