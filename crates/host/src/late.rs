//! Finds clicks that the network held back for so long that nobody expects them any more.

use nodedesk_wire::Input;
use std::time::{Duration, Instant};

/// Milliseconds. Ordinary delays on a bad mobile network stay below this.
const LATE: i32 = 1500;
/// When everything comes late for this long, the way has become longer.
const USUAL: Duration = Duration::from_secs(2);
/// Who stops typing for this long has looked up.
const PAUSE: Duration = Duration::from_secs(2);

/// Tapping a picture that stands still must not set off ten clicks at once when the network is back.
/// Typing is different: a word with a letter missing is worse than one that comes late.
pub struct Late {
    begun: Instant,
    /// The smallest difference between the two clocks, and when it was seen.
    least: Option<(u32, Instant)>,
    since: Option<Instant>,
    /// When a click was dropped, or something typed after it, which would end up somewhere else.
    dropped: Option<Instant>,
}

impl Late {
    pub fn new(now: Instant) -> Self {
        Self { begun: now, least: None, since: None, dropped: None }
    }

    /// True if the PC should still do this. `at` is when it happened, in milliseconds on the viewer's clock.
    pub fn allows(&mut self, input: &Input, at: u32, now: Instant) -> bool {
        let late = at != 0 && self.late(at, now);
        match input {
            Input::Button { down: true, .. } => {
                self.dropped = late.then_some(now);
                !late
            }
            Input::Wheel { .. } => !late,
            // It belongs to the last click, until the person has stopped typing and seen what happened.
            Input::Key { down: true, .. } | Input::Text { .. } => {
                self.dropped = self.dropped.filter(|last| now.duration_since(*last) < PAUSE).map(|_| now);
                self.dropped.is_none()
            }
            // Letting go is always right, and moving the pointer does no harm.
            _ => true,
        }
    }

