//! Turns the sound packets of the PC into sound. When something fails here,
//! the sound is missing and nothing else.

use super::codec::{Codec, Finished, Format};
use super::speaker::{Speaker, STORE};
use crate::log::say;
use crate::store::Frame;
use crate::video::Broken;
use data_encoding::BASE64;
use nodedesk_wire::{SoundFormat, SoundPacket};
use std::collections::VecDeque;
use std::ffi::CStr;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

const AAC: &CStr = c"audio/mp4a-latm";
/// Frames in one packet.
const PACKET: u64 = 1024;
/// How long a packet may stay in the decoder. By then the next one is due.
const DECODING: Duration = Duration::from_millis(20);
/// Packets that came all at once, about 200 ms. Older ones are left out.
const MOST: usize = 10;
/// Packets that waited longer than this for a phone that is too slow are left out as well.
const LATE: Duration = Duration::from_millis(100);
/// Microseconds between two packets that are a pause on the PC and not a delay on the way.
const PAUSE: u64 = 100_000;
/// After this long without a packet the loudspeaker is closed. Also the pause after a fault.
const QUIET: Duration = Duration::from_secs(2);

pub enum Order {
    /// Everything after this has this format.
    Format(SoundFormat),
    /// A packet and when it arrived.
    Packet(SoundPacket, Instant),
    /// The connection is over.
    Stop,
}

/// Works until the sender of `orders` is dropped.
pub fn run(orders: &Receiver<Order>) {
    let mut player =
        Player { format: None, waiting: VecDeque::new(), last: 0, decoder: None, speaker: None, fault: None };
    loop {
        // A new format leaves the loudspeaker open, but perhaps nothing comes after it.
        let order = if player.decoder.is_some() || player.speaker.is_some() {
            orders.recv_timeout(QUIET)
        } else {
            orders.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        match order {
            Ok(order) => {
                player.take(order);
                orders.try_iter().for_each(|order| player.take(order));
            }
            Err(RecvTimeoutError::Timeout) => player.stop(),
            Err(RecvTimeoutError::Disconnected) => return,
        }
        player.work();
    }
}

struct Player {
    format: Option<SoundFormat>,
    waiting: VecDeque<(SoundPacket, Instant)>,
    /// When the PC recorded the last packet.
    last: u64,
    decoder: Option<Decoder>,
    speaker: Option<Speaker>,
    fault: Option<Instant>,
}

struct Decoder {
    codec: Codec,
    rate: u32,
    channels: usize,
    packets: u64,
}

impl Player {
    fn take(&mut self, order: Order) {
        match order {
            Order::Format(format) => {
                self.waiting.clear();
                self.decoder = None;
                self.format = Some(format);
            }
            // Without a format this is a straggler of a connection that is over.
            Order::Packet(packet, at) => {
                if self.format.is_some() {
                    self.waiting.push_back((packet, at));
                }
                if self.waiting.len() > MOST {
                    self.waiting.pop_front();
                }
            }
            Order::Stop => {
                self.waiting.clear();
                self.format = None;
                self.stop();
            }
        }
    }

    fn work(&mut self) {
        while let Some((packet, at)) = self.waiting.pop_front() {
            if packet.at.saturating_sub(self.last) > PAUSE {
                STORE.pause();
            }
            self.last = packet.at;
            if at.elapsed() > LATE || self.fault.is_some_and(|at| at.elapsed() < QUIET) {
                continue;
            }
            if self.play(&packet.data).is_err() {
                say("The sound cannot be played");
                self.stop();
                self.fault = Some(Instant::now());
            }
        }
    }

    fn play(&mut self, data: &[u8]) -> Result<(), Broken> {
        let decoder = match &mut self.decoder {
            Some(decoder) => decoder,
            none => none.insert(Decoder::open(self.format.as_ref().ok_or(Broken)?)?),
        };
        decoder.put(data)?;
        let speaker = &mut self.speaker;
        let mut wait = DECODING;
        while decoder.next(wait, |rate, frames| {
            if !speaker.as_mut().is_some_and(|s| s.works() && s.rate == rate) {
                close(speaker);
                *speaker = Some(Speaker::open(rate).ok_or(Broken)?);
                say(&format!("Sound started with {rate} frames per second"));
            }
            STORE.put(frames);
            Ok(())
        })? {
            wait = Duration::ZERO;
        }
        Ok(())
    }

    fn stop(&mut self) {
        self.decoder = None;
        close(&mut self.speaker);
    }
}

fn close(speaker: &mut Option<Speaker>) {
    if speaker.take().is_some() {
        let counts = STORE.counts();
        say(&format!("Sound stopped after {} frames, {} gaps and {} jumps", counts.played, counts.gaps, counts.jumps));
    }
}

impl Decoder {
    fn open(format: &SoundFormat) -> Result<Self, Broken> {
        let config = BASE64.decode(format.config.as_bytes()).map_err(|_| Broken)?;
        let (rate, channels) = (format.rate, format.channels);
        if !(8_000..=96_000).contains(&rate) || !(1..=8).contains(&channels) {
            return Err(Broken);
        }
        let mut wish = Format::new(AAC)?;
        wish.number(c"sample-rate", rate as i32);
        wish.number(c"channel-count", channels as i32);
        wish.bytes(c"csd-0", &config);
        let codec = Codec::start(AAC, None, &wish, None)?;
        Ok(Self { codec, rate, channels: channels as usize, packets: 0 })
    }

    fn put(&mut self, data: &[u8]) -> Result<(), Broken> {
        // Without room the packet is lost, which is better than sound that comes later and later.
        if self.codec.put(data, self.packets * PACKET * 1_000_000 / u64::from(self.rate))? {
            self.packets += 1;
        }
        Ok(())
    }

    /// Passes on the next piece of sound with its frames per second. False if there is none yet.
    fn next(
        &mut self,
        wait: Duration,
        play: impl FnOnce(u32, &mut dyn Iterator<Item = Frame>) -> Result<(), Broken>,
    ) -> Result<bool, Broken> {
        loop {
            match self.codec.finished(wait)? {
                Finished::Nothing => return Ok(false),
                Finished::Format(format) => {
                    self.rate = format.read(c"sample-rate").filter(|r| *r > 0).ok_or(Broken)?;
                    self.channels = format.read(c"channel-count").filter(|c| *c > 0).ok_or(Broken)? as usize;
                }
                Finished::Piece(piece) => {
                    let sample = |frame: &[u8], n: usize| match frame.get(n * 2..n * 2 + 2) {
                        Some(&[low, high]) => i16::from_le_bytes([low, high]),
                        _ => 0,
                    };
                    let right = usize::from(self.channels > 1);
                    let frames = self.codec.data(&piece).chunks_exact(self.channels * 2);
                    play(self.rate, &mut frames.map(|f| [sample(f, 0), sample(f, right)]))?;
                    self.codec.drop_piece(piece)?;
                    return Ok(true);
                }
            }
        }
    }
}
