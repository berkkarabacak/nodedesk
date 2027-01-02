//! Measures how long the person waits until they see what a click did, for the log.
//!
//! Three times for each click, key or turn of the wheel, all from the moment it arrived here: until Windows had it,
//! until the first picture with something new left, and until the viewer said that this picture is on its screen.
//! Whether that picture shows what the click did or something else that moved, nobody can tell. The middle of many
//! is right all the same.

use nodedesk_wire::{Button, Input, Way};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// How often there may be a line in the log, ...
const EVERY: Duration = Duration::from_secs(30);
/// ... and the least that it is about. A single click says little.
const FEW: usize = 5;
/// A click that changed nothing for so long will not change anything any more.
const NOTHING: Duration = Duration::from_secs(2);
/// More than this many, for example from a wheel that turns all the time, tell nothing new.
const MANY: usize = 1000;

/// Shared by the thread that clicks and the one that sends the pictures.
#[derive(Clone, Default)]
pub struct Delay(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    /// The clicks that Windows has.
    waiting: VecDeque<Click>,
    /// The time to Windows, to the picture and to the answer.
    done: [Vec<Duration>; 3],
    said: Option<Instant>,
    /// Since when the link has no room for the next picture, and the longest time that it had none.
    full: Option<Instant>,
    longest: Duration,
    /// How often the viewer had to begin again with a key picture, because its decoder gave nothing any more.
    keys: u32,
    /// Clicks and keys that came too late for Windows, see [`crate::late`].
    dropped: u32,
    /// The shortest and the longest trip. If they are far apart in one home, the Wi-Fi of one device sleeps in between.
    trips: Option<(Duration, Duration)>,
}

struct Click {
    came: Instant,
    /// When Windows had it, also on the clock of the pictures.
    handed: Instant,
    clock: u64,
    /// The first picture after it, and when that left.
    picture: Option<(u32, Instant)>,
}

/// The person waits for something to happen after this.
pub fn counts(input: &Input) -> bool {
    matches!(
        input,
        Input::Button { button: Button::Left, down: true }
            | Input::Key { down: true, .. }
            | Input::Text { .. }
            | Input::Wheel { .. }
    )
}

impl Delay {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Windows has what came at this time. `clock` is [`nodedesk_screen::now`].
    pub fn handed(&self, came: Instant, handed: Instant, clock: u64) {
        let mut state = self.lock();
        state.waiting.retain(|click| click.picture.is_some() || handed.duration_since(click.handed) < NOTHING);
        if state.waiting.len() < MANY {
            state.waiting.push_back(Click { came, handed, clock, picture: None });
        }
    }

    /// A picture with something new in it leaves. The screen was read at the time `clock`.
    pub fn left(&self, id: u32, clock: u64, now: Instant) {
        for click in &mut self.lock().waiting {
            let fresh = now.saturating_duration_since(click.handed) < NOTHING;
            if click.picture.is_none() && clock >= click.clock && fresh {
                click.picture = Some((id, now));
            }
        }
    }

    /// The viewer shows this picture or a newer one.
    pub fn shown(&self, id: u32, now: Instant) {
        let state = &mut *self.lock();
        let done = &mut state.done;
        state.waiting.retain(|click| {
            let Some((_, left)) = click.picture.filter(|(picture, _)| *picture <= id) else { return true };
            if done[0].len() < MANY {
                let times = [click.handed, left, now].map(|at| at.saturating_duration_since(click.came));
                done.iter_mut().zip(times).for_each(|(all, time)| all.push(time));
            }
            false
        });
    }

    /// How long the trip there and back takes at the moment.
    pub fn trip(&self, trip: Duration) {
        let mut state = self.lock();
        let (least, most) = state.trips.unwrap_or((trip, trip));
        state.trips = Some((least.min(trip), most.max(trip)));
    }

    /// Whether the link has no room for the next picture at the moment.
    pub fn full(&self, full: bool, now: Instant) {
        let mut state = self.lock();
        let since = if full { *state.full.get_or_insert(now) } else { state.full.take().unwrap_or(now) };
        state.longest = state.longest.max(now.saturating_duration_since(since));
    }

    /// The viewer asked for a key picture. Two seconds until a picture was shown and one of these each time
    /// mean that its decoder kept the picture, and not the network.
    pub fn key(&self) {
        self.lock().keys += 1;
    }

    /// Something came so late that Windows does not get it.
    pub fn dropped(&self) {
        self.lock().dropped += 1;
    }

    /// Pictures that are on their way will not be answered.
    pub fn forget(&self) {
        let mut state = self.lock();
        state.waiting.clear();
        state.full = None;
    }

