//! See the library next to this file. Without a word it passes on input, `on <person>`, `off` and `cable` change this PC.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let done = match words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => {
            nodedesk_admin::serve();
            Ok(())
        }
        ["on", person] => nodedesk_admin::turn_on(person),
        ["off"] => nodedesk_admin::turn_off(),
        ["cable"] => nodedesk_admin::cable::set_up(),
        _ => Err(nodedesk_admin::Trouble::Other),
    };
    std::process::exit(done.map_or_else(|trouble| trouble as i32, |()| 0));
}

#[cfg(not(windows))]
fn main() {}
