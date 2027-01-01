//! The windows: one with the start page and the tabs, and one for each PC that somebody wants beside it. They are made
//! when somebody wants to see them and cost nothing while they are closed.

use crate::apart::{self, Pc};
use crate::home::Place;
use crate::remote::{hold, Remote};
use crate::{handover, log, toast, tray, voice};
use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::{LazyLock, Mutex};
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::utils::config::{WebviewUrl, WindowConfig};
use tauri::window::Color;
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, Result, WebviewWindow, WebviewWindowBuilder, Window, WindowEvent};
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

/// The window with the start page and the tabs.
pub const MAIN: &str = "main";
/// Every other one belongs to a PC and has the number of its tab behind this.
const PC: &str = "pc-";
/// Where the pointer holds a window that was pulled out of the tabs, in points of a usual screen.
const GRIP: (f64, f64) = (120.0, 16.0);

/// Whether the browser part of Windows was there at the start. The library looks for it only then, and
/// without it shows a box of its own that holds everything up until somebody closes it.
static BROWSER: LazyLock<bool> = LazyLock::new(|| tauri::webview_version().is_ok());

pub fn begin() {
    LazyLock::force(&BROWSER);
}

pub fn get(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(MAIN)
}

pub fn all(app: &AppHandle) -> Vec<WebviewWindow> {
    app.webview_windows().into_values().collect()
}

pub fn label(tab: u32) -> String {
    format!("{PC}{tab}")
}

/// The number of the tab that has this window. `None` for the one with the tabs.
pub fn number(label: &str) -> Option<u32> {
    label.strip_prefix(PC)?.parse().ok()
}

pub fn to_front(window: &WebviewWindow) -> Result<()> {
    window.unminimize()?;
    window.show()?;
    window.set_focus()
}

/// Brings the window to the front, wherever it is.
pub fn open(app: &AppHandle) {
    open_and(app, |_, _| ());
}

/// The same, and then this happens. It learns whether the window is there.
pub fn open_and(app: &AppHandle, then: impl FnOnce(&AppHandle, bool) + Send + 'static) {
    make_and(app, show, then);
}

/// Opens a window for this PC. `at`: somebody pulled it out of the tabs and let go of it there.
pub fn open_pc(app: &AppHandle, pc: Pc, at: Option<(f64, f64)>, then: impl FnOnce(&AppHandle, bool) + Send + 'static) {
    make_and(app, move |app| show_pc(app, &pc, at), then);
}

fn make_and(
    app: &AppHandle, make: impl FnOnce(&AppHandle) -> Result<()> + Send + 'static, then: impl FnOnce(&AppHandle, bool) + Send + 'static,
) {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let app = app.clone();
    // The main thread makes the window, so it must not be the one that waits for it.
    tauri::async_runtime::spawn_blocking(move || {
        let turn = hold(&ONE_AT_A_TIME);
        let shown = make(&app);
        drop(turn);
        if let Err(error) = &shown {
            log::say(&format!("The window could not be opened: {error}"));
            toast::show(&app, "The NodeDesk window could not be opened", "Restart this PC or install NodeDesk again.");
        }
        then(&app, shown.is_ok());
    });
}

fn show(app: &AppHandle) -> Result<()> {
    if let Some(window) = get(app) {
        return to_front(&window);
    }
    make(app, &config(app)?).map(drop)
}

/// As it is in `tauri.conf.json`.
fn config(app: &AppHandle) -> Result<WindowConfig> {
    let found = app.config().app.windows.iter().find(|window| window.label == MAIN);
    found.cloned().ok_or_else(|| std::io::Error::other("nothing says what the window looks like").into())
}

fn show_pc(app: &AppHandle, pc: &Pc, at: Option<(f64, f64)>) -> Result<()> {
    let config = WindowConfig {
        label: label(pc.tab),
        title: pc.name.clone(),
        url: WebviewUrl::App("index.html".into()),
        // Windows puts each new one a little beside the one before.
        center: false,
        // It is not seen before it is in its place.
        visible: false,
        ..config(app)?
    };
    let window = make(app, &config)?;
    let before = app.state::<Remote>().home.settings().places.get(&pc.id).copied().unwrap_or_default();
    if before.width > 0 {
        window.set_size(PhysicalSize::new(before.width, before.height))?;
    }
    if let Some((x, y)) = at {
        let scale = app.monitor_from_point(x, y)?.map_or(1.0, |screen| screen.scale_factor());
        window.set_position(PhysicalPosition::new(x - GRIP.0 * scale, y - GRIP.1 * scale))?;
    } else if before.width > 0 && can_be_seen(app, before)? {
        window.set_position(PhysicalPosition::new(before.x, before.y))?;
    }
    if before.large && at.is_none() {
        window.maximize()?;
    }
    to_front(&window)
}

