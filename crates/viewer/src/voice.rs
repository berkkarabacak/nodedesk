//! What the person says, on its way to the PC.

use nodedesk_link::Session;
use nodedesk_wire::{frame, SoundFormat, SoundPacket, VOICE};
use std::time::Instant;
use tokio::sync::mpsc::{channel, error::TrySendError, Receiver, Sender};

/// So many packets wait at most, usually 200 ms. When the network is stuck, the rest is lost, because words
/// that come much later help nobody.
const WAITING: usize = 10;

/// The microphone of this device. The PC hears it until this is dropped.
pub struct Voice {
    packets: Sender<SoundPacket>,
    begun: Instant,
}

/// The other end of it.
pub struct Words {
    rate: u32,
    packets: Receiver<SoundPacket>,
}

pub fn pair(rate: u32) -> (Voice, Words) {
    let (out, packets) = channel(WAITING);
    (Voice { packets: out, begun: Instant::now() }, Words { rate, packets })
}

impl Voice {
    /// The next samples of one channel, best some 20 ms at a time. Returns at once. False if the PC does not
    /// listen any more, for example because the connection was lost.
    pub fn say(&self, samples: &[i16]) -> bool {
        let packet = SoundPacket::plain(self.begun.elapsed().as_micros() as u64, samples);
        !matches!(self.packets.try_send(packet), Err(TrySendError::Closed(_)))
    }
}

impl Words {
    pub async fn send(mut self, session: Session) {
        let Ok(mut out) = session.open(VOICE).await else { return };
        let format = SoundFormat { rate: self.rate, channels: 1, config: String::new() };
        if out.send(&frame(&format)).await.is_err() {
            return;
        }
        while let Some(packet) = self.packets.recv().await {
            if out.send(&packet.to_bytes()).await.is_err() {
                return;
            }
        }
    }
}
