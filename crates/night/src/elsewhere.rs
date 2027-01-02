//! For systems other than Windows, where there is no guard. So that the rest can be built and tested there.

use crate::talk::Hello;
use nodedesk_screen::{Encoded, ScreenError};
use nodedesk_wire::{Input, ToViewer};
use std::convert::Infallible;
use std::time::Duration;

/// There is none.
pub type Way = Infallible;

pub fn is_on() -> bool {
    false
}

pub fn lacks_screen() -> bool {
    false
}

pub fn reach(_hello: &Hello) -> Option<Way> {
    None
}

pub struct Glass(Infallible);

#[allow(clippy::missing_errors_doc)]
impl Glass {
    pub fn open(way: Way, _: u32, _: (u32, u32), _: u32, _: u32) -> Result<Self, ScreenError> {
        match way {}
    }

    pub fn size(&self) -> (u32, u32) {
        match self.0 {}
    }

    pub fn size_within(&self, _: (u32, u32)) -> (u32, u32) {
        match self.0 {}
    }

    pub fn next(&mut self, _: Duration) -> Result<Option<Encoded>, ScreenError> {
        match self.0 {}
    }

    pub fn refresh(&mut self, _: bool) {
        match self.0 {}
    }

    pub fn push(&mut self) {
        match self.0 {}
    }

    pub fn set_bitrate(&mut self, _: u32) {
        match self.0 {}
    }

    pub fn set_fps(&mut self, _: u32) {
        match self.0 {}
    }

    pub fn steps(&self) -> String {
        match self.0 {}
    }

    pub fn describe(&self) -> String {
        match self.0 {}
    }
}

pub struct Hands(Infallible);

impl Hands {
    pub fn open(way: Way, _: u32) -> Option<Self> {
        match way {}
    }

    pub fn show(&mut self, _: u32) -> bool {
        match self.0 {}
    }

    pub fn apply(&mut self, _: &Input) -> bool {
        match self.0 {}
    }

    pub fn write(&mut self, _: &str) -> bool {
        match self.0 {}
    }

    pub fn release(&mut self) -> bool {
        match self.0 {}
    }

    pub fn look(&mut self) -> Option<Vec<ToViewer>> {
        match self.0 {}
    }
}
