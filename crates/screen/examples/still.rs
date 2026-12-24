//! Takes a single picture of the main screen, as the helper sees it.
//!
//!     cargo run --example still -- <file.jpg> [<left> <top> <right> <bottom>]
//!
//! The four numbers cut out a part, 0 to 65535 in both directions.

use nodedesk_screen::{displays, still, Part};
use std::time::Instant;

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let numbers: Vec<u16> = arguments.iter().skip(1).map(|n| n.parse().expect("a number")).collect();
    let part = match numbers[..] {
        [left, top, right, bottom] => Some(Part { from: (left, top), to: (right, bottom) }),
        _ => None,
    };
    let begun = Instant::now();
    let still = still(displays().first().map_or(1, |d| d.id), part).expect("a picture");
    println!("{:?} with {} bytes after {:?}", still.size, still.jpeg.len(), begun.elapsed());
    std::fs::write(arguments.first().expect("a file"), still.jpeg).expect("room on the disk");
}
