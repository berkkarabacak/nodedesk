//! Says whether NodeDesk's own screen is there, and with `alone` makes it the only one.

fn main() {
    #[cfg(windows)]
    {
        if std::env::args().nth(1).as_deref() == Some("alone") {
            println!("{:?}", nodedesk_screen::alone());
        }
        let begun = std::time::Instant::now();
        println!(
            "{:?}, another one is lit: {}, monitors: {}, after {:?}",
            nodedesk_screen::own(), nodedesk_screen::lit(), nodedesk_screen::monitors(), begun.elapsed()
        );
        for display in nodedesk_screen::displays() {
            println!("{display:?}");
        }
    }
}
