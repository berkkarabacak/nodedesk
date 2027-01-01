//! PCs that have a window of their own instead of a tab. The label of such a window has the number of the tab, which
//! stays the same when a tab becomes a window and when it comes back. See "Windows of their own" in docs/one-app.md.

use crate::handover::Handover;
use crate::home::Place;
use crate::remote::{hold, Answer, Remote};
use crate::ways::Page;
use crate::window;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Mutex;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

/// A PC between two windows, or in one of its own.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pc {
    pub tab: u32,
    pub id: String,
    /// As it is called at that moment. The page knows better soon.
    pub name: String,
    /// There is a connection to go on with. Otherwise the page makes one.
    pub handed: bool,
}

#[derive(Default)]
pub struct Apart {
    /// Those that have a window, by the number.
    windows: Mutex<BTreeMap<u32, Pc>>,
    /// Those that the page with the tabs has to take, or to open if there is no number.
    back: Mutex<Vec<Pc>>,
}

impl Apart {
    /// The number for a window that never was a tab. The page counts up from the time of its start, and this counts
    /// down from the end, so they never meet.
    fn number(windows: &BTreeMap<u32, Pc>, last: &Mutex<u32>) -> u32 {
        let mut last = hold(last);
        loop {
            *last = last.checked_sub(1).unwrap_or(u32::MAX);
            if *last > 0 && !windows.contains_key(&last) {
                return *last;
            }
        }
    }

    fn ids(&self) -> Vec<String> {
        hold(&self.windows).values().map(|pc| pc.id.clone()).collect()
    }
}

/// The page with the tabs shows which PCs have a window.
fn tell(app: &AppHandle) {
    app.emit("computers-apart", app.state::<Remote>().apart.ids()).ok();
}

/// The window of this PC is gone. Its connection too, unless it went on somewhere else.
pub fn gone(app: &AppHandle, tab: u32) {
    let remote = app.state::<Remote>();
    hold(&remote.apart.windows).remove(&tab);
    remote.leave(&window::label(tab));
    tell(app);
}

/// Where the window is, for the next time. A large one keeps the place that it had before.
pub fn remember(app: &AppHandle, tab: u32) {
    let remote = app.state::<Remote>();
    let Some(id) = hold(&remote.apart.windows).get(&tab).map(|pc| pc.id.clone()) else { return };
    let Some(window) = app.get_webview_window(&window::label(tab)) else { return };
    // Its place says nothing then.
    if window.is_minimized().unwrap_or(false) || window.is_fullscreen().unwrap_or(false) {
        return;
    }
    let before = remote.home.settings().places.get(&id).copied();
    let place = if window.is_maximized().unwrap_or(false) {
        Place { large: true, ..before.unwrap_or_default() }
    } else {
        let (Ok(at), Ok(size)) = (window.outer_position(), window.inner_size()) else { return };
        Place { x: at.x, y: at.y, width: size.width, height: size.height, large: false }
    };
    if before != Some(place) {
        remote.home.change(|settings| _ = settings.places.insert(id, place)).ok();
    }
}

/// Opens the window. If that does not work, the PC becomes a tab, where the person at least sees it.
fn open(app: &AppHandle, pc: Pc, at: Option<(f64, f64)>) {
    hold(&app.state::<Remote>().apart.windows).insert(pc.tab, pc.clone());
    tell(app);
    window::open_pc(app, pc.clone(), at, move |app, there| {
        if !there {
            hold(&app.state::<Remote>().apart.windows).remove(&pc.tab);
            tell(app);
            bring_back(app, pc);
        }
    });
}

/// The page with the tabs takes it, also if it has to be opened first.
fn bring_back(app: &AppHandle, pc: Pc) {
    let remote = app.state::<Remote>();
    // Until that page takes it. While it loads, everything that still belongs to its window ends.
    remote.belongs(pc.tab, "");
    hold(&remote.apart.back).push(pc.clone());
    window::open_and(app, move |app, there| {
        if there {
            app.emit("computers-back", ()).ok();
        } else {
            hold(&app.state::<Remote>().apart.back).retain(|one| one.tab != pc.tab);
            let remote = app.state::<Remote>();
            remote.belongs(pc.tab, window::MAIN);
            remote.leave(window::MAIN);
        }
    });
}

/// The page lets go of this PC, and the connection goes on. The last event for this page is `out`, and then it passes
/// everything on with `computer_hand`.
#[tauri::command]
pub async fn computer_out(remote: State<'_, Remote>, tab: u32) -> Answer<bool> {
    Ok(remote.let_go(tab))
}

/// What the page knows about this PC, for the next one: from the window with the tabs into a window of its own, and from
/// there back. Without that there is no connection any more, and the next page makes a new one. `pulled`: the person
/// pulled the tab out, so the window comes where the pointer is.
#[tauri::command]
pub async fn computer_hand(
    app: AppHandle, remote: State<'_, Remote>, window: WebviewWindow, tab: u32, known: Option<Value>, pulled: bool,
) -> Answer {
    let old = hold(&remote.apart.windows).get(&tab).cloned();
    let pc = match (known, old) {
        (None, Some(old)) => Pc { handed: false, ..old },
        (known, _) => {
            let handed = known.is_some();
            let (id, name) = remote.keep(tab, known)?;
            Pc { tab, id, name, handed }
        }
    };
    if window.label() == window::MAIN {
        remote.belongs(tab, &window::label(tab));
        let at = app.cursor_position().ok().filter(|_| pulled).map(|at| (at.x, at.y));
        open(&app, pc, at);
    } else {
        remember(&app, tab);
        bring_back(&app, pc);
        window.destroy().ok();
    }
    Ok(())
}

