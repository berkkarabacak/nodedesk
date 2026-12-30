//! How loud something is, for the bars of the sound check.

use nodedesk_wire::loudest;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

/// Keeps the loudest moment until somebody asks. It never waits, because the loudspeaker must not.
pub struct Loud(AtomicU8);

impl Loud {
    pub const fn new() -> Self {
        Self(AtomicU8::new(0))
    }

    pub fn hear(&self, samples: &[i16]) {
        self.0.fetch_max(loudest(samples), Relaxed);
    }

    /// From 0 to 100, since the last time.
    pub fn take(&self) -> u8 {
        self.0.swap(0, Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_loudest_moment_waits_until_somebody_asks() {
        let loud = Loud::new();
        assert_eq!(loud.take(), 0);
        loud.hear(&[0, i16::MIN]);
        loud.hear(&[3]);
        loud.hear(&[]);
        assert_eq!(loud.take(), 100);
        assert_eq!(loud.take(), 0, "only once");
        loud.hear(&[1036]);
        assert_eq!(loud.take(), 50);
    }
}
