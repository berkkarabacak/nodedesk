//! Which of the open PCs the person looks at.

use std::time::{Duration, Instant};

/// Something that was copied on a PC may be on its way for so long after the person has left it.
const ON_ITS_WAY: Duration = Duration::from_secs(2);

/// Only this PC is heard, hears the phone and has the same clipboard.
#[derive(Default)]
pub struct Front {
    /// `None`: no PC is on the screen.
    pc: Option<String>,
    before: Option<(String, Instant)>,
}

impl Front {
    pub const fn new() -> Self {
        Self { pc: None, before: None }
    }

    /// Returns false if the person looks at this one already.
    pub fn turn(&mut self, pc: Option<String>, at: Instant) -> bool {
        if pc == self.pc {
            return false;
        }
        self.before = std::mem::replace(&mut self.pc, pc).map(|before| (before, at));
        true
    }

    pub fn is(&self, pc: &str) -> bool {
        self.pc.as_deref() == Some(pc)
    }

    /// Whether something that was copied on this PC still comes here. People copy it, go to another PC and paste it there.
    pub fn takes(&self, pc: &str, at: Instant) -> bool {
        let just_now = |(before, left): &(String, Instant)| before == pc && at.saturating_duration_since(*left) < ON_ITS_WAY;
        self.is(pc) || self.before.as_ref().is_some_and(just_now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_pc_in_front_and_the_one_just_left_have_the_same_clipboard() {
        let mut front = Front::new();
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);
        assert!(!front.is("a") && !front.takes("a", start));
        assert!(front.turn(Some("a".into()), start) && front.is("a") && front.takes("a", start));
        assert!(front.turn(Some("b".into()), after(100)));
        assert!(!front.is("a") && front.takes("a", after(2_000)), "it was copied before that");
        assert!(!front.takes("a", after(2_200)) && front.takes("b", after(9_000)));
        assert!(!front.turn(Some("b".into()), after(9_000)), "nothing changes");
        assert!(front.turn(None, after(10_000)) && !front.is("b") && front.takes("b", after(10_100)));
        assert!(front.turn(Some("c".into()), after(10_200)));
        assert!(!front.takes("b", after(10_300)), "it was not the one before");
    }
}
