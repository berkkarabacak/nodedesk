//! Shows the person at a viewer which loudspeakers and microphones the PC has and how loud they are.

use crate::desk::{Check, Desk};
use crate::Log;
use nodedesk_wire::{SoundKind, ToViewer};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;

#[derive(Debug)]
pub enum Order {
    On(bool),
    Choose(SoundKind, String),
    Chime,
}

/// So often the levels go over. A bar that moves less often seems to stand still.
const LEVELS: Duration = Duration::from_millis(100);
/// How often to look which devices there are.
const DEVICES: Duration = Duration::from_secs(2);

/// Runs until the sender of `orders` is dropped.
pub fn check(desk: Arc<dyn Desk>, log: Log, orders: Receiver<Order>, say: UnboundedSender<ToViewer>) {
    let mut open: Option<Box<dyn Check>> = None;
    let mut told = None;
    // `None`: at once.
    let mut looked: Option<Instant> = None;
    loop {
        let wait = if open.is_some() { LEVELS } else { Duration::from_secs(3600) };
        match orders.recv_timeout(wait) {
            Ok(Order::On(false)) => open = None,
            Ok(Order::On(true)) => {
                (told, looked) = (None, None);
                if open.is_none() {
                    open = desk.check().map_err(|error| log.say(&error)).ok();
                }
            }
            Ok(Order::Choose(kind, id)) => {
                if let Err(error) = desk.choose(kind, &id) {
                    log.say(&error);
                }
                // Also after an error, so that the person sees what counts.
                (told, looked) = (None, None);
            }
            Ok(Order::Chime) => desk.chime(),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let Some(open) = &mut open else { continue };
        if looked.is_none_or(|looked| looked.elapsed() > DEVICES) {
            let now = open.devices();
            if told.as_ref() != Some(&now) {
                let (speakers, microphones) = now.clone();
                say.send(ToViewer::Devices { speakers, microphones }).ok();
                told = Some(now);
            }
            looked = Some(Instant::now());
        }
        let (speaker, microphone) = open.levels();
        say.send(ToViewer::Levels { speaker, microphone }).ok();
    }
}
