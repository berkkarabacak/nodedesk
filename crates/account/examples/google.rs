//! A pretended Google for trying NodeDesk on this computer, with any number of accounts.
//!
//! `cargo run --example google -- 8800` listens on this port until it is stopped. The PC app uses it with
//! `NODEDESK_GOOGLE=http://127.0.0.1:8800`, a phone app in the emulator when it was built with
//! `-Pgoogle=http://10.0.2.2:8800`. Then, in a browser or with curl:
//!
//! - `http://127.0.0.1:8800/pretend` shows all files.
//! - `/pretend?person=bob@example.com` lets Bob sign in from now on in place of Ann. `/pretend?person=` refuses.
//! - `/pretend?fault=silent` never answers, `broken` has too much to do, `refuse` lets nobody in any more, `late`
//!   with `&seconds=5` shows new files later, `none` is well again.
//! - `/pretend?end=1` ends the sign-ins of all PCs.

use nodedesk_account::pretend::Server;

#[tokio::main(flavor = "current_thread")]
async fn main() -> std::io::Result<()> {
    let port = std::env::args().nth(1).and_then(|port| port.parse().ok()).unwrap_or(0);
    let server = Server::start(port).await?;
    println!("{}", server.address());
    std::future::pending::<()>().await;
    Ok(())
}
