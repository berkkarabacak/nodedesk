//! Decides how finely each picture is encoded, so that it fits what the link
//! can carry at the moment.
//!
//! The rate control inside the encoders cannot be used: some follow a new
//! bitrate only with a key picture, others not at all. But all of them obey a
//! quality number (the quantiser of H.264: 0 is perfect, 51 the coarsest) for
//! every single picture. So this module predicts the size of a picture from
//! what changed on the screen and how much detail is there, and picks the best
//! quality that fits.

use crate::motion::{self, Lines};

/// What the graphics card reports about a square of [`BLOCK`] pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Block {
    /// Different as soon as a single pixel is different.
    pub print: u32,
    /// How much there is to describe in a fine picture ...
    pub fine: u16,
    /// ... and in a coarse one.
    pub coarse: u16,
}

pub const BLOCK: u32 = 32;
/// `fine` and `coarse` are measured for these quality numbers, in eighths.
pub const FINE: u8 = 22;
pub const COARSE: u8 = 42;

/// Nobody sees a difference beyond this, ...
const BEST: u8 = 21;
/// ... except next to thin lines. From 16 upwards, H.264 smooths the borders of blocks, and that can mix a
/// quarter of a line into the pixels beside it. So a still picture gets this if the link can carry it quickly.
const EXACT: u8 = 15;
/// Text can still be read.
const WORST: u8 = 48;
/// So coarse that an unchanged picture costs almost nothing and stays as it is.
const REPEAT: u8 = 51;
/// A repeated picture improves by at least this much. Smaller steps cost more in
/// the end, larger ones keep a slow link busy for too long.
const STEP: u8 = 3;
/// It may always have this many bits. The host takes a tiny one as a sign that nothing is left to improve.
const ENOUGH: f64 = 40_000.0;

/// A picture with something new may fill the link for this many seconds, ...
const BURST: f64 = 0.12;
/// ... a key picture for this many, ...
const LONG: f64 = 0.25;
/// ... and one in which things only moved for this many. The sooner the next one
/// follows, the shorter is the way over which the encoder has to find them.
const SHORT: f64 = 0.045;
/// Every picture may take this long, even right after one that was too large.
const LEAST: f64 = 0.008;
/// Something that changed twice within this time (in microseconds) is moving, even if nobody knows how far.
const MOVING: u64 = 250_000;

/// The part of a moved page that an encoder does not find in the picture before
/// and describes anew: for motion that nobody could measure, and then for
/// distances from 1, 2, 4, 8 pixels and so on. This is what the weakest encoders
/// do. The others show soon that they can do more.
const LOST: [f64; 12] = [1.0, 0.1, 0.1, 0.1, 0.1, 0.4, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0];

#[derive(Clone, Copy, PartialEq)]
enum News {
    Nothing,
    /// The viewer has the same or something similar nearby.
    Moved,
    New,
}

#[derive(Clone, Copy)]
struct Seen {
    block: Block,
    changed: u64,
    news: News,
    /// The quality in which the viewer has this block, or what was there before.
    sent: u8,
}

#[derive(Default, Clone, Copy)]
struct Detail {
    fine: f64,
    coarse: f64,
}

impl Detail {
    fn add(&mut self, block: Block) {
        self.fine += f64::from(block.fine) / 8.0;
        self.coarse += f64::from(block.coarse) / 8.0;
    }

    /// The detail that remains at this quality.
    fn at(self, quality: u8) -> f64 {
        if self.fine <= 0.0 {
            return 0.0;
        }
        let part = (f64::from(quality) - f64::from(FINE)) / f64::from(COARSE - FINE);
        self.fine * (self.coarse.max(self.fine * 0.01) / self.fine).powf(part)
    }

    /// The same for something that was not there before. Encoders find more and more
    /// that looks similar, the less it has to be like it.
    fn anew(self, quality: u8) -> f64 {
        self.at(quality) * ((f64::from(FINE) - f64::from(quality)) / 14.0).exp2()
    }
}

