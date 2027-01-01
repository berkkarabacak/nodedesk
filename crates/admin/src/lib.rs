//! Clicks and keys for programs that run as administrator.
//!
//! Windows keeps them away from NodeDesk, which has the usual rights. After an approval of Windows, a small program of
//! NodeDesk gets more rights. While a device is connected it does one thing: pass on what NodeDesk sends to the mouse and the keyboard.
//!
//! - Turning it on takes one approval of Windows. The program is then copied to the folder for programs, where only an
//!   administrator can change it, and Windows gets a task that starts it with these rights for this person only.
//! - NodeDesk starts it when a device connects. It ends when NodeDesk lets go of it.
//! - The same program sets up the virtual microphone, see [`cable`]. That does not need the rest and leaves nothing of
//!   NodeDesk behind.
//! - Only programs of the same person reach it. NodeDesk itself lies where every program of this person can change it,
//!   so this program cannot tell them apart. Whoever turns it on has to know that.

#[cfg(windows)]
mod approve;
#[cfg(windows)]
pub mod cable;
#[cfg(windows)]
mod door;
#[cfg(windows)]
mod place;
#[cfg(windows)]
mod rights;

#[cfg(windows)]
pub use approve::{change, run, set_up_cable};
#[cfg(windows)]
pub use door::{serve, serve_at, Door};
#[cfg(windows)]
pub use place::{clear, is_on, is_on_for, programs, turn_off, turn_off_for, turn_on, Trouble};
#[cfg(windows)]
pub use rights::{approval, level, person, person_at, Approval, ADMIN};
