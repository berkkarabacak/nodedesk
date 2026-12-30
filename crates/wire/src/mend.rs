//! Brings back what got lost on the way without asking for it again.
//!
//! A lost packet is sent a second time, but that takes a whole trip and more, and everything after it has to wait. So
//! patches go along beside a stream. What was sent is written in rows, one below the other, and a patch holds one
//! number for every column. A row is longer than what a packet carries, so whatever packet gets lost, every column
//! misses at most one byte of it. With one patch that byte can be worked out, with two patches it can be two.
//!
//! The stream itself still brings everything. Whoever does not know patches, or gets none, only waits longer.

use std::collections::VecDeque;

/// At the beginning of each patch: the stream, where its part begins there, how long that is, how long a row is, which
/// patch of the part this is, and at which column it begins.
pub const HEAD: usize = 18;
/// So much more of a stream than of the numbers of a patch fits into a packet, and a bit to spare: 24 bytes were seen.
/// A row that is one byte too short for a packet makes its patch useless.
pub const MORE: usize = 40;
/// Never more rows than this, or two patches for them would be too few.
pub const ROWS: usize = 12;
/// More patches than this for one part are not known.
pub const PATCHES: usize = 2;
/// What was read already stays for so long, because a patch needs what it does not bring back.
const KEPT: usize = 64 << 10;
const FULL: usize = 256 << 10;
/// So many patches wait for the rest of their part.
const WAITING: usize = 96;

/// Counting without ever leaving a byte: adding is `^`, and this is multiplying by two.
const fn twice(byte: u8) -> u8 {
    (byte << 1) ^ if byte & 0x80 != 0 { 0x1d } else { 0 }
}

const POWERS: [u8; 512] = {
    let (mut all, mut n, mut byte) = ([0; 512], 0, 1);
    while n < 512 {
        all[n] = byte;
        byte = twice(byte);
        n += 1;
    }
    all
};

const LOGS: [u8; 256] = {
    let (mut all, mut n) = ([0; 256], 0);
    while n < 255 {
        all[POWERS[n] as usize] = n as u8;
        n += 1;
    }
    all
};

fn times(a: u8, b: u8) -> u8 {
    if a == 0 || b == 0 {
        return 0;
    }
    POWERS[LOGS[a as usize] as usize + LOGS[b as usize] as usize]
}

/// `b` is never 0 here.
fn over(a: u8, b: u8) -> u8 {
    if a == 0 {
        return 0;
    }
    POWERS[LOGS[a as usize] as usize + 255 - LOGS[b as usize] as usize]
}

/// How many patches a part of so many rows needs, so that only about one in 300 has to wait, if this share of all
/// packets gets lost.
pub fn needed(rows: usize, lost: f64) -> usize {
    if lost <= 0.001 {
        return 0;
    }
    (1..PATCHES)
        .find(|patches| {
            let all = rows + patches;
            let mut chance = (1.0 - lost).powi(all as i32);
            let mut fine = chance;
            for n in 0..*patches {
                chance *= lost / (1.0 - lost) * (all - n) as f64 / (n + 1) as f64;
                fine += chance;
            }
            1.0 - fine < 0.003
        })
        .unwrap_or(PATCHES)
}

/// The patches for `part`, which begins at `start` in this stream. A patch may be `room` bytes long, all in all.
pub fn patches(stream: u32, start: u64, part: &[u8], count: usize, room: usize) -> Vec<Vec<u8>> {
    if part.is_empty() || room <= HEAD + MORE {
        return vec![];
    }
    let width = if part.len() + HEAD <= room { part.len() } else { room - HEAD + MORE };
    let mut all = vec![];
    // One row has nothing to be mixed with, so its second patch would be the same.
    for which in 0..count.min(PATCHES) {
        let mut sums = vec![0; width];
        for row in part.chunks(width).rev() {
            if which == 1 {
                sums.iter_mut().for_each(|sum| *sum = twice(*sum));
            }
            sums.iter_mut().zip(row).for_each(|(sum, byte)| *sum ^= byte);
        }
        // The first one is as long as a packet. The few columns that are left go along with something else.
        for (n, columns) in sums.chunks(room - HEAD).enumerate() {
            let mut patch = Vec::with_capacity(HEAD + columns.len());
            patch.extend(stream.to_be_bytes());
            patch.extend(&start.to_be_bytes()[2..]);
            patch.extend(&(part.len() as u32).to_be_bytes()[1..]);
            patch.extend((width as u16).to_be_bytes());
            patch.push(which as u8);
            patch.extend(((n * (room - HEAD)) as u16).to_be_bytes());
            patch.extend(columns);
            all.push(patch);
        }
    }
    all
}