/// The picture to encode, sorted by what its parts will cost.
struct Work {
    key: Detail,
    new: Detail,
    moved: Detail,
    /// What the viewer has, by its quality.
    old: [Detail; REPEAT as usize + 1],
}

/// The detail that has to be described at one quality: in a key picture or to improve
/// something old, in something new, and in something moved if the encoder does not find it.
#[derive(Default, Clone, Copy)]
struct Parts {
    still: f64,
    new: f64,
    moved: f64,
}

impl Work {
    fn parts(&self, quality: u8) -> Parts {
        let improve = |(sent, detail): (usize, &Detail)| {
            let better = sent as f64 - f64::from(quality);
            // Even one step is work, because encoders leave out what they find too small.
            let steps = (better + 3.0).powi(2);
            if better > 0.0 { detail.at(quality) * steps / (steps + 110.0) } else { 0.0 }
        };
        // Very coarse pictures need less than their detail suggests.
        let coarse = (-f64::from(quality.saturating_sub(38)) / 12.0).exp2();
        Parts {
            still: (self.key.at(quality) + self.old.iter().enumerate().map(improve).sum::<f64>()) * coarse,
            new: self.new.anew(quality),
            moved: self.moved.anew(quality),
        }
    }
}

pub struct Budget {
    /// Bits per second.
    rate: f64,
    /// Bits that the link can take now without falling behind. Below zero it already has.
    room: f64,
    looked: u64,
    seen: Vec<Seen>,
    lines: Lines,
    /// The place in `lost` for how far the page was moved.
    way: usize,
    /// Bits for one unit of detail, learned from the pictures so far: in still and in new parts.
    still: f64,
    fresh: f64,
    /// See [`LOST`].
    lost: [f64; LOST.len()],
    /// The picture being encoded.
    key: bool,
    quality: u8,
    parts: Parts,
}

impl Budget {
    pub fn new(rate: u32) -> Self {
        let rate = f64::from(rate.max(1));
        Self {
            rate,
            room: rate * BURST,
            looked: 0,
            seen: vec![],
            lines: Lines::default(),
            way: 0,
            still: 2.6,
            fresh: 2.0,
            lost: LOST,
            key: true,
            quality: WORST,
            parts: Parts::default(),
        }
    }

    pub fn set_rate(&mut self, rate: u32) {
        let rate = f64::from(rate.max(1));
        self.room *= rate / self.rate;
        self.rate = rate;
    }

    /// Takes in the newest picture. Returns true if anything in it is new.
    pub fn look(&mut self, blocks: impl ExactSizeIterator<Item = Block>, now: u64) -> bool {
        self.way = 0;
        if self.seen.len() != blocks.len() {
            self.seen = blocks.map(|block| Seen { block, changed: now, news: News::New, sent: WORST }).collect();
            return true;
        }
        let mut new = false;
        for (seen, block) in self.seen.iter_mut().zip(blocks) {
            if seen.block != block {
                // Where there was much less before, something appeared.
                let alike = block.fine / 2 <= seen.block.fine;
                let moving = alike && now.saturating_sub(seen.changed) < MOVING;
                let news = if moving { News::Moved } else { News::New };
                *seen = Seen { block, changed: now, news, ..*seen };
                new = true;
            }
        }
        new
    }

    /// The same picture line by line. It shows whether a page was moved, and how far.
    pub fn look_closer(&mut self, lines: Lines) {
        let changed = self.seen.iter().map(|s| s.news != News::Nothing);
        if let Some(distance) = motion::distance(&self.lines, &lines, changed) {
            self.moved(distance);
        }
        self.lines = lines;
    }

    fn moved(&mut self, distance: u32) {
        self.way = (distance.max(1).ilog2() as usize + 1).min(LOST.len() - 1);
        self.seen.iter_mut().filter(|s| s.news == News::New).for_each(|s| s.news = News::Moved);
    }

