//! The short ways between the page and this half, for what cannot wait.
//!
//! **Pictures and sound, to the page.** //! The library lets the page fetch everything that is not tiny:
//! it tells the page that there is something, the page asks for it, and then it comes. Measured, a picture needs 20 ms
//! that way, and 9 with memory that the browser part of Windows shares with the page. Very old ones cannot do that,
//! and then everything goes the way of the library.
//!
//! **Clicks, keys and answers to pictures, from the page.** For the library each of them is a request like one to a
//! website. That takes 11 ms there and back, and the next one waits for it. A message takes 3 and needs no answer.

use crate::remote::Remote;
use crate::log;
use nodedesk_wire::ToHost;
use serde::Deserialize;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::webview::PlatformWebview;
use tauri::{AppHandle, Manager, WebviewWindow};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2Environment12, ICoreWebView2_17, COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_ONLY as ONLY_READ,
};
use webview2_com::{take_pwstr, WebMessageReceivedEventHandler};
use windows::core::{Interface, Result, HSTRING, PWSTR};
use windows::Win32::Foundation::E_POINTER;

pub struct Handover {
    app: AppHandle,
    /// The label of the window with the page.
    window: String,
    /// The way of the library. Its number also tells the page where shared memory belongs.
    channel: Channel<InvokeResponseBody>,
    /// Sharing does not work here.
    old: Arc<AtomicBool>,
}

impl Handover {
    pub fn new(app: AppHandle, window: &str, channel: Channel<InvokeResponseBody>) -> Self {
        Self { app, window: window.into(), channel, old: Arc::default() }
    }

    /// Everything arrives in the order of the calls, also if the way changes in between: both go through the main
    /// thread, and what is on its way there goes the same way.
    pub fn send(&self, record: Vec<u8>) {
        if self.old.load(Relaxed) {
            self.channel.send(InvokeResponseBody::Raw(record)).ok();
            return;
        }
        let Some(window) = self.app.get_webview_window(&self.window) else { return };
        let (channel, old) = (self.channel.clone(), self.old.clone());
        window
            .with_webview(move |view| {
                if !old.load(Relaxed) {
                    let Err(error) = share(&view, channel.id(), &record) else { return };
                    old.store(true, Relaxed);
                    log::say(&format!("Pictures reach the window in the slower way: {}", error.code()));
                }
                channel.send(InvokeResponseBody::Raw(record)).ok();
            })
            .ok();
    }
}

fn share(view: &PlatformWebview, number: u32, record: &[u8]) -> Result<()> {
    // SAFETY: this is the thread of the window. Windows makes the memory as large as it is asked for, and it stays
    // there until `Close`. The page has its own hold on it.
    unsafe {
        let page = view.controller().CoreWebView2()?.cast::<ICoreWebView2_17>()?;
        let shared = view.environment().cast::<ICoreWebView2Environment12>()?.CreateSharedBuffer(record.len() as u64)?;
        let mut memory = std::ptr::null_mut();
        shared.Buffer(&mut memory)?;
        if memory.is_null() {
            return Err(E_POINTER.into());
        }
        memory.copy_from_nonoverlapping(record.as_ptr(), record.len());
        let posted = page.PostSharedBufferToScript(&shared, ONLY_READ, &HSTRING::from(format!(r#"{{"media":{number}}}"#)));
        shared.Close().ok();
        posted
    }
}

/// What the page says without waiting for an answer.
#[derive(Deserialize)]
struct Said {
    tab: u32,
    /// For the PC in this tab.
    message: Option<ToHost>,
    /// The picture with this id is on the screen, or was dropped.
    shown: Option<u32>,
}

/// The library hears every message first. If one is not a text, nobody hears it after that. So the page sends a text
/// that looks to the library like a request without its secret key, which it leaves alone. See `handover.ts`.
pub fn listen(window: &WebviewWindow) -> tauri::Result<()> {
    let app = window.app_handle().clone();
    window.with_webview(move |view| {
        let heard = WebMessageReceivedEventHandler::create(Box::new(move |_, what| {
            let Some(what) = what else { return Ok(()) };
            let (mut from, mut said) = (PWSTR::null(), PWSTR::null());
            // SAFETY: both live until the calls are over, and `take_pwstr` gives their memory back.
            let (from, said) = unsafe {
                what.Source(&mut from)?;
                let from = take_pwstr(from);
                what.TryGetWebMessageAsString(&mut said)?;
                (from, take_pwstr(said))
            };
            if ours(&from) {
                if let Ok(said) = serde_json::from_str(&said) {
                    pass_on(&app, said);
                }
            }
            Ok(())
        }));
        // SAFETY: the page was made just now, and Windows only writes the number of the listener.
        unsafe { view.controller().CoreWebView2().and_then(|page| page.add_WebMessageReceived(&heard, &mut 0)).ok() };
    })
}

/// The window shows no other page, see `window.rs`. This is a second lock on the same door.
fn ours(page: &str) -> bool {
    page.starts_with("http://tauri.localhost/")
}

/// A tab that is closed by now needs nothing any more.
fn pass_on(app: &AppHandle, Said { tab, message, shown }: Said) {
    let Ok(viewer) = app.state::<Remote>().viewer(tab) else { return };
    if let Some(message) = message {
        viewer.send(message);
    }
    if let Some(id) = shown {
        viewer.shown(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nodedesk_wire::Input;

    #[test]
    fn the_page_says_what_was_agreed() {
        let said = |text: &str| serde_json::from_str::<Said>(text).ok();
        let key = said(r#"{"tab":2,"message":{"t":"input","event":{"k":"key","vk":65,"down":true}}}"#).unwrap();
        assert!(matches!(key.message, Some(ToHost::Input { event: Input::Key { vk: 65, down: true, .. }, .. })));
        assert_eq!((key.tab, key.shown), (2, None));
        let shown = said(r#"{"tab":3,"shown":77}"#).unwrap();
        assert_eq!((shown.tab, shown.shown, shown.message.is_none()), (3, Some(77), true));
        let whole = said(r#"{"cmd":"","callback":0,"error":0,"payload":null,"__TAURI_INVOKE_KEY__":"","tab":4,"shown":1}"#);
        assert_eq!(whole.unwrap().tab, 4);
        // A request to the library.
        assert!(said(r#"{"cmd":"computer_send","callback":1,"error":2,"payload":{"tab":1}}"#).is_none());
    }

    #[test]
    fn only_the_page_of_nodedesk_is_heard() {
        assert!(ours("http://tauri.localhost/") && ours("http://tauri.localhost/index.html"));
        assert!(!ours("http://tauri.localhost.example.com/") && !ours("https://example.com/") && !ours("about:blank"));
    }
}
