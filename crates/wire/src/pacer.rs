//! Decides when the host may send its next picture and what the link can carry.
//!
//! The newest picture always wins: the host reads the screen only when the
//! link has room, so an old picture never waits in a queue. Every picture that
//! arrived is answered by the viewer. Answers that come later than usual mean
//! that something queues, so the host pauses. That alone is normal on a mobile
//! network and says nothing about its speed, which shows in how fast the
//! pictures came in at the viewer: its [`Pace`].

use crate::{Pace, Way};
use std::collections::VecDeque;
use std::time::Duration;

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// How long an answer counts when the normal answer time is worked out.
const MEMORY: Duration = ms(10_000);
/// Pictures that wait this long show that too much was sent.
const CROWDED: Duration = ms(90);
/// Pictures that wait less than this show that there is room for more.
const RELAXED: Duration = ms(35);
/// How often the rate may grow.
const LOOK: Duration = ms(500);
/// How long the speed of a full link is remembered.
const CEILING: Duration = ms(8_000);
/// A viewer needs less time than this to decode and show a picture.
const SHOWING: Duration = ms(150);
/// This much may be sent ahead of its time, so that a small change can follow a large one.
const AHEAD: Duration = ms(40);
/// What came in longer ago than this says nothing about the speed now.
const RECENT: Duration = ms(3_000);
/// The speed is worked out from at least this much, ...
const PROOF: Pace = Pace { bytes: 12_000, time: ms(30) };
/// ... and from more than that if it is there.
const PLENTY: Duration = ms(150);
/// About what a small change needs. A slow link gets fewer pictures.
const LEAST: f64 = 48_000.0;
/// A link that carries this many times the rate is a much faster one.
const MUCH: f64 = 1.8;
/// After this many late answers in a row the way itself is longer than before.
const LONGER: u32 = 8;
/// The speed of a link counts as measured after this many looks in a row. A connection that has just begun
/// is slower for a moment than it is going to be.
const LOOKS: u32 = 2;
/// Never more pictures on their way than this.
const MOST: usize = 24;

struct Sent {
    id: u32,
    at: Duration,
    bytes: usize,
    /// The encoder would have used more if it had been allowed to.
    full: bool,
}

struct Answer {
    at: Duration,
    /// How long it took, without the time that the picture was coming in.
    rest: Duration,
    /// The time that single packets needed to the viewer and back.
    trip: Duration,
    pace: Pace,
}

/// Bits per second to begin with. A short way is probably a fast one, and
/// public forwarding servers pass on about half a megabit per second.
fn first_guess(way: Way) -> f64 {
    if way.direct {
        (160e3 / way.trip.as_secs_f64().max(0.001)).clamp(1.5e6, 8e6)
    } else {
        500e3
    }
}

pub struct Pacer {
    /// Bits per second for this link.
    rate: f64,
    min: f64,
    max: f64,
    interval: Duration,
    flying: VecDeque<Sent>,
    /// The link has room again at this time, if the rate is right.
    ready_at: Duration,
    /// The answers of the last seconds.
    answers: VecDeque<Answer>,
    way: Way,
    /// What the link carried when it was full, and when that was.
    ceiling: Option<(f64, Duration)>,
    /// Pictures sent before this say nothing about the present rate.
    reduced_at: Duration,
    /// Send nothing more until the queue is gone.
    drain: bool,
    looked_at: Duration,
    /// Since the last look: the shortest wait of a picture, whether one was full, and the bytes of all.
    queue: Duration,
    full: bool,
    bytes: usize,
    /// Since the last look: the most that a whole picture proved, in bits per second.
    quick: f64,
    /// The shortest trip since this way is used. Our own queue makes the later ones longer.
    base: Duration,
    /// When a picture last went out while no other was on its way.
    alone_at: Duration,
    /// Late answers in a row that were not the fault of the rate.
    late: u32,
    /// This many pictures may be on their way before the viewer falls behind.
    most: usize,
    /// The looks in a row at which pictures came in no quicker than `rate` says. Before the first one it is a guess.
    measured: u32,
}

