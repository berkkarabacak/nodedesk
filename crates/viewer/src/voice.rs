//! What the person says, on its way to the PC.

use nodedesk_link::Session;
use nodedesk_wire::{frame, SoundFormat, SoundPacket, VOICE};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{channel, error::TrySendError, Receiver, Sender};
use tokio::task::JoinSet;

/// So many packets wait at most, usually 200 ms. When the network is stuck, the rest is lost, because words
/// that come much later help nobody.
const WAITING: usize = 10;
/// How often to look whether the PC gets the words.
const LOOK: Duration = Duration::from_millis(100);
/// If they are on their way for longer than this, the line cannot carry them, and new ones are lost until it can.
const PATIENCE: Duration = Duration::from_millis(500);
/// What is allowed on top of the trip to a PC that is very far away.
const SLACK: Duration = Duration::from_millis(200);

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

    /// The same answer without saying anything.
    pub fn is_heard(&self) -> bool {
        !self.packets.is_closed()
    }
}

impl Words {
    pub async fn send(mut self, session: Session) {
        let Ok(mut out) = session.open(VOICE).await else { return };
        let format = SoundFormat { rate: self.rate, channels: 1, config: String::new() };
        if out.send(&frame(&format)).await.is_err() {
            return;
        }
        // The link takes many seconds of words and keeps them, however old they get. So this looks when they arrive.
        let (mut look, mut begun) = (JoinSet::new(), Instant::now());
        while let Some(packet) = self.packets.recv().await {
            while look.try_join_next().is_some() {}
            if !look.is_empty() && begun.elapsed() > PATIENCE.max(session.way().trip + SLACK) {
                continue;
            }
            if out.send(&packet.to_bytes()).await.is_err() {
                return;
            }
            if look.is_empty() && begun.elapsed() >= LOOK {
                let session = session.clone();
                look.spawn(async move { session.sound_arrived().await });
                begun = Instant::now();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iroh::address_lookup::memory::MemoryLookup;
    use nodedesk_link::slow::Line;
    use nodedesk_link::{new_key, Link, Net};
    use nodedesk_wire::ToHost;
    use std::time::Duration;
    use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};
    use tokio::time::{sleep, sleep_until, Instant as Clock};

    /// What the PC heard: when it was said and how much later it came, in milliseconds.
    type Heard = UnboundedReceiver<(u64, u64)>;

    /// A phone behind this line that has turned its microphone on.
    async fn speaking(line: Line) -> (Voice, Heard, impl Sized) {
        let list = MemoryLookup::new();
        let pc = Link::open(&new_key(), Net::Only(list.clone())).await.unwrap();
        let phone = Link::open(&new_key(), Net::Slow(list, line)).await.unwrap();
        let id = pc.id();
        let door = tokio::spawn(async move {
            let parts = pc.accept().await.unwrap().knock().await.unwrap().welcome().await.unwrap();
            (pc, parts)
        });
        let (session, mut out, inn) = phone.connect(&id).await.unwrap();
        out.send(&frame(&ToHost::NeedKey)).await.unwrap();
        let there = door.await.unwrap();
        let (voice, words) = pair(16_000);
        let (tell, heard) = unbounded_channel();
        let (begun, ears) = (voice.begun, there.1 .0.clone());
        tokio::spawn(async move {
            while let Ok((kind, mut stream)) = ears.next_stream().await {
                // As the PC does it since the first version with a microphone.
                if kind != VOICE {
                    continue;
                }
                let tell = tell.clone();
                tokio::spawn(async move {
                    stream.next().await.unwrap();
                    while let Ok(record) = stream.next().await {
                        let said = SoundPacket::from_body(&record).unwrap().at / 1000;
                        tell.send((said, (begun.elapsed().as_millis() as u64).saturating_sub(said))).ok();
                    }
                });
            }
        });
        tokio::spawn(words.send(session.clone()));
        // The viewer says something every second, which also shows it soon that a hole in the network is over.
        tokio::spawn(async move {
            while out.send(&frame(&ToHost::NeedKey)).await.is_ok() {
                sleep(Duration::from_secs(1)).await;
            }
        });
        (voice, heard, (phone, session, inn, there))
    }

    /// Speaks without a pause.
    async fn say(voice: &Voice, time: Duration) {
        let mut next = Clock::now();
        let end = next + time;
        while next < end {
            assert!(voice.say(&[7; 320]));
            next += Duration::from_millis(20);
            sleep_until(next).await;
        }
    }

    fn all(heard: &mut Heard) -> Vec<(u64, u64)> {
        std::iter::from_fn(|| heard.try_recv().ok()).collect()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn on_a_slow_line_words_are_lost_and_not_late() {
        // A voice needs 34 kB a second.
        let (voice, mut heard, _all) = speaking(Line::new(20_000)).await;
        say(&voice, Duration::from_secs(8)).await;
        let heard = all(&mut heard);
        let latest = heard.iter().map(|(_, late)| *late).max().unwrap();
        println!("{} of 400 came, at most {latest} ms late", heard.len());
        assert!(latest < 900, "{latest}");
        assert!(heard.len() > 120, "{}", heard.len());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn after_a_hole_in_the_network_only_new_words_come() {
        let line = Line::new(1_000_000);
        let (voice, mut heard, _all) = speaking(line.clone()).await;
        say(&voice, Duration::from_secs(1)).await;
        assert!(all(&mut heard).len() > 40);
        line.becomes(1);
        say(&voice, Duration::from_secs(5)).await;
        line.becomes(1_000_000);
        say(&voice, Duration::from_secs(2)).await;
        sleep(Duration::from_millis(300)).await;
        let heard = all(&mut heard);
        let old = heard.iter().filter(|(_, late)| *late > 1000).count();
        println!("{old} old ones of {}", heard.len());
        assert!(old <= 40, "{old}");
        assert!(heard.iter().filter(|(_, late)| *late < 300).count() > 35, "{heard:?}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn on_a_good_line_nothing_is_lost() {
        let (voice, mut heard, _all) = speaking(Line::new(1_000_000)).await;
        say(&voice, Duration::from_secs(3)).await;
        sleep(Duration::from_millis(300)).await;
        let heard = all(&mut heard);
        assert_eq!(heard.len(), 150);
        assert!(heard.is_sorted());
    }
}
