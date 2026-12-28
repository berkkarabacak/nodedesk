//! What comes in from all devices: the notes about it, the unfinished files, and the free space.

use crate::basket::Basket;
use crate::Place;
use nodedesk_wire::post::{Miss, Offer, Why};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

/// There is one for the whole app. Every batch is known by the device and its number together.
#[expect(dead_code, reason = "nothing is received yet")]
pub struct Nest {
    data: PathBuf,
    place: Arc<dyn Place>,
}

/// The answer to an offer that needs no stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// The whole batch is here already. Only the last word got lost.
    Over { done: u32, failed: Vec<Miss> },
    /// It does not fit, was cancelled here, or breaks a rule.
    Stop(Why),
}

impl Nest {
    /// Deletes nothing: who is signed in may not be known yet.
    pub fn open(data: &Path, place: Arc<dyn Place>) -> Self {
        Self { data: data.into(), place }
    }

    /// Finds the notes about this batch or begins new ones. Looks whether it fits beside everything else that is on
    /// its way. Only one basket of a batch at a time.
    pub fn basket(&self, _device: &str, _offer: &Offer) -> Result<Basket, Reply> {
        Err(Reply::Stop(Why::Failed))
    }

    /// Either side wants the rest no more. Drop the basket first. Complete files stay, and the next offer of this
    /// batch gets [`Why::Cancelled`].
    pub fn cancel(&self, _device: &str, _batch: &str) {}

    /// The device was removed. `None`: this device was signed out, so everything goes.
    pub fn forget(&self, _device: Option<&str>) {}

    /// Deletes what is too old. For the start, but only once it is known who is signed in, and then once a day.
    pub fn sweep(&self, _now: SystemTime) {}
}
