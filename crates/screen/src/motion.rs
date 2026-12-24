//! Finds out how far a page was scrolled since the picture before.
//!
//! Encoders describe moved content with very few bytes, but each of them finds
//! it only up to a certain distance. So `budget` has to know the distance.

use crate::budget::BLOCK;

/// The brightness of every line of a block, from the top of the picture to the
/// bottom, for one column of blocks after the other.
#[derive(Default)]
pub struct Lines {
    pub light: Vec<u8>,
    pub height: usize,
}

const SIDE: usize = BLOCK as usize;
/// So many blocks show it well enough, and every fourth of their lines.
const SAMPLES: usize = 48;
const APART: usize = 4;
/// Fewer than this may look moved by chance.
const FEW: usize = 16;
/// The brightness has to change by this much from line to line in a block that can be recognised.
const LIVELY: u32 = 60;
/// Elsewhere on the page the lines differ much more than at the right place.
const ALIKE: f32 = 0.18;

/// How many pixels the changed blocks were moved up or down, if they were.
/// `changed` has a value for every block, row by row.
pub fn distance(before: &Lines, now: &Lines, changed: impl Iterator<Item = bool>) -> Option<u32> {
    let height = now.height;
    let same_size = (before.height, before.light.len()) == (height, now.light.len());
    if height < SIDE || now.light.len() < height || !same_size {
        return None;
    }
    let columns = now.light.len() / height;
    let places = changed.enumerate().filter(|(_, new)| *new).map(|(i, _)| (i % columns, i / columns * SIDE));
    let lively: Vec<_> = places
        .filter_map(|(column, top)| {
            let block = now.light.get(column * height..)?.get(..height)?.get(top..top + SIDE)?;
            let steps: u32 = block.windows(2).map(|w| u32::from(w[0].abs_diff(w[1]))).sum();
            (steps > LIVELY).then_some((column, top, block))
        })
        .collect();
    if lively.len() < FEW {
        return None;
    }
    // For every distance: how much the lines differ, and in how many blocks they could be compared.
    let mut sums = vec![(0, 0); 2 * height];
    let chosen = lively.iter().step_by(lively.len().div_ceil(SAMPLES));
    let enough = chosen.len() as u32 / 2;
    for (column, top, block) in chosen {
        let old = &before.light[column * height..][..height];
        for (sum, place) in sums[height - top..].iter_mut().zip(old.windows(SIDE)) {
            let pairs = place.iter().step_by(APART).zip(block.iter().step_by(APART));
            *sum = (sum.0 + pairs.map(|(a, b)| u32::from(a.abs_diff(*b))).sum::<u32>(), sum.1 + 1);
        }
    }
    let differ = |(at, (sum, count)): (usize, &(u32, u32))| (*sum as f32 / *count as f32, at.abs_diff(height));
    let known = || sums.iter().enumerate().filter(|(_, (_, count))| *count > enough).map(differ);
    let usual = known().map(|(differ, _)| differ).sum::<f32>() / known().count().max(1) as f32;
    let (least, distance) = known().min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))?;
    (distance > 0 && least < usual * ALIKE).then_some(distance as u32)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::hash::{DefaultHasher, Hash, Hasher};

    const HEIGHT: usize = 1200;
    const COLUMNS: usize = 60;

    /// A window on a long page with lines of text of 26 pixels, `scroll` pixels down. Every
    /// column has other words.
    pub fn page(scroll: usize, seed: u32) -> Lines {
        let light = |column: usize, y: usize| {
            let (line, part) = (y / 26, y % 26);
            let mut word = DefaultHasher::new();
            (line, column, seed).hash(&mut word);
            let word = word.finish() as usize % 101;
            if (6..20).contains(&part) { 250 - (word + part * word % 37) as u8 } else { 255 }
        };
        let light = (0..COLUMNS).flat_map(|c| (0..HEIGHT).map(move |y| light(c, y + scroll))).collect();
        Lines { light, height: HEIGHT }
    }

    fn all() -> impl Iterator<Item = bool> {
        std::iter::repeat_n(true, COLUMNS * HEIGHT.div_ceil(SIDE))
    }

    #[test]
    fn finds_how_far_a_page_was_scrolled() {
        for way in [1, 2, 7, 25, 26, 70, 151, 333, 500] {
            assert_eq!(distance(&page(1000, 0), &page(1000 + way, 0), all()), Some(way as u32), "down");
            assert_eq!(distance(&page(1000 + way, 0), &page(1000, 0), all()), Some(way as u32), "up");
        }
    }

    #[test]
    fn another_page_is_not_a_moved_one() {
        assert_eq!(distance(&page(1000, 0), &page(1000, 50), all()), None);
        assert_eq!(distance(&page(1000, 0), &page(4000, 0), all()), None);
        let empty = || Lines { light: vec![255; COLUMNS * HEIGHT], height: HEIGHT };
        assert_eq!(distance(&empty(), &page(0, 0), all()), None);
        assert_eq!(distance(&page(0, 0), &empty(), all()), None);
        assert_eq!(distance(&Lines::default(), &page(0, 0), all()), None);
        assert_eq!(distance(&Lines::default(), &Lines::default(), all()), None);
        let nothing = || Lines { light: vec![], height: HEIGHT };
        assert_eq!(distance(&nothing(), &nothing(), all()), None);
    }

    #[test]
    fn only_the_changed_part_counts() {
        // A list on the right is scrolled, everything else stands still.
        let (old, new) = (page(500, 0), page(540, 0));
        let mut light = old.light.clone();
        light[40 * HEIGHT..].copy_from_slice(&new.light[40 * HEIGHT..]);
        let now = Lines { light, height: HEIGHT };
        assert_eq!(distance(&old, &now, all().enumerate().map(|(i, _)| i % COLUMNS >= 40)), Some(40));
        // One letter is not enough to say anything.
        assert_eq!(distance(&old, &now, all().enumerate().map(|(i, _)| i == 777)), None);
    }
}
