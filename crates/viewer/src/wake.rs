//! Wakes a PC that is asleep, while somebody waits for a connection to it.

use crate::overview::Here;
use crate::{Event, Viewer};
use std::time::Duration;
use tokio::task::JoinSet;
use tokio::time::sleep;

/// A PC that is awake is there sooner.
const BEFORE: Duration = Duration::from_secs(4);
/// How long to wait after each call. Some PCs need half a minute until they are back in the network.
const PAUSES: [Duration; 4] = [Duration::from_secs(6), Duration::from_secs(10), Duration::from_secs(15), Duration::from_secs(15)];

impl Viewer {
    /// Whether this device knows how to call the PC.
    pub(crate) fn can_wake(&self, pc: &str) -> bool {
        !self.0.memory.wakers(&self.0.account.status(), pc).is_empty()
    }

    /// Calls the PC, from here and from every other PC that may be on. They may be in the same network as it.
    pub(crate) async fn wake(self, pc: String) {
        let cards = self.0.memory.wakers(&self.0.account.status(), &pc);
        if cards.is_empty() {
            return;
        }
        sleep(BEFORE).await;
        self.tell(Event::Waking);
        for pause in PAUSES {
            // Those who have not answered by the next time are asked again.
            let mut asked = JoinSet::new();
            for other in self.pcs().into_iter().filter(|other| *other != pc && self.0.watch.here(other) != Some(Here::No)) {
                let (link, cards) = (self.0.link.clone(), cards.clone());
                asked.spawn(async move { link.ask_to_wake(&other, &cards).await });
            }
            self.0.link.wake(&cards).await;
            sleep(pause).await;
        }
    }
}
