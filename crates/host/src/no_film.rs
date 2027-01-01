//! Only a PC with Windows has the short way to a browser, see `film.rs`.

use std::net::IpAddr;
use std::time::Duration;
use tokio::sync::mpsc::{Sender, UnboundedReceiver, UnboundedSender};

pub struct Film {
    pub answer: String,
    pub out: Out,
    pub heard: UnboundedReceiver<Vec<u8>>,
}

#[derive(Clone)]
pub struct Out {
    pub messages: UnboundedSender<Vec<u8>>,
    pub pictures: Sender<Vec<u8>>,
}

impl Out {
    pub fn trip(&self) -> Duration {
        Duration::ZERO
    }
}

pub async fn open(_: &str, _: Vec<IpAddr>) -> Result<Film, Box<dyn std::error::Error + Send + Sync>> {
    Err("not on this system".into())
}
