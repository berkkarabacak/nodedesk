//! Pointer, keyboard, sound, microphone and clipboard of a Windows PC.
//!
//! Everything compiles on every platform and does something on Windows only.

/// What somebody copied on this PC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Copied {
    Text(String),
    /// Files and folders, usually from the Explorer.
    Files(Vec<std::path::PathBuf>),
    /// A picture, as PNG.
    Picture(Vec<u8>),
    /// Something that NodeDesk does not share, such as a password.
    Other,
}

#[cfg(windows)]
pub mod awake;
#[cfg(windows)]
pub mod cable;
#[cfg(windows)]
pub mod cards;
#[cfg(windows)]
pub mod check;
#[cfg(windows)]
pub mod clipboard;
#[cfg(windows)]
pub mod controls;
#[cfg(windows)]
pub mod cursor;
#[cfg(windows)]
pub mod dark;
#[cfg(windows)]
pub mod desk;
#[cfg(windows)]
pub mod field;
#[cfg(windows)]
pub mod fit;
#[cfg(windows)]
mod front;
#[cfg(windows)]
mod hurry;
#[cfg(windows)]
pub mod keeper;
#[cfg(windows)]
pub mod marked;
#[cfg(windows)]
mod out;
#[cfg(windows)]
pub mod pasted;
#[cfg(windows)]
mod picture;
#[cfg(windows)]
pub mod preview;
#[cfg(windows)]
pub mod quick;
#[cfg(windows)]
pub mod quiet;
#[cfg(windows)]
pub mod sound;
#[cfg(windows)]
pub mod speech;
#[cfg(windows)]
pub mod voice;
#[cfg(windows)]
mod win;

#[cfg(not(windows))]
mod elsewhere;
#[cfg(not(windows))]
pub use elsewhere::{awake, cable, cards, check, clipboard, controls, cursor, dark, desk, field, fit, keeper, marked, pasted, quick, quiet, sound, speech, voice};