    /// The quality number for the picture looked at last. With `better` it is
    /// a repetition and has to improve what the viewer has.
    pub fn choose(&mut self, key: bool, better: bool, now: u64) -> u8 {
        let time = now.saturating_sub(self.looked) as f64 / 1e6;
        self.looked = now;
        self.room = (self.room + self.rate * time).min(self.rate * BURST);
        let nothing = Detail::default();
        let mut work = Work { key: nothing, new: nothing, moved: nothing, old: [nothing; REPEAT as usize + 1] };
        let mut worst = 0;
        for seen in &self.seen {
            let old = &mut work.old[usize::from(seen.sent.min(REPEAT))];
            match seen.news {
                _ if key => work.key.add(seen.block),
                News::New => work.new.add(seen.block),
                News::Moved => {
                    work.moved.add(seen.block);
                    old.add(seen.block);
                }
                News::Nothing => {
                    old.add(seen.block);
                    if seen.block.fine > 0 {
                        worst = worst.max(seen.sent);
                    }
                }
            }
        }
        let nothing_new = self.seen.iter().all(|s| s.news == News::Nothing) && !key;
        let quality = if nothing_new && worst <= EXACT {
            REPEAT
        } else {
            let next = worst.saturating_sub(STEP).max(BEST);
            let lost = self.lost[self.way];
            // The encoder may find less than it did so far, because the page moves a little faster now.
            let doubt = self.lost[self.way + usize::from((1..LOST.len() - 1).contains(&self.way))];
            let news = |q| self.bits(Parts { still: 0.0, ..work.parts(q) }, lost);
            let found = work.moved.fine * (1.0 - lost) / (work.moved.fine + work.new.fine).max(1.0);
            // Something new may have come in between. A whole new page comes first.
            let (room, most, coarsest) = match (key, better && news(next) <= self.rate * BURST) {
                (true, _) => (self.rate * LONG, f64::MAX, WORST),
                (_, true) => (self.room.max(ENOUGH), f64::MAX, next),
                _ => {
                    (self.room.max(self.rate * LEAST), self.rate * (BURST + (SHORT - BURST) * found), WORST)
                }
            };
            let fits = |q: &u8| {
                let parts = work.parts(*q);
                self.bits(parts, lost) <= room && news(*q) <= most && self.bits(parts, doubt) <= self.rate * LONG
            };
            // If nothing fits, a picture that looks perfect already stays as it is.
            let otherwise = if nothing_new && worst <= BEST { REPEAT } else { coarsest };
            // Somebody waits for a key picture, so that one is quick rather than exact.
            let exact = (better && !key).then_some(EXACT);
            exact.into_iter().chain(BEST..coarsest).find(fits).unwrap_or(otherwise)
        };
        (self.key, self.quality, self.parts) = (key, quality, work.parts(quality));
        quality
    }

    /// The quality number for the same picture once more, if it must not change anything for the viewer.
    /// What the viewer has stays as it is known, so the next better picture is not affected.
    pub fn repeat(&mut self) -> u8 {
        (self.key, self.quality, self.parts) = (false, REPEAT, Parts::default());
        REPEAT
    }

    /// The size of a picture if the encoder does not find this part of what was moved.
    fn bits(&self, parts: Parts, lost: f64) -> f64 {
        parts.still * self.still + (parts.new + parts.moved * lost) * self.fresh
    }

