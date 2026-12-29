//! The icon next to the clock. NodeDesk is there while its window is closed.

use crate::remote::{Remote, Status};
use crate::{post, window};
use nodedesk_account::State;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Result, Wry};
use windows_sys::core::w;
use windows_sys::Win32::UI::WindowsAndMessaging::{RegisterWindowMessageW, SendMessageW};

pub struct Tray {
    icon: TrayIcon,
    allow: CheckMenuItem<Wry>,
    idle: Image<'static>,
    busy: Image<'static>,
    /// Whether the taskbar took the icon the last time.
    taken: AtomicBool,
}

pub fn build(app: &AppHandle) -> Result<()> {
    let open = MenuItem::with_id(app, "open", "Open NodeDesk", true, None::<&str>)?;
    let allow = CheckMenuItem::with_id(app, "allow", "Allow connections", true, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let idle = app.default_window_icon().cloned().unwrap_or_else(|| Image::new(&[], 0, 0)).to_owned();
    let icon = TrayIconBuilder::new()
        .icon(idle.clone())
        .tooltip("NodeDesk")
        .menu(&Menu::with_items(app, &[&open, &allow, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => window::open(app),
            "allow" => app.state::<Remote>().switch_access(),
            "quit" => post::quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left, button_state: MouseButtonState::Up, ..
            } = event
            {
                window::open(tray.app_handle());
            }
        })
        .build(app)?;
    let busy = swapped(&idle);
    app.manage(Tray { icon, allow, idle, busy, taken: AtomicBool::new(false) });
    Ok(())
}

/// The goodbye to a connected device takes a moment. Nobody has to watch it.
pub fn leave(app: &AppHandle) {
    if let Some(window) = window::get(app) {
        window.hide().ok();
    }
    hide(app);
    app.exit(0);
}

/// Windows would show the icon of an ended program until the mouse passes over it.
pub fn hide(app: &AppHandle) {
    if let Some(tray) = app.try_state::<Tray>() {
        tray.icon.set_visible(false).ok();
    }
}

/// Whether people can find the icon. Without it a hidden window would be lost.
pub fn is_there(app: &AppHandle) -> bool {
    // Copies for trying NodeDesk out may run where no taskbar is.
    cfg!(feature = "pretend") || app.try_state::<Tray>().is_some_and(|tray| tray.taken.load(Relaxed))
}

/// False if the taskbar did not take it. It may be busy or just starting again.
pub fn show(app: &AppHandle, status: &Status) -> bool {
    let Some(tray) = app.try_state::<Tray>() else { return true };
    tray.allow.set_checked(status.host.access).ok();
    let icon = if status.host.connected.is_empty() { &tray.idle } else { &tray.busy };
    let taken = tray.icon.set_icon(Some(icon.clone())).and_then(|()| tray.icon.set_tooltip(Some(tip(status)))).is_ok();
    tray.taken.store(taken, Relaxed);
    if !taken {
        // The icon itself may be missing. Its own window adds it when it hears of a new taskbar.
        let added = tray.icon.with_inner_tray_icon(|inner| {
            // SAFETY: both calls only take values.
            unsafe { SendMessageW(inner.window_handle(), RegisterWindowMessageW(w!("TaskbarCreated")), 0, 0) }
        });
        added.ok();
    }
    taken
}

fn tip(status: &Status) -> String {
    let speaks = status.host.microphone.as_deref();
    match (status.host.connected.as_slice(), speaks) {
        ([guest], Some(_)) => format!("{} is connected, its microphone is on", status.guest(guest)),
        ([guest], None) => format!("{} is connected to this PC", status.guest(guest)),
        // Windows has no room for many names.
        ([_, _, ..], Some(id)) => {
            let (count, guest) = (status.host.connected.len(), status.guest(id));
            format!("{count} devices are connected, the microphone of {guest} is on")
        }
        ([_, _, ..], None) => format!("{} devices are connected to this PC", status.host.connected.len()),
        _ if status.account.state != State::In => "NodeDesk: not signed in".into(),
        _ if !status.host.access => "NodeDesk: connections are turned off".into(),
        _ if !status.host.online => "NodeDesk: no internet connection".into(),
        _ => "NodeDesk".into(),
    }
}

/// The icon with its colours swapped: a dark letter on a bright tile.
fn swapped(icon: &Image) -> Image<'static> {
    const TILE: [u8; 3] = [0x6e, 0xe7, 0xb7];
    const LETTER: [u8; 3] = [0x02, 0x2c, 0x22];
    /// How green the letter of the icon is. Its tile is nearly black.
    const GREEN: u32 = 211;
    let mut pixels = icon.rgba().to_vec();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let letter = pixel.get(1).map_or(0, |green| u32::from(*green).min(GREEN));
        for ((colour, tile), ink) in pixel.iter_mut().zip(TILE).zip(LETTER) {
            *colour = ((u32::from(tile) * (GREEN - letter) + u32::from(ink) * letter) / GREEN) as u8;
        }
    }
    Image::new_owned(pixels, icon.width(), icon.height())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::tests::status;

    #[test]
    fn the_icon_of_a_connection_is_bright_with_a_dark_letter() {
        let icon = Image::new(&[9, 9, 11, 255, 0x34, 211, 0x99, 255, 0, 0, 0, 0], 3, 1);
        let swapped = swapped(&icon);
        assert_eq!((swapped.width(), swapped.height()), (3, 1));
        assert_eq!(&swapped.rgba()[..8], &[0x69, 0xdf, 0xb0, 255, 0x02, 0x2c, 0x22, 255]);
        assert_eq!(swapped.rgba()[11], 0, "what was clear stays clear");
    }

    #[test]
    fn the_tip_says_what_matters_most() {
        let mut now = status();
        assert_eq!(tip(&now), "My phone is connected, its microphone is on");
        now.host.connected.push("c".into());
        assert_eq!(tip(&now), "2 devices are connected, the microphone of My phone is on");
        now.host.microphone = None;
        assert_eq!(tip(&now), "2 devices are connected to this PC");
        now.host.connected.pop();
        assert_eq!(tip(&now), "My phone is connected to this PC");
        now.host.connected.clear();
        assert_eq!(tip(&now), "NodeDesk");
        now.host.online = false;
        assert_eq!(tip(&now), "NodeDesk: no internet connection");
        now.host.access = false;
        assert_eq!(tip(&now), "NodeDesk: connections are turned off");
        now.account.state = State::Out;
        assert_eq!(tip(&now), "NodeDesk: not signed in");
    }
}
