//! Keeps a screen of this PC lit for whoever looks at it from far away.
//!
//! With the lid closed, or with the monitor off, Windows draws only a few pictures a second, or there is no screen at
//! all. Then this asks the guard for the virtual screen. As soon as a real one is lit again, it goes away.

use crate::glass::{reach, Way};
use crate::talk::{hear, Answer, Hello};
use nodedesk_controls::desk::lid_closed;
use nodedesk_screen::{alone, displays, lit, monitors, own, Own};
use std::io::Write;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// With this size nothing has to be made smaller for a phone, so small text stays sharp.
pub const SIZE: (u32, u32) = (1920, 1080);
/// How often it looks while somebody is connected, and while nobody is.
const OFTEN: Duration = Duration::from_millis(1000);
const SELDOM: Duration = Duration::from_secs(10);
/// A monitor that sleeps needs a few seconds until it is lit. Behind a closed lid nothing wakes up.
const MONITOR: Duration = Duration::from_secs(6);
const LID: Duration = Duration::from_millis(300);
/// Windows takes about half a second until a new screen is part of the desktop.
const ARRIVAL: Duration = Duration::from_secs(4);
/// For a size that it knows the guard needs less.
const QUICK: Duration = Duration::from_millis(60);
/// Whoever connects waits no longer than this for the first look.
const PATIENCE: Duration = Duration::from_secs(5);
/// After the guard did not help. It may only be on its way to a newer version.
const AGAIN: Duration = Duration::from_secs(15);

type Say = Box<dyn Fn(&str) + Send>;

/// As long as this exists, somebody looks after the screens.
pub struct Lit(Arc<Shared>);

struct Shared {
    now: Mutex<Now>,
    changed: Condvar,
}

#[derive(Default)]
struct Now {
    /// This PC has to be reachable, and somebody is connected.
    wanted: bool,
    session: bool,
    /// Our screen has to know this size too.
    shape: Option<(u32, u32)>,
    /// How often that changed, and for which of these changes the work is done.
    turn: u64,
    done: u64,
    over: bool,
}

impl Shared {
    fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Lit {
    /// `say` gets lines for the log.
    pub fn new(say: impl Fn(&str) + Send + 'static) -> Self {
        let shared = Arc::new(Shared { now: Mutex::default(), changed: Condvar::new() });
        let there = shared.clone();
        thread::Builder::new().name("lit".into()).spawn(move || Keeper::new(Box::new(say)).stay(&there)).ok();
        Self(shared)
    }

    pub fn set(&self, wanted: bool, session: bool) {
        let mut now = self.0.now();
        if (now.wanted, now.session) != (wanted, session) {
            (now.wanted, now.session) = (wanted, session);
            now.turn += 1;
            self.0.changed.notify_all();
        }
    }

    /// Somebody is connecting. Returns when there is something to see, as far as that is possible. Usually at once.
    pub fn wait(&self) {
        // With the lid open the screen wakes up by itself.
        if lid_closed() != Some(true) && !displays().is_empty() {
            return;
        }
        let mut now = self.0.now();
        if !now.session {
            now.session = true;
            now.turn += 1;
            self.0.changed.notify_all();
        }
        self.done(now);
    }

    /// Our screen can have this size from now on, if it is there. If the size is new, the screen is away for a moment.
    pub fn shape(&self, size: (u32, u32)) {
        let mut now = self.0.now();
        now.shape = Some(size);
        now.turn += 1;
        self.0.changed.notify_all();
        self.done(now);
    }

    fn done(&self, now: MutexGuard<'_, Now>) {
        let turn = now.turn;
        let _ = self.0.changed.wait_timeout_while(now, PATIENCE, |now| now.done < turn && !now.over);
    }
}

impl Drop for Lit {
    fn drop(&mut self) {
        self.0.now().over = true;
        self.0.changed.notify_all();
    }
}

struct Keeper {
    say: Say,
    /// The guard keeps the screen as long as this is open.
    way: Option<Way>,
    /// Since when no real screen is lit.
    dark: Option<Instant>,
    /// When the guard did not help.
    failed: Option<Instant>,
    /// How many monitors were plugged in when ours came.
    monitors: usize,
}

/// What to do now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Nothing,
    /// Look again soon, before anything is done.
    Soon,
    PlugIn,
    TakeAway,
}