    /// The picture came out this large.
    pub fn spent(&mut self, bytes: usize) {
        let bits = bytes as f64 * 8.0;
        self.room = (self.room - bits).max(-self.rate * LONG);
        let Parts { still, new, moved } = self.parts;
        let expected = self.bits(self.parts, self.lost[self.way]);
        let lost = &mut self.lost[self.way];
        let (still_bits, new_bits, moved_bits) = (still * self.still, new * self.fresh, moved * *lost * self.fresh);
        // Tiny pictures consist mostly of headers and teach nothing.
        if expected.max(bits) > 20_000.0 {
            if moved_bits + new_bits > expected * 0.7 || moved > 0.0 && bits > expected {
                if moved_bits < new_bits {
                    self.fresh = ((self.fresh + (bits - still_bits - moved_bits) / new) / 2.0).clamp(0.2, 8.0);
                } else {
                    let share = (bits - still_bits - new_bits) / (moved * self.fresh);
                    // The next picture must not be too large again. Good news can wait.
                    *lost = if share > *lost { share } else { (*lost + share) / 2.0 };
                    self.fresh = (self.fresh * lost.max(1.0)).min(8.0);
                    *lost = lost.clamp(0.02, 1.0);
                }
            } else if still_bits > expected * 0.7 {
                self.still = self.still * 0.7 + ((bits - new_bits - moved_bits) / still).clamp(0.8, 4.0) * 0.3;
            }
        }
        // What the encoder found again is as good as before, the rest is not.
        let again = if moved > 0.0 { ((bits - still_bits) / (moved * self.fresh) * 1.5).clamp(0.0, 1.0) } else { 1.0 };
        for seen in &mut self.seen {
            let coarser = self.quality.saturating_sub(seen.sent);
            seen.sent = match seen.news {
                // After the best key picture, a second one at the same quality still gains a lot.
                _ if self.key => self.quality.max(BEST + 1),
                News::New => self.quality,
                News::Moved if coarser > 0 => seen.sent + (f64::from(coarser) * again).ceil() as u8,
                _ => seen.sent.min(self.quality),
            };
            seen.news = News::Nothing;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nodedesk_wire::{pacer::Pacer, Pace};
    use std::collections::VecDeque;
    use std::time::Duration;

    const MBIT: u32 = 1_000_000;
    /// 1920 x 1200 pixels.
    const BLOCKS: usize = 60 * 38;

    /// The detail of a block in a page full of text, as measured. `print` tells pages apart.
    fn text(print: u32) -> Block {
        Block { print, fine: 7600, coarse: 2560 }
    }

    /// The bits that such a block needed at the qualities 20, 24, 28 ... 48 in a key picture ...
    const KEY: [f64; 8] = [2839.0, 2204.0, 1789.0, 1428.0, 1091.0, 814.0, 551.0, 333.0];
    /// ... and when there was another page before.
    const NEW: [f64; 8] = [2147.0, 1312.0, 832.0, 551.0, 361.0, 249.0, 182.0, 119.0];

    fn bits(table: [f64; 8], block: &Block, quality: u8) -> f64 {
        let at = usize::from(quality.clamp(20, WORST) - 20);
        let (this, next) = (table[at / 4], table[(at / 4 + 1).min(7)]);
        (this + (next - this) * (at % 4) as f64 / 4.0) * f64::from(block.fine) / 7600.0
    }

    fn page(print: u32) -> Vec<Block> {
        vec![text(print); BLOCKS]
    }

    /// What is different in a picture that has something new.
    #[derive(Clone, Copy, PartialEq)]
    enum Change {
        New,
        /// Every picture is a little different.
        Film,
        /// Everything was moved by this many pixels.
        Moved(u32),
    }
    use Change::*;

    /// Stands in for an encoder and needs about as much as the real ones do for such pages.
    struct Encoder {
        budget: Budget,
        blocks: Vec<Block>,
        /// The quality in which the viewer has each block.
        had: Vec<u8>,
        /// How much more it needs for something new than the video hardware.
        weak: f64,
        /// It finds almost everything that was moved up to this distance.
        reach: u32,
    }

    impl Encoder {
        fn new(rate: u32) -> Self {
            Self { budget: Budget::new(rate), blocks: page(0), had: vec![REPEAT; BLOCKS], weak: 1.0, reach: 160 }
        }

        /// The quality and the size in bytes.
        fn picture(&mut self, blocks: Vec<Block>, change: Change, now: u64) -> (u8, usize) {
            self.look(&blocks, change, now);
            self.encode(blocks, change, (false, false), now)
        }

        fn look(&mut self, blocks: &[Block], change: Change, now: u64) {
            self.budget.look(blocks.iter().copied(), now);
            if let Moved(distance) = change {
                self.budget.moved(distance);
            }
        }

        /// The first picture.
        fn key(&mut self, blocks: Vec<Block>) -> (u8, usize) {
            self.look(&blocks, New, 0);
            self.encode(blocks, New, (true, false), 0)
        }

        /// The same picture once more, as the host asks for it.
        fn repeat(&mut self, now: u64) -> (u8, usize) {
            self.encode(self.blocks.clone(), New, (false, true), now)
        }

        fn encode(&mut self, blocks: Vec<Block>, change: Change, (key, better): (bool, bool), now: u64) -> (u8, usize) {
            let quality = self.budget.choose(key, better, now);
            let mut all = 800.0;
            for (i, ((block, old), had)) in blocks.iter().zip(&self.blocks).zip(&mut self.had).enumerate() {
                let steps = f64::from(had.saturating_sub(quality));
                let improved = bits(KEY, block, quality) * steps / (steps + 10.0);
                let lost = match change {
                    New => true,
                    Film => i % 5 == 0,
                    Moved(distance) => distance > self.reach || i % 12 == 0,
                };
                (all, *had) = match block == old {
                    _ if key => (all + bits(KEY, block, quality), quality + 1),
                    false if lost => (all + bits(NEW, block, quality) * self.weak, quality),
                    _ => (all + improved, quality.min(*had)),
                };
            }
            self.blocks = blocks;
            let bytes = (all / 8.0) as usize;
            self.budget.spent(bytes);
            (quality, bytes)
        }

        /// Shows a page until it is sharp. Returns the time.
        fn sharpen(&mut self, mut now: u64) -> u64 {
            for _ in 0..12 {
                now += 200_000;
                self.repeat(now);
            }
            assert!(self.had.iter().all(|had| *had == BEST));
            now
        }
    }

    fn seconds(bytes: usize, rate: u32) -> f64 {
        bytes as f64 * 8.0 / f64::from(rate)
    }

    #[test]
    fn only_a_changed_picture_is_new() {
        let mut budget = Budget::new(MBIT);
        assert!(budget.look(page(1).into_iter(), 0));
        assert!(!budget.look(page(1).into_iter(), 1000));
        let mut other = page(1);
        other[777].print = 2;
        assert!(budget.look(other.clone().into_iter(), 2000));
        assert!(!budget.look(other.into_iter(), 3000));
        assert!(budget.look(vec![text(1); 10].into_iter(), 4000), "another size");
    }

    #[test]
    fn a_new_page_fits_the_link() {
        for (rate, weak) in [2, 6, 16, 40].into_iter().flat_map(|r| [(r * MBIT, 1.0), (r * MBIT, 2.2)]) {
            let mut encoder = Encoder { weak, ..Encoder::new(rate) };
            let (quality, key) = encoder.key(page(1));
            assert!(quality == WORST || seconds(key, rate) < 0.26, "{rate}: key of {key}");
            let first = encoder.picture(page(2), New, 5_000_000);
            assert!(seconds(first.1, rate) < 0.36, "{rate}: {first:?}");
            encoder.picture(page(3), New, 10_000_000);
            let (quality, bytes) = encoder.picture(page(4), New, 15_000_000);
            let time = seconds(bytes, rate);
            assert!([WORST, BEST].contains(&quality) || (0.07..0.15).contains(&time), "{rate}: {quality}, {time} s");
        }
    }

    #[test]
    fn a_still_page_becomes_sharp_and_then_costs_nothing() {
        // How well it ends depends on the link, and on how much of the page is empty.
        for (rate, full, end) in
            [(MBIT / 2, 1, BEST), (6 * MBIT, 1, BEST), (40 * MBIT, 1, EXACT), (2 * MBIT, 20, EXACT)]
        {
            let mut encoder = Encoder::new(rate);
            let mut blocks = page(1);
            blocks[BLOCKS / full..].fill(Block { print: 1, fine: 0, coarse: 0 });
            let (mut last, _) = encoder.key(blocks);
            let mut now = 0;
            for round in 0.. {
                now += 90_000;
                let (quality, bytes) = encoder.repeat(now);
                if quality == REPEAT {
                    assert!(bytes < 1500);
                    break;
                }
                assert!(bytes > 1500 || quality == EXACT, "{rate}: the host would stop too early");
                assert!(quality + STEP <= last || quality == BEST, "{rate}: {last} to {quality}");
                assert!(round < 12, "{rate}: the host does not ask more often");
                last = quality;
            }
            assert_eq!(last, end, "{rate}");
        }
    }

    #[test]
    fn a_key_picture_is_quick_rather_than_exact() {
        let mut encoder = Encoder::new(40 * MBIT);
        encoder.key(page(1));
        assert_eq!(encoder.repeat(1_000_000).0, EXACT);
        // The host wants a key picture and the newest content in one.
        assert_eq!(encoder.encode(page(1), New, (true, true), 2_000_000).0, BEST);
        assert_eq!(encoder.repeat(3_000_000).0, EXACT);
    }

    #[test]
    fn a_small_change_does_not_end_the_sharpening() {
        for rate in [MBIT * 2 / 5, MBIT, 6 * MBIT] {
            let mut encoder = Encoder::new(rate);
            let mut blocks = page(1);
            let (mut last, _) = encoder.key(blocks.clone());
            for round in 1..=12 {
                // Something small blinks whenever a repetition is due, and the link is still full.
                blocks[500].print += 1;
                encoder.look(&blocks, New, round * 90_000);
                let (quality, bytes) = encoder.encode(blocks.clone(), New, (false, true), round * 90_000);
                assert!(last == BEST || quality + STEP <= last || quality == BEST, "{rate}: {last} to {quality}");
                assert!(last == BEST || bytes > 1500, "{rate}: the host would stop at {last}");
                last = quality;
            }
            assert_eq!(last, BEST);
        }
    }

    #[test]
    fn a_push_does_not_count_as_better_or_worse() {
        for rate in [MBIT / 2, 6 * MBIT, 40 * MBIT] {
            let [plain, pushed] = [0, 3].map(|pushes| {
                let mut encoder = Encoder::new(rate);
                encoder.key(page(1));
                let mut all = vec![encoder.picture(page(2), New, 5_000_000).0];
                for round in 1..=12 {
                    let had: Vec<u8> = encoder.budget.seen.iter().map(|s| s.sent).collect();
                    for _ in 0..pushes {
                        assert_eq!(encoder.budget.repeat(), REPEAT);
                        encoder.budget.spent(100);
                    }
                    assert!(encoder.budget.seen.iter().map(|s| s.sent).eq(had));
                    all.push(encoder.repeat(5_000_000 + round * 90_000).0);
                }
                all
            });
            assert_eq!(pushed.last(), Some(&REPEAT), "{rate}: {pushed:?}");
            // Pushes take a little of the room, so one step may be a little coarser.
            assert!(plain.iter().zip(&pushed).all(|(a, b)| a.abs_diff(*b) <= 1), "{rate}: {plain:?} {pushed:?}");
        }
    }

    #[test]
    fn a_new_page_comes_before_a_better_old_one() {
        let [asked, plain] = [true, false].map(|better| {
            let mut encoder = Encoder::new(16 * MBIT);
            encoder.key(page(1));
            encoder.repeat(90_000);
            // A page appears at the moment when the old one should be improved.
            encoder.look(&page(2), New, 5_000_000);
            encoder.encode(page(2), New, (false, better), 5_000_000)
        });
        assert_eq!(asked, plain);
        assert!(asked.1 < 250_000, "{asked:?}");
    }

    #[test]
    fn typing_is_sharp_and_does_not_send_the_whole_page_again() {
        let mut encoder = Encoder::new(6 * MBIT);
        let mut blocks = page(1);
        encoder.key(blocks.clone());
        // The page is still coarse. A letter must not make it perfect at once.
        blocks[500].print = 2;
        let (_, bytes) = encoder.picture(blocks.clone(), New, 200_000);
        assert!(bytes < 95_000, "{bytes}");
        encoder.sharpen(300_000);
        blocks[500].print = 3;
        let (quality, bytes) = encoder.picture(blocks, New, 5_000_000);
        assert_eq!(quality, BEST);
        assert!(bytes < 1000, "{bytes}");
    }

    #[test]
    fn a_film_uses_the_rate_at_any_pace() {
        for (pace, rate) in [(16_667, 6 * MBIT), (47_000, 6 * MBIT), (47_000, 16 * MBIT), (100_000, 2 * MBIT)] {
            let mut encoder = Encoder::new(rate);
            encoder.key(page(1));
            let film = (2..60).map(|i| encoder.picture(page(i), Film, 1_000_000 + u64::from(i) * pace).1);
            let used = film.skip(10).sum::<usize>() as f64 * 8.0 / (48.0 * pace as f64 / 1e6) / f64::from(rate);
            // Pictures that seldom come are rather quick than fine.
            assert!((0.4..1.1).contains(&used), "{pace} us, {rate} bit/s: uses {used}");
        }
    }

    #[test]
    fn a_film_does_not_keep_the_rest_of_the_screen_coarse() {
        let mut encoder = Encoder::new(3 * MBIT);
        let mut blocks = page(1);
        encoder.key(blocks.clone());
        for i in 2..100 {
            blocks[..BLOCKS / 6].fill(Block { print: i, fine: 2000, coarse: 200 });
            let (_, bytes) = encoder.picture(blocks.clone(), Film, u64::from(i) * 47_000);
            assert!(seconds(bytes, 3 * MBIT) < 0.2, "{bytes}");
        }
        assert!(encoder.had[BLOCKS - 1] <= 30, "still at {}", encoder.had[BLOCKS - 1]);
    }

    #[test]
    fn a_new_scene_after_motion_stays_small() {
        let mut encoder = Encoder::new(6 * MBIT);
        encoder.key(page(1));
        for i in 2..40 {
            encoder.picture(page(i), Film, 1_000_000 + u64::from(i) * 47_000);
        }
        // A page that loads: empty for a moment, then full. That is no motion.
        encoder.picture(vec![Block { print: 1, fine: 0, coarse: 0 }; BLOCKS], New, 2_900_000);
        let (quality, bytes) = encoder.picture(page(41), New, 3_000_000);
        assert!(quality == WORST || bytes < 95_000, "{quality}: {bytes}");
    }

    #[test]
    fn a_page_stays_sharp_while_it_is_scrolled_slowly() {
        for rate in [3 * MBIT, 6 * MBIT] {
            let mut encoder = Encoder::new(rate);
            encoder.key(page(1));
            let start = encoder.sharpen(0);
            for i in 2..40 {
                let (quality, bytes) = encoder.picture(page(i), Moved(14), start + u64::from(i) * 47_000);
                assert!(quality <= 32, "{rate}: {quality} in picture {i}");
                assert!(seconds(bytes, rate) < 0.1, "{rate}: {bytes} in picture {i}");
            }
        }
    }

    #[test]
    fn motion_that_the_encoder_does_not_find_again_stays_small() {
        // Slowly at first, then with a jump. The other way round it learns that this one can do more.
        for (reach, weak) in [(16, 2.2), (32, 1.0), (320, 1.0)] {
            let rate = 6 * MBIT;
            let mut encoder = Encoder { reach, weak, ..Encoder::new(rate) };
            encoder.key(page(1));
            let mut now = encoder.sharpen(0);
            let mut first = 0;
            for (i, distance) in [14; 10].into_iter().chain([250; 10]).chain([14; 10]).chain([250; 10]).enumerate() {
                now += 100_000;
                let (quality, bytes) = encoder.picture(page(i as u32 + 2), Moved(distance), now);
                assert!(seconds(bytes, rate) < 0.25, "reach {reach}, picture {i} by {distance}: {bytes} at {quality}");
                if i == 10 {
                    first = quality;
                }
                if i == 30 && reach == 320 {
                    assert!(quality < first, "{quality} after {first}");
                }
            }
        }
    }

    #[test]
    fn the_lines_of_a_picture_show_the_motion() {
        use crate::motion::tests::page as lines;
        let mut budget = Budget::new(MBIT);
        budget.look(page(1).into_iter(), 0);
        budget.look_closer(lines(0, 0));
        budget.choose(true, false, 0);
        budget.spent(1000);
        // Longer ago than anything that is taken for motion otherwise.
        budget.look(page(2).into_iter(), 5_000_000);
        budget.look_closer(lines(40, 0));
        assert_eq!(budget.way, 6, "32 to 63 pixels");
        assert!(budget.seen.iter().all(|s| s.news == News::Moved));
        budget.spent(1000);
        budget.look(page(3).into_iter(), 10_000_000);
        budget.look_closer(lines(5000, 0));
        assert_eq!(budget.way, 0);
        assert!(budget.seen.iter().all(|s| s.news == News::New));
    }

    #[test]
    fn a_new_rate_counts_at_once() {
        let mut encoder = Encoder::new(MBIT);
        encoder.key(page(0));
        let mut now = 1_000_000;
        let mut print = 1;
        for rate in [MBIT, 15 * MBIT, 3 * MBIT] {
            encoder.budget.set_rate(rate);
            let mut bytes = vec![];
            for _ in 0..30 {
                now += 47_000;
                print += 1;
                bytes.push(encoder.picture(page(print), Film, now).1);
            }
            let used = seconds(bytes[5..].iter().sum(), rate) / (25.0 * 0.047);
            assert!((0.5..1.15).contains(&used) || rate == MBIT, "{rate}: {used}");
        }
    }

    /// Scrolls a page by `speed` pixels in a second with the host's speed control on top, over
    /// a link that carries `mbit`. Returns what was used, the rate at the end and the longest wait.
    fn over_a_link(mbit: f64, pace_ms: u64, speed: u64) -> (f64, f64, Duration) {
        const SECONDS: u64 = 20;
        let trip = Duration::from_millis(30);
        let way = nodedesk_wire::Way { direct: true, trip };
        let mut pacer = Pacer::new(way, 120_000, 16 * MBIT, 60);
        let mut encoder = Encoder::new(pacer.rate());
        let time = |bytes: usize| Duration::from_secs_f64(bytes as f64 * 8.0 / (mbit * 1e6));
        let mut answers: VecDeque<(Duration, u32, Pace)> = VecDeque::new();
        let (mut free, mut sent, mut worst, mut place) = (Duration::ZERO, 0, Duration::ZERO, 0);
        let half = Duration::from_secs(SECONDS / 2);
        for i in 0..SECONDS * 1000 / pace_ms {
            let now = Duration::from_millis(i * pace_ms);
            while answers.front().is_some_and(|a| a.0 <= now) {
                let Some((at, id, pace)) = answers.pop_front() else { break };
                pacer.answered(id, way, pace, at);
                encoder.budget.set_rate(pacer.rate());
            }
            if pacer.wait(now) != Some(Duration::ZERO) {
                continue;
            }
            let blocks = page(i as u32 + 1);
            let next = i * pace_ms * speed / 1000;
            let moved = Moved((next - std::mem::replace(&mut place, next)) as u32);
            let (_, bytes) = if i == 0 { encoder.key(blocks) } else { encoder.picture(blocks, moved, now.as_micros() as u64) };
            pacer.sent(i as u32, bytes, now);
            free = free.max(now) + time(bytes);
            // The first packets tell nothing about the speed.
            let told = bytes.saturating_sub(2400);
            answers.push_back((free + trip, i as u32, Pace { bytes: told as u32, time: time(told) }));
            if now > half {
                sent += bytes;
                worst = worst.max(free - now);
            }
        }
        (sent as f64 * 8.0 / 1e6 / half.as_secs_f64(), f64::from(pacer.rate()) / 1e6, worst)
    }

    #[test]
    fn the_speed_control_finds_what_the_link_carries() {
        for (mbit, pace) in [(3.0, 47), (6.0, 17), (12.0, 47), (12.0, 17), (50.0, 47), (50.0, 17)] {
            // In a second one screen high, and much faster than any encoder can follow.
            for speed in [1500, 5000] {
                let (used, rate, wait) = over_a_link(mbit, pace, speed);
                let what = format!("{mbit} Mbit/s, every {pace} ms, {speed} pixels/s");
                assert!(used > mbit.min(16.0) * 0.45, "{what}: {used} used, rate {rate}, wait {wait:?}");
                assert!(wait < Duration::from_millis(250), "{what}: waits {wait:?}");
            }
        }
    }
}