/// For which stream this patch is.
pub fn stream(patch: &[u8]) -> Option<u32> {
    patch.first_chunk().map(|id| u32::from_be_bytes(*id))
}

/// The patches of one part.
#[derive(Debug)]
struct Part {
    start: u64,
    length: usize,
    width: usize,
    /// The sums of each patch, and how many of its columns are there from the beginning and from the end.
    sums: [Option<(Vec<u8>, usize, usize)>; PATCHES],
}

impl Part {
    fn end(&self) -> u64 {
        self.start + self.length as u64
    }

    /// What this patch says about a column.
    fn sum(&self, which: usize, column: usize) -> Option<u8> {
        let (sums, first, last) = self.sums[which].as_ref()?;
        (column < *first || column >= *last).then(|| sums[column])
    }
}

/// Puts a stream together from pieces that come in any order, and from patches.
#[derive(Debug)]
pub struct Quilt {
    /// Where in the stream `data` begins, and up to where it was read.
    from: u64,
    read: u64,
    data: Vec<u8>,
    /// The pieces that are there, in order and never touching each other.
    have: Vec<(u64, u64)>,
    parts: VecDeque<Part>,
    /// What does not fit into so many bytes after `read` is not kept.
    most: usize,
    /// The bytes that patches brought back.
    mended: u64,
}

impl Quilt {
    /// The first piece begins at `start`.
    pub fn new(start: u64, most: usize) -> Self {
        let have = vec![(start, start)];
        Self { from: start, read: start, data: vec![], have, parts: VecDeque::new(), most, mended: 0 }
    }

    pub fn mended(&self) -> u64 {
        self.mended
    }

    /// Returns false if this is too far ahead.
    #[must_use]
    pub fn piece(&mut self, at: u64, bytes: &[u8]) -> bool {
        let end = at + bytes.len() as u64;
        if end > self.read + self.most as u64 {
            return false;
        }
        // What was read already is known.
        let skip = (self.read.saturating_sub(at) as usize).min(bytes.len());
        if skip < bytes.len() {
            self.put(at + skip as u64, &bytes[skip..]);
        }
        self.mend(at, end);
        true
    }

    /// One that makes no sense is left out.
    pub fn patch(&mut self, patch: &[u8]) {
        let Some((head, columns)) = patch.split_at_checked(HEAD) else { return };
        let number = |bytes: &[u8]| bytes.iter().fold(0u64, |sum, byte| sum << 8 | u64::from(*byte));
        let (start, length, width) = (number(&head[4..10]), number(&head[10..13]) as usize, number(&head[13..15]) as usize);
        let (which, first) = (head[15] as usize, number(&head[16..18]) as usize);
        let end = start + length as u64;
        let fits = which < PATCHES && width > 0 && (1..=ROWS * width).contains(&length) && first + columns.len() <= width;
        if !fits || start < self.from || end > self.read + self.most as u64 || self.has(start, end) {
            return;
        }
        let same = |part: &Part| (part.start, part.length, part.width) == (start, length, width);
        let place = self.parts.iter().position(same).unwrap_or_else(|| {
            if self.parts.len() >= WAITING {
                self.parts.pop_front();
            }
            self.parts.push_back(Part { start, length, width, sums: [const { None }; PATCHES] });
            self.parts.len() - 1
        });
        let (sums, front, back) = self.parts[place].sums[which].get_or_insert_with(|| (vec![0; width], 0, width));
        sums[first..first + columns.len()].copy_from_slice(columns);
        if first <= *front {
            *front = (*front).max(first + columns.len());
        }
        if first + columns.len() >= *back {
            *back = (*back).min(first);
        }
        self.mend(start, end);
    }

    /// Everything that can be read now, in order and only once.
    pub fn take(&mut self) -> &[u8] {
        let first = self.have.first().map_or(self.read, |piece| piece.1).max(self.read);
        let gone = (self.read - self.from) as usize;
        if gone > FULL {
            self.data.drain(..gone - KEPT);
            self.from = self.read - KEPT as u64;
            let from = self.from;
            self.have[0].0 = self.have[0].0.max(from);
            self.parts.retain(|part| part.start >= from);
        }
        let old = std::mem::replace(&mut self.read, first);
        &self.data[(old - self.from) as usize..(first - self.from) as usize]
    }

