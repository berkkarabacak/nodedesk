//! The Rust half of the phone app. `dev.nodedesk.app.Core` calls it, see
//! "Contract: phone app" in docs/one-app.md.
//!
//! What can be tested without a phone is here, what needs one is in `android`.
#![cfg_attr(not(target_os = "android"), allow(dead_code))]

#[cfg(target_os = "android")]
mod android;
mod app;
mod door;
mod events;
mod front;
mod key;
mod log;
mod loud;
mod news;
mod post;
mod quiet;
mod size;
mod store;
mod video;