impl Pacer {
    /// The rates are in bits per second.
    pub fn new(way: Way, min: u32, max: u32, fps: u32) -> Self {
        Self {
            rate: first_guess(way).clamp(f64::from(min), f64::from(max)),
            min: f64::from(min),
            max: f64::from(max),
            interval: Duration::from_secs(1) / fps.max(1),
            flying: VecDeque::new(),
            ready_at: Duration::ZERO,
            answers: VecDeque::new(),
            way,
            ceiling: None,
            reduced_at: Duration::ZERO,
            drain: false,
            looked_at: Duration::ZERO,
            queue: Duration::MAX,
            full: false,
            bytes: 0,
            quick: 0.0,
            base: Duration::MAX,
            alone_at: Duration::ZERO,
            late: 0,
            most: MOST,
            measured: 0,
        }
    }

    /// What this link is trusted to carry, in bits per second.
    pub fn rate(&self) -> u32 {
        self.rate as u32
    }

    /// Whether the pictures have shown that the link carries about [`Self::rate`] and not much more. Until then
    /// that is only a guess, and a link that seems slow may be a fast one.
    pub fn proven(&self) -> bool {
        self.measured >= LOOKS
    }

    pub fn set_range(&mut self, min: u32, max: u32) {
        (self.min, self.max) = (f64::from(min), f64::from(max.max(min)));
        self.rate = self.rate.clamp(self.min, self.max);
    }

    pub fn set_fps(&mut self, fps: u32) {
        self.interval = Duration::from_secs(1) / fps.max(1);
    }

    /// Pictures sent and not yet answered.
    pub fn flying(&self) -> usize {
        self.flying.len()
    }

    /// How long the next picture has to wait. `None` means until the viewer answers.
    pub fn wait(&self, now: Duration) -> Option<Duration> {
        if self.flying.is_empty() {
            return Some(Duration::ZERO);
        }
        if self.drain || self.flying.len() >= self.limit() {
            return None;
        }
        // Is the way longer than it was, or does our own queue never end? Only a picture that is alone on its way tells.
        if now.saturating_sub(self.alone_at) > MEMORY && self.normal() > self.base.saturating_add(ms(60)) {
            return None;
        }
        // At the highest rate the link is not what limits the pictures.
        let early = if self.rate < self.max { self.ready_at } else { Duration::ZERO };
        Some(early.saturating_sub(now + AHEAD))
    }

    pub fn sent(&mut self, id: u32, bytes: usize, now: Duration) {
        let full = bytes as f64 * 8.0 > self.share() * 0.6;
        if self.flying.is_empty() {
            self.alone_at = now;
        }
        self.flying.push_back(Sent { id, at: now, bytes, full });
        // What was sent above the rate is not held against the next pictures for long.
        self.ready_at = self.ready_at.clamp(now, now + ms(300)) + self.time(bytes);
    }

