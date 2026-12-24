//! A small store of sound between the network and the loudspeaker, so that
//! packets may come a little late. The sound thread fills it. The loudspeaker
//! empties it from a thread that must never wait for anything.

use std::sync::atomic::{
    AtomicBool, AtomicU32,
    Ordering::{Acquire, Relaxed, Release},
};
use std::sync::{Mutex, PoisonError};

/// More than a second of sound at 48,000 frames per second. A power of two.
const SIZE: usize = 1 << 16;
/// Playing starts, and starts again after a gap, with this much in the store.
const START_MS: u32 = 80;
/// Where packets come late now and then, it is as much more as they were late, at most this.
/// So a delay that comes again is heard only once.
const LONGEST_MS: u32 = 210;
/// If this much more has piled up, the oldest is left out.
const SLACK_MS: u32 = 40;
/// A sudden step would crackle. This much of it is left one frame later.
const SOFTEN: f32 = 0.99;

/// One sample for the left ear and one for the right.
pub type Frame = [i16; 2];

pub struct Store {
    frames: [AtomicU32; SIZE],
    /// How many frames ever came in and went out. Both start again at zero after the largest number.
    written: AtomicU32,
    read: AtomicU32,
    /// Frames per second.
    rate: AtomicU32,
    /// There was no sound on the PC before the newest frames, so they are not late.
    paused: AtomicBool,
    counts: [AtomicU32; 3],
    out: Mutex<Out>,
}

/// What the loudspeaker's side has to remember.
#[derive(Default)]
struct Out {
    playing: bool,
    /// For how many frames the store was empty, and then for how many something was in it without being played.
    empty: u32,
    waited: u32,
    /// How many frames more than usual it takes to start, because packets came late.
    more: u32,
    /// The last frame that was played, and what is left of the last step in the sound.
    last: [f32; 2],
    step: [f32; 2],
}

/// What happened since the last [`Store::restart`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
    /// Frames of the PC's sound, without the silence in between.
    pub played: u32,
    /// How often the store ran dry.
    pub gaps: u32,
    /// How often something was left out because too much had piled up.
    pub jumps: u32,
}

impl Store {
    pub const fn new() -> Self {
        Self {
            frames: [const { AtomicU32::new(0) }; SIZE],
            written: AtomicU32::new(0),
            read: AtomicU32::new(0),
            rate: AtomicU32::new(48_000),
            paused: AtomicBool::new(true),
            counts: [const { AtomicU32::new(0) }; 3],
            out: Mutex::new(Out { playing: false, empty: 0, waited: 0, more: 0, last: [0.0; 2], step: [0.0; 2] }),
        }
    }

    /// Forgets everything for a new loudspeaker. Only for the thread that calls [`Store::put`].
    pub fn restart(&self, rate: u32) {
        let mut out = self.out.lock().unwrap_or_else(PoisonError::into_inner);
        *out = Out::default();
        self.rate.store(rate, Relaxed);
        self.read.store(self.written.load(Relaxed), Release);
        self.pause();
        self.counts.iter().for_each(|count| count.store(0, Relaxed));
    }

    /// There was no sound for a while, so what comes next is not late.
    pub fn pause(&self) {
        self.paused.store(true, Relaxed);
    }

    pub fn counts(&self) -> Counts {
        let [played, gaps, jumps] = [0, 1, 2].map(|i: usize| self.counts[i].load(Relaxed));
        Counts { played, gaps, jumps }
    }

    /// Adds sound at the end. What does not fit is lost.
    pub fn put(&self, frames: impl Iterator<Item = Frame>) {
        let mut written = self.written.load(Relaxed);
        let taken = written.wrapping_sub(self.read.load(Acquire)) as usize;
        for [left, right] in frames.take(SIZE.saturating_sub(taken)) {
            let both = u32::from(left as u16) << 16 | u32::from(right as u16);
            self.frames[written as usize % SIZE].store(both, Relaxed);
            written = written.wrapping_add(1);
        }
        self.written.store(written, Release);
    }

    fn frame(&self, at: u32) -> [f32; 2] {
        let both = self.frames[at as usize % SIZE].load(Relaxed);
        [f32::from((both >> 16) as u16 as i16), f32::from(both as u16 as i16)]
    }

