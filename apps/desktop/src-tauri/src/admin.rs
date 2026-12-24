//! Lets the devices use programs that run as administrator on this PC. See `crates/admin`.

use crate::log;
use crate::remote::Answer;
use nodedesk_admin::Trouble;
use tauri::async_runtime::spawn_blocking;

/// Whether somebody has turned it on.
#[tauri::command]
pub async fn admin_status() -> bool {
    nodedesk_admin::is_on()
}

/// Windows asks the person at this PC first, so this can take a while. Counts from the next connection on.
#[tauri::command]
pub async fn admin_change(on: bool) -> Answer {
    let done = spawn_blocking(move || {
        let program = std::env::current_exe().map_err(|_| Trouble::Other)?;
        nodedesk_admin::change(&program.with_file_name("payload").join("nodedesk-admin.exe"), on)
    });
    let done = done.await.unwrap_or(Err(Trouble::Other));
    log::say(&match done {
        Ok(()) => format!("Programs that run as administrator: turned {}", if on { "on" } else { "off" }),
        Err(trouble) => format!("Programs that run as administrator: not changed, {trouble:?}"),
    });
    done.map_err(|trouble| sentence(trouble).into())
}

fn sentence(trouble: Trouble) -> &'static str {
    match trouble {
        Trouble::Refused => "Windows did not get your approval, so nothing has changed.",
        Trouble::Account => "This only works in a Windows account that is an administrator itself.",
        Trouble::Other => "This did not work. Restart this PC and try again.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_trouble_is_a_finished_sentence() {
        for text in [Trouble::Refused, Trouble::Account, Trouble::Other].map(sentence) {
            assert!(text.ends_with('.') && text.starts_with(char::is_uppercase), "{text}");
        }
    }
}