    /// The viewer showed picture `id` and everything before it, which came in at this pace.
    pub fn answered(&mut self, id: u32, way: Way, pace: Pace, now: Duration) {
        if way.direct != self.way.direct {
            // Nothing known about the one way counts for the other, nor do the pictures that went there.
            self.restart();
            self.forget();
            self.measured = 0;
            let guess = first_guess(way);
            self.rate = if way.direct { self.rate.max(guess) } else { self.rate.min(guess) }.clamp(self.min, self.max);
            self.look_again(now);
        }
        self.way = way;
        let mut newest = None;
        while self.flying.front().is_some_and(|s| s.id <= id) {
            newest = self.flying.pop_front();
            self.full |= newest.as_ref().is_some_and(|s| s.full);
            self.bytes += newest.as_ref().map_or(0, |s| s.bytes);
        }
        let Some(newest) = newest else { return };
        while self.answers.front().is_some_and(|a| a.at + MEMORY < now) {
            self.answers.pop_front();
        }
        // The last picture on its way keeps the viewer busy while the next one is made.
        self.drain &= self.flying.len() > 1;
        if !way.trip.is_zero() {
            self.base = self.base.min(way.trip);
        }
        let took = now.saturating_sub(newest.at);
        if newest.bytes >= PROOF.bytes as usize {
            self.quick = self.quick.max(newest.bytes as f64 * 8.0 / took.as_secs_f64().max(0.001));
        }
        let own = if pace.bytes > 0 {
            pace.time.mul_f64(newest.bytes as f64 / f64::from(pace.bytes))
        } else {
            self.time(newest.bytes)
        };
        let apart = now.saturating_sub(self.answers.back().map_or(Duration::ZERO, |a| a.at));
        self.answers.push_back(Answer { at: now, rest: took.saturating_sub(own), trip: way.trip, pace });

        // A large picture takes longer to arrive without any queue building up.
        let queue = took.saturating_sub(self.normal() + self.time(newest.bytes).min(own));
        self.queue = self.queue.min(queue);
        if newest.at < self.reduced_at {
            return;
        }
        let carried = self.carried();
        if queue > CROWDED {
            if let Some(carried) = carried.filter(|c| *c < self.rate) {
                self.drain = self.flying.len() > 1;
                self.measured = self.measured.saturating_add(1);
                self.reduce(carried, carried * 0.9, now);
                self.look_again(now);
                return;
            }
            // When a network stops for a moment, the answers after it come all at once.
            self.late += u32::from(apart > self.interval * 3 / 2);
            if self.late > LONGER {
                // From Wi-Fi to a mobile network, for example.
                self.forget();
            } else if self.late > 1 && !self.drain {
                self.most = (self.limit() / 2).max(2);
            }
            self.drain = self.flying.len() > 1;
            return;
        }
        self.late = 0;
        if now.saturating_sub(self.looked_at) < LOOK {
            return;
        }
        let seen = carried.unwrap_or(0.0).max(self.quick);
        if seen > self.rate * MUCH {
            self.measured = 0;
        } else if carried.is_some() {
            self.measured = self.measured.saturating_add(1);
        }
        // Many small pictures can use up the rate just as well.
        self.full |= self.time(self.bytes) > now.saturating_sub(self.looked_at) / 2;
        if self.queue < RELAXED {
            self.grow(carried, now);
            self.most = (self.most + 1).min(MOST);
        } else if let Some(carried) = carried.filter(|c| *c < self.rate * 1.1) {
            self.reduce(carried, (carried * 0.9).min(self.rate * 0.88), now);
        }
        self.look_again(now);
    }

    /// The stream restarted, for example on another screen.
    pub fn restart(&mut self) {
        self.flying.clear();
        self.drain = false;
    }

    /// The bits one picture may have when something moves all the time.
    fn share(&self) -> f64 {
        (self.rate * self.interval.as_secs_f64()).max(LEAST)
    }

    /// How long the link is busy with this much data, if the rate is right.
    fn time(&self, bytes: usize) -> Duration {
        Duration::from_secs_f64(bytes as f64 * 8.0 / self.rate)
    }

    /// The answer time for a tiny picture when nothing queues.
    fn normal(&self) -> Duration {
        let trip = self.answers.iter().map(|a| a.trip).min().unwrap_or(self.way.trip);
        let rest = self.answers.iter().map(|a| a.rest).min().unwrap_or(Duration::MAX);
        rest.clamp(trip.min(self.base), trip + SHOWING)
    }

    /// Enough to keep a distant viewer moving, few enough that nothing queues.
    fn limit(&self) -> usize {
        if self.answers.is_empty() {
            // The first picture shows what this link is like.
            return 1;
        }
        let apart = (self.share() / self.rate).max(self.interval.as_secs_f64());
        (((self.normal() + AHEAD).as_secs_f64() / apart).ceil() as usize + 1).clamp(2, self.most)
    }

    /// The bits per second at which the last pictures came in. `None` if that was too little to say.
    fn carried(&self) -> Option<f64> {
        let now = self.answers.back()?.at;
        let mut sum = Pace::default();
        for a in self.answers.iter().rev().take_while(|a| a.at + RECENT > now) {
            sum = sum.and(a.pace);
            if sum.bytes >= PROOF.bytes && sum.time >= PLENTY {
                break;
            }
        }
        let proof = sum.bytes >= PROOF.bytes && sum.time >= PROOF.time;
        proof.then(|| f64::from(sum.bytes) * 8.0 / sum.time.as_secs_f64())
    }

    fn grow(&mut self, carried: Option<f64>, now: Duration) {
        let ceiling = self.ceiling.filter(|(_, at)| *at + CEILING > now).map(|(carried, _)| carried);
        let proven = carried.unwrap_or(0.0).max(self.quick);
        let step = if proven > self.rate * MUCH && proven > ceiling.unwrap_or(0.0) * 1.3 {
            1.5
        } else if !self.full {
            // Growing without a need would prove nothing.
            1.0
        } else if ceiling.is_some_and(|c| self.rate > c * 0.85) {
            1.03
        } else {
            1.2
        };
        self.rate = (self.rate * step).min(self.max);
    }