/// What it sees.
#[derive(Debug, Clone, Copy, Default)]
struct View {
    /// Another screen than ours is lit.
    real: bool,
    /// How long none is.
    dark: Duration,
    /// None for a PC without a lid.
    lid: Option<bool>,
    /// A monitor is plugged in, but it is off.
    monitor: bool,
    /// One more was plugged in or turned on since ours came.
    more: bool,
    /// Somebody is connected.
    session: bool,
    /// There is nothing at all that Windows could put its windows on.
    empty: bool,
    /// Our screen is there.
    there: bool,
    /// This program asked for it.
    ours: bool,
}

fn step(view: View) -> Step {
    let View { real, dark, lid, monitor, more, session, empty, there, ours } = view;
    // Whoever opens the lid wants to see something there. Whoever comes back to a monitor too: while ours is there, the
    // monitor is no part of the desktop and would stay black.
    if real || lid == Some(false) || more || (monitor && !session) {
        return if there { Step::TakeAway } else { Step::Nothing };
    }
    if there && ours {
        return Step::Nothing;
    }
    // It is left from before an update.
    if there {
        return Step::PlugIn;
    }
    // Without anybody connected only if there is no screen at all.
    if !session && !empty {
        return Step::Nothing;
    }
    let patience = if monitor || lid.is_none() { MONITOR } else { LID };
    if dark < patience { Step::Soon } else { Step::PlugIn }
}

impl Keeper {
    fn new(say: Say) -> Self {
        Self { say, way: None, dark: None, failed: None, monitors: 0 }
    }

