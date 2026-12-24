//! Decides how much of a file may be on its way at once.
//!
//! Pictures, sound and clicks go first, but they cannot overtake what is in the
//! network already. So a file fills only what the others leave free: the
//! receiver says how much has arrived, and when that takes longer than usual,
//! something waits somewhere, and less is sent. [`crate::pacer::Pacer`] accepts
//! longer waits than this, so where both compete, the file gives way.

use std::collections::VecDeque;
use std::time::Duration;

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// A file may make everything else later by this much.
const LATER: Duration = ms(25);
/// How long an answer counts when the normal time is worked out.
const MEMORY: Duration = ms(10_000);
/// Even beside a film on a slow link a file goes on a little.
const LEAST: f64 = 2400.0;
const FIRST: f64 = 8192.0;
/// Enough for 80 megabits per second to the other side of the world. The network library holds more than that,
/// so pictures always find room in it.
const MOST: f64 = 1_048_576.0;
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
        }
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
        }
        self.best[0] = self.best[0].min(trip);
        self.wait = self.wait.min(trip.saturating_sub(self.best[0].min(self.best[1])));
        if self.got >= self.turn {
            self.look();
        }
    }

    fn look(&mut self) {
        let late = self.wait.as_secs_f64() / LATER.as_secs_f64();
        if late > 1.0 {
            self.size *= (1.0 / late).clamp(0.5, 0.9);
            self.fresh = false;
        } else if self.full {
            self.size *= if self.fresh && late < 0.5 { 2.0 } else { 1.0 + 0.25 * (1.0 - late) };
        }
        self.size = self.size.clamp(LEAST, MOST);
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
        let mut window = Window::new();
        let (mut sent, mut free, mut worst) = (0u64, 0.0f64, 0.0f64);
        let mut other = Receiver::default();
        for t in 0..600_000u64 {
            let now = t as f64;
            if other.answer(t, &mut window) == Some(size) {
                return (now / 1000.0, worst);
            }
            while let bytes @ 1.. = (window.room() as u64).min(size - sent) {
                sent += bytes;
                window.sent(bytes as usize, ms(t));
                free = free.max(now) + bytes as f64 * 8000.0 / bits;
                worst = worst.max(free - now);
                other.due.push_back((free + trip as f64, sent));
            }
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
