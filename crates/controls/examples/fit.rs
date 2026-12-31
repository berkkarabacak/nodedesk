//! Tries whether the screen gets its own size back when NodeDesk ends in the middle.
//!
//! The main screen changes for as many seconds as the first word says. Whoever ends this program before that sees what
//! the second process does. Nobody should be working at this PC meanwhile.

#[cfg(windows)]
fn main() {
    use nodedesk_controls::fit::{Fit, Wish};
    use std::time::Duration;

    if nodedesk_controls::keeper::keeper() {
        return;
    }
    let seconds = std::env::args().nth(1).and_then(|word| word.parse().ok()).unwrap_or(5);
    let display = std::env::args().nth(2).and_then(|word| word.parse().ok()).unwrap_or(1);
    let file = std::env::temp_dir().join("nodedesk-fit-trial");
    let wish = Wish { who: "trial".into(), room: (2184, 1968), dots: 367, size: None, scale: None };
    match Fit::begin(&file, display, &wish) {
        Ok((fit, shape)) => {
            println!("{}x{} at {} %", shape.size.0, shape.size.1, shape.scale);
            std::thread::sleep(Duration::from_secs(seconds));
            fit.end();
            std::thread::sleep(Duration::from_secs(3));
        }
        Err(why) => println!("{why:?}"),
    }
}

#[cfg(not(windows))]
fn main() {}