    fn reduce(&mut self, carried: f64, rate: f64, now: Duration) {
        self.ceiling = Some((carried, now));
        self.rate = rate.max(self.min);
        self.reduced_at = now;
        self.late = 0;
    }

    fn forget(&mut self) {
        self.answers.clear();
        self.ceiling = None;
        self.base = Duration::MAX;
        self.late = 0;
        self.most = MOST;
    }

    fn look_again(&mut self, now: Duration) {
        (self.looked_at, self.queue, self.full, self.bytes, self.quick) = (now, Duration::MAX, false, 0, 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::{tests::Receiver, Window};

    const FPS: u32 = 60;

    /// A link and a screen in milliseconds since the start.
    struct World {
        /// To the viewer and back.
        trip: fn(u64) -> u64,
        bits: fn(u64) -> f64,
        /// The bytes for the change at this moment, in the best and in the worst quality. 0 is no change.
        change: fn(u64) -> (usize, usize),
        /// How long the viewer needs to show one picture.
        show: u64,
    }

    const WORLD: World = World { trip: |_| 60, bits: |_| 30e6, change: VIDEO, show: 0 };

    struct Seen {
        pictures: Vec<(u64, u64, usize)>,
    }

    impl Seen {
        /// The longest time a picture sent within these seconds needed.
        fn worst(&self, seconds: std::ops::Range<u64>) -> u64 {
            self.within(seconds).map(|p| p.1).max().unwrap()
        }

        fn within(&self, s: std::ops::Range<u64>) -> impl Iterator<Item = &(u64, u64, usize)> {
            self.pictures.iter().filter(move |p| (s.start * 1000..s.end * 1000).contains(&p.0))
        }
    }

    fn run(pacer: &mut Pacer, world: &World, seconds: std::ops::Range<u64>) -> Seen {
        run_beside(pacer, None, world, seconds)
    }

    /// The same while a file without an end uses the link too.
    fn run_beside(
        pacer: &mut Pacer,
        mut file: Option<&mut File>,
        world: &World,
        seconds: std::ops::Range<u64>,
    ) -> Seen {
        let mut due: VecDeque<(f64, u32, u64, usize, Pace)> = VecDeque::new();
        let (mut free, mut id, mut next, mut wanted) = (0.0f64, seconds.start as u32 * 1000, 0, (0, 0));
        let mut room = 0.0f64;
        let mut seen = Seen { pictures: vec![] };
        // What was on its way at the end of an earlier run never arrives.
        pacer.restart();
        for t in seconds.start * 1000..seconds.end * 1000 {
            let now = ms(t);
            while due.front().is_some_and(|d| d.0 <= t as f64) {
                let (_, id, at, bytes, pace) = due.pop_front().unwrap();
                seen.pictures.push((at, t - at, bytes));
                pacer.answered(id, way((world.trip)(t)), pace, now);
            }
            // What the encoder makes of it: see `budget` in the screen crate.
            room = (room + f64::from(pacer.rate()) / 1000.0).min(f64::from(pacer.rate()) * 0.12);
            wanted = wanted.max((world.change)(t));
            if wanted.0 > 0 && t >= next && pacer.wait(now) == Some(Duration::ZERO) {
                id += 1;
                let bytes = wanted.0.min((room / 8.0) as usize).max(wanted.1);
                room -= bytes as f64 * 8.0;
                pacer.sent(id, bytes, now);
                let bits = (world.bits)(t);
                free = free.max(t as f64) + bytes as f64 * 8000.0 / bits;
                // Nothing overtakes on this link, like on a real one.
                let before = due.back().map_or(0.0, |d| d.0);
                let arrives = (free + (world.trip)(t) as f64).max(before) + world.show as f64;
                // The first packet and the longest pause tell nothing.
                let told = bytes.saturating_sub(2400);
                let pace = Pace { bytes: told as u32, time: Duration::from_secs_f64(told as f64 * 8.0 / bits) };
                due.push_back((arrives, id, t, bytes, pace));
                (wanted, next) = ((0, 0), t + 1000 / u64::from(FPS));
            }
            if let Some(file) = &mut file {
                free = file.step(t, free, world);
            }
        }
        seen
    }

    /// Nothing overtakes it once it was sent, which is the worst that a network can do to the pictures.
    struct File {
        window: Window,
        sent: u64,
        got: u64,
        other: Receiver,
    }

    impl File {
        fn new() -> Self {
            Self { window: Window::new(), sent: 0, got: 0, other: Receiver::default() }
        }

        fn step(&mut self, t: u64, free: f64, world: &World) -> f64 {
            self.got = self.other.answer(t, &mut self.window).unwrap_or(self.got);
            let mut free = free;
            while let bytes @ 1.. = self.window.room() {
                self.sent += bytes as u64;
                self.window.sent(bytes, ms(t));
                free = free.max(t as f64) + bytes as f64 * 8000.0 / (world.bits)(t);
                self.other.due.push_back((free + (world.trip)(t) as f64, self.sent));
            }
            free
        }
    }

    fn way(trip: u64) -> Way {
        Way { direct: true, trip: ms(trip) }
    }

    fn pacer(trip: u64) -> Pacer {
        Pacer::new(way(trip), 120_000, 16_000_000, FPS)
    }

    const VIDEO: fn(u64) -> (usize, usize) = |t| if t % 16 == 0 { (90_000, 5_000) } else { (0, 0) };
    const TYPING: fn(u64) -> (usize, usize) = |t| if t % 130 == 0 { (6_000, 2_000) } else { (0, 0) };
    const BLINKING: fn(u64) -> (usize, usize) = |t| if t % 530 == 0 { (400, 200) } else { (0, 0) };
    const PAGES: fn(u64) -> (usize, usize) = |t| if t % 4000 == 0 { (400_000, 72_000) } else { TYPING(t) };
    /// Mostly the normal time, and every now and then up to 170 ms more.
    const MOBILE: fn(u64) -> u64 = |t| 70 + (t / 90 * 7919 % 100).pow(3) / 6_000;

    #[test]
    fn a_fast_link_reaches_the_best_quality() {
        let mut pacer = pacer(8);
        let seen = run(&mut pacer, &World { trip: |_| 8, bits: |_| 200e6, ..WORLD }, 0..15);
        assert_eq!(pacer.rate(), 16_000_000);
        assert!(seen.worst(5..15) < 40, "{}", seen.worst(5..15));
        assert!(seen.within(5..15).count() > 550, "{}", seen.within(5..15).count());
    }

    #[test]
    fn a_slow_link_gets_fewer_pictures_and_no_growing_delay() {
        let mut pacer = pacer(110);
        let seen = run(&mut pacer, &World { trip: |_| 110, bits: |_| 700e3, ..WORLD }, 0..60);
        assert!((400_000..900_000).contains(&pacer.rate()), "{}", pacer.rate());
        assert!(seen.worst(5..60) < 420, "{}", seen.worst(5..60));
        assert!(seen.within(5..60).count() > 55 * 7, "{}", seen.within(5..60).count());
    }

    #[test]
    fn a_film_stays_fluent_beside_a_file() {
        for (trip, bits) in [
            ((|_| 110) as fn(u64) -> u64, (|_| 700e3) as fn(u64) -> f64),
            (|_| 60, |_| 4e6),
            (|_| 60, |_| 30e6),
            (|_| 8, |_| 200e6),
        ] {
            let world = World { trip, bits, ..WORLD };
            let mut alone = pacer(trip(0));
            let before = run(&mut alone, &world, 0..60);
            let (mut beside, mut file) = (pacer(trip(0)), File::new());
            let seen = run_beside(&mut beside, Some(&mut file), &world, 0..60);
            let second = |seen: &Seen| seen.within(10..60).count() / 50;
            println!(
                "{} ms, {} kbit: {} instead of {} pictures, {} instead of {} ms, {} instead of {} kbit, file {} kbit",
                trip(0), bits(0) / 1e3, second(&seen), second(&before), seen.worst(10..60), before.worst(10..60),
                beside.rate() / 1000, alone.rate() / 1000, file.got * 8 / 60_000
            );
            assert!(second(&seen) * 5 >= second(&before) * 4, "too few pictures");
            assert!(seen.worst(10..60) <= before.worst(10..60) + 80, "too late");
            assert!(beside.rate() * 4 >= alone.rate() * 3, "worse pictures");
            assert!(file.got > 500_000, "the file has to go on");
        }
    }

    #[test]
    fn a_file_is_quick_while_little_happens_on_the_screen() {
        let (mut pacer, mut file) = (pacer(60), File::new());
        let world = World { bits: |_| 8e6, change: TYPING, ..WORLD };
        let seen = run_beside(&mut pacer, Some(&mut file), &world, 0..30);
        println!("{} ms, file {} kbit", seen.worst(5..30), file.got * 8 / 30_000);
        assert!(seen.worst(5..30) < 160, "{}", seen.worst(5..30));
        assert!(file.got * 8 > 30 * 5_000_000, "{}", file.got * 8);
    }

    #[test]
    fn a_page_on_a_slow_link_takes_its_own_time_and_not_more() {
        let mut pacer = pacer(60);
        let seen = run(&mut pacer, &World { bits: |_| 350e3, change: PAGES, ..WORLD }, 0..60);
        assert!((250_000..430_000).contains(&pacer.rate()), "{}", pacer.rate());
        // The page alone needs 1650 ms, and nothing that was typed meanwhile waits behind another page.
        assert!(seen.worst(5..60) < 1900, "{}", seen.worst(5..60));
        let typed = seen.within(5..60).filter(|p| p.2 < 10_000).map(|p| p.1).max().unwrap();
        assert!(typed < 500, "{typed}");
    }

    #[test]
    fn a_viewer_that_needs_long_for_a_picture_gets_fewer_and_not_worse_ones() {
        let mut pacer = pacer(10);
        let seen = run(&mut pacer, &World { trip: |_| 10, bits: |_| 200e6, show: 45, ..WORLD }, 0..20);
        assert!(pacer.rate() >= 8_000_000, "{}", pacer.rate());
        assert!(seen.worst(3..20) < 260, "{}", seen.worst(3..20));
        assert!(seen.within(3..20).count() > 17 * 15, "{}", seen.within(3..20).count());
    }

    #[test]
    fn late_answers_on_a_quiet_screen_mean_nothing() {
        for change in [TYPING, BLINKING] {
            let mut pacer = pacer(70);
            let before = pacer.rate();
            run(&mut pacer, &World { trip: MOBILE, bits: |_| 12e6, change, show: 0 }, 0..60);
            assert!(pacer.rate() >= before, "{} to {}", before, pacer.rate());
        }
    }

    #[test]
    fn a_link_that_stops_for_a_moment_is_as_good_as_before() {
        let mut pacer = pacer(60);
        run(&mut pacer, &WORLD, 0..10);
        let before = pacer.rate();
        // Nothing arrives from 11.0 to 13.0.
        let trip = |t: u64| if (11_000..13_000).contains(&t) { 13_060 - t } else { 60 };
        run(&mut pacer, &World { trip, ..WORLD }, 10..16);
        assert!(pacer.rate() > before / 2, "{} to {}", before, pacer.rate());
    }

    #[test]
    fn a_link_that_recovers_is_used_again() {
        let mut pacer = pacer(60);
        let bits = |t: u64| if (10_000..25_000).contains(&t) { 600e3 } else { 30e6 };
        let seen = run(&mut pacer, &World { bits, ..WORLD }, 0..45);
        // What was on its way needs a while.
        assert!(seen.worst(14..25) < 420, "{}", seen.worst(14..25));
        assert!(pacer.rate() > 10_000_000, "{}", pacer.rate());
    }

    #[test]
    fn small_pictures_find_out_that_a_link_recovered() {
        let mut pacer = pacer(60);
        let bits = |t: u64| if t < 15_000 { 300e3 } else { 20e6 };
        // A film in a small window. None of its pictures says much about the link.
        let change = |t: u64| if t.is_multiple_of(33) { (9_000, 400) } else { (0, 0) };
        run(&mut pacer, &World { bits, change, ..WORLD }, 0..15);
        assert!(pacer.rate() < 400_000, "{}", pacer.rate());
        run(&mut pacer, &World { bits, change, ..WORLD }, 15..30);
        assert!(pacer.rate() > 2_000_000, "{}", pacer.rate());
    }

    #[test]
    fn a_longer_way_is_not_mistaken_for_a_full_link() {
        let mut pacer = pacer(6);
        // From the home network to a mobile one.
        let trip = |t: u64| if t < 20_000 { 6 } else { 280 };
        let seen = run(&mut pacer, &World { trip, bits: |_| 100e6, ..WORLD }, 0..50);
        assert!(pacer.rate() > 10_000_000, "{}", pacer.rate());
        assert!(seen.within(35..50).count() > 15 * 40, "{}", seen.within(35..50).count());
    }

    #[test]
    fn waits_when_nothing_is_answered_and_goes_on_after() {
        let mut pacer = pacer(20);
        let mut id = 0;
        while pacer.wait(ms(id * 1000)) == Some(Duration::ZERO) {
            id += 1;
            pacer.sent(id as u32, 1000, ms(id * 1000));
        }
        assert!(id < 25);
        assert_eq!(pacer.wait(ms(900_000)), None);
        // One answer covers every earlier picture. Unknown and repeated answers are harmless.
        let mut answer = |id, at| {
            pacer.answered(id, way(20), Pace::default(), ms(at));
            (pacer.flying(), pacer.wait(ms(at)))
        };
        for (id, at) in [(id as u32, 900_000), (id as u32, 900_001), (9999, 900_002), (0, 900_003)] {
            assert_eq!(answer(id, at), (0, Some(Duration::ZERO)));
        }
    }

    /// What it knows about a forwarded link after pictures of `bytes`, five in a second, that came in at `bits`.
    fn forwarded(bytes: u32, bits: f64, seconds: u64) -> Pacer {
        let far = Way { direct: false, trip: ms(80) };
        let mut pacer = Pacer::new(far, 120_000, 16_000_000, FPS);
        for n in 1..=seconds * 5 {
            let time = Duration::from_secs_f64(f64::from(bytes) * 8.0 / bits);
            pacer.sent(n as u32, bytes as usize, ms(n * 200));
            pacer.answered(n as u32, far, Pace { bytes, time }, ms(n * 200 + 80) + time);
        }
        pacer
    }

    #[test]
    fn a_guess_is_not_a_measurement() {
        // Nothing large enough to tell.
        let still = forwarded(300, 30e6, 10);
        assert!(!still.proven() && still.rate() == 500_000, "{}", still.rate());
        let fast = forwarded(20_000, 30e6, 1);
        assert!(!fast.proven(), "{}", fast.rate());
        assert!(forwarded(20_000, 30e6, 10).rate() > 2_000_000);
        let slow = forwarded(12_000, 600e3, 4);
        assert!(slow.proven() && slow.rate() < 900_000, "{}", slow.rate());
        // One picture alone may have come in while the connection was still beginning.
        let mut one = Pacer::new(Way { direct: false, trip: ms(80) }, 120_000, 16_000_000, FPS);
        one.sent(1, 40_000, ms(600));
        let pace = Pace { bytes: 38_000, time: ms(500) };
        one.answered(1, Way { direct: false, trip: ms(80) }, pace, ms(1200));
        assert!(!one.proven());
    }

    #[test]
    fn what_was_measured_counts_only_for_its_own_way() {
        let mut pacer = forwarded(12_000, 600e3, 4);
        assert!(pacer.proven());
        pacer.sent(100, 300, ms(9000));
        pacer.answered(100, way(5), Pace::default(), ms(9010));
        assert!(!pacer.proven() && pacer.rate() > 900_000, "{}", pacer.rate());
        // And a slow one that everybody knows as fast is found out.
        let mut pacer = self::pacer(110);
        run(&mut pacer, &World { trip: |_| 110, bits: |_| 500e3, ..WORLD }, 0..20);
        assert!(pacer.proven() && pacer.rate() < 900_000, "{}", pacer.rate());
    }

    #[test]
    fn the_range_is_respected() {
        let mut pacer = Pacer::new(way(1), 400_000, 16_000_000, 60);
        pacer.set_range(400_000, 1_500_000);
        assert_eq!(pacer.rate(), 1_500_000);
        pacer.set_range(3_000_000, 1_000_000);
        assert_eq!(pacer.rate(), 3_000_000);
    }
}
