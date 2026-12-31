//! Speech on its way to a PC that turns it into text. Nothing of it gets lost, because a word that is missing makes a
//! wrong sentence, and one that comes a second later is as good as before.

use nodedesk_link::Session;
use nodedesk_wire::{frame, SoundPacket, SpeechHead, SPEECH, SPEECH_RATE};
use tokio::sync::mpsc::{channel, error::TrySendError, Receiver, Sender};

/// So many packets wait at most while the network is stuck, usually 30 seconds.
const WAITING: usize = 1500;

/// What the person says, until this is dropped. Then the PC writes the last words.
pub struct Speech {
    packets: Sender<SoundPacket>,
    said: u64,
}

/// The other end of it.
pub struct Said {
    head: SpeechHead,
    packets: Receiver<SoundPacket>,
}

pub fn pair(turn: u32, language: &str) -> (Speech, Said) {
    let (out, packets) = channel(WAITING);
    (Speech { packets: out, said: 0 }, Said { head: SpeechHead { turn, language: language.into() }, packets })
}

impl Speech {
    /// The next samples of one channel, 16 000 a second. Returns at once. False if nobody gets them any more.
    pub fn say(&mut self, samples: &[i16]) -> bool {
        let packet = SoundPacket::plain(self.said * 1_000_000 / u64::from(SPEECH_RATE), samples);
        self.said += samples.len() as u64;
        // After 30 seconds without a network the connection is over anyway.
        !matches!(self.packets.try_send(packet), Err(TrySendError::Closed(_)))
    }
}

impl Said {
    pub async fn send(mut self, session: Session) {
        let Ok(mut out) = session.open(SPEECH).await else { return };
        if out.send(&frame(&self.head)).await.is_err() {
            return;
        }
        while let Some(packet) = self.packets.recv().await {
            if out.send(&packet.to_bytes()).await.is_err() {
                return;
            }
        }
        out.finish();
    }
}
