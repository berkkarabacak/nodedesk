//! Decides what of the microphone goes to the PC. Where the network costs by the amount, silence stays here.

use std::borrow::Cow;

/// Up to this loudness nobody speaks, as the root of the mean square of samples of 16 bits. A quiet room has less.
/// Too low a value only costs data, too high a one would cost words.
const LEVEL: u64 = 20;
/// So many parts of a second go along from before a word, because it may begin softly.
const BEFORE: usize = 10;
/// The pauses of somebody who speaks are shorter than this, in seconds.
const LONG: usize = 3;
/// Loudness is looked at in so many parts of a second, so that a short word does not get lost between silence.
const LOOKS: usize = 100;

pub struct Quiet {
    rate: usize,
    /// So many samples in a row were quiet.
    still: usize,
    /// The newest ones that were not sent.
    before: Vec<i16>,
}

impl Quiet {
    /// `rate` is the number of samples per second.
    pub fn new(rate: u32) -> Self {
        Self { rate: rate as usize, still: 0, before: vec![] }
    }

    /// Takes the next samples and returns what goes to the PC now. Usually it is just these. It is nothing while a
    /// long silence would cost something, and after that also what came shortly before.
    pub fn next<'a>(&mut self, samples: &'a [i16], metered: bool) -> Cow<'a, [i16]> {
        for part in samples.chunks((self.rate / LOOKS).max(1)) {
            self.still = if loud(part) { 0 } else { self.still.saturating_add(part.len()) };
        }
        if metered && self.still >= self.rate.saturating_mul(LONG) {
            self.before.extend_from_slice(samples);
            let old = self.before.len().saturating_sub(self.rate / BEFORE);
            self.before.drain(..old);
            return Cow::Borrowed(&[]);
        }
        if self.before.is_empty() {
            return Cow::Borrowed(samples);
        }
        let mut all = std::mem::take(&mut self.before);
        all.extend_from_slice(samples);
        Cow::Owned(all)
    }
}

fn loud(samples: &[i16]) -> bool {
    let sum: u64 = samples.iter().map(|sample| u64::from(sample.unsigned_abs()).pow(2)).sum();
    sum > LEVEL * LEVEL * samples.len() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNDER: i16 = LEVEL as i16 - 1;
    const OVER: i16 = LEVEL as i16 + 1;

    /// A steady noise of so many milliseconds.
    fn noise(rate: u32, time: usize, loudness: i16) -> Vec<i16> {
        (0..rate as usize * time / 1000).map(|n| if n % 2 == 0 { loudness } else { -loudness }).collect()
    }

    /// All that is sent, for what the microphone gives in pieces of 20 ms.
    fn sent(quiet: &mut Quiet, samples: &[i16], metered: bool) -> Vec<i16> {
        samples.chunks(quiet.rate / 50).flat_map(|piece| quiet.next(piece, metered).into_owned()).collect()
    }

    #[test]
    fn everything_is_sent_where_it_costs_nothing() {
        let mut quiet = Quiet::new(16_000);
        let silence = noise(16_000, 10_000, 0);
        assert_eq!(sent(&mut quiet, &silence, false), silence);
    }

    #[test]
    fn a_long_silence_is_not_sent_and_no_word_is_cut() {
        // Every sample of the silence before is another one, so that a missing or doubled one would show.
        let silence: Vec<i16> = (0..160_000).map(|n| (n % 37) as i16 - 18).collect();
        for rate in [8_000, 16_000, 44_100, 48_000] {
            let mut quiet = Quiet::new(rate);
            // The first three seconds go, until it is sure.
            let first = sent(&mut quiet, &silence, true);
            let long = rate as usize * 3;
            assert!(first.len() < long && first.len() + rate as usize / 25 >= long, "{rate}: {}", first.len());
            assert_eq!(first, silence[..first.len()]);
            assert_eq!(quiet.before.len(), rate as usize / 10);
            // A word begins in the middle of a piece.
            let word = [noise(rate, 13, 0), noise(rate, 187, 3000)].concat();
            let next = sent(&mut quiet, &word, true);
            let before = &silence[silence.len() - rate as usize / 10..];
            assert_eq!(next, [before, &word].concat(), "{rate}");
        }
    }

    #[test]
    fn pauses_between_words_are_sent() {
        let mut quiet = Quiet::new(16_000);
        let speech = [noise(16_000, 300, 500), noise(16_000, 2_900, 3)].concat().repeat(5);
        assert_eq!(sent(&mut quiet, &speech, true), speech);
        // After the last word it takes the same three seconds.
        let rest = sent(&mut quiet, &noise(16_000, 20_000, 3), true).len();
        assert!((1_000..=1_600).contains(&rest), "{rest}");
    }

    #[test]
    fn the_level_is_a_sharp_line() {
        for (loudness, silent) in [(0, true), (UNDER, true), (LEVEL as i16, true), (OVER, false), (i16::MIN, false)] {
            let mut quiet = Quiet::new(16_000);
            sent(&mut quiet, &noise(16_000, 3_000, 0), true);
            let noise: Vec<i16> = vec![loudness; 16_000];
            assert_eq!(sent(&mut quiet, &noise, true).is_empty(), silent, "{loudness}");
        }
    }

    #[test]
    fn a_short_sound_in_a_large_piece_is_heard() {
        let mut quiet = Quiet::new(16_000);
        sent(&mut quiet, &noise(16_000, 5_000, 0), true);
        let mut second = noise(16_000, 1_000, 0);
        second[8_000..8_160].copy_from_slice(&noise(16_000, 10, 40));
        assert_eq!(quiet.next(&second, true).len(), 16_000 + 1_600);
    }

    #[test]
    fn the_network_may_change_in_the_middle() {
        let mut quiet = Quiet::new(16_000);
        let silence = noise(16_000, 5_000, 2);
        // The silence of before counts, so it stops at once.
        assert_eq!(sent(&mut quiet, &silence, false).len(), silence.len());
        assert!(sent(&mut quiet, &silence, true).is_empty());
        // And it goes on without a hole in what was not sent yet.
        let piece = noise(16_000, 20, 2);
        assert_eq!(quiet.next(&piece, false).len(), 1_600 + 320);
        assert_eq!(quiet.next(&piece, false), piece);
        assert!(quiet.next(&piece, true).is_empty());
    }

    #[test]
    fn strange_pieces_and_rates_do_no_harm() {
        for rate in [0, 1, 7, 99, 101, 384_000] {
            let mut quiet = Quiet::new(rate);
            for size in [0, 1, 2, 5_000] {
                quiet.next(&vec![i16::MIN; size], true);
                quiet.next(&vec![0; size], true);
                assert!(quiet.before.len() <= rate as usize / 10);
            }
        }
        // One sample at a time.
        let mut quiet = Quiet::new(100);
        let samples = [vec![0; 400], vec![900; 5]].concat();
        let sent: Vec<i16> = samples.chunks(1).flat_map(|piece| quiet.next(piece, true).into_owned()).collect();
        assert_eq!(sent, [vec![0; 299 + 10], vec![900; 5]].concat());
    }
}
