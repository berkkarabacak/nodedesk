//! Does for a while what NodeDesk does while a device is connected: if no screen of this PC is lit, there is a virtual
//! one. The guard must be on.
//!
//!     cargo run --example lit -- <seconds>

fn main() {
    #[cfg(windows)]
    {
        let seconds = std::env::args().nth(1).and_then(|word| word.parse().ok()).unwrap_or(20);
        let begun = std::time::Instant::now();
        let lit = nodedesk_night::lit::Lit::new(move |line| println!("{:?}  {line}", begun.elapsed()));
        lit.set(true, true);
        lit.wait();
        println!("{:?}  {:?}", begun.elapsed(), nodedesk_screen::displays());
        std::thread::sleep(std::time::Duration::from_secs(seconds));
    }
}
