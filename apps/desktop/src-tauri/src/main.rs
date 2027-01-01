//! NodeDesk for Windows. It lets the devices of one account see and control this PC,
//! also while its window is closed, and shows other PCs in its window.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod admin;
mod apart;
mod cable;
mod autostart;
mod board;
mod choices;
mod files;
mod folders;
mod guard;
mod handover;
mod helper;
mod home;
mod key;
mod log;
mod microphone;
mod post;
mod rdp;
mod remote;
mod rightclick;
mod signin;
mod single;
mod toast;
mod together;
mod tray;
mod update;
mod vault;
mod voice;
mod ways;
mod visits;
mod window;

use home::Home;
use remote::Remote;
use std::time::Duration;
use tauri::{Manager, RunEvent};
use tokio::time::timeout;

const NAME: &str = "dev.nodedesk.app";

fn main() {
    if nodedesk_host::desk::only_waits() {
        return;
    }
    let order = rightclick::order(std::env::args_os());
    let left = order.as_ref().is_some_and(rightclick::leave);
    if left && home::test_folder().is_some() {
        return;
    }
    // If the files could not be passed on, the window at least shows that they are not on their way.
    let quiet = left || std::env::args_os().any(|word| word == autostart::QUIET);
    let mut bell = None;
    if home::test_folder().is_none() {
        bell = single::first(NAME, !quiet);
        if bell.is_none() || (!quiet && update::under_way()) {
            return;
        }
    }
    let app = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            update::update_status,
            update::update_look,
            update::update_install,
            remote::remote_status,
            remote::remote_looking,
            remote::account_sign_in,
            remote::account_cancel,
            remote::account_sign_out,
            remote::device_rename,
            remote::device_remove,
            remote::device_cancel,
            remote::remote_access,
            remote::remote_browsers,
            remote::remote_end,
            remote::remote_settings,
            remote::remote_lid,
            remote::computer_connect,
            remote::computer_front,
            apart::computer_out,
            apart::computer_hand,
            apart::computer_take,
            apart::computer_window,
            apart::computers_apart,
            apart::computers_back,
            apart::window_about,
            apart::window_home,
            apart::window_step, apart::window_go,
            remote::computer_send,
            remote::computer_shown,
            remote::computer_disconnect,
            remote::computer_speak,
            remote::computer_words,
            remote::computer_board,
            files::computer_pick,
            files::computer_give,
            files::computer_save,
            files::computer_stop,
            files::computer_picture,
            files::files_hint,
            files::report_save,
            post::files_status,
            post::files_pick,
            post::files_send,
            post::files_cancel,
            post::files_again,
            post::files_pause,
            post::files_anyway,
            post::files_clear,
            post::files_open,
            post::files_quit,
            folders::folders_list,
            folders::folders_get,
            folders::folders_marked,
            folders::folders_send,
            visits::visits_status,
            visits::visits_clear,
            choices::choices_status,
            choices::choices_change,
            choices::choices_folder,
            choices::choices_together,
            helper::helper_status,
            helper::helper_start,
            helper::helper_settings,
            helper::helper_forget,
            admin::admin_status,
            admin::admin_change,
            admin::admin_first,
            admin::admin_all,
            guard::guard_status,
            guard::guard_change,
            cable::cable_status,
            cable::cable_set_up,
            rdp::rdp_connect,
            rdp::rdp_settings,
            rdp::rdp_remembered,
            rdp::rdp_remember,
            voice::voice_start,
            voice::voice_stop,
            voice::voice_status,
        ])
        .on_window_event(window::on_event)
        .setup(move |app| {
            window::begin();
            let app = app.handle().clone();
            let home = Home::find(&app);
            log::open(&home.logs);
            log::say(&format!("NodeDesk {} started", app.package_info().version));
            autostart::begin(&home);
            let quiet = !update::wants_window(&home) && quiet;
            remote::start(&app, home);
            update::start(&app);
            // Without its icon NodeDesk still works. Starting it again opens the window.
            match tray::build(&app) {
                // The icon has missed all news so far.
                Ok(()) => app.state::<Remote>().refresh(),
                Err(error) => log::say(&format!("There is no icon next to the clock: {error}")),
            }
            if !quiet {
                window::open(&app);
            }
            if let Some(bell) = bell {
                bell.answer(move || window::open(&app));
            }
            Ok(())
        })
        .build(tauri::generate_context!());
    match app {
        Ok(app) => app.run(|app, event| match event {
            // The window was closed. Only the menu next to the clock quits.
            RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
            // This also comes when Windows shuts down or a new version is installed.
            RunEvent::Exit => {
                update::on_exit(app);
                if home::test_folder().is_none() {
                    single::goodbye(NAME);
                }
                // The driver of a microphone may hang. NodeDesk has to end all the same.
                let stopping = tauri::async_runtime::spawn_blocking(voice::stop);
                tauri::async_runtime::block_on(async {
                    app.state::<Remote>().goodbye().await;
                    timeout(Duration::from_secs(1), stopping).await.ok();
                });
                tray::hide(app);
                log::say("NodeDesk stopped");
            }
            _ => {}
        }),
        Err(error) => log::say(&format!("NodeDesk could not start: {error}")),
    }
}
