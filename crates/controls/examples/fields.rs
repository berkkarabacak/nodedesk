//! Says for 30 seconds whether what has the focus is a place for text. For a try by hand with real programs:
//!
//!     cargo run --example fields
//!
//! Click into fields and beside them. It prints the control type, the framework and the decision, never a name or
//! a text. Asking a browser makes it describe its pages until it is closed, which costs it some memory.

#[cfg(windows)]
fn main() {
    use nodedesk_controls::field::{Blind, Eyes};
    use std::time::{Duration, Instant};

    let Some(eyes) = Eyes::open() else {
        println!("Windows does not offer this here");
        return;
    };
    let (begun, mut before) = (Instant::now(), String::new());
    while begun.elapsed() < Duration::from_secs(30) {
        let line = match eyes.focus() {
            Ok(look) => {
                let kind = look.kind.map_or("not asked".into(), |kind| kind.to_string());
                let decision = if look.takes_text() { "a place for text" } else { "no" };
                format!("type {kind}, framework {}: {decision}", look.framework)
            }
            Err(Blind::Late) => "no answer in time".into(),
            Err(Blind::Nothing) => "nothing to ask".into(),
        };
        if line != before {
            println!("{line}");
            before = line;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[cfg(not(windows))]
fn main() {}