    fn stay(mut self, shared: &Shared) {
        let mut now = shared.now();
        loop {
            let (turn, wanted, session, shape) = (now.turn, now.wanted, now.session, now.shape);
            if now.over {
                return;
            }
            drop(now);
            let soon = self.look(wanted, session);
            if let Some(size) = shape.filter(|_| !soon) {
                self.shape(size);
            }
            now = shared.now();
            if !soon {
                now.shape = now.shape.filter(|_| now.turn != turn);
                now.done = now.done.max(turn);
                shared.changed.notify_all();
            }
            let pause = if soon { LID / 2 } else if session { OFTEN } else { SELDOM };
            now = shared.changed.wait_timeout_while(now, pause, |now| now.turn == turn && !now.over).unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    /// True if it has to look again soon.
    fn look(&mut self, wanted: bool, session: bool) -> bool {
        if !wanted && !session && self.way.is_none() {
            self.dark = None;
            return false;
        }
        // Without an answer nothing is known, so everything stays as it is.
        let Ok(state) = own() else { return false };
        let real = lit();
        let there = state != Own::Missing;
        if !there {
            self.way = None;
        }
        if real {
            self.dark = None;
        }
        let dark = if real { Duration::ZERO } else { self.dark.get_or_insert_with(Instant::now).elapsed() };
        let monitors = monitors();
        let ours = self.way.is_some();
        if ours {
            self.monitors = self.monitors.min(monitors);
        }
        let view = View {
            real,
            dark,
            lid: lid_closed(),
            monitor: monitors > 0,
            more: ours && monitors > self.monitors,
            session,
            empty: displays().is_empty(),
            there,
            ours,
        };
        match step(view) {
            Step::Nothing => {
                // Somebody has to see everything in one picture, and not on a monitor that is off.
                if state == Own::Beside && self.way.is_some() {
                    alone().ok();
                }
                false
            }
            Step::Soon => true,
            Step::PlugIn => {
                self.plug_in();
                false
            }
            Step::TakeAway => {
                if self.way.is_none() {
                    self.way = ask(SIZE).ok();
                }
                if let Some(mut way) = self.way.take() {
                    if way.write_all(&[0]).is_ok() {
                        hear::<Answer>(&mut way).ok();
                    }
                    (self.say)("The virtual screen is gone, so that the real one can be used");
                }
                // A monitor gets its time to wake up.
                self.dark = None;
                false
            }
        }
    }

    fn shape(&mut self, size: (u32, u32)) {
        if self.way.is_none() {
            return;
        }
        let begun = Instant::now();
        match ask(size).and_then(arrived) {
            Ok(way) => {
                self.way = Some(way);
                // Otherwise it knew the size already.
                if begun.elapsed() > QUICK {
                    (self.say)(&format!("The virtual screen has learned {}x{} in {} ms", size.0, size.1, begun.elapsed().as_millis()));
                }
            }
            Err(why) => (self.say)(&format!("The virtual screen cannot learn {}x{}: {why}", size.0, size.1)),
        }
    }

    fn plug_in(&mut self) {
        if self.failed.is_some_and(|at| at.elapsed() < AGAIN) {
            return;
        }
        let begun = Instant::now();
        match ask(SIZE).and_then(arrived) {
            Ok(way) => {
                (self.way, self.failed, self.monitors) = (Some(way), None, monitors());
                let time = begun.elapsed().as_millis();
                (self.say)(&format!("No screen of this PC is lit. There is a virtual one after {time} ms"));
            }
            Err(why) => {
                // Once is enough for the log.
                if self.failed.is_none() {
                    (self.say)(&format!("No screen of this PC is lit, and there is no virtual one: {why}"));
                }
                self.failed = Some(Instant::now());
            }
        }
    }
}

/// Waits until Windows shows it.
fn arrived(way: Way) -> Result<Way, String> {
    let begun = Instant::now();
    while begun.elapsed() < ARRIVAL {
        match own() {
            Ok(Own::Alone) => break,
            Ok(Own::Beside) => drop(alone()),
            _ => {}
        }
        thread::sleep(Duration::from_millis(50));
    }
    if matches!(own(), Ok(Own::Missing)) { Err("Windows does not show it".into()) } else { Ok(way) }
}

fn ask((width, height): (u32, u32)) -> Result<Way, String> {
    let hello = Hello::Screen { width, height };
    let mut way = reach(&hello).ok_or("the part for the lock screen is off")?;
    match hear(&mut way) {
        Ok(Answer::Done) => Ok(way),
        Ok(Answer::Failed(why)) => Err(why),
        Ok(_) => Err("a strange answer".into()),
        Err(_) => Err("the part for the lock screen is older and does not know it".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: Duration = Duration::from_secs(60);

    /// The lid is closed, nothing is plugged in, and somebody is connected.
    const CLOSED: View = View {
        real: false, dark: LONG, lid: Some(true), monitor: false, more: false, session: true, empty: false, there: false, ours: false,
    };
    const PLUGGED_IN: View = View { there: true, ours: true, ..CLOSED };

    #[test]
    fn it_comes_only_when_nothing_is_lit() {
        assert_eq!(step(View { real: true, ..CLOSED }), Step::Nothing);
        assert_eq!(step(View { dark: Duration::ZERO, ..CLOSED }), Step::Soon);
        assert_eq!(step(View { dark: LID, ..CLOSED }), Step::PlugIn);
        assert_eq!(step(View { session: false, ..CLOSED }), Step::Nothing);
        assert_eq!(step(View { session: false, empty: true, ..CLOSED }), Step::PlugIn);
        assert_eq!(step(View { lid: Some(false), ..CLOSED }), Step::Nothing);
    }

    #[test]
    fn a_monitor_gets_time_to_wake_up() {
        for view in [View { lid: None, ..CLOSED }, View { monitor: true, ..CLOSED }] {
            assert_eq!(step(View { dark: LID, ..view }), Step::Soon);
            assert_eq!(step(View { dark: MONITOR, ..view }), Step::PlugIn);
        }
    }

    #[test]
    fn it_goes_when_somebody_is_at_the_pc() {
        assert_eq!(step(View { real: true, ..PLUGGED_IN }), Step::TakeAway);
        assert_eq!(step(View { lid: Some(false), ..PLUGGED_IN }), Step::TakeAway);
        assert_eq!(step(View { monitor: true, more: true, ..PLUGGED_IN }), Step::TakeAway);
        // Also one that is left from before.
        assert_eq!(step(View { real: true, ours: false, ..PLUGGED_IN }), Step::TakeAway);
    }

    #[test]
    fn a_monitor_that_was_off_can_be_used_after_the_visit() {
        assert_eq!(step(View { monitor: true, ..PLUGGED_IN }), Step::Nothing);
        assert_eq!(step(View { monitor: true, session: false, ..PLUGGED_IN }), Step::TakeAway);
        // And then it does not come again and again.
        assert_eq!(step(View { monitor: true, session: false, ..CLOSED }), Step::Nothing);
    }

    #[test]
    fn it_stays_while_there_is_nothing_else() {
        assert_eq!(step(View { session: false, ..PLUGGED_IN }), Step::Nothing);
        assert_eq!(step(View { session: false, dark: Duration::ZERO, ours: false, ..PLUGGED_IN }), Step::PlugIn);
    }
}