    /// Fills `out` with left and right samples in turn. Only for the loudspeaker.
    pub fn take(&self, out: &mut [i16]) {
        // Taken only while one loudspeaker replaces another.
        let Ok(mut state) = self.out.try_lock() else {
            return out.fill(0);
        };
        let ms = self.rate.load(Relaxed) / 1000;
        let written = self.written.load(Acquire);
        let mut read = self.read.load(Relaxed);
        let there = written.wrapping_sub(read);
        let [mut played, mut gaps, mut jumps] = [0, 0, 0];
        // True when the next frame does not follow the last one.
        let mut step = false;
        if there > 0 {
            let more = state.more.saturating_add(std::mem::take(&mut state.empty));
            if !self.paused.swap(false, Relaxed) && more <= ms * (LONGEST_MS - START_MS) {
                state.more = more;
            }
        }
        let start = ms * START_MS + state.more;
        if !state.playing && there > 0 {
            state.waited = state.waited.saturating_add(out.len() as u32 / 2);
            // A short sound never fills the store and is played all the same.
            if there >= start || state.waited >= start {
                (state.playing, state.waited, step) = (true, 0, true);
            }
        }
        if state.playing && there > start + ms * SLACK_MS {
            jumps = u32::from(!step);
            (read, step) = (written.wrapping_sub(start), true);
        }
        for place in out.as_chunks_mut::<2>().0 {
            let mut frame = [0.0; 2];
            if state.playing && read != written {
                frame = self.frame(read);
                read = read.wrapping_add(1);
                played += 1;
            } else if state.playing {
                (state.playing, gaps, step) = (false, 1, true);
            }
            state.empty = state.empty.saturating_add(u32::from(!state.playing && read == written));
            for side in 0..2 {
                if step {
                    state.step[side] = state.last[side] - frame[side];
                }
                state.last[side] = frame[side] + state.step[side];
                state.step[side] *= SOFTEN;
                place[side] = state.last[side] as i16;
            }
            step = false;
        }
        self.read.store(read, Release);
        for (count, more) in self.counts.iter().zip([played, gaps, jumps]) {
            count.fetch_add(more, Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PACKET: u32 = 1024;
    const MS: usize = 48;

    fn store() -> Box<Store> {
        let store = Box::new(Store::new());
        // The counters start again in the middle of every test.
        store.written.store(u32::MAX - 9000, Relaxed);
        store.restart(48_000);
        store
    }

    /// A loud tone. `from` is the number of the first frame.
    fn tone(from: u32, count: u32) -> impl Iterator<Item = Frame> {
        (from..from + count).map(|n| {
            let value = (f64::from(n) * 440.0 / 48_000.0 * std::f64::consts::TAU).sin() * 20_000.0;
            [value as i16, -value as i16]
        })
    }

    fn take(store: &Store, frames: usize) -> Vec<i16> {
        let mut out = vec![1; frames * 2];
        store.take(&mut out);
        out
    }

    /// How many frames are in the store.
    fn left(store: &Store) -> usize {
        store.written.load(Relaxed).wrapping_sub(store.read.load(Relaxed)) as usize
    }

    /// The largest difference between two samples of one ear. The tone itself has up to 1,152.
    fn roughest(sound: &[i16]) -> i32 {
        let steps = sound.iter().zip(&sound[2..]).map(|(a, b)| (i32::from(*a) - i32::from(*b)).abs());
        steps.max().unwrap()
    }

    #[test]
    fn playing_starts_with_80_ms_and_is_exact() {
        let store = store();
        store.put(tone(0, 3 * PACKET));
        assert!(take(&store, 10 * MS).iter().all(|s| *s == 0), "only 64 ms are there");
        store.put(tone(3 * PACKET, PACKET));
        let sound = take(&store, 60 * MS);
        let expected: Vec<i16> = tone(0, 60 * MS as u32).flatten().collect();
        assert_eq!(sound, expected);
        assert_eq!(store.counts(), Counts { played: 60 * MS as u32, gaps: 0, jumps: 0 });
    }

    #[test]
    fn a_short_sound_is_played_too() {
        let store = store();
        store.put(tone(0, PACKET));
        let sound: Vec<i16> = (0..20).flat_map(|_| take(&store, 10 * MS)).collect();
        assert!(sound[..70 * MS * 2].iter().all(|s| *s == 0));
        assert_eq!(store.counts(), Counts { played: PACKET, gaps: 1, jumps: 0 });
        assert!(sound[sound.len() - 100..].iter().all(|s| *s == 0));
        assert!(roughest(&sound) < 1500);
    }

    #[test]
    fn late_packets_make_one_gap_without_crackling() {
        let store = store();
        let mut sound = vec![];
        let mut sent = 0;
        // One packet about every 21 ms. For 150 ms none arrives, then all of them at once.
        for ms in 0..2000 {
            let due = ms * MS as u32 / PACKET + 1;
            if !(700..850).contains(&ms) && due > sent {
                store.put(tone(sent * PACKET, (due - sent) * PACKET));
                sent = due;
            }
            sound.extend(take(&store, MS));
        }
        let counts = store.counts();
        assert_eq!((counts.gaps, counts.jumps), (1, 0));
        assert!(roughest(&sound) < 1500, "{}", roughest(&sound));
        assert!((120 * MS..=250 * MS).contains(&left(&store)), "{}", left(&store));
    }

    /// Plays ten seconds. In every second no packet comes for `late` ms, then those of this time at once.
    fn hiccups(late: u32, paused: bool) -> (Box<Store>, usize) {
        let store = store();
        let (mut sent, mut most) = (0, 0);
        for ms in 0..10_000 {
            let due = ms * MS as u32 / PACKET + 1;
            if ms % 1000 >= late && due > sent {
                if paused && due > sent + 1 {
                    store.pause();
                }
                store.put(tone(sent * PACKET, (due - sent) * PACKET));
                sent = due;
            }
            take(&store, MS);
            most = most.max(left(&store));
        }
        (store, most)
    }

    #[test]
    fn a_delay_that_comes_again_is_heard_only_once() {
        // The very first second begins with nothing, and that is no delay.
        let (store, most) = hiccups(60, false);
        assert_eq!((store.counts().gaps, most <= 125 * MS), (0, true), "less than what is in the store anyway");
        let (store, most) = hiccups(150, false);
        assert!(store.counts().gaps <= 2 && most <= 250 * MS, "{:?} {most}", store.counts());
        // Nothing helps against long ones, so the sound does not wait for them.
        let (store, most) = hiccups(500, false);
        assert!(store.counts().gaps == 9 && most <= 125 * MS, "{:?} {most}", store.counts());
        // The PC was only silent.
        let (store, most) = hiccups(150, true);
        assert!(store.counts().gaps == 9 && most <= 125 * MS, "{:?} {most}", store.counts());
    }

    #[test]
    fn what_piles_up_is_left_out_without_crackling() {
        let store = store();
        let mut sound = vec![];
        // The PC's clock is far too fast: 1024 frames for every 1000 that are played.
        for n in 0..400 {
            store.put(tone(n * PACKET, PACKET));
            sound.extend(take(&store, 1000));
            assert!(left(&store) <= 120 * MS);
        }
        let counts = store.counts();
        assert!(counts.gaps == 0 && (3..8).contains(&counts.jumps), "{counts:?}");
        assert!(roughest(&sound) < 1500, "{}", roughest(&sound));
    }

    #[test]
    fn a_store_that_nobody_empties_stays_whole() {
        let store = store();
        store.put(tone(0, 3 * SIZE as u32));
        let sound = take(&store, 40 * MS);
        let expected: Vec<i16> = tone((SIZE - 80 * MS) as u32, 40 * MS as u32).flatten().collect();
        // The first frames still carry the step from the silence.
        assert!(sound.iter().zip(&expected).skip(2000).all(|(a, b)| a.abs_diff(*b) <= 1));
        store.restart(44_100);
        assert!(take(&store, MS).iter().all(|s| *s == 0));
        assert_eq!(store.counts().played, 0);
    }

    #[test]
    fn two_threads_do_not_get_in_each_others_way() {
        let store = store();
        let done = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                // Every frame holds its own number.
                for packet in 0..2000u32 {
                    let first = packet * PACKET;
                    store.put((first..first + PACKET).map(|n| [(n >> 16) as i16, n as u16 as i16]));
                    while store.written.load(Relaxed).wrapping_sub(store.read.load(Acquire)) > 100 * MS as u32 {
                        std::hint::spin_loop();
                    }
                }
                done.store(true, Release);
            });
            let mut at = store.read.load(Relaxed);
            let first = at;
            while !done.load(Acquire) {
                take(&store, 64);
                let written = store.written.load(Acquire);
                if written != at {
                    let [high, low] = store.frame(written.wrapping_sub(1));
                    let number = (high as i32) << 16 | i32::from(low as i16 as u16);
                    assert_eq!(number as u32, written.wrapping_sub(first).wrapping_sub(1));
                    at = written;
                }
            }
        });
    }
}
