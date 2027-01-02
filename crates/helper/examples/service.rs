//! A pretended AI service for trying the helper on this computer at no cost.
//!
//! `cargo run --example service -- 8900` listens on this port until it is stopped. The PC app uses it with
//! `NODEDESK_HELPER=http://127.0.0.1:8900`. It accepts every key but `wrong`, and `everywhere`, which is for several
//! workspaces. It answers as the service whose model is chosen, also as SkyCUA, which takes `http://127.0.0.1:8900` as its
//! key. Instead of thinking, it does what the person writes. Steps are divided by `;`, and actions that belong together
//! by `&`:
//!
//! - `click 500 300`, `double 500 300`, `right 500 300`, `move 500 300`, `drag 100 100 500 300`, `scroll down`
//! - `type hello`, `key ctrl+s`, `wait 5`, `look`, `zoom 0 0 400 200`
//! - `risky click 500 300`: OpenAI and Google want your yes first.
//! - `ask Shall I send it?` ends with a question, `refuse` and `poor` end in trouble.
//!
//! For example: `key super & type notepad & key Return; wait 1; type Hello from NodeDesk`

use nodedesk_helper::pretend::{obey, Server};

fn main() -> std::io::Result<()> {
    let port = std::env::args().nth(1).and_then(|port| port.parse().ok()).unwrap_or(0);
    let server = Server::start(port, obey)?;
    println!("{}", server.address());
    loop {
        std::thread::park();
    }
}