    fn late(&mut self, at: u32, now: Instant) -> bool {
        let lag = (now.duration_since(self.begun).as_millis() as u32).wrapping_sub(at);
        let over = self.least.map_or(0, |(least, seen)| {
            // Two clocks never run quite alike, but they differ by less than one millisecond in five seconds.
            (lag.wrapping_sub(least) as i32).saturating_sub(now.duration_since(seen).as_secs() as i32 / 5)
        });
        if over <= 0 {
            self.least = Some((lag, now));
        }
        if over < LATE {
            self.since = None;
            return false;
        }
        if now.duration_since(*self.since.get_or_insert(now)) < USUAL {
            return true;
        }
        (self.least, self.since) = (Some((lag, now)), None);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nodedesk_wire::Button;

    const CLICK: Input = Input::Button { button: Button::Left, down: true };
    const LET_GO: Input = Input::Button { button: Button::Left, down: false };
    const BACKSPACE: Input = key(0x08);
    const ENTER: Input = key(0x0d);
    const CTRL: Input = key(0x11);
    const X: Input = key(0x58);

    const fn key(vk: u16) -> Input {
        Input::Key { vk, down: true }
    }

    fn text() -> Input {
        Input::Text { text: "a".into() }
    }

    /// What is allowed of these: (input, when it happened, when it arrived). Any two clocks.
    fn allowed(late: &mut Late, all: &[(Input, u64, u64)]) -> Vec<bool> {
        let begun = late.begun;
        all.iter()
            .map(|(input, at, came)| {
                late.allows(input, (u64::from(u32::MAX) - 4000 + at) as u32, begun + Duration::from_millis(*came))
            })
            .collect()
    }

    #[test]
    fn what_piled_up_is_dropped_and_the_newest_counts() {
        let mut late = Late::new(Instant::now());
        // Ordinary delays, then nothing gets through from 3 s to 8 s.
        assert_eq!(allowed(&mut late, &[(CLICK, 1000, 1700), (LET_GO, 1100, 1750), (text(), 2000, 2100)]), [true; 3]);
        let burst = [
            (text(), 3500, 8000),
            (CLICK, 4000, 8001),
            (LET_GO, 4100, 8001),
            (text(), 4500, 8002),
            (Input::Move { x: 1, y: 1 }, 5000, 8002),
            (Input::Wheel { dx: 0, dy: 120 }, 5000, 8003),
            (CLICK, 7500, 8003),
            (text(), 7600, 8004),
        ];
        assert_eq!(allowed(&mut late, &burst), [true, false, true, false, true, false, true, true]);
    }

    #[test]
    fn after_a_dropped_click_nothing_is_typed_into_the_old_place() {
        let mut late = Late::new(Instant::now());
        assert_eq!(allowed(&mut late, &[(CLICK, 1000, 1050)]), [true]);
        // A tap on another field and what was typed there. Only the first three come much too late.
        let burst = [
            (CLICK, 1700, 4050),
            (BACKSPACE, 2000, 4050),
            (text(), 2300, 4050),
            (text(), 2700, 4051),
            (ENTER, 3200, 4051),
        ];
        assert_eq!(allowed(&mut late, &burst), [false; 5]);
        // The person types on and has not noticed yet.
        assert_eq!(allowed(&mut late, &[(text(), 4200, 4250), (text(), 5500, 5550), (ENTER, 5600, 5650)]), [false; 3]);
        // The next tap says where the text belongs.
        assert_eq!(allowed(&mut late, &[(CLICK, 6000, 6050), (text(), 6100, 6150), (ENTER, 6200, 6250)]), [true; 3]);
        // Without one, a pause does.
        let later = [(CLICK, 7000, 9050), (text(), 10_800, 10_850), (text(), 12_900, 12_950)];
        assert_eq!(allowed(&mut late, &later), [false, false, true]);
    }

    #[test]
    fn what_was_typed_while_nothing_got_through_arrives_complete() {
        let mut late = Late::new(Instant::now());
        assert_eq!(allowed(&mut late, &[(CLICK, 1000, 1050), (text(), 1500, 1550)]), [true; 2]);
        // A phone's keyboard corrects a word, and then the word is cut out. Without one of the keys something
        // else would happen: the word would stand there twice, or an x would replace it.
        let word = [(text(), 2000), (BACKSPACE, 2100), (text(), 2100), (CTRL, 2600), (X, 2700), (ENTER, 4900)];
        assert_eq!(allowed(&mut late, &word.map(|(input, at)| (input, at, 5000))), [true; 6]);
    }

    #[test]
    fn late_clicks_are_dropped_even_after_an_hour_without_input() {
        let mut late = Late::new(Instant::now());
        assert_eq!(allowed(&mut late, &[(CLICK, 0, 50)]), [true]);
        let taps = [0, 400, 800, 1200].map(|n| (CLICK, 3_600_000 + n, 3_603_750));
        assert_eq!(allowed(&mut late, &taps), [false; 4]);
    }

    #[test]
    fn a_longer_way_becomes_the_usual_one() {
        let mut late = Late::new(Instant::now());
        assert_eq!(allowed(&mut late, &[(CLICK, 0, 50)]), [true]);
        // From now on everything takes four seconds, or the viewer's clock stood still while it slept.
        let slow: Vec<_> = (1..=30).map(|n| (CLICK, n * 200, n * 200 + 4000)).collect();
        let allowed = allowed(&mut late, &slow);
        assert_eq!(allowed.iter().filter(|a| !**a).count(), 10);
        assert!(allowed[10..].iter().all(|a| *a));
    }

    #[test]
    fn clocks_that_run_apart_change_nothing() {
        let mut late = Late::new(Instant::now());
        for drift in [-200i64, 200] {
            // Parts per million, for five hours.
            let day: Vec<_> = (0..1800u64)
                .map(|n| (CLICK, n * 10_000, (n * 10_000).saturating_add_signed(n as i64 * drift / 100 + 5000)))
                .collect();
            late = Late::new(late.begun);
            assert!(allowed(&mut late, &day).iter().all(|a| *a));
        }
        assert!(late.allows(&CLICK, 0, Instant::now()));
    }
}
