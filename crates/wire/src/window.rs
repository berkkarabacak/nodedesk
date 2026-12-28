//! Decides how much of a file may be on its way at once.
//!
//! Pictures, sound and clicks go first, but they cannot overtake what is in the
//! network already. So a file fills only what the others leave free: the
//! receiver says how much has arrived, and when that takes longer than usual,
//! something waits somewhere, and less is sent. [`crate::pacer::Pacer`] accepts
//! longer waits than this, so where both compete, the file gives way.
//!
//! While nobody looks at a screen there is nothing to give way to. Then a file
//! may wait longer, and much more of it is on its way, see [`Window::alone`].

use std::collections::VecDeque;
use std::time::Duration;

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// A file may make everything else later by this much.
const LATER: Duration = ms(25);
/// If nobody looks. A PC that is busy answers late now and then, and that is no reason to go slower. It is also how
/// long a picture has to wait for the file at most, when somebody opens a screen in the middle of it.
const LATER_ALONE: Duration = ms(200);
/// How long an answer counts when the normal time is worked out.
const MEMORY: Duration = ms(10_000);
/// Even beside a film on a slow link a file goes on a little.
const LEAST: f64 = 2400.0;
const FIRST: f64 = 8192.0;
/// Enough for 80 megabits per second to the other side of the world. The network library holds more than that,
/// so pictures always find room in it.
const MOST: f64 = 1_048_576.0;
/// If nobody looks. An answer comes only every ten to twenty milliseconds, and a cable carries 2 MB in this time.
pub const MOST_ALONE: u32 = 8 << 20;
/// A piece never has fewer bytes than one packet, and never so many that it keeps others waiting by itself.
const PIECE: std::ops::RangeInclusive<f64> = 1200.0..=16_384.0;

pub struct Window {
    size: f64,
    sent: u64,
    got: u64,
    /// Where a piece ended, and when it was sent.
    flying: VecDeque<(u64, Duration)>,
    /// The quickest answer in the present stretch of time and in the one before.
    best: [Duration; 2],
    since: Duration,
    /// Nothing had to wait so far.
    fresh: bool,
    /// When everything up to here has arrived, it is time to look again.
    turn: u64,
    /// Since the last look: the shortest wait, and whether more would have been sent.
    wait: Duration,
    full: bool,
    alone: bool,
}

impl Window {
    #[allow(clippy::new_without_default)] // Each one belongs to one file.
    pub fn new() -> Self {
        Self {
            size: FIRST,
            sent: 0,
            got: 0,
            flying: VecDeque::new(),
            best: [Duration::MAX; 2],
            since: Duration::ZERO,
            fresh: true,
            turn: 0,
            wait: Duration::MAX,
            full: false,
            alone: false,
        }
    }

    /// Whether nobody looks at a screen at either end, so that nothing but files is on its way.
    pub fn alone(&mut self, yes: bool) {
        if self.alone && !yes {
            // Somebody has opened a screen. The answers that tell how much waits come too late for them.
            self.size *= 0.5;
        }
        self.alone = yes;
        self.size = self.size.min(self.most());
    }

    fn most(&self) -> f64 {
        if self.alone { MOST_ALONE.into() } else { MOST }
    }

    /// The next piece may have so many bytes now. Several small ones tell more than one large one.
    pub fn room(&self) -> usize {
        let room = (self.size as u64).saturating_sub(self.sent - self.got);
        room.min((self.size / 4.0).clamp(*PIECE.start(), *PIECE.end()) as u64) as usize
    }

    pub fn sent(&mut self, bytes: usize, now: Duration) {
        self.sent += bytes as u64;
        self.flying.push_back((self.sent, now));
        self.full |= self.room() == 0;
    }

    /// The other side has this much of the file, and kept the answer for `held`.
    pub fn answered(&mut self, got: u64, held: Duration, now: Duration) {
        // Never more than was sent, whatever the other side says.
        self.got = self.got.max(got.min(self.sent));
        let mut newest = None;
        while let Some((_, at)) = self.flying.pop_front_if(|(end, _)| *end <= self.got) {
            newest = Some(at);
        }
        let Some(at) = newest else { return };
        let trip = now.saturating_sub(at).saturating_sub(held);
        if now.saturating_sub(self.since) >= MEMORY {
            self.best = [Duration::MAX, self.best[0]];
            self.since = now;
            if self.alone {
                // What always waits looks like the normal time after a while. With less on its way it shows again.
                self.size *= 0.5;
            }
        }
        self.best[0] = self.best[0].min(trip);
        self.wait = self.wait.min(trip.saturating_sub(self.best[0].min(self.best[1])));
        if self.got >= self.turn {
            self.look();
        }
    }

