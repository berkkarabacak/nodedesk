//! The thread that sends pictures of the screen.

use crate::delay::Delay;
use crate::desk::{Desk, Screen};
use crate::Log;
use nodedesk_screen::ScreenError;
use nodedesk_wire::pacer::Pacer;
use nodedesk_wire::{Pace, Picture, Quality, ScreenState, ToViewer, Way, PLAIN};
use std::collections::VecDeque;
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
/// Some decoders give a picture out only when the next ones come. So this many follow the last change that show
/// nothing else, until the change itself is decoded. They cost almost nothing, and the viewer does not have to wait
/// for the first better picture.
const PUSHES: u32 = 3;
const PUSH_EVERY: Duration = Duration::from_millis(25);
/// In a film the next picture comes sooner than this and pushes just as well. After so many that came slower than
/// pushes the first one waits for that, or the viewer would have to decode twice as many.
const FILM: Duration = Duration::from_millis(60);
const FILM_AFTER: u32 = 10;
/// When this many pictures should have an answer by now and have none, the decoder is slow or the network stands
/// still. More pushes would only pile up there. Fewer say nothing, because a decoder may keep them.
const LATE: usize = 3;
/// How much longer than the trip an answer may take.
const GRACE: Duration = Duration::from_millis(40);
/// An answer that comes sooner than this after the last picture was there, or after the last such answer, says that
/// something was decoded. For a picture that its decoder keeps, a phone answers only after 60 ms without any movement,
/// see `HELD` in `apps/android/core/src/video.rs`. Such an answer does not say that anybody sees the change.
const DECODED: Duration = Duration::from_millis(55);
/// Pictures without an answer after so long without any movement are kept by the decoder.
const STILL: Duration = Duration::from_millis(100);
/// With answers as close together as this the decoder gave out several pictures at once or kept several.
const TOGETHER: Duration = Duration::from_millis(5);
/// After so many changes in a row that left no more than one picture inside, the decoder is known to keep no more.
const SURE: u32 = 3;
/// For so long a decoder counts as slow after pictures have waited in it.
const BEHIND: Duration = Duration::from_secs(30);
/// How often to look whether the PC is locked and whether the picture still fits the link.
const CHECK: Duration = Duration::from_millis(500);
/// A link that is known to carry less than this for a while gets a smaller picture,
/// which is there in half the time.
const SLOW: u32 = 900_000;
const SLOW_FOR: Duration = Duration::from_secs(3);
/// One that carries more than this for a while gets the large one again, ...
const QUICK: u32 = 2_000_000;
const QUICK_FOR: Duration = Duration::from_secs(6);
/// ... and this one does not have to wait.
const FAST: u32 = 4_000_000;
/// But the picture stands still while its size changes. So that happens no more often than this.
const CALM: Duration = Duration::from_secs(30);
/// The longest that a small picture stays although the link has become quick.
const LONGEST: Duration = Duration::from_secs(600);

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
    pub quality: Quality,
    /// Without the lock screen. It is announced instead.
    pub browser: bool,
    /// The viewer is in the background from the beginning.
    pub paused: bool,
    pub way: Box<dyn Fn() -> Way + Send>,
    pub pulse: Pulse,
    pub delay: Delay,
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

/// Pictures per second that every link gets if the viewer asks for them.
const USUAL: u32 = 60;
/// Above this many bits per second there may be more of them, ...
const ROOM: u32 = 12_000_000;
/// ... until there is less than this. Otherwise each of them would only be worse.
const NO_ROOM: u32 = 8_000_000;

/// Whether there may be more pictures than usual at this rate, if there are more (`now`) or not.
fn quick(now: bool, rate: u32) -> bool {
    rate >= if now { NO_ROOM } else { ROOM }
}

/// The largest picture, the highest rate and the most pictures per second.
fn bounds(quality: Quality, small: bool, size: (u32, u32), fps: u32) -> ((u32, u32), u32, u32) {
    let (edge, rate, most) = match quality {
        Quality::Auto => (if small { 1280 } else { 1920 }, 16_000_000, 120),
        Quality::Saver => (1280, 1_500_000, 24),
        Quality::Sharp => (3840, 40_000_000, 60),
    };
    ((size.0.clamp(SMALLEST, edge), size.1.clamp(SMALLEST, edge)), rate, fps.clamp(5, most))
}

/// Whether the link gets the large or the small picture. The times count from the beginning of the session.
#[derive(Default)]
struct Fit {
    /// The link is too slow for a large picture.
    small: bool,
    /// Since when the link would rather have the other size.
    unfit: Option<Duration>,
    /// When the size changed last.
    turned: Option<Duration>,
    /// How often the picture became small. Each time a large one waits longer, because every change can be seen.
    falls: u32,
}

impl Fit {
    /// Chooses the other size when the link has shown for a while that it needs it. Returns true then.
    fn turns(&mut self, rate: u32, proven: bool, now: Duration) -> bool {
        let (unfit, time) = match self.small {
            false => (rate < SLOW && proven, SLOW_FOR),
            true if rate > FAST => (true, Duration::from_secs(1)),
            true => (rate > QUICK, QUICK_FOR),
        };
        if !unfit {
            self.unfit = None;
            return false;
        }
        let since = *self.unfit.get_or_insert(now);
        let rest = if self.small { (CALM * 4u32.pow(self.falls.saturating_sub(1).min(3))).min(LONGEST) } else { CALM };
        let calm = self.turned.is_none_or(|turned| now.saturating_sub(turned) >= rest);
        if !calm || now.saturating_sub(since) < time {
            return false;
        }
        let falls = self.falls + u32::from(!self.small);
        *self = Self { small: !self.small, unfit: None, turned: Some(now), falls };
        true
    }
}

/// What the answers of the viewer say about its decoder.
struct Decoder {
    /// When every picture without an answer was sent, pushes too, which the pacer does not count.
    owed: VecDeque<Instant>,
    /// How many pictures were sent since the last change, with it, and whether the change itself is decoded.
    since: usize,
    out: bool,
    /// When the last answer came, and the last one that says that something was decoded.
    answered: Instant,
    decoded: Instant,
    /// The most pictures that it kept since the last change, once that is known.
    kept: Option<usize>,
    /// The changes in a row after which it kept no more than one.
    few: u32,
    /// When pictures waited in it for the last time.
    late: Option<Instant>,
}

impl Decoder {
    fn new(now: Instant) -> Self {
        let owed = VecDeque::new();
        Self { owed, since: 0, out: false, answered: now, decoded: now, kept: None, few: 0, late: None }
    }

    /// The viewer may use another decoder from now on.
    fn forget(&mut self) {
        (self.kept, self.few, self.late) = (None, 0, None);
    }