/// The screen may be gone since then. The middle of the title bar has to be on one, because people move it there.
fn can_be_seen(app: &AppHandle, Place { x, y, width, .. }: Place) -> Result<bool> {
    let middle = f64::from(x) + f64::from(width) / 2.0;
    Ok(app.monitor_from_point(middle, f64::from(y) + GRIP.1)?.is_some())
}

/// All windows share one browser part, which has one folder.
fn folder(app: &AppHandle) -> PathBuf {
    static LAST: Mutex<Option<PathBuf>> = Mutex::new(None);
    let mut last = hold(&LAST);
    match &*last {
        Some(folder) if !all(app).is_empty() => folder.clone(),
        _ => last.insert(app.state::<Remote>().home.free_folder()).clone(),
    }
}

fn make(app: &AppHandle, config: &WindowConfig) -> Result<WebviewWindow> {
    if !*BROWSER {
        return Err(std::io::Error::other("the browser part of Windows is missing").into());
    }
    let mut window = WebviewWindowBuilder::from_config(app, config)?
        .data_directory(folder(app))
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
            if load.event() == PageLoadEvent::Started && window.label() == MAIN {
                leave(window.app_handle());
            }
        });
    if app.state::<Remote>().home.test {
        window = window.title(format!("{} (test)", config.title));
    }
    let window = window.build()?;
    if let Some(ground) = config.background_color {
        paint_title_bar(&window, ground);
    }
    may_hear(&window)?;
    handover::listen(&window)?;
    close_after_a_crash(&window)?;
    Ok(window)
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
pub fn pictures_per_second(window: &WebviewWindow) -> u32 {
    let Ok(window) = window.hwnd() else { return 0 };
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
    let (app, label) = (window.app_handle().clone(), window.label().to_string());
    window.with_webview(move |view| {
        let failed = ProcessFailedEventHandler::create(Box::new(move |_, what| {
            let Some(what) = what else { return Ok(()) };
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            // SAFETY: `kind` lives until the call is over.
            unsafe { what.ProcessFailedKind(&mut kind)? };
            // Other parts of the browser come back by themselves.
            if matches!(kind, BROWSER_ENDED | PAGE_ENDED) {
                log::say("A window was closed because the browser part of Windows failed");
                if let Some(window) = app.get_webview_window(&label) {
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
    let own = number(window.label());
    match event {
        WindowEvent::CloseRequested { .. } => match own {
            Some(tab) => apart::remember(app, tab),
            None => tell_about_the_icon(app),
        },
        // Then only the icon is left, not a button in the taskbar. Everything goes on, also connections to other PCs.
        // The window of a PC stays in the taskbar with its name, because that is how people go from one to the next.
        WindowEvent::Resized(_) if own.is_none() && window.is_minimized().unwrap_or(false) && tray::is_there(app) => {
            if window.hide().is_ok() {
                tell_about_the_icon(app);
            }
        }
        WindowEvent::Destroyed => match own {
            Some(tab) => apart::gone(app, tab),
            None => leave(app),
        },
        WindowEvent::Focused(true) => {
            remote.goes_to(window.label());
            // The person may come back from the settings of Windows.
            remote.refresh();
        }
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

/// The page with the tabs is gone, and with it everything that needs somebody who looks at it.
fn leave(app: &AppHandle) {
    app.state::<Remote>().leave(MAIN);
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
    fn the_window_of_a_pc_has_its_number() {
        assert_eq!((number(&label(7)), number(MAIN), number("pc-x")), (Some(7), None, None));
    }

    #[test]
    fn the_title_bar_gets_the_colour_of_the_page() {
        let config: tauri::Config = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let window = config.app.windows.iter().find(|window| window.label == MAIN).unwrap();
        assert_eq!(window.background_color.map(for_windows), Some(0x000b_0909));
    }
}
