//! Pointer, keyboard, sound and clipboard of a Windows PC.
//!
//! Everything compiles on every platform and does something on Windows only.

#[cfg(windows)]
pub mod awake;
#[cfg(windows)]
pub mod clipboard;
#[cfg(windows)]
pub mod controls;
#[cfg(windows)]
pub mod cursor;
#[cfg(windows)]
pub mod desk;
#[cfg(windows)]
mod hurry;
#[cfg(windows)]
pub mod sound;
#[cfg(windows)]
mod win;

#[cfg(not(windows))]
mod elsewhere;
#[cfg(not(windows))]
pub use elsewhere::{awake, clipboard, controls, cursor, desk, sound};