    /// How many pushes the last change may get. A slow decoder needs so long for three that the next change has to
    /// wait. If it keeps no more than one picture, one push is enough.
    fn pushes(&self, now: Instant) -> u32 {
        let slow = self.late.is_some_and(|at| now.saturating_duration_since(at) < BEHIND);
        match () {
            _ if self.out => 0,
            _ if slow && self.few >= SURE => 1,
            _ => PUSHES,
        }
    }

    /// Looks at what has no answer yet. Returns whether that is too much for another push.
    fn look(&mut self, trip: Duration, now: Instant) -> bool {
        if let Some(sent) = self.owed.back() {
            if now.saturating_duration_since(self.decoded.max(*sent + trip)) >= STILL {
                self.keeps(self.owed.len());
            }
        }
        let most = if self.few >= SURE { 2 } else { LATE };
        let late = self.owed.get(most - 1).is_some_and(|sent| now.saturating_duration_since(*sent) > trip + GRACE);
        if late {
            self.late = Some(now);
        }
        late
    }

    fn sent(&mut self, new: bool, now: Instant) {
        if new {
            if let Some(kept) = self.kept.take() {
                self.few = if kept < 2 { self.few.saturating_add(1) } else { 0 };
            }
            (self.since, self.out) = (0, false);
        }
        self.since += 1;
        self.owed.push_back(now);
    }

    /// An answer came, and `left` pictures were sent after the one it is for.
    fn answered(&mut self, left: usize, trip: Duration, now: Instant) {
        let count = self.owed.len().saturating_sub(left);
        if count == 0 {
            return;
        }
        if now.saturating_duration_since(self.answered) < TOGETHER {
            self.keeps(2);
        }
        self.answered = now;
        let came = self.owed.iter().map(|sent| *sent + trip).filter(|at| *at <= now).max();
        let moved = came.map_or(self.decoded, |at| at.max(self.decoded));
        self.owed.drain(..count);
        if now.saturating_duration_since(moved) < DECODED {
            self.decoded = now;
            self.out |= self.owed.len() < self.since;
        }
        if self.owed.is_empty() {
            self.keeps(0);
        }
    }

    fn keeps(&mut self, count: usize) {
        self.kept = self.kept.max(Some(count));
        if count >= 2 {
            self.few = 0;
        }
    }
}

struct Run {
    show: Show,
    pacer: Pacer,
    quality: Quality,
    fit: Fit,
    /// The link has room for more pictures per second than usual.
    quick: bool,
    paused: bool,
    /// What is different since the screen was opened. Perhaps it can stay open all the same.
    changed: Option<&'static str>,
    /// Why the screen is opened again, for the log.
    again: Option<&'static str>,
    /// How the last answer came, and the size of the last pictures, also for the log.
    way: Way,
    shape: (u32, u32),
    /// The last thing the viewer was told about the screen.
    told: Option<ScreenState>,
    begun: Instant,
    last_id: u32,
    /// The last key picture and when it was sent.
    key: Option<(u32, Instant)>,
    answered: u32,
    decoder: Decoder,
}