    fn look(&mut self) {
        let later = if self.alone { LATER_ALONE } else { LATER };
        let late = self.wait.as_secs_f64() / later.as_secs_f64();
        if late > 1.0 {
            self.size *= (1.0 / late).clamp(0.5, 0.9);
            self.fresh = false;
        } else if self.full {
            self.size *= if self.fresh && self.wait < LATER / 2 { 2.0 } else { 1.0 + 0.25 * (1.0 - late) };
        }
        self.size = self.size.clamp(LEAST, self.most());
        (self.turn, self.wait, self.full) = (self.sent, Duration::MAX, false);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The other side of a pretended link. It answers when something arrives, at most every ten milliseconds.
    /// What came too early for that waits for the clock of Windows, which ticks every sixteen.
    #[derive(Default)]
    pub struct Receiver {
        /// When which part of the file arrives.
        pub due: VecDeque<(f64, u64)>,
        answered: u64,
        waits: Option<(f64, u64)>,
    }

    impl Receiver {
        /// Has to be asked for every millisecond.
        pub fn answer(&mut self, t: u64, window: &mut Window) -> Option<u64> {
            let mut new = false;
            while let Some(came) = self.due.pop_front_if(|(at, _)| *at <= t as f64) {
                (self.waits, new) = (Some(came), true);
            }
            let (came, got) = self.waits.filter(|_| t >= self.answered + 10 && (new || t.is_multiple_of(16)))?;
            (self.answered, self.waits) = (t, None);
            window.answered(got, ms((t as f64 - came) as u64), ms(t));
            Some(got)
        }
    }

    /// Sends a file over a link with nothing else on it. Returns the seconds it took and the longest wait in
    /// milliseconds.
    fn send(size: u64, trip: u64, bits: f64) -> (f64, f64) {
        let (seconds, waits) = send_to(size, trip, bits, |_| false, |_| 0);
        (seconds, longest(&waits))
    }

    fn longest(waits: &[f64]) -> f64 {
        waits.iter().copied().fold(0.0, f64::max)
    }

    /// `alone`: whether nobody looks at a screen at a time. `busy`: what arrives at a time stays there for so many
    /// milliseconds before anybody sees it. Returns how long something new would have had to wait for the file in each
    /// millisecond.
    fn send_to(size: u64, trip: u64, bits: f64, alone: impl Fn(u64) -> bool, busy: impl Fn(u64) -> u64) -> (f64, Vec<f64>) {
        let mut window = Window::new();
        let mut last = 0.0f64;
        let (mut sent, mut free, mut waits) = (0u64, 0.0f64, vec![]);
        let mut other = Receiver::default();
        for t in 0..600_000u64 {
            let now = t as f64;
            // The other side says it, so it takes a trip.
            window.alone(alone(t.saturating_sub(trip)));
            if other.answer(t, &mut window) == Some(size) {
                return (now / 1000.0, waits);
            }
            while let bytes @ 1.. = (window.room() as u64).min(size - sent) {
                sent += bytes;
                window.sent(bytes as usize, ms(t));
                free = free.max(now) + bytes as f64 * 8000.0 / bits;
                last = last.max(free + (trip + busy(t)) as f64);
                other.due.push_back((last, sent));
            }
            waits.push((free - now).max(0.0));
        }
        panic!("the file never arrived");
    }

    #[test]
    fn a_link_with_nothing_else_on_it_is_used() {
        for (size, trip, bits, at_most) in [
            (20_000_000, 3, 200e6, 1.5),
            (20_000_000, 60, 30e6, 6.5),
            (1_000_000, 110, 700e3, 15.0),
            (20_000_000, 200, 40e6, 6.0),
            (300_000, 150, 300e3, 16.0),
        ] {
            let (seconds, worst) = send(size, trip, bits);
            assert!(seconds < at_most, "{trip} ms, {bits}: {seconds} s");
            assert!(worst < 300.0, "{trip} ms, {bits}: {worst} ms");
        }
    }

    #[test]
    fn a_file_that_is_alone_uses_a_cable() {
        // 118 MB/s is all that a cable for a gigabit carries.
        let (seconds, _) = send_to(1_000_000_000, 1, 940e6, |_| true, |_| 0);
        assert!(seconds < 9.5, "{seconds} s");
    }

    #[test]
    fn a_file_that_is_alone_never_makes_anybody_wait_for_long() {
        for (size, trip, bits, at_most) in [(1_000_000_000, 3, 200e6, 44.0), (100_000_000, 60, 30e6, 30.0), (20_000_000, 40, 5e6, 36.0)] {
            let (seconds, waits) = send_to(size, trip, bits, |_| true, |_| 0);
            let worst = longest(&waits);
            assert!(seconds < at_most, "{trip} ms, {bits}: {seconds} s");
            assert!(worst < 700.0, "{trip} ms, {bits}: {worst} ms");
        }
    }

    #[test]
    fn a_busy_pc_is_no_crowded_network() {
        // Nobody sees what has come for up to 120 ms, most of the time.
        let busy = |t: u64| (t / 40) * 7919 % 120;
        let (gentle, _) = send_to(400_000_000, 1, 940e6, |_| false, busy);
        let (alone, _) = send_to(400_000_000, 1, 940e6, |_| true, busy);
        assert!(alone < 8.0 && alone * 3.0 < gentle, "{alone} s, and {gentle} s while somebody looks");
    }

    #[test]
    fn a_file_gives_way_when_somebody_opens_a_screen() {
        for (size, trip, bits) in [(2_000_000_000, 1, 940e6), (500_000_000, 3, 200e6), (100_000_000, 60, 30e6), (15_000_000, 40, 5e6)] {
            for opened in [8_000, 9_999, 10_050, 13_000] {
                let (seconds, waits) = send_to(size, trip, bits, |t| t < opened as u64, |_| 0);
                assert!(seconds > 15.0, "{trip} ms, {bits}: the file was there after {seconds} s");
                let after = longest(&waits[opened + 500..opened + 2000]);
                // A file that was never alone makes others wait up to 58 ms here.
                assert!(after < 80.0, "{trip} ms, {bits}, opened at {opened}: {after} ms");
            }
        }
    }

    #[test]
    fn nonsense_from_the_other_side_does_no_harm() {
        let mut window = Window::new();
        window.answered(u64::MAX, ms(0), ms(1));
        window.sent(1000, ms(2));
        window.answered(u64::MAX, Duration::MAX, ms(3));
        window.answered(5, ms(0), ms(4));
        window.answered(0, ms(0), ms(1));
        assert!((1200..=16_384).contains(&window.room()));
    }
}
