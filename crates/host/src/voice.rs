//! What the person at a viewer says, for the programs on this PC. They hear one device at a time.

use crate::desk::{Desk, Voice};
use crate::{hold, Log};
use nodedesk_link::Reader;
use nodedesk_wire::{loudest, parse, SoundFormat, SoundPacket, ToViewer};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

#[derive(Debug)]
pub enum Order {
    /// The microphone is on, with so many samples per second.
    Begin(u32),
    Samples(Vec<i16>),
    End,
}

/// A phone turns its microphone on again a moment after it failed. That long, the device that has just lost its place
/// to another one does not take it back.
const BACK: Duration = Duration::from_secs(15);

/// Whom the programs hear. There is only one microphone, and whoever turns theirs on last has it.
#[derive(Clone, Default)]
pub struct Floor(Arc<Parts>);

#[derive(Default)]
struct Parts {
    turn: Mutex<Turn>,
    /// Held as long as a voice is open. The next one waits until the one before is gone.
    voice: Mutex<()>,
}

#[derive(Default)]
struct Turn {
    /// The number of the guest that may speak, and its device.
    speaks: Option<(u64, String)>,
    /// The programs hear it already.
    heard: bool,
    /// The device that spoke before it, and since when it does not any more.
    lost: Option<(String, Instant)>,
}

impl Floor {
    /// The device that the programs hear.
    pub fn heard(&self) -> Option<String> {
        let turn = hold(&self.0.turn);
        turn.speaks.as_ref().filter(|_| turn.heard).map(|(_, device)| device.clone())
    }

    /// `changed` is called when the programs begin or cease to hear this guest.
    pub fn mouth(&self, number: u64, device: &str, changed: impl Fn() + Send + 'static) -> Mouth {
        Mouth { floor: self.clone(), number, device: device.into(), changed: Box::new(changed) }
    }
}

/// The place of one guest at the [`Floor`].
pub struct Mouth {
    floor: Floor,
    number: u64,
    device: String,
    changed: Box<dyn Fn() + Send>,
}

impl Mouth {
    /// False if this device has just lost its turn to the one that speaks now.
    fn begin(&self) -> bool {
        let mut turn = hold(&self.floor.0.turn);
        let other = turn.speaks.take_if(|(number, _)| *number != self.number);
        if let Some(other) = other {
            let just = |(device, since): &(String, Instant)| *device == self.device && since.elapsed() < BACK;
            if other.1 != self.device && turn.lost.as_ref().is_some_and(just) {
                turn.speaks = Some(other);
                return false;
            }
            turn.lost = Some((other.1, Instant::now()));
            turn.heard = false;
        }
        turn.speaks = Some((self.number, self.device.clone()));
        true
    }

    fn may(&self) -> bool {
        hold(&self.floor.0.turn).speaks.as_ref().is_some_and(|(number, _)| *number == self.number)
    }

    fn heard(&self) {
        let mut turn = hold(&self.floor.0.turn);
        turn.heard = turn.speaks.as_ref().is_some_and(|(number, _)| *number == self.number);
        drop(turn);
        (self.changed)();
    }

    fn end(&self) {
        let mut turn = hold(&self.floor.0.turn);
        if turn.speaks.take_if(|(number, _)| *number == self.number).is_some() {
            turn.heard = false;
        }
        drop(turn);
        (self.changed)();
    }
}

/// Runs until the sender of `orders` is dropped.
pub fn speak(desk: Arc<dyn Desk>, log: Log, orders: Receiver<Order>, say: UnboundedSender<ToViewer>, mouth: Mouth) {
    // The voice goes first when both are dropped.
    let mut voice: Option<(Box<dyn Voice>, MutexGuard<'_, ()>)> = None;
    // How loud it was at most. Whoever looks for a reason why nobody was heard has to know whether there was a sound.
    let mut top = 0;
    let off = |line: &str| {
        mouth.end();
        log.say(line);
        say.send(ToViewer::Microphone { on: false }).ok();
    };
    loop {
        let wait = Duration::from_millis(if voice.is_some() { 10 } else { 3_600_000 });
        let samples = match orders.recv_timeout(wait) {
            Ok(Order::Begin(rate)) => {
                voice = None;
                if !mouth.begin() {
                    off("The programs go on hearing another device");
                    continue;
                }
                // The one before notices within a few milliseconds that it has lost its turn.
                let place = hold(&mouth.floor.0.voice);
                match desk.voice(rate) {
                    Ok(new) => {
                        voice = Some((new, place));
                        top = 0;
                        mouth.heard();
                        log.say("The programs hear the microphone of the device");
                        say.send(ToViewer::Microphone { on: true }).ok();
                    }
                    Err(error) => off(&format!("The microphone of the device cannot be used: {error}")),
                }
                continue;
            }
            Ok(Order::Samples(samples)) => samples,
            Ok(Order::End) => {
                if voice.take().is_some() {
                    log.say("The programs hear the own microphone again");
                    log.say(&format!("The device was heard with a loudness of up to {top} of 100"));
                    mouth.end();
                }
                continue;
            }
            Err(RecvTimeoutError::Timeout) => vec![],
            Err(RecvTimeoutError::Disconnected) => break,
        };
        if voice.is_some() && !mouth.may() {
            voice = None;
            off("The programs hear another device now");
        }
        top = top.max(loudest(&samples));
        if voice.as_mut().is_some_and(|(voice, _)| voice.moved()) {
            log.say("A program listened to another microphone. That one is off as long as the device is heard");
        }
        if let Some(Err(error)) = voice.as_mut().map(|(voice, _)| voice.play(&samples)) {
            voice = None;
            off(&format!("The microphone of the device was turned off: {error}"));
        }
    }
    if voice.take().is_some() {
        mouth.end();
    }
}

/// Takes the streams of the viewer. Only the newest one counts.
pub async fn listen(mut streams: UnboundedReceiver<Reader>, orders: Sender<Order>) {
    let mut next = streams.recv().await;
    while let Some(mut stream) = next {
        let newer = tokio::select! {
            newer = streams.recv() => Some(newer),
            () = pass_on(&mut stream, &orders) => None,
        };
        orders.send(Order::End).ok();
        next = match newer {
            Some(newer) => newer,
            None => streams.recv().await,
        };
    }
}

/// Until the viewer ends the stream or sends something that is not a voice.
async fn pass_on(stream: &mut Reader, orders: &Sender<Order>) {
    let Some(format) = stream.next().await.ok().and_then(|record| parse::<SoundFormat>(&record)) else { return };
    let SoundFormat { rate: rate @ 8_000..=48_000, channels: 1, config } = format else { return };
    if !config.is_empty() {
        return;
    }
    orders.send(Order::Begin(rate)).ok();
    while let Ok(record) = stream.next().await {
        let Some(packet) = SoundPacket::from_body(&record) else { return };
        // Half a second. Nobody waits so long before sending something.
        if packet.data.len() > rate as usize || orders.send(Order::Samples(packet.samples())).is_err() {
            return;
        }
    }
}
