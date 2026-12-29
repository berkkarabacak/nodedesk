//! The window. It is made when somebody wants to see it and costs nothing while it is closed.

use crate::remote::Remote;
use crate::{handover, log, toast, tray, voice};
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::{LazyLock, Mutex, PoisonError};
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::window::Color;
use tauri::{AppHandle, Manager, Result, WebviewWindow, WebviewWindowBuilder, Window, WindowEvent};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_PERMISSION_KIND, COREWEBVIEW2_PERMISSION_KIND_MICROPHONE as MICROPHONE, COREWEBVIEW2_PERMISSION_STATE_ALLOW,
    COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED as BROWSER_ENDED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED as PAGE_ENDED,
};
use webview2_com::{PermissionRequestedEventHandler, ProcessFailedEventHandler};
use windows_sys::core::w;
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CAPTION_COLOR};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplaySettingsW, GetMonitorInfoW, MonitorFromWindow, DEVMODEW, ENUM_CURRENT_SETTINGS, MONITORINFOEXW,
    MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::System::Com::{
    CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const LABEL: &str = "main";

/// Whether the browser part of Windows was there at the start. The library looks for it only then, and
/// without it shows a box of its own that holds everything up until somebody closes it.
static BROWSER: LazyLock<bool> = LazyLock::new(|| tauri::webview_version().is_ok());

pub fn begin() {
    LazyLock::force(&BROWSER);
}

pub fn get(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

/// Brings the window to the front, wherever it is.
pub fn open(app: &AppHandle) {
    open_and(app, |_, _| ());
}

/// The same, and then this happens. It learns whether the window is there.
pub fn open_and(app: &AppHandle, then: impl FnOnce(&AppHandle, bool) + Send + 'static) {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let app = app.clone();
    // The main thread makes the window, so it must not be the one that waits for it.
    tauri::async_runtime::spawn_blocking(move || {
        let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        let shown = show(&app);
        if let Err(error) = &shown {
            log::say(&format!("The window could not be opened: {error}"));
            toast::show(&app, "The NodeDesk window could not be opened", "Restart this PC or install NodeDesk again.");
        }
        then(&app, shown.is_ok());
    });
}

fn show(app: &AppHandle) -> Result<()> {
    if let Some(window) = get(app) {
        window.unminimize()?;
        window.show()?;
        return window.set_focus();
    }
    if !*BROWSER {
        return Err(std::io::Error::other("the browser part of Windows is missing").into());
    }
    let Some(config) = app.config().app.windows.iter().find(|window| window.label == LABEL) else { return Ok(()) };
    let home = &app.state::<Remote>().home;
    let mut window = WebviewWindowBuilder::from_config(app, config)?
        .data_directory(home.free_folder())
        // Nothing but the pages of NodeDesk is ever shown here. Links lead to the browser of the person.
        .on_navigation(|url| url.host_str() == Some(if tauri::is_dev() { "localhost" } else { "tauri.localhost" }))
        .on_new_window(|url, _| {
            if url.scheme() == "https" {
                // This can take a moment, and the page would stand still.
                tauri::async_runtime::spawn_blocking(move || browse(url.as_str()));
            }
            NewWindowResponse::Deny
        })
        .on_page_load(|window, load| {
            if load.event() == PageLoadEvent::Started {
                leave(window.app_handle());
            }
        });
    if home.test {
        window = window.title(format!("{} (test)", config.title));
    }
    let window = window.build()?;
    if let Some(ground) = config.background_color {
        paint_title_bar(&window, ground);
    }
    may_hear(&window)?;
    handover::listen(&window)?;
    close_after_a_crash(&window)
}

/// Gives the title bar the colour of the page, so that both look like one piece.
fn paint_title_bar(window: &WebviewWindow, ground: Color) {
    let Ok(handle) = window.hwnd() else { return };
    let colour = for_windows(ground);
    // Windows 10 does not know this and answers with an error. Its title bar stays dark grey then.
    // SAFETY: `colour` lives until the call is over, and the size is its own.
    unsafe {
        DwmSetWindowAttribute(
            handle.0,
            DWMWA_CAPTION_COLOR as u32,
            (&raw const colour).cast(),
            size_of_val(&colour) as u32,
        )
    };
}

/// How many pictures per second the screen shows that the window is on. Zero if Windows does not say.
pub fn pictures_per_second(app: &AppHandle) -> u32 {
    let Some(window) = get(app).and_then(|window| window.hwnd().ok()) else { return 0 };
    // SAFETY: Windows only fills these two, and each says how large it is.
    unsafe {
        let mut monitor: MONITORINFOEXW = zeroed();
        monitor.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        let mut mode: DEVMODEW = zeroed();
        mode.dmSize = size_of::<DEVMODEW>() as u16;
        let screen = MonitorFromWindow(window.0, MONITOR_DEFAULTTONEAREST);
        let known = GetMonitorInfoW(screen, (&raw mut monitor).cast()) != 0
            && EnumDisplaySettingsW(monitor.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) != 0;
        if known { mode.dmDisplayFrequency } else { 0 }
    }
}

/// Windows wants blue first, and nothing in the highest byte.
fn for_windows(Color(red, green, blue, _): Color) -> u32 {
    u32::from_be_bytes([0, blue, green, red])
}

/// Without the browser part of Windows the window would stay empty for ever. The next one works again.
fn close_after_a_crash(window: &WebviewWindow) -> Result<()> {
    let app = window.app_handle().clone();
    window.with_webview(move |view| {
        let failed = ProcessFailedEventHandler::create(Box::new(move |_, what| {
            let Some(what) = what else { return Ok(()) };
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            // SAFETY: `kind` lives until the call is over.
            unsafe { what.ProcessFailedKind(&mut kind)? };
            // Other parts of the browser come back by themselves.
            if matches!(kind, BROWSER_ENDED | PAGE_ENDED) {
                log::say("The window was closed because the browser part of Windows failed");
                if let Some(window) = get(&app) {
                    window.destroy().ok();
                }
            }
            Ok(())
        }));
        // SAFETY: the page was made just now, and Windows only writes the number of the listener.
        unsafe { view.controller().CoreWebView2().and_then(|page| page.add_ProcessFailed(&failed, &mut 0)).ok() };
    })
}

/// The page may use the microphone without a question of the browser part, because it has a switch for it, and Windows
/// has one too. There is no other page in this window. Everything else that it could ask for is refused as before.
fn may_hear(window: &WebviewWindow) -> Result<()> {
    window.with_webview(|view| {
        let asked = PermissionRequestedEventHandler::create(Box::new(|_, what| {
            let Some(what) = what else { return Ok(()) };
            let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
            // SAFETY: `kind` lives until the call is over.
            unsafe {
                what.PermissionKind(&mut kind)?;
                if kind == MICROPHONE {
                    what.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW)?;
                }
            }
            Ok(())
        }));
        // SAFETY: the page was made just now, and Windows only writes the number of the listener.
        unsafe { view.controller().CoreWebView2().and_then(|page| page.add_PermissionRequested(&asked, &mut 0)).ok() };
    })
}

/// Lets Windows open a page of the internet or of its settings. False if that did not work.
pub fn browse(page: &str) -> bool {
    let page: Vec<u16> = page.encode_utf16().chain([0]).collect();
    // SAFETY: the texts end with a zero, and what this thread begins it also ends.
    unsafe {
        // Some browsers register themselves in a way that needs this.
        let begun = CoInitializeEx(null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32);
        let done = ShellExecuteW(null_mut(), w!("open"), page.as_ptr(), null(), null(), SW_SHOWNORMAL);
        if begun >= 0 {
            CoUninitialize();
        }
        // This is how Windows says it since its first days.
        done as usize > 32
    }
}

pub fn on_event(window: &Window, event: &WindowEvent) {
    let app = window.app_handle();
    let remote = app.state::<Remote>();
    match event {
        WindowEvent::CloseRequested { .. } => tell_about_the_icon(app),
        // Then only the icon is left, not a button in the taskbar. Everything goes on, also connections to other PCs.
        WindowEvent::Resized(_) if window.is_minimized().unwrap_or(false) && tray::is_there(app) => {
            if window.hide().is_ok() {
                tell_about_the_icon(app);
            }
        }
        WindowEvent::Destroyed => leave(app),
        // The person may come back from the settings of Windows.
        WindowEvent::Focused(true) => remote.refresh(),
        _ => {}
    }
}

/// Once, when the window goes away for the first time.
fn tell_about_the_icon(app: &AppHandle) {
    let remote = app.state::<Remote>();
    if remote.home.settings().knows_the_icon {
        return;
    }
    remote.home.change(|settings| settings.knows_the_icon = true).ok();
    toast::show(
        app,
        "NodeDesk keeps running",
        "Its icon is next to the clock, so your devices can still connect. Right-click it to quit.",
    );
}

/// The page is gone, and with it everything that needs somebody who looks at it.
fn leave(app: &AppHandle) {
    app.state::<Remote>().leave();
    // This waits for the microphone.
    tauri::async_runtime::spawn_blocking(voice::stop);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_turned_around_for_windows() {
        assert_eq!(for_windows(Color(0x11, 0x22, 0x33, 0xff)), 0x0033_2211);
    }

    #[test]
    fn the_title_bar_gets_the_colour_of_the_page() {
        let config: tauri::Config = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let window = config.app.windows.iter().find(|window| window.label == LABEL).unwrap();
        assert_eq!(window.background_color.map(for_windows), Some(0x000b_0909));
    }
}
