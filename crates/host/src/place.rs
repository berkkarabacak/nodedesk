//! What the helper gets to see and to use: this PC on the connection of one device.

use crate::desk::Desk;
use crate::hands::Touch;
use crate::Log;
use nodedesk_helper::{Part, Pc, Still, Thing};
use nodedesk_wire::{Input, ToViewer};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{mpsc, Arc};
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

pub struct Place {
    pub desk: Arc<dyn Desk>,
    pub log: Log,
    /// The number of the screen that the device sees.
    pub shown: AtomicU32,
    /// The same way that the inputs of the device take, so that nothing overtakes anything.
    pub touches: mpsc::Sender<Touch>,
    pub say: UnboundedSender<ToViewer>,
}

impl Pc for Place {
    fn display(&self) -> u32 {
        self.shown.load(Relaxed)
    }

    fn look(&self, display: u32, part: Option<Part>) -> Option<Still> {
        // Behind the lock screen everything would seem to be as before.
        if self.desk.locked() {
            return None;
        }
        self.desk.still(display, part).inspect_err(|error| self.log.say(&format!("Helper: no picture: {error:?}"))).ok()
    }

    fn thing(&self, display: u32, at: Option<(u16, u16)>) -> Option<Thing> {
        if self.desk.locked() { None } else { self.desk.thing(display, at) }
    }

    fn touch(&self, inputs: Vec<Input>) -> oneshot::Receiver<()> {
        let (done, answer) = oneshot::channel();
        for input in inputs {
            self.touches.send(Touch::Help(input)).ok();
        }
        self.touches.send(Touch::Done(done)).ok();
        answer
    }

    fn say(&self, message: ToViewer) {
        self.say.send(message).ok();
    }
}