    /// The next line for the log, if it is time for one or if this is the `end`.
    pub fn line(&self, end: bool, way: Way, rate: u32, size: (u32, u32), now: Instant) -> Option<String> {
        let mut state = self.lock();
        let since = *state.said.get_or_insert(now);
        let count = state.done[0].len();
        let news = count > 0 || state.keys > 0 || state.dropped > 0;
        let due = if end { news } else { count >= FEW && now.duration_since(since) >= EVERY };
        if !due {
            return None;
        }
        let times = std::mem::take(&mut state.done).map(|mut all| {
            all.sort_unstable();
            let at = |n: usize| all.get(n).map_or(0, Duration::as_millis);
            format!("{} ms (at worst {})", at(all.len() / 2), at(all.len().saturating_sub(1)))
        });
        let [handed, left, shown] = times;
        let what = if count > 0 {
            format!(
                "{count} clicks and keys: Windows had them after {handed}, a new picture left after {left} and was \
                 shown after {shown}"
            )
        } else {
            "No click or key was measured".to_string()
        };
        let gap = std::mem::take(&mut state.longest);
        let (keys, dropped) = (std::mem::take(&mut state.keys), std::mem::take(&mut state.dropped));
        let (least, most) = state.trips.take().unwrap_or((way.trip, way.trip));
        state.said = Some(now);
        Some(format!(
            "{what}. Trip {} ms ({} to {}), {}, {} kbit/s, {}x{}, no room for a picture for up to {} ms, key pictures asked \
             for: {keys}, late clicks and keys dropped: {dropped}",
            way.trip.as_millis(),
            least.min(way.trip).as_millis(),
            most.max(way.trip).as_millis(),
            if way.direct { "direct" } else { "forwarded" },
            rate / 1000,
            size.0,
            size.1,
            gap.as_millis()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WAY: Way = Way { direct: true, trip: Duration::from_millis(12) };

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn line(delay: &Delay, end: bool, now: Instant) -> Option<String> {
        delay.line(end, WAY, 8_000_000, (1920, 1200), now)
    }

    /// Windows has it after 2 ms, the picture leaves after `left` and is shown after `shown`.
    fn click(delay: &Delay, id: u32, came: Instant, left: u64, shown: u64) {
        delay.handed(came, came + ms(2), 100);
        // These two were read before the click, or belong to another one.
        delay.left(id - 1, 99, came + ms(3));
        delay.shown(id - 1, came + ms(4));
        delay.left(id, 100, came + ms(left));
        delay.left(id + 1, 101, came + ms(left + 10));
        delay.shown(id, came + ms(shown));
    }

    #[test]
    fn the_middle_and_the_worst_of_all_three() {
        let (delay, start) = (Delay::default(), Instant::now());
        assert_eq!(line(&delay, false, start), None);
        for (n, extra) in [(1, 0), (2, 5), (3, 300), (4, 1)] {
            click(&delay, n * 10, start + ms(u64::from(n) * 1000), 20 + extra, 45 + extra);
        }
        [14, 3, 48, 20].into_iter().for_each(|trip| delay.trip(ms(trip)));
        delay.full(true, start + ms(5000));
        delay.full(true, start + ms(5020));
        delay.full(false, start + ms(5035));
        delay.full(false, start + ms(9000));
        assert_eq!(line(&delay, false, start + ms(40_000)), None, "too few");
        click(&delay, 50, start + ms(41_000), 22, 47);
        assert_eq!(
            line(&delay, false, start + ms(42_000)).as_deref(),
            Some(
                "5 clicks and keys: Windows had them after 2 ms (at worst 2), a new picture left after 22 ms \
                 (at worst 320) and was shown after 47 ms (at worst 345). Trip 12 ms (3 to 48), direct, \
                 8000 kbit/s, 1920x1200, no room for a picture for up to 35 ms, key pictures asked for: 0, late clicks and keys \
                 dropped: 0"
            )
        );
        // Everything starts again, and at the end one is enough.
        assert_eq!(line(&delay, true, start + ms(43_000)), None);
        click(&delay, 60, start + ms(44_000), 20, 45);
        assert_eq!(line(&delay, false, start + ms(60_000)), None);
        assert!(line(&delay, true, start + ms(60_000)).is_some_and(|line| line.starts_with("1 click")));
    }

    #[test]
    fn a_decoder_that_gives_up_can_be_told_from_a_slow_network() {
        let (delay, start) = (Delay::default(), Instant::now());
        // It answers the picture that it kept, and then it wants to begin again.
        click(&delay, 10, start, 30, 2000);
        delay.key();
        delay.forget();
        delay.dropped();
        delay.dropped();
        let said = line(&delay, true, start + ms(3000)).unwrap();
        assert!(said.contains("left after 30 ms (at worst 30) and was shown after 2000 ms"), "{said}");
        assert!(said.ends_with("key pictures asked for: 1, late clicks and keys dropped: 2"), "{said}");
        assert_eq!(line(&delay, true, start + ms(4000)), None);
        // This is worth a line even if nothing was measured, but not in between.
        delay.dropped();
        assert_eq!(line(&delay, false, start + ms(60_000)), None);
        let said = line(&delay, true, start + ms(60_000)).unwrap();
        assert!(said.starts_with("No click or key was measured. Trip 12 ms (12 to 12)"), "{said}");
        assert!(said.ends_with("asked for: 0, late clicks and keys dropped: 1"), "{said}");
    }

    #[test]
    fn a_click_that_changes_nothing_does_not_count() {
        let (delay, start) = (Delay::default(), Instant::now());
        delay.handed(start, start, 1);
        // Somebody else changed this.
        delay.left(1, 2, start + ms(2500));
        delay.shown(1, start + ms(2510));
        assert_eq!(line(&delay, true, start + ms(3000)), None);
        // What was on its way when the viewer went away.
        delay.handed(start + ms(4000), start + ms(4000), 3);
        delay.left(2, 4, start + ms(4010));
        delay.forget();
        delay.shown(2, start + ms(9000));
        assert_eq!(line(&delay, true, start + ms(9000)), None);
        for _ in 0..MANY * 3 {
            delay.handed(start + ms(9000), start + ms(9000), 5);
        }
        assert_eq!(delay.lock().waiting.len(), MANY);
    }

    #[test]
    fn only_what_the_person_waits_for_is_measured() {
        assert!(counts(&Input::Wheel { dx: 0, dy: 120 }) && counts(&Input::Text { text: "a".into() }));
        assert!(counts(&Input::Key { vk: 13, down: true }) && !counts(&Input::Key { vk: 13, down: false }));
        assert!(counts(&Input::Button { button: Button::Left, down: true }));
        assert!(!counts(&Input::Button { button: Button::Left, down: false }));
        assert!(!counts(&Input::Move { x: 1, y: 1 }) && !counts(&Input::Release));
    }
}