    fn put(&mut self, at: u64, bytes: &[u8]) {
        let (place, end) = ((at - self.from) as usize, at + bytes.len() as u64);
        if self.data.len() < place + bytes.len() {
            self.data.resize(place + bytes.len(), 0);
        }
        self.data[place..place + bytes.len()].copy_from_slice(bytes);
        let first = self.have.partition_point(|piece| piece.1 < at);
        let last = self.have.partition_point(|piece| piece.0 <= end);
        let mut whole = (at, end);
        if first < last {
            whole = (at.min(self.have[first].0), end.max(self.have[last - 1].1));
        }
        self.have.splice(first..last, [whole]);
    }

    fn has(&self, from: u64, to: u64) -> bool {
        self.have.iter().any(|piece| piece.0 <= from && to <= piece.1)
    }

    /// Looks whether something between these places can be worked out now.
    fn mend(&mut self, from: u64, to: u64) {
        let mut n = 0;
        while let Some(part) = self.parts.get(n) {
            let (start, end) = (part.start, part.end());
            if start >= to || end <= from {
                n += 1;
            } else if self.has(start, end) {
                self.parts.remove(n);
            } else if let Some(bytes) = self.work_out(part) {
                let had = |piece: &(u64, u64)| piece.1.min(end).saturating_sub(piece.0.max(start));
                self.mended += end - start - self.have.iter().map(had).sum::<u64>();
                self.put(start, &bytes);
                self.parts.remove(n);
            } else {
                n += 1;
            }
        }
    }

