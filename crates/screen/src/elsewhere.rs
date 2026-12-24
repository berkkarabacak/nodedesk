//! Other systems than Windows: there is no screen to read.

use crate::{Checks, Encoded, ScreenError};
use nodedesk_wire::Display;
use std::time::Duration;

pub struct Screen;

pub fn displays() -> Vec<Display> {
    vec![]
}

pub fn now() -> u64 {
    0
}

impl Screen {
    pub fn open(_: u32, _: (u32, u32), _: u32, _: u32, _: Checks) -> Result<Self, ScreenError> {
        Err(ScreenError::Failed("not supported here".into()))
    }

    pub fn size(&self) -> (u32, u32) {
        (0, 0)
    }

    pub fn next(&mut self, _: Duration) -> Result<Option<Encoded>, ScreenError> {
        Ok(None)
    }

    pub fn refresh(&mut self, _: bool) {}

    pub fn set_bitrate(&mut self, _: u32) {}

    pub fn describe(&self) -> String {
        String::new()
    }
}
