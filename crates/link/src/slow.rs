//! A pretended slow line for tests.

use iroh::endpoint::{Controller, ControllerFactory, ControllerMetrics};
use std::any::Any;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Instant;

/// So many bytes leave this device in a second. A test may change that at any time.
#[derive(Debug, Clone)]
pub struct Line(Arc<AtomicU64>);

impl Line {
    pub fn new(rate: u64) -> Self {
        Self(Arc::new(AtomicU64::new(rate)))
    }

    pub fn becomes(&self, rate: u64) {
        self.0.store(rate, Relaxed);
    }
}

impl ControllerFactory for Line {
    fn build(self: Arc<Self>, _: Instant, _: u16) -> Box<dyn Controller> {
        self.clone_box()
    }
}

impl Controller for Line {
    fn on_congestion_event(&mut self, _: Instant, _: Instant, _: bool, _: bool, _: u64, _: u64) {}

    fn on_mtu_update(&mut self, _: u16) {}

    fn window(&self) -> u64 {
        1 << 20
    }

    fn metrics(&self) -> ControllerMetrics {
        let mut metrics = ControllerMetrics::default();
        metrics.congestion_window = self.window();
        metrics.pacing_rate = Some(self.0.load(Relaxed));
        metrics
    }

    fn clone_box(&self) -> Box<dyn Controller> {
        Box::new(self.clone())
    }

    fn initial_window(&self) -> u64 {
        self.window()
    }

    fn into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{new_key, Link, Net};
    use iroh::address_lookup::memory::MemoryLookup;
    use nodedesk_wire::{frame, SoundPacket, ToHost, VOICE};
    use std::time::Duration;
    use tokio::time::{interval, sleep, timeout};

    /// Upwards 20 kB a second go through, and a voice needs 34.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_click_does_not_wait_for_a_voice() {
        let list = MemoryLookup::new();
        let pc = Link::open(&new_key(), Net::Only(list.clone())).await.unwrap();
        let phone = Link::open(&new_key(), Net::Slow(list, Line::new(20_000))).await.unwrap();
        let id = pc.id();
        let door = tokio::spawn(async move {
            let parts = pc.accept().await.unwrap().knock().await.unwrap().welcome().await.unwrap();
            (pc, parts)
        });
        let (session, mut out, _inn) = phone.connect(&id).await.unwrap();
        out.send(&frame(&ToHost::NeedKey)).await.unwrap();
        let (_pc, (_there, _out, mut inn)) = door.await.unwrap();
        inn.next().await.unwrap();

        let mut voice = session.open(VOICE).await.unwrap();
        let speaking = tokio::spawn(async move {
            let mut next = interval(Duration::from_millis(20));
            loop {
                next.tick().await;
                voice.send(&SoundPacket::plain(1, &[7; 320]).to_bytes()).await.unwrap();
            }
        });
        sleep(Duration::from_secs(2)).await;
        let mut worst = Duration::ZERO;
        for _ in 0..10 {
            let begun = Instant::now();
            out.send(&frame(&ToHost::NeedKey)).await.unwrap();
            let came = timeout(Duration::from_secs(8), inn.next()).await;
            worst = worst.max(begun.elapsed());
            assert!(came.is_ok(), "a click never came");
            sleep(Duration::from_millis(100)).await;
        }
        speaking.abort();
        println!("The slowest click needed {worst:?}");
        assert!(worst < Duration::from_millis(400), "{worst:?}");
    }
}