/// This page shows the PC from now on. False if there is nothing to go on with.
#[tauri::command]
pub async fn computer_take(
    app: AppHandle, remote: State<'_, Remote>, window: WebviewWindow, tab: u32, events: Channel<InvokeResponseBody>,
    media: Channel<InvokeResponseBody>,
) -> Answer<bool> {
    let page = Page { events, media: Handover::new(app, window.label(), media) };
    Ok(remote.take(tab, window.label(), page))
}

/// What the page with the tabs has to take now. It asks after every `computers-back`, and when it begins.
#[tauri::command]
pub async fn computers_back(remote: State<'_, Remote>) -> Answer<Vec<Pc>> {
    Ok(std::mem::take(&mut *hold(&remote.apart.back)))
}

/// The ids of the PCs that have a window. Also sent as the event `computers-apart`.
#[tauri::command]
pub async fn computers_apart(remote: State<'_, Remote>) -> Answer<Vec<String>> {
    Ok(remote.apart.ids())
}

/// Opens this PC in a window of its own, or brings the one to the front that it has.
#[tauri::command]
pub async fn computer_window(app: AppHandle, remote: State<'_, Remote>, id: String, name: String) -> Answer {
    static LAST: Mutex<u32> = Mutex::new(u32::MAX);
    let there = hold(&remote.apart.windows).values().find(|pc| pc.id == id).map(|pc| pc.tab);
    if let Some(window) = there.and_then(|tab| app.get_webview_window(&window::label(tab))) {
        return window::to_front(&window).map_err(|error| error.to_string());
    }
    let tab = Apart::number(&hold(&remote.apart.windows), &LAST);
    open(&app, Pc { tab, id, name, handed: false }, None);
    Ok(())
}

/// Which PC this window belongs to. Null for the one with the tabs.
#[tauri::command]
pub async fn window_about(remote: State<'_, Remote>, window: WebviewWindow) -> Answer<Option<Pc>> {
    Ok(window::number(window.label()).and_then(|tab| hold(&remote.apart.windows).get(&tab).cloned()))
}

/// Opens the window with the start page and the tabs.
#[tauri::command]
pub async fn window_home(app: AppHandle) {
    window::open(&app);
}

/// Goes to this PC from a window of its own: to its window, or to its tab. If it is not open, it is opened.
#[tauri::command]
pub async fn window_go(app: AppHandle, remote: State<'_, Remote>, id: String, name: String) -> Answer {
    if remote.apart.ids().contains(&id) {
        return computer_window(app, remote, id, name).await;
    }
    // Only the page with the tabs knows what it shows.
    hold(&remote.apart.back).push(Pc { tab: 0, id, name, handed: false });
    window::open_and(&app, |app, there| {
        if there {
            app.emit("computers-back", ()).ok();
        } else {
            hold(&app.state::<Remote>().apart.back).retain(|pc| pc.tab != 0);
        }
    });
    Ok(())
}

/// Goes to the next window (1) or the one before (-1). The one with the tabs hears from which side somebody comes.
#[tauri::command]
pub async fn window_step(app: AppHandle, remote: State<'_, Remote>, window: WebviewWindow, by: i32) -> Answer {
    let numbers: Vec<_> = hold(&remote.apart.windows).keys().copied().collect();
    match next(&numbers, window::number(window.label()), by) {
        Some(tab) => _ = app.get_webview_window(&window::label(tab)).map(|window| window::to_front(&window)),
        None => window::open_and(&app, move |app, _| _ = app.emit("window-step", by)),
    }
    Ok(())
}

/// `None` is the window with the tabs. It comes before the first of the others.
fn next(numbers: &[u32], here: Option<u32>, by: i32) -> Option<u32> {
    let all: Vec<_> = std::iter::once(None).chain(numbers.iter().copied().map(Some)).collect();
    let at = all.iter().position(|one| *one == here).unwrap_or(0) as i32;
    all[(at + by.signum()).rem_euclid(all.len() as i32) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_go_round_through_all_windows() {
        let step = |here, by| next(&[4, 9], here, by);
        assert_eq!([step(None, 1), step(Some(4), 1), step(Some(9), 1)], [Some(4), Some(9), None]);
        assert_eq!([step(None, -1), step(Some(9), -1), step(Some(4), -1)], [Some(9), Some(4), None]);
        assert_eq!((next(&[], None, 1), step(Some(7), 1)), (None, Some(4)));
    }

    #[test]
    fn a_window_that_never_was_a_tab_gets_a_number_of_its_own() {
        let pc = |tab| Pc { tab, id: String::new(), name: String::new(), handed: false };
        let windows = [(u32::MAX - 2, pc(u32::MAX - 2))].into();
        let last = Mutex::new(u32::MAX);
        let numbers = [Apart::number(&windows, &last), Apart::number(&windows, &last)];
        assert_eq!(numbers, [u32::MAX - 1, u32::MAX - 3]);
        assert_eq!(window::number(&window::label(numbers[0])), Some(numbers[0]));
    }
}
