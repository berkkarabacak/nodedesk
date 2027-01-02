//! Other systems than Windows: there is no screen to read.

use crate::{Checks, Encoded, Own, Part, ScreenError, Still};
use nodedesk_wire::Display;
use std::time::Duration;

pub struct Screen;

pub fn displays() -> Vec<Display> {
    vec![]
}

pub fn now() -> u64 {
    0
}

pub fn still(_: u32, _: Option<Part>) -> Result<Still, ScreenError> {
    Err(ScreenError::Failed("not supported here".into()))
}

pub fn own() -> std::io::Result<Own> {
    Ok(Own::Missing)
}

pub fn lit() -> bool {
    true
}

pub fn monitors() -> usize {
    0
}

pub fn alone() -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

impl Screen {
    pub fn open(_: u32, _: (u32, u32), _: u32, _: u32, _: Checks) -> Result<Self, ScreenError> {
        Err(ScreenError::Failed("not supported here".into()))
    }

    pub fn size(&self) -> (u32, u32) {
        (0, 0)
    }

    pub fn size_within(&self, _: (u32, u32)) -> (u32, u32) {
        (0, 0)
    }

    pub fn next(&mut self, _: Duration) -> Result<Option<Encoded>, ScreenError> {
        Ok(None)
    }

    pub fn refresh(&mut self, _: bool) {}

    pub fn push(&mut self) {}

    pub fn set_bitrate(&mut self, _: u32) {}

    pub fn set_fps(&mut self, _: u32) {}

    pub fn steps(&self) -> String {
        String::new()
    }

    pub fn describe(&self) -> String {
        String::new()
    }
}
