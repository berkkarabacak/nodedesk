//! What the person at the viewer says, for the programs on this PC.

use crate::desk::{Desk, Voice};
use crate::Log;
use nodedesk_link::Reader;
use nodedesk_wire::{parse, SoundFormat, SoundPacket, ToViewer};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

#[derive(Debug)]
pub enum Order {
    /// The microphone is on, with so many samples per second.
    Begin(u32),
    Samples(Vec<i16>),
    End,
}

/// Runs until the sender of `orders` is dropped. `heard` learns whether the programs hear the viewer now.
pub fn speak(
    desk: Arc<dyn Desk>,
    log: Log,
    orders: Receiver<Order>,
    say: UnboundedSender<ToViewer>,
    heard: impl Fn(bool),
) {
    let mut voice: Option<Box<dyn Voice>> = None;
    loop {
        let wait = Duration::from_millis(if voice.is_some() { 10 } else { 3_600_000 });
        let samples = match orders.recv_timeout(wait) {
            Ok(Order::Begin(rate)) => {
                voice = None;
                match desk.voice(rate) {
                    Ok(new) => {
                        voice = Some(new);
                        heard(true);
                        log.say("The programs hear the microphone of the device");
                        say.send(ToViewer::Microphone { on: true }).ok();
                    }
                    Err(error) => {
                        heard(false);
                        log.say(&format!("The microphone of the device cannot be used: {error}"));
                        say.send(ToViewer::Microphone { on: false }).ok();
                    }
                }
                continue;
            }
            Ok(Order::Samples(samples)) => samples,
            Ok(Order::End) => {
                if voice.take().is_some() {
                    log.say("The programs hear the own microphone again");
                    heard(false);
                }
                continue;
            }
            Err(RecvTimeoutError::Timeout) => vec![],
            Err(RecvTimeoutError::Disconnected) => break,
        };
        if let Some(Err(error)) = voice.as_mut().map(|voice| voice.play(&samples)) {
            voice = None;
            heard(false);
            log.say(&format!("The microphone of the device was turned off: {error}"));
            say.send(ToViewer::Microphone { on: false }).ok();
        }
    }
    if voice.take().is_some() {
        heard(false);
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
