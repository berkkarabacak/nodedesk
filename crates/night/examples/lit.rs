//! Does for a while what NodeDesk does while a device is connected: if no screen of this PC is lit, there is a virtual
//! one. The guard must be on.
//!
//!     cargo run --example lit -- <seconds> [sizes]

fn main() {
    #[cfg(windows)]
    {
        let seconds = std::env::args().nth(1).and_then(|word| word.parse().ok()).unwrap_or(20);
        let begun = std::time::Instant::now();
        let lit = nodedesk_night::lit::Lit::new(move |line| println!("{:?}  {line}", begun.elapsed()));
        lit.set(true, true);
        lit.wait();
        println!("{:?}  {:?}", begun.elapsed(), nodedesk_screen::displays());
        // More words are sizes that it learns, such as 2002x900.
        for word in std::env::args().skip(2) {
            let size = word.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))).expect("a size");
            lit.shape(size);
            println!("{:?}  {:?}", begun.elapsed(), nodedesk_screen::displays());
        }
        std::thread::sleep(std::time::Duration::from_secs(seconds));
    }
}
