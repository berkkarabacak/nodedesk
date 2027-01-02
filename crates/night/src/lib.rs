//! The lock screen and the sign-in screen of this PC.
//!
//! Windows shows them on a desktop of its own, and only programs that Windows itself has started may look at it. If a
//! person wants it, such a program is there: the guard (`crates/guard`), a service of Windows. This crate has what
//! both sides need.
//!
//! - [`talk`]: what they say to each other. NodeDesk asks, and the other side answers each question before the next.
//! - `eye`: looks at the lock screen and clicks there. It only does that while the PC is locked or nobody is signed
//!   in. Permission questions of Windows stay out of reach.
//! - `field`: brings the field for the PIN or the password when Windows shows none.
//! - `lit`: asks the guard for a virtual screen while no real one is lit.
//! - `glass`: NodeDesk's end of it. To the rest of NodeDesk it is a screen like the others.

pub mod talk;

#[cfg(windows)]
pub mod eye;
#[cfg(windows)]
mod field;
#[cfg(windows)]
pub mod glass;
#[cfg(not(windows))]
#[path = "elsewhere.rs"]
pub mod glass;
#[cfg(windows)]
pub mod lit;
#[cfg(not(windows))]
pub mod lit {
    /// Only Windows can have a screen that is not really there.
    pub struct Lit;

    impl Lit {
        pub fn new(_say: impl Fn(&str) + Send + 'static) -> Self {
            Self
        }

        pub fn set(&self, _wanted: bool, _session: bool) {}

        pub fn wait(&self) {}

        pub fn shape(&self, _size: (u32, u32)) {}
    }
}
#[cfg(windows)]
pub mod state;
#[cfg(not(windows))]
pub mod state {
    /// Only Windows says it.
    pub fn locked() -> bool {
        false
    }
}