/// Why the screen must be opened again with other values.
struct Reopen(&'static str);

impl Show {
    pub fn run(self) {
        let (_, most, fps) = bounds(self.quality, false, self.size, self.fps);
        let way = (self.way)();
        let mut run = Run {
            // Most connections are forwarded only for a moment. Until the link has shown that it is slow, a small
            // picture would only have to be replaced soon.
            fit: Fit::default(),
            quick: false,
            pacer: Pacer::new(way, MIN, most, fps.min(USUAL)),
            quality: self.quality,
            paused: self.paused,
            changed: None,
            again: None,
            way,
            shape: (0, 0),
            told: None,
            begun: Instant::now(),
            last_id: 0,
            key: None,
            answered: 0,
            decoder: Decoder::new(Instant::now()),
            show: self,
        };
        while run.one_screen().is_continue() {}
        run.report(true);
    }
}

impl Run {
    /// Shows one screen until something about it changes. Breaks when the session is over.
    /// The lock screen shows, and this viewer does not get it.
    fn hidden(&self) -> bool {
        let desk = &self.show.desk;
        desk.hidden() || self.show.browser && desk.locked()
    }

    fn one_screen(&mut self) -> ControlFlow<()> {
        if self.paused {
            self.show.pulse.rest();
            return self.wait(Duration::from_secs(3600));
        }
        self.show.pulse.beat();
        if self.hidden() {
            return self.unavailable(ScreenState::Locked);
        }
        self.changed = None;
        let (limit, fps) = self.wishes();
        let opened = Instant::now();
        let mut screen = match self.show.desk.screen(self.show.display, limit, fps, self.pacer.rate()) {
            Ok(screen) => screen,
            Err(ScreenError::Locked) if self.hidden() => return self.unavailable(ScreenState::Locked),
            Err(ScreenError::Locked | ScreenError::Changed) => return self.wait(Duration::from_millis(50)),
            Err(error) => {
                if self.told != Some(ScreenState::Off) {
                    self.show.log.say(&format!("Screen {} cannot be opened: {error:?}", self.show.display));
                }
                return self.unavailable(ScreenState::Off);
            }
        };
        self.way = (self.show.way)();
        self.show.log.say(&format!(
            "Screen {} opened in {} ms ({}), {}{}: {}",
            self.show.display,
            opened.elapsed().as_millis(),
            screen.steps(),
            if self.way.direct { "direct" } else { "forwarded" },
            self.again.take().map_or(String::new(), |why| format!(", again because of {why}")),
            screen.describe()
        ));
        // Pictures of the earlier screen no longer count.
        self.pacer.restart();
        self.decoder.forget();
        self.key = None;
        self.shape = screen.size();
        let (width, height) = self.shape;
        self.show.say.send(ToViewer::Picture { width, height }).ok();
        self.tell(ScreenState::Shown);
        let end = self.pictures(&mut *screen, fps)?;
        drop(screen);
        self.show.delay.forget();
        self.again = Some(match &end {
            Ok(Reopen(why)) => why,
            Err(ScreenError::Changed) => "a change of the screen",
            Err(ScreenError::Locked) => "the lock screen",
            Err(_) => "a failure",
        });
        match end {
            Ok(Reopen(_)) | Err(ScreenError::Changed) => Continue(()),
            Err(ScreenError::Locked) if self.hidden() => self.unavailable(ScreenState::Locked),
            // It can be reached in another way.
            Err(ScreenError::Locked) => Continue(()),
            Err(error) => {
                self.show.log.say(&format!("Screen {} stopped: {error:?}", self.show.display));
                self.wait(Duration::from_millis(100))
            }
        }
    }

    /// The largest picture and the pictures per second that are right at the moment.
    fn wishes(&mut self) -> ((u32, u32), u32) {
        let (mut limit, most, fps) = bounds(self.quality, self.fit.small, self.show.size, self.show.fps);
        if self.quality == Quality::Auto && !self.fit.small {
            // A long screen can have a side that is too long, and still it is not too large.
            let all = self.show.desk.displays();
            let whole = all.iter().find(|one| one.id == self.show.display).filter(|one| one.width.saturating_mul(one.height) <= PLAIN);
            if let Some(one) = whole {
                let edge = one.width.max(one.height);
                limit = (limit.0.max(edge.min(self.show.size.0)), limit.1.max(edge.min(self.show.size.1)));
            }
        }
        self.quick = quick(self.quick, self.pacer.rate());
        let fps = if self.quick { fps } else { fps.min(USUAL) };
        self.pacer.set_range(MIN, most);
        self.pacer.set_fps(fps);
        (limit, fps)
    }

    fn pictures(&mut self, screen: &mut dyn Screen, fps: u32) -> ControlFlow<(), Result<Reopen, ScreenError>> {
        let display = self.show.display;
        let mut interval = Duration::from_secs(1) / fps;
        // Since when the viewer is in the background.
        let mut resting: Option<Instant> = None;
        let mut next_at = Instant::now();
        let mut changed_at = Instant::now();
        let mut looked = Instant::now();
        let (mut repeated, mut pushed) = (SHARPEN, PUSHES);
        // The changes in a row that came as in a film.
        let mut film = 0;
        let mut rate = self.pacer.rate();
        loop {
            self.show.pulse.beat();
            loop {
                match self.show.orders.try_recv() {
                    Ok(order) => self.take(order, Some(screen)),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return Break(()),
                }
            }
            if looked.elapsed() > CHECK {
                looked = Instant::now();
                if self.hidden() {
                    return Continue(Err(ScreenError::Locked));
                }
                if !self.paused {
                    self.resize();
                    self.report(false);
                }
            }
            if self.paused {
                // People leave the app for a moment and come back. Until then nothing is encoded or sent, and
                // Windows keeps only the newest picture.
                let since = *resting.get_or_insert_with(Instant::now);
                let left = self.show.desk.patience().saturating_sub(since.elapsed());
                if left.is_zero() {
                    return Continue(Ok(Reopen("the pause")));
                }
                self.wait_with(left.min(CHECK), screen)?;
                continue;
            }
            if let Some(why) = self.changed.take() {
                let (limit, fps) = self.wishes();
                if self.show.display != display {
                    return Continue(Ok(Reopen("the display")));
                }
                if screen.size_within(limit) != screen.size() {
                    return Continue(Ok(Reopen(why)));
                }
                let new = Duration::from_secs(1) / fps;
                if std::mem::replace(&mut interval, new) != new {
                    screen.set_fps(fps);
                }
            }
            if resting.take().is_some() {
                self.key = None;
                self.start_over(screen);
            }
            let wanted = self.pacer.rate();
            if wanted.abs_diff(rate) > rate / 20 {
                rate = wanted;
                screen.set_bitrate(rate);
            }
            let early = next_at.saturating_duration_since(Instant::now());
            let room = self.pacer.wait(self.begun.elapsed()).unwrap_or(Duration::from_millis(50));
            self.show.delay.full(!room.is_zero(), Instant::now());
            let nap = room.max(early);
            if !nap.is_zero() {
                // Reading the screen later means that the picture is newer.
                self.wait_with(nap, screen)?;
                continue;
            }
            // The screen looks for something new first, whatever it is asked for here.
            let quiet = changed_at.elapsed();
            let better = repeated < SHARPEN && quiet >= SHARPEN_EVERY * (repeated + 1) && self.pacer.flying() == 0;
            // A better picture pushes just as well. And as long as one waits here, nothing gets through.
            let through = self.show.pictures.capacity() == self.show.pictures.max_capacity();
            let still = if film < FILM_AFTER { PUSH_EVERY } else { FILM } + PUSH_EVERY * pushed;
            let now = Instant::now();
            let late = self.decoder.look(self.way.trip, now);
            let push = !better && through && !late && pushed < self.decoder.pushes(now) && quiet >= still;
            if better {
                screen.refresh(false);
            } else if push {
                screen.push();
            }
            let picture = match screen.next(LOOK) {
                Ok(Some(picture)) => picture,
                Ok(None) => continue,
                Err(error) => return Continue(Err(error)),
            };
            let new = picture.new || picture.key;
            let small = picture.data.len() < SHARP_ENOUGH;
            if new {
                film = if (PUSH_EVERY..FILM).contains(&changed_at.elapsed()) { film + 1 } else { 0 };
                (changed_at, repeated, pushed) = (Instant::now(), 0, 0);
            } else if push {
                // With an encoder that cannot make them small they would only be in the way.
                pushed = if small { pushed + 1 } else { PUSHES };
            } else {
                repeated = if small { SHARPEN } else { repeated + 1 };
            }
            self.last_id = self.last_id.wrapping_add(1);
            let id = self.last_id;
            if picture.key {
                self.key = Some((id, Instant::now()));
            }
            let read = picture.at;
            let record = Picture { id, key: picture.key, at: read, data: picture.data }.to_bytes();
            // Nothing has to wait because of a push, neither the next change nor a better picture. A decoder may
            // keep the last one, so its answer says nothing.
            if new || !push || !small {
                next_at = (next_at + interval).max(Instant::now());
                self.pacer.sent(id, record.len(), self.begun.elapsed());
            }
            self.decoder.sent(new, Instant::now());
            // Takes long when the network is gone.
            self.show.pulse.rest();
            if self.show.pictures.blocking_send(record).is_err() {
                return Break(());
            }
            if new {
                self.show.delay.left(id, read, Instant::now());
            }
        }
    }

    fn resize(&mut self) {
        if self.quality != Quality::Auto {
            self.fit.unfit = None;
        } else if self.fit.turns(self.pacer.rate(), self.pacer.proven(), self.begun.elapsed()) {
            self.changed = Some("the speed");
        }
        if quick(self.quick, self.pacer.rate()) != self.quick {
            self.changed.get_or_insert("the speed");
        }
    }

    /// Writes into the log how long clicks took, now and then and at the `end`.
    fn report(&mut self, end: bool) {
        if let Some(line) = self.show.delay.line(end, self.way, self.pacer.rate(), self.shape, Instant::now()) {
            self.show.log.say(&line);
        }
    }

    /// The viewer begins again with a key picture, so it will not answer earlier ones.
    fn start_over(&mut self, screen: &mut dyn Screen) {
        self.pacer.restart();
        self.decoder.forget();
        self.show.delay.forget();
        screen.refresh(true);
    }

    fn take(&mut self, order: Order, screen: Option<&mut dyn Screen>) {
        match order {
            Order::Ack(id, pace) => {
                self.answered = id;
                let before = std::mem::replace(&mut self.way, (self.show.way)());
                if self.way.direct && !before.direct {
                    // This is another link. What the one before was like says nothing about it.
                    self.fit.falls = 0;
                }
                self.decoder.answered(self.last_id.wrapping_sub(id) as usize, self.way.trip, Instant::now());
                self.pacer.answered(id, self.way, pace, self.begun.elapsed());
                self.show.delay.shown(id, Instant::now());
                self.show.delay.trip(self.way.trip);
            }
            Order::NeedKey => {
                // The viewer answers every picture, even one that it cannot show. A large one takes a while on a
                // slow link, and a second one would only add to that.
                let coming = self.key.is_some_and(|(id, sent)| {
                    self.answered < id && sent.elapsed() < Duration::from_secs(5)
                });
                if let (false, Some(screen)) = (coming, screen) {
                    self.show.delay.key();
                    self.start_over(screen);
                }
            }
            Order::Size(width, height) => {
                self.show.size = (width, height);
                self.changed = Some("the size");
            }
            Order::Display(id) => {
                self.show.display = id;
                self.changed = Some("the display");
            }
            Order::Quality(quality) => {
                self.quality = quality;
                self.changed = Some("the quality");
            }
            Order::Pause(on) => self.paused = on,
        }
    }

    fn wait_with(&mut self, time: Duration, screen: &mut dyn Screen) -> ControlFlow<()> {
        match self.show.orders.recv_timeout(time) {
            Ok(order) => {
                self.take(order, Some(screen));
                Continue(())
            }
            Err(RecvTimeoutError::Timeout) => Continue(()),
            Err(RecvTimeoutError::Disconnected) => Break(()),
        }
    }

    /// Waits without an open screen, at most until the next order.
    fn wait(&mut self, time: Duration) -> ControlFlow<()> {
        match self.show.orders.recv_timeout(time) {
            Ok(order) => {
                self.take(order, None);
                Continue(())
            }
            Err(RecvTimeoutError::Timeout) => Continue(()),
            Err(RecvTimeoutError::Disconnected) => Break(()),
        }
    }

    fn unavailable(&mut self, state: ScreenState) -> ControlFlow<()> {
        self.tell(state);
        self.wait(RETRY)
    }

    fn tell(&mut self, state: ScreenState) {
        if self.told != Some(state) {
            self.told = Some(state);
            self.show.say.send(ToViewer::Screen { state }).ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desk::{Hands, Sound, Voice};
    use nodedesk_screen::{Encoded, Part, Still};
    use nodedesk_wire::files::Target;
    use nodedesk_wire::{fit, Display};
    use std::sync::mpsc::channel;
    use std::thread::{sleep, spawn};
    use tokio::sync::mpsc::unbounded_channel;

    const WHOLE: (u32, u32) = (2880, 1800);

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// Only its screen is used. Notes the size of every picture that it was opened for.
    #[derive(Default)]
    struct Pc {
        opened: Mutex<Vec<(u32, u32)>>,
        /// Without one, something moves all the time.
        page: Option<Page>,
    }

    struct Moving((u32, u32));

    impl Desk for Pc {
        fn displays(&self) -> Vec<Display> {
            vec![]
        }

        fn screen(&self, _: u32, limit: (u32, u32), _: u32, _: u32) -> Result<Box<dyn Screen>, ScreenError> {
            let size = fit(WHOLE, limit);
            self.opened.lock().unwrap().push(size);
            Ok(match &self.page {
                Some(page) => Box::new(page.clone()),
                None => Box::new(Moving(size)),
            })
        }

        fn still(&self, _: u32, _: Option<Part>) -> Result<Still, ScreenError> {
            Err(ScreenError::Off)
        }

        fn hands(&self, _: u32) -> Box<dyn Hands> {
            unreachable!()
        }

        fn sound(&self) -> Result<Box<dyn Sound>, String> {
            Err(String::new())
        }

        fn microphone(&self) -> bool {
            false
        }

        fn voice(&self, _: u32) -> Result<Box<dyn Voice>, String> {
            Err(String::new())
        }

        fn locked(&self) -> bool {
            false
        }

        fn awake(&self, _: bool, _: bool) {}

        fn save(&self, _: &str, _: u64) -> std::io::Result<Box<dyn Target>> {
            Err(std::io::ErrorKind::Unsupported.into())
        }

        fn arrived(&self, _: &str, _: &[String]) {}
    }

    impl Screen for Moving {
        fn size(&self) -> (u32, u32) {
            self.0
        }

        fn size_within(&self, limit: (u32, u32)) -> (u32, u32) {
            fit(WHOLE, limit)
        }

        fn next(&mut self, _: Duration) -> Result<Option<Encoded>, ScreenError> {
            Ok(Some(Encoded { key: false, new: true, at: nodedesk_screen::now(), data: vec![1; 9_000] }))
        }

        fn refresh(&mut self, _: bool) {}

        fn push(&mut self) {}

        fn set_bitrate(&mut self, _: u32) {}

        fn set_fps(&mut self, _: u32) {}

        fn steps(&self) -> String {
            String::new()
        }

        fn describe(&self) -> String {
            String::new()
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Kind {
        Key,
        New,
        Better,
        Push,
    }
    use Kind::*;

    /// A page that stands still until a test changes it.
    #[derive(Clone, Default)]
    struct Page(Arc<Mutex<Paper>>);

    #[derive(Default)]
    struct Paper {
        /// Something new, which needs this many bytes.
        change: Option<usize>,
        /// The same at the moment of the next push.
        surprise: Option<usize>,
        better: bool,
        key: bool,
        push: bool,
        /// The bytes of a push. Without them it does nothing, as before there were any.
        tiny: Option<usize>,
        /// Until the page is sharp.
        steps: u32,
        made: Vec<(Kind, Instant)>,
    }

    impl Page {
        fn new(tiny: Option<usize>) -> Self {
            Self(Arc::new(Mutex::new(Paper { tiny, key: true, ..Paper::default() })))
        }

        fn change(&self, bytes: usize) {
            self.0.lock().unwrap().change = Some(bytes);
        }

        /// What was made since the last call.
        fn made(&self) -> Vec<(Kind, Instant)> {
            std::mem::take(&mut self.0.lock().unwrap().made)
        }

        fn kinds(&self) -> Vec<Kind> {
            self.made().into_iter().map(|(kind, _)| kind).collect()
        }
    }

    impl Paper {
        fn picture(&mut self) -> Option<(Kind, usize)> {
            let change = self.change.take();
            let (better, key) = (std::mem::take(&mut self.better), std::mem::take(&mut self.key));
            let push = std::mem::take(&mut self.push);
            if key || change.is_some() {
                self.steps = 4;
                return Some((if key { Key } else { New }, change.unwrap_or(20_000)));
            }
            if better {
                let left = self.steps > 0;
                self.steps = self.steps.saturating_sub(1);
                return Some((Better, if left { 4_000 } else { 100 }));
            }
            self.tiny.filter(|_| push).map(|bytes| (Push, bytes))
        }
    }

    impl Screen for Page {
        fn size(&self) -> (u32, u32) {
            (1920, 1200)
        }

        fn size_within(&self, _: (u32, u32)) -> (u32, u32) {
            self.size()
        }

        fn next(&mut self, wait: Duration) -> Result<Option<Encoded>, ScreenError> {
            let begun = Instant::now();
            loop {
                let mut paper = self.0.lock().unwrap();
                if let Some((kind, bytes)) = paper.picture() {
                    paper.made.push((kind, Instant::now()));
                    let new = matches!(kind, Key | New);
                    return Ok(Some(Encoded { key: kind == Key, new, at: nodedesk_screen::now(), data: vec![1; bytes] }));
                }
                drop(paper);
                if begun.elapsed() >= wait {
                    return Ok(None);
                }
                sleep(ms(1));
            }
        }

        fn refresh(&mut self, key: bool) {
            let mut paper = self.0.lock().unwrap();
            paper.better = true;
            paper.key |= key;
        }

        fn push(&mut self) {
            let mut paper = self.0.lock().unwrap();
            paper.push = true;
            if let Some(bytes) = paper.surprise.take() {
                paper.change = Some(bytes);
            }
        }

        fn set_bitrate(&mut self, _: u32) {}

        fn set_fps(&mut self, _: u32) {}

        fn steps(&self) -> String {
            String::new()
        }

        fn describe(&self) -> String {
            String::new()
        }
    }

    /// A viewer that is reached over `way` and measures `bits` per second, or nothing if there are none.
    struct Viewer {
        pc: Arc<Pc>,
        way: Arc<Mutex<Way>>,
        bits: Arc<Mutex<Option<f64>>>,
        /// It neither reads nor answers.
        stuck: Arc<Mutex<bool>>,
        /// How long its decoder works on every picture, and how many it gives out only when more come. After 60 ms
        /// without any movement it answers for those too, like a phone.
        needs: Arc<Mutex<Duration>>,
        keeps: Arc<Mutex<usize>>,
        /// How many pictures wait for an answer, and the most that ever did.
        waiting: Arc<Mutex<(usize, usize)>>,
        /// The size of every picture and when all of it was there.
        came: Arc<Mutex<Vec<(usize, Instant)>>>,
        delay: Delay,
        log: Arc<Mutex<Vec<String>>>,
    }

    impl Viewer {
        fn new(direct: bool, bits: Option<f64>) -> (Self, std::sync::mpsc::Sender<Order>) {
            Self::of(Pc::default(), direct, bits)
        }

        fn of(pc: Pc, direct: bool, bits: Option<f64>) -> (Self, std::sync::mpsc::Sender<Order>) {
            Self::over(Way { direct, trip: Duration::from_millis(40) }, pc, bits)
        }

        fn over(way: Way, pc: Pc, bits: Option<f64>) -> (Self, std::sync::mpsc::Sender<Order>) {
            let (pc, trip) = (Arc::new(pc), way.trip);
            let way = Arc::new(Mutex::new(way));
            let (bits, log) = (Arc::new(Mutex::new(bits)), Arc::new(Mutex::new(vec![])));
            let (stuck, came, delay) = (Arc::new(Mutex::new(false)), Arc::new(Mutex::new(vec![])), Delay::default());
            let (needs, waiting) = (Arc::new(Mutex::new(Duration::ZERO)), Arc::new(Mutex::new((0, 0))));
            let keeps = Arc::new(Mutex::new(0));
            let (order, orders) = channel();
            let (pictures, mut picture) = tokio::sync::mpsc::channel::<Vec<u8>>(2);
            let show = Show {
                desk: pc.clone(),
                log: Log::new({ let log = log.clone(); move |line| log.lock().unwrap().push(line.to_string()) }),
                orders,
                say: unbounded_channel().0,
                pictures,
                display: 1,
                size: (2712, 2712),
                fps: 60,
                quality: Quality::Auto,
                browser: false,
                paused: false,
                way: Box::new({ let way = way.clone(); move || *way.lock().unwrap() }),
                pulse: Pulse::default(),
                delay: delay.clone(),
            };
            // One picture after the other comes through the link, and each answer needs the time of the trip.
            let (arrived, arrivals) = channel();
            let link = {
                let (bits, stuck, came) = (Arc::downgrade(&bits), stuck.clone(), came.clone());
                let waiting = waiting.clone();
                move || {
                    let mut free = Instant::now();
                    while let Some(record) = picture.blocking_recv() {
                        while bits.strong_count() > 0 && *stuck.lock().unwrap() {
                            sleep(ms(5));
                        }
                        // Ends together with the test, and with it everything else.
                        let Some(bits) = bits.upgrade().map(|bits| *bits.lock().unwrap()) else { return };
                        let Some(shown) = Picture::from_body(&record[4..]) else { return };
                        let bytes = record.len() as u32;
                        let time = Duration::from_secs_f64(bits.map_or(0.0, |bits| f64::from(bytes) * 8.0 / bits));
                        free = free.max(Instant::now()) + time;
                        came.lock().unwrap().push((shown.data.len(), free));
                        {
                            let mut waiting = waiting.lock().unwrap();
                            *waiting = (waiting.0 + 1, waiting.1.max(waiting.0 + 1));
                        }
                        let pace = if bits.is_some() { Pace { bytes, time } } else { Pace::default() };
                        arrived.send((free + trip, Order::Ack(shown.id, pace))).ok();
                    }
                }
            };
            let answers = {
                let (order, needs, waiting, keeps) = (order.clone(), needs.clone(), waiting.clone(), keeps.clone());
                move || {
                    let (mut busy, mut inside) = (Instant::now(), VecDeque::new());
                    loop {
                        let quiet = if inside.is_empty() { ms(3_600_000) } else { ms(60) };
                        let left = match arrivals.recv_timeout((busy + quiet).saturating_duration_since(Instant::now())) {
                            Ok((at, ack)) => {
                                busy = busy.max(at) + *needs.lock().unwrap();
                                sleep(busy.saturating_duration_since(Instant::now()));
                                inside.push_back(ack);
                                *keeps.lock().unwrap()
                            }
                            Err(RecvTimeoutError::Timeout) => 0,
                            Err(RecvTimeoutError::Disconnected) => return,
                        };
                        for ack in inside.drain(..inside.len().saturating_sub(left)) {
                            waiting.lock().unwrap().0 -= 1;
                            order.send(ack).ok();
                        }
                    }
                }
            };
            spawn(move || show.run());
            spawn(link);
            spawn(answers);
            (Self { pc, way, bits, stuck, needs, keeps, waiting, came, delay, log }, order)
        }

        /// It has seen the page long enough for it to be sharp.
        fn reading(tiny: Option<usize>, bits: f64) -> (Self, Page, std::sync::mpsc::Sender<Order>) {
            let page = Page::new(tiny);
            let pc = Pc { page: Some(page.clone()), ..Pc::default() };
            let (viewer, order) = Self::of(pc, true, Some(bits));
            sleep(ms(1500));
            (viewer, page, order)
        }

        fn opened(&self) -> Vec<(u32, u32)> {
            self.pc.opened.lock().unwrap().clone()
        }
    }

    /// The pushes among them, and the rest.
    fn pushes(made: &[Kind]) -> (usize, Vec<Kind>) {
        let rest: Vec<_> = made.iter().copied().filter(|kind| *kind != Push).collect();
        (made.len() - rest.len(), rest)
    }

    #[test]
    fn pushes_end_with_the_answer_to_the_change_and_move_nothing_else() {
        let (_viewer, page, order) = Viewer::reading(Some(80), 50e6);
        // Without pushes, as it was before.
        let (_other, plain, other_order) = Viewer::reading(None, 50e6);
        // The first picture has its answer before anything else may go out.
        for page in [&page, &plain] {
            assert_eq!(page.kinds(), [Key, Better, Better, Better, Better, Better]);
        }
        // As if something was scrolled, slower than pushes come.
        for _ in 0..5 {
            page.change(3000);
            plain.change(3000);
            sleep(ms(40));
        }
        sleep(ms(1500));
        let after = |all: &[(Kind, Instant)], wanted: Kind| -> Vec<u128> {
            let start = all.iter().rev().find(|(kind, _)| *kind == New).unwrap().1;
            let all = all.iter().filter(|(kind, at)| *kind == wanted && *at > start);
            all.map(|(_, at)| at.duration_since(start).as_millis()).collect()
        };
        let (made, plain) = (page.made(), plain.made());
        // The answer comes after 40 ms, so there is one push, or two when the PC is busy.
        let pushes = after(&made, Push);
        assert!((1..=2).contains(&pushes.len()) && (25..65).contains(&pushes[0]), "{pushes:?}");
        let (with, without) = (after(&made, Better), after(&plain, Better));
        assert_eq!((with.len(), without.len()), (5, 5));
        assert!(with.iter().zip(&without).all(|(a, b)| a.abs_diff(*b) < 40), "{with:?} {without:?}");
        drop((order, other_order));
    }

    #[test]
    fn a_decoder_that_keeps_pictures_gets_three_pushes() {
        let (viewer, page, order) = Viewer::reading(Some(80), 50e6);
        *viewer.keeps.lock().unwrap() = 3;
        // Also after many changes, when its ways are known.
        for _ in 0..8 {
            page.made();
            page.change(3000);
            sleep(ms(900));
            let made = page.made();
            let kinds: Vec<_> = made.iter().map(|(kind, _)| *kind).collect();
            assert_eq!(kinds[..5], [New, Push, Push, Push, Better]);
            assert!(!kinds[5..].contains(&Push), "{kinds:?}");
            let at: Vec<_> = made[1..4].iter().map(|(_, at)| at.duration_since(made[0].1).as_millis()).collect();
            assert!(at.iter().zip([25, 50, 75]).all(|(at, wanted)| (wanted..wanted + 40).contains(at)), "{at:?}");
        }
        drop(order);
    }

    #[test]
    fn a_film_is_not_pushed_until_it_ends() {
        let (viewer, page, order) = Viewer::reading(Some(80), 50e6);
        *viewer.keeps.lock().unwrap() = 2;
        page.made();
        for _ in 0..60 {
            page.change(3000);
            sleep(ms(35));
        }
        sleep(ms(1000));
        let made = page.kinds();
        let last = made.iter().rposition(|kind| *kind == New).unwrap();
        // Nobody knows at first that it is one, and a busy PC may show it unevenly.
        assert!(pushes(&made[..last]).0 < 30, "{made:?}");
        assert!((2..=3).contains(&pushes(&made[last..]).0), "{made:?}");
        drop(order);
    }

    #[test]
    fn something_new_in_place_of_a_push_counts_as_new() {
        let (viewer, page, order) = Viewer::reading(Some(80), 50e6);
        page.made();
        page.0.lock().unwrap().surprise = Some(200);
        let came = Instant::now();
        page.change(3000);
        sleep(ms(20));
        // What this click does is seen at the moment of the first push.
        viewer.delay.handed(came, Instant::now(), nodedesk_screen::now());
        sleep(ms(1500));
        let (count, rest) = pushes(&page.kinds());
        assert!((1..=2).contains(&count), "{count}");
        assert_eq!(rest, [New, New, Better, Better, Better, Better, Better]);
        let way = *viewer.way.lock().unwrap();
        let line = viewer.delay.line(true, way, 0, (0, 0), Instant::now());
        assert!(line.as_ref().is_some_and(|line| line.starts_with("1 clicks and keys")), "{line:?}");
        drop(order);
    }

    #[test]
    fn a_push_that_comes_out_large_is_the_last_one() {
        let (viewer, page, order) = Viewer::reading(Some(SHARP_ENOUGH), 50e6);
        // It would get more small ones.
        *viewer.keeps.lock().unwrap() = 3;
        page.made();
        page.change(3000);
        sleep(ms(1200));
        let kinds = page.kinds();
        assert_eq!(kinds[..3], [New, Push, Better]);
        assert_eq!(pushes(&kinds).0, 1, "{kinds:?}");
        drop(order);
    }

    #[test]
    fn whoever_cannot_take_a_push_gets_none() {
        // Nobody answers the first picture, so nobody knows the link yet.
        let silent = Page::new(Some(80));
        let (viewer, order) = Viewer::of(Pc { page: Some(silent.clone()), ..Pc::default() }, true, Some(50e6));
        *viewer.stuck.lock().unwrap() = true;
        // The network stops for a moment.
        let (stopped, still, other) = Viewer::reading(Some(80), 50e6);
        // Somebody goes to another app.
        let (_away, left, gone) = Viewer::reading(Some(80), 50e6);
        assert_eq!(silent.kinds(), [Key]);
        still.made();
        left.made();
        *stopped.stuck.lock().unwrap() = true;
        still.change(3000);
        left.change(3000);
        sleep(ms(15));
        gone.send(Order::Pause(true)).unwrap();
        sleep(ms(1000));
        // One picture is on its way and one push waits behind it.
        assert_eq!(still.kinds(), [New, Push]);
        assert_eq!(left.kinds(), [New]);
        // Whoever comes back gets a key picture, and that is new.
        gone.send(Order::Pause(false)).unwrap();
        sleep(ms(300));
        assert_eq!(left.kinds()[..2], [Key, Push]);
        drop((order, other, gone));
    }

    #[test]
    fn pushes_do_not_pile_up_in_a_slow_decoder() {
        // Something small moves all the time, and the decoder has time for one picture until it moves again.
        let (viewer, page, order) = Viewer::reading(Some(80), 50e6);
        *viewer.needs.lock().unwrap() = ms(80);
        viewer.waiting.lock().unwrap().1 = 0;
        for _ in 0..50 {
            page.change(3000);
            sleep(ms(100));
        }
        let most = viewer.waiting.lock().unwrap().1;
        println!("at most {most} pictures wait");
        assert!(most <= 10, "{most} pictures wait");
        // Then it stands still. Its answers come so late that it is mostly unclear whether it keeps pictures, and then the
        // last change gets all pushes. If a slow PC shows that it keeps none, one is enough.
        sleep(ms(1000));
        page.made();
        page.change(3000);
        sleep(ms(1000));
        let kinds = page.kinds();
        assert_eq!(kinds[0], New);
        assert!([1, 3].contains(&pushes(&kinds).0), "{kinds:?}");
        drop(order);
    }

    #[test]
    fn pushes_do_not_pile_up_while_a_distant_network_stands_still() {
        let page = Page::new(Some(80));
        let (way, pc) = (Way { direct: true, trip: ms(285) }, Pc { page: Some(page.clone()), ..Pc::default() });
        let (viewer, order) = Viewer::over(way, pc, Some(50e6));
        // First something that shows how much the link carries.
        for _ in 0..300 {
            page.change(12_000);
            sleep(ms(17));
        }
        sleep(ms(1000));
        viewer.waiting.lock().unwrap().1 = 0;
        for n in 0..50 {
            // Everything that is sent now arrives together after three seconds.
            *viewer.needs.lock().unwrap() = if n == 20 { ms(3000) } else { Duration::ZERO };
            if n == 35 {
                // Then the pacer begins again.
                order.send(Order::NeedKey).unwrap();
            }
            page.change(3000);
            sleep(ms(100));
        }
        let most = viewer.waiting.lock().unwrap().1;
        println!("at most {most} pictures wait");
        // With more than 50 a phone with 2.0.0-preview.10 thinks that its decoder is broken.
        assert!(most <= 50, "{most} pictures wait");
        drop(order);
    }

    #[test]
    fn a_click_right_after_a_change_is_not_slower_on_a_slow_link() {
        // As large as the largest that a real encoder made of a sharp page.
        let all = [Some(300), None].map(|tiny| Viewer::reading(tiny, 500e3));
        let mut took = [vec![], vec![]];
        for round in 0..12 {
            for (_, page, _) in &all {
                page.change(6000);
            }
            // At different moments between the pushes.
            sleep(ms(100 + round * 9));
            for (viewer, page, _) in &all {
                viewer.came.lock().unwrap().clear();
                page.change(2001);
            }
            let clicked = Instant::now();
            sleep(ms(900));
            for ((viewer, ..), took) in all.iter().zip(&mut took) {
                let came = viewer.came.lock().unwrap();
                let (_, at) = came.iter().find(|(size, _)| *size == 2001).expect("a new picture");
                took.push(at.duration_since(clicked).as_millis());
            }
        }
        let [with, without] = took.map(|mut all| { all.sort_unstable(); all });
        println!("with pushes {with:?}, without {without:?}");
        assert!(with[6] <= without[6] + 15, "{with:?} {without:?}");
    }

    /// A decoder in a time of its own. It needs `needs` for every picture and gives out all but the last `keeps`.
    /// Something changes a few times with pauses and then every 100 ms, and gets its pushes as in `Run`. Returns how
    /// many each of the last changes got, and the longest time until one of them was decoded.
    fn moving(needs: u64, keeps: usize, trip: u64) -> (Vec<u32>, u64) {
        let begun = Instant::now();
        let mut decoder = Decoder::new(begun);
        // What was sent and is not decoded yet, what stays inside, and when the last answer left.
        let (mut coming, mut inside, mut free) = (VecDeque::<(u32, u64)>::new(), VecDeque::new(), 0);
        let mut answers = VecDeque::<(u32, u64)>::new();
        let (mut last, mut changed, mut pushed) = (0u32, (0u32, 0u64), 0);
        let (mut counts, mut worst) = (vec![], 0);
        for time in 0..6_000 {
            let now = begun + ms(time);
            while let Some((id, _)) = coming.pop_front_if(|(_, at)| (*at).max(free) + needs <= time) {
                free = time;
                inside.push_back(id);
                while inside.len() > keeps {
                    answers.extend(inside.pop_front().map(|id| (id, time + trip / 2)));
                }
            }
            // Like the phone, which answers for all of them when nothing moves.
            if coming.is_empty() && time >= free + 60 {
                answers.extend(inside.drain(..).map(|id| (id, time + trip / 2)));
            }
            while let Some((id, _)) = answers.pop_front_if(|(_, at)| *at <= time) {
                decoder.answered((last - id) as usize, ms(trip), now);
                if time > 5_000 && id == changed.0 {
                    worst = worst.max(time - changed.1);
                }
            }
            let late = decoder.look(ms(trip), now);
            let new = time % if time < 2_500 { 500 } else { 100 } == 0;
            if new {
                counts.push(pushed);
                (changed, pushed) = ((last + 1, time), 0);
            } else if !late && pushed < decoder.pushes(now) && time - changed.1 >= 25 * (u64::from(pushed) + 1) {
                pushed += 1;
            } else {
                continue;
            }
            last += 1;
            decoder.sent(new, now);
            coming.push_back((last, time + trip / 2));
        }
        (counts.split_off(counts.len() - 10), worst)
    }

    #[test]
    fn a_decoder_gets_as_many_pushes_as_it_needs() {
        for trip in [10, 120] {
            // Quick ones that keep pictures need them to show a change before the next one comes.
            for keeps in [2, 3] {
                let (counts, _) = moving(5, keeps, trip);
                assert!(counts.iter().all(|count| *count as usize >= keeps), "keeps {keeps}, {trip} ms: {counts:?}");
            }
            // Slow ones would still be busy with pushes when the next change comes.
            for keeps in [0, 1] {
                let (counts, worst) = moving(40, keeps, trip);
                assert!(counts.iter().all(|count| *count <= 1), "keeps {keeps}, {trip} ms: {counts:?}");
                assert!(worst <= trip + 90, "keeps {keeps}, {trip} ms: {worst} ms");
            }
        }
        // At home the answer comes before the first push.
        assert_eq!(moving(5, 0, 10).0, [0; 10]);
    }

    #[test]
    fn an_answer_for_a_picture_that_is_kept_does_not_end_the_pushes() {
        let begun = Instant::now();
        let (at, trip) = (|n| begun + ms(n), ms(100));
        let mut decoder = Decoder::new(begun);
        decoder.sent(true, at(1000));
        // It was there after 50 ms, stayed inside, and the phone answered 60 ms later.
        decoder.answered(0, trip, at(1161));
        assert_eq!(decoder.pushes(at(1161)), PUSHES);
        decoder.sent(false, at(1162));
        // This one lets the change out, and is kept itself.
        decoder.sent(false, at(1187));
        decoder.answered(1, trip, at(1290));
        assert_eq!(decoder.pushes(at(1290)), 0);
        // Everything new begins again.
        decoder.sent(true, at(1300));
        assert_eq!(decoder.pushes(at(1300)), PUSHES);
        // An answer to something older says nothing about it, and neither does one to nothing at all.
        decoder.answered(1, trip, at(1301));
        decoder.answered(7, trip, at(1302));
        decoder.answered(usize::MAX, trip, at(1303));
        assert_eq!(decoder.pushes(at(1303)), PUSHES);
    }

    #[test]
    fn only_a_quick_link_gets_more_pictures_than_usual() {
        let fps = |quality, asked| bounds(quality, false, (1920, 1200), asked).2;
        assert_eq!([fps(Quality::Auto, 120), fps(Quality::Auto, 60), fps(Quality::Auto, 240)], [120, 60, 120]);
        assert_eq!([fps(Quality::Sharp, 120), fps(Quality::Saver, 120)], [60, 24]);
        // A rate that swings a little does not change it all the time.
        let mut now = false;
        let turns = [4, 11, 12, 9, 11, 7, 11, 16].map(|megabits| {
            now = quick(now, megabits * 1_000_000);
            now
        });
        assert_eq!(turns, [false, false, true, true, true, false, false, true]);
    }

    #[test]
    fn a_link_that_swings_changes_the_size_seldom() {
        // Ten seconds slow, ten seconds quick, and so on. In the time of the pacer, so nobody has to wait.
        let way = Way { direct: true, trip: ms(40) };
        let (mut pacer, mut fit) = (Pacer::new(way, MIN, 16_000_000, 60), Fit::default());
        let (mut flying, mut free, mut turned) = (std::collections::VecDeque::new(), Duration::ZERO, vec![]);
        for n in 0..60_000 {
            let now = ms(n);
            while let Some((id, pace, _)) = flying.pop_front_if(|(_, _, at)| *at <= now) {
                pacer.answered(id, way, pace, now);
            }
            if pacer.wait(now) == Some(Duration::ZERO) {
                let bytes = (pacer.rate() / 8 / 60).max(6_000);
                let bits = if n / 10_000 % 2 == 0 { 0.7e6 } else { 3e6 };
                let time = Duration::from_secs_f64(f64::from(bytes) * 8.0 / bits);
                pacer.sent(n as u32, bytes as usize, now);
                free = free.max(now) + time;
                flying.push_back((n as u32, Pace { bytes, time }, free + way.trip));
            }
            if n % 500 == 0 && fit.turns(pacer.rate(), pacer.proven(), now) {
                turned.push(now);
            }
        }
        assert!((1..=2).contains(&turned.len()), "{turned:?}");
        assert!(turned[0] < ms(10_000) && turned.windows(2).all(|t| t[1] - t[0] >= CALM), "{turned:?}");
    }

    #[test]
    fn a_picture_that_became_small_again_stays_small_for_longer() {
        let (mut fit, mut turned) = (Fit::default(), vec![]);
        // Half a minute slow, a minute quick, and so on for half an hour.
        for n in 0..3600 {
            let rate = if n / 2 % 90 < 30 { SLOW / 2 } else { QUICK * 3 / 2 };
            if fit.turns(rate, true, ms(n * 500)) {
                turned.push(n / 2);
            }
        }
        let small: Vec<_> = turned.chunks(2).filter(|pair| pair.len() == 2).map(|pair| pair[1] - pair[0]).collect();
        assert!(turned.len() <= 9 && small[0] < 60 && small.windows(2).all(|two| two[1] > two[0]), "{turned:?}");
    }

    #[test]
    fn a_forwarded_connection_that_becomes_direct_opens_the_screen_once() {
        let (viewer, order) = Viewer::new(false, None);
        // Longer than a link has to be slow. It may well be, but nothing has shown it.
        sleep(SLOW_FOR + Duration::from_secs(2));
        assert_eq!(viewer.opened(), [(1920, 1200)]);
        *viewer.way.lock().unwrap() = Way { direct: true, trip: Duration::from_millis(5) };
        *viewer.bits.lock().unwrap() = Some(50e6);
        sleep(Duration::from_secs(2));
        assert_eq!(viewer.opened(), [(1920, 1200)]);
        assert!(viewer.log.lock().unwrap()[0].contains("forwarded"), "{:?}", viewer.log);
        drop(order);
    }

    #[test]
    fn a_link_that_is_known_to_be_slow_gets_a_smaller_picture() {
        let (viewer, order) = Viewer::new(false, Some(400e3));
        let begun = Instant::now();
        while viewer.opened().len() < 2 && begun.elapsed() < Duration::from_secs(15) {
            sleep(Duration::from_millis(50));
        }
        assert_eq!(viewer.opened(), [(1920, 1200), (1280, 800)]);
        assert!(begun.elapsed() > SLOW_FOR, "{:?}", begun.elapsed());
        assert!(viewer.log.lock().unwrap()[1].contains("again because of the speed"), "{:?}", viewer.log);
        // Another size of the viewer changes nothing about that.
        order.send(Order::Size(2000, 2000)).unwrap();
        sleep(Duration::from_millis(500));
        assert_eq!(viewer.opened().len(), 2);
        drop(order);
    }
}
