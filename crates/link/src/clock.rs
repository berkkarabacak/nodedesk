//! Time and tasks that work both natively and in a browser.

#[cfg(not(target_family = "wasm"))]
pub use std::time::{Duration, Instant};
#[cfg(not(target_family = "wasm"))]
pub use tokio::spawn;
#[cfg(not(target_family = "wasm"))]
pub use tokio::task::AbortHandle;
#[cfg(not(target_family = "wasm"))]
pub use tokio::time::{sleep, timeout};

#[cfg(target_family = "wasm")]
pub use n0_future::task::{spawn, AbortHandle};
#[cfg(target_family = "wasm")]
pub use n0_future::time::{sleep, timeout, Duration, Instant};