    /// The whole part, if its patches are enough for what is missing.
    fn work_out(&self, part: &Part) -> Option<Vec<u8>> {
        let mut bytes = vec![0; part.length];
        let mut there = vec![false; part.length];
        let mut missing = part.length;
        for (from, to) in &self.have {
            let (from, to) = ((*from).max(part.start), (*to).min(part.end()));
            if from < to {
                let (first, last) = ((from - part.start) as usize, (to - part.start) as usize);
                let place = (from - self.from) as usize;
                bytes[first..last].copy_from_slice(&self.data[place..place + last - first]);
                there[first..last].fill(true);
                missing -= last - first;
            }
        }
        if missing > part.width * part.sums.iter().flatten().count() {
            return None;
        }
        for column in 0..part.width.min(part.length) {
            let rows = || (column..part.length).step_by(part.width);
            let mut lost = rows().enumerate().filter(|(_, at)| !there[*at]);
            let (Some(a), b) = (lost.next(), lost.next()) else { continue };
            if lost.next().is_some() {
                return None;
            }
            // What is left of the sums when everything that is there is taken away.
            let left = |which: usize| {
                let mut sum = part.sum(which, column)?;
                for (row, at) in rows().enumerate().filter(|(_, at)| there[*at]) {
                    sum ^= if which == 0 { bytes[at] } else { times(bytes[at], POWERS[row]) };
                }
                Some(sum)
            };
            match b {
                None => {
                    bytes[a.1] = match left(0) {
                        Some(sum) => sum,
                        None => over(left(1)?, POWERS[a.0]),
                    }
                }
                Some(b) => {
                    let (plain, weighed) = (left(0)?, left(1)?);
                    bytes[b.1] = over(weighed ^ times(plain, POWERS[a.0]), POWERS[a.0] ^ POWERS[b.0]);
                    bytes[a.1] = plain ^ bytes[b.1];
                }
            }
        }
        Some(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same numbers in every run.
    struct Dice(u64);

    impl Dice {
        fn next(&mut self, below: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 20) as usize % below
        }
    }

    fn bytes(count: usize, dice: &mut Dice) -> Vec<u8> {
        (0..count).map(|_| dice.next(256) as u8).collect()
    }

    fn all(quilt: &mut Quilt) -> Vec<u8> {
        quilt.take().to_vec()
    }

    #[test]
    fn any_lost_packets_come_back() {
        let mut dice = Dice(7);
        for round in 0..3000 {
            let room = 100 + dice.next(100);
            let carries = room - HEAD + dice.next(MORE + 1);
            let (count, start) = (1 + dice.next(2), 1 + dice.next(1 << 40) as u64);
            let most = (room - HEAD + MORE) * ROWS;
            let part = bytes(1 + dice.next(most), &mut dice);
            // The packets begin anywhere, because something else was before.
            let first = dice.next(carries) + 1;
            let mut packets = vec![(0, &part[..first.min(part.len())])];
            for (n, packet) in part[first.min(part.len())..].chunks(carries).enumerate() {
                packets.push((first + n * carries, packet));
            }
            let lost: Vec<_> = (0..count).map(|_| dice.next(packets.len())).collect();
            let mut quilt = Quilt::new(start, 1 << 20);
            let patches = patches(9, start, &part, count, room);
            assert!(patches.iter().all(|patch| patch.len() <= room && stream(patch) == Some(9)));
            let mut things: Vec<Result<(usize, &[u8]), _>> = patches.iter().map(Err).collect();
            things.extend(packets.iter().enumerate().filter(|(n, _)| !lost.contains(n)).map(|(_, packet)| Ok(*packet)));
            while !things.is_empty() {
                match things.swap_remove(dice.next(things.len())) {
                    Ok((at, packet)) => assert!(quilt.piece(start + at as u64, packet)),
                    Err(patch) => quilt.patch(patch),
                }
            }
            assert!(all(&mut quilt) == part, "round {round}, {count} patches, {} bytes", part.len());
            // Later the lost ones come all the same.
            for n in lost {
                assert!(quilt.piece(start + packets[n].0 as u64, packets[n].1));
            }
            assert!(all(&mut quilt).is_empty());
        }
    }

    #[test]
    fn too_much_lost_only_waits() {
        let mut dice = Dice(3);
        let part = bytes(1000, &mut dice);
        let mut quilt = Quilt::new(0, 1 << 20);
        for patch in patches(1, 0, &part, 2, 150) {
            quilt.patch(&patch);
        }
        assert!(quilt.piece(0, &part[..400]));
        assert_eq!(all(&mut quilt), part[..400]);
        assert!(quilt.piece(800, &part[800..]));
        assert!(all(&mut quilt).is_empty());
        // With this one only two are missing.
        assert!(quilt.piece(400, &part[400..540]));
        assert_eq!(all(&mut quilt), part[400..]);
        assert_eq!(quilt.mended(), 260);
    }

    #[test]
    fn a_long_stream_with_losses() {
        let mut dice = Dice(11);
        let whole = bytes(3 << 20, &mut dice);
        let (mut quilt, mut got) = (Quilt::new(0, 1 << 20), Vec::<u8>::new());
        let mut late = VecDeque::<(usize, &[u8])>::new();
        let mut at = 0;
        while at < whole.len() {
            let part = &whole[at..(at + 1 + dice.next(14_000)).min(whole.len())];
            for patch in patches(1, at as u64, part, 2, 1200) {
                if dice.next(20) > 0 {
                    quilt.patch(&patch);
                }
            }
            for (n, packet) in part.chunks(1190).enumerate() {
                match dice.next(20) {
                    0 => late.push_back((at + n * 1190, packet)),
                    _ => assert!(quilt.piece((at + n * 1190) as u64, packet)),
                }
            }
            if late.len() > 6 {
                let (at, packet) = late.pop_front().unwrap();
                assert!(quilt.piece(at as u64, packet));
            }
            got.extend(quilt.take());
            at += part.len();
            assert!(quilt.data.len() < 1 << 20 && quilt.parts.len() <= WAITING);
        }
        for (at, packet) in late {
            assert!(quilt.piece(at as u64, packet));
        }
        got.extend(quilt.take());
        assert!(got == whole);
        assert!(quilt.mended() > 50_000, "{}", quilt.mended());
    }

    #[test]
    fn nonsense_does_no_harm() {
        let mut dice = Dice(5);
        let mut quilt = Quilt::new(100, 10_000);
        assert!(!quilt.piece(100, &[0; 10_001]));
        assert!(quilt.piece(100, &[1; 50]) && quilt.piece(50, &[1; 20]));
        for _ in 0..200_000 {
            let length = dice.next(60);
            let mut patch = bytes(length, &mut dice);
            // Most of them have a head that could be right.
            if length > HEAD && dice.next(4) > 0 {
                patch[..10].fill(0);
                patch[10..12].fill(0);
                patch[13] = 0;
                patch[14] %= 60;
                patch[15] %= 3;
                patch[16] = 0;
                patch[17] %= 60;
            }
            quilt.patch(&patch);
        }
        assert!(quilt.data.len() <= 10_100 && quilt.parts.len() <= WAITING);
    }

    #[test]
    fn no_more_patches_than_needed() {
        assert_eq!([needed(10, 0.0), needed(1, 0.0005)], [0, 0]);
        assert_eq!([needed(1, 0.03), needed(6, 0.01), needed(2, 0.02)], [1, 1, 1]);
        assert_eq!([needed(12, 0.01), needed(3, 0.1)], [2, 2]);
    }
}
