//! The guard: a service of Windows that lets NodeDesk see and use the lock screen of this PC.
//!
//! Only programs that Windows itself started may look at that screen. So this one runs as a service, from the start of
//! the PC on. It does as little as possible itself:
//!
//! - [`door`]: waits for NodeDesk. Only the people for whom it was turned on get in, and only from this PC.
//! - [`child`]: for each connection it starts this program once more, at the desktop that the monitor shows. That one
//!   looks at the lock screen, see `crates/night`, and ends with the connection.
//! - [`alone`]: while nobody is signed in to Windows, NodeDesk itself does not run. Then the guard is this PC for the
//!   devices of the account, with nothing but the sign-in screen. What it needs for that is in [`secret`].
//! - [`screen`]: a virtual screen while no real one is lit, for example with the lid closed. Its driver comes from
//!   [`driver`].
//! - [`place`]: turning it on and off, which takes an approval of Windows.
//!
//! Without a word Windows starts it as a service. `on <person>`, `off <person>` and `gone <person>` change this
//! PC, `all <person>` also turns on the part for administrator programs, `leave` asks for the rights to do `gone`, and
//! `eye` is the child.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod alone;
#[cfg(windows)]
mod child;
#[cfg(windows)]
mod desk;
#[cfg(windows)]
mod door;
#[cfg(windows)]
mod driver;
#[cfg(windows)]
mod place;
#[cfg(windows)]
mod screen;
#[cfg(windows)]
mod secret;
#[cfg(windows)]
mod service;

#[cfg(windows)]
fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let done = match words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => service::run(),
        ["eye"] => child::look(nodedesk_night::eye::night),
        // Permission questions too.
        ["eye", "all"] => child::look(nodedesk_night::eye::covered),
        ["on", person] => place::turn_on(person),
        ["all", person] => place::turn_all_on(person),
        ["off", person] => place::turn_off(person),
        ["leave"] => place::leave(),
        ["gone", person] => place::gone(person),
        _ => Err(std::io::ErrorKind::InvalidInput.into()),
    };
    std::process::exit(done.is_err().into());
}

#[cfg(not(windows))]
fn main() {}
