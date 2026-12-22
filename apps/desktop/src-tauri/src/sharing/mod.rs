//! Optional sharing during one saved Windows desktop session. User choices
//! live only in memory. A new stream requires a new request and approval.
#[cfg(windows)]
pub(crate) mod audio;
#[cfg(windows)]
mod clipboard;
mod wire;

use crate::personal::{sharing_route, SharingRoute};
use crate::state::{random_code, AppState};
use crate::moonlight;
use serde::Serialize;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager, State};
use tokio::net::{TcpListener, TcpSocket, TcpStream};
use tokio::sync::{mpsc, watch};
use tokio::time::{sleep, timeout};
use wire::{Channel, Data, Features};

const PORT: u16 = 47804;
const GONE: &str = "This sharing request has ended.";
const CHANGED: &str = "Your personal session changed. Sharing stopped.";
const SETUP: Duration = Duration::from_secs(120);
const SESSION: Duration = Duration::from_secs(4 * 60 * 60);

fn has_cable() -> bool {
    #[cfg(windows)]
    { audio::available() }
    #[cfg(not(windows))]
    { false }
}

#[derive(Clone, Default, Serialize)]
pub struct Status {
    phase: &'static str,
    controller: bool,
    peer: String,
    session: String,
    code: String,
    clipboard: bool,
    microphone: bool,
    cable: bool,
    message: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Permit { Pending, Approved, Stop }

#[derive(Default)]
struct Slot {
    status: Status,
    control: Option<watch::Sender<Permit>>,
}

#[derive(Default)]
pub struct Sessions(Mutex<Slot>);

impl Sessions {
    fn reserve(&self, offer: Option<Features>) -> Result<(String, watch::Receiver<Permit>), String> {
        if offer == Some(Features::default()) {
            return Err("Choose text or microphone sharing first.".into());
        }
        let mut slot = self.0.lock().map_err(|_| GONE)?;
        if slot.control.is_some() {
            return Err("Stop the current request before starting another.".into());
        }
        let (tx, rx) = watch::channel(Permit::Pending);
        let session = random_code(24);
        let features = offer.unwrap_or_default();
        slot.status = Status { phase: "connecting", session: session.clone(),
            controller: offer.is_some(), clipboard: features.clipboard,
            microphone: features.microphone, ..Default::default() };
        slot.control = Some(tx);
        Ok((session, rx))
    }

    fn update(&self, session: &str, change: impl FnOnce(&mut Status)) -> Result<(), String> {
        let mut slot = self.0.lock().map_err(|_| GONE)?;
        if slot.control.is_none() || slot.status.session != session { return Err(GONE.into()); }
        change(&mut slot.status);
        Ok(())
    }

    fn approve(&self, session: &str, cable: bool) -> Result<(), String> {
        let mut slot = self.0.lock().map_err(|_| GONE)?;
        let s = &slot.status;
        if s.controller || s.phase != "review" || s.session != session || s.code.len() != 6
            || !(s.clipboard || s.microphone) {
            return Err(GONE.into());
        }
        if s.microphone && !cable {
            return Err("For a microphone without a virtual cable, reconnect using Windows Remote Desktop.".into());
        }
        slot.control.as_ref().ok_or(GONE)?.send(Permit::Approved).map_err(|_| GONE)?;
        slot.status.phase = "connecting";
        Ok(())
    }

    pub fn busy(&self) -> bool {
        self.0.lock().map(|slot| slot.control.is_some()).unwrap_or(true)
    }

    pub fn stop(&self) {
        if let Ok(mut slot) = self.0.lock() {
            if let Some(tx) = slot.control.take() { let _ = tx.send(Permit::Stop); }
            slot.status = Status::default();
        }
    }

    fn finish(&self, session: &str, message: String) {
        if let Ok(mut slot) = self.0.lock() {
            if slot.status.session == session {
                slot.control = None;
                slot.status = Status { phase: "error", message, ..Default::default() };
            }
        }
    }
}

#[tauri::command]
pub async fn sharing_status(state: State<'_, AppState>) -> Result<Status, String> {
    let mut status = state.sharing.0.lock().map_err(|_| GONE)?.status.clone();
    if status.phase.is_empty() { status.phase = "idle"; }
    status.cable = !status.controller && has_cable();
    Ok(status)
}

#[tauri::command]
pub fn sharing_stop(state: State<'_, AppState>) {
    state.sharing.stop();
}

#[tauri::command]
pub async fn sharing_approve(state: State<'_, AppState>, session: String) -> Result<(), String> {
    state.sharing.approve(&session, has_cable())
}

#[tauri::command]
pub fn sharing_offer(app: AppHandle, id: String, clipboard: bool, microphone: bool) -> Result<(), String> {
    start(app, id, Some(Features { clipboard, microphone }))
}

#[tauri::command]
pub fn sharing_join(app: AppHandle, id: String) -> Result<(), String> {
    start(app, id, None)
}

fn start(app: AppHandle, id: String, offer: Option<Features>) -> Result<(), String> {
    if !cfg!(windows) { return Err("Session sharing requires Windows.".into()); }
    let (session, mut control) = app.state::<AppState>().sharing.reserve(offer)?;
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let task = run(&state, &session, &id, offer, control.clone());
        let message = tokio::select! {
            biased;
            _ = control.wait_for(|p| *p == Permit::Stop) => return,
            result = timeout(SESSION, task) => match result {
                Ok(Err(message)) => message,
                Ok(Ok(())) => "Sharing ended.".into(),
                Err(_) => "Sharing stopped after four hours. Start again to continue.".into(),
            }
        };
        state.sharing.finish(&session, message);
    });
    Ok(())
}

async fn monitor(state: &AppState, id: &str, route: &SharingRoute) -> Result<(), String> {
    let check_account = async {
        loop {
            sleep(Duration::from_secs(4)).await;
            if sharing_route(state, id, route.pid.is_some()).await? != *route {
                return Err(CHANGED.to_string());
            }
        }
    };
    let check_process = async {
        let Some(pid) = route.pid else { return std::future::pending().await };
        let host = route.peer.to_string();
        loop {
            sleep(Duration::from_millis(250)).await;
            if moonlight::personal_pid(state, &host, id)? != pid {
                return Err(CHANGED.to_string());
            }
        }
    };
    tokio::select! { result = check_account => result, result = check_process => result }
}

async fn connect(route: &SharingRoute) -> Result<TcpStream, String> {
    let socket = if route.pid.is_some() {
        // Listen only for this request, on our private IP. Ignore other sources.
        let listener = TcpListener::bind((route.local, PORT)).await
            .map_err(|_| "Cannot open the private sharing port. Check Tailscale and retry.")?;
        loop {
            let (socket, addr) = listener.accept().await.map_err(|_| GONE)?;
            if addr.ip() == IpAddr::V4(route.peer) { break socket; }
        }
    } else {
        let socket = TcpSocket::new_v4().map_err(|_| GONE)?;
        socket.bind(SocketAddr::from((route.local, 0))).map_err(|_| GONE)?;
        timeout(Duration::from_secs(10), socket.connect(SocketAddr::from((route.peer, PORT))))
            .await.ok().and_then(Result::ok)
            .ok_or("Start sharing on the other PC first. Check private TCP port 47804 if this continues.")?
    };
    socket.set_nodelay(true).map_err(|_| GONE)?;
    Ok(socket)
}

async fn run(state: &AppState, session: &str, id: &str, offer: Option<Features>,
             mut control: watch::Receiver<Permit>) -> Result<(), String> {
    let route = sharing_route(state, id, offer.is_some()).await?;
    let controller = offer.is_some();
    state.sharing.update(session, |s| {
        s.peer.clone_from(&route.name);
        if controller { s.phase = "waiting"; }
    })?;
    let exchange = async {
        let setup = async {
            let mut socket = connect(&route).await?;
            let channel = timeout(Duration::from_secs(8), Channel::negotiate(&mut socket, offer))
                .await.map_err(|_| "The other PC did not respond.")??;
            let features = channel.features;
            state.sharing.update(session, |s| {
                s.code.clone_from(&channel.code);
                s.clipboard = features.clipboard;
                s.microphone = features.microphone;
                if !controller { s.phase = "review"; }
            })?;
            if !controller {
                let approved = *control.wait_for(|p| *p != Permit::Pending).await.map_err(|_| GONE)?;
                if approved != Permit::Approved { return Err(GONE.to_string()); }
                if sharing_route(state, id, false).await? != route { return Err(CHANGED.into()); }
            }
            let active = channel.approved(&mut socket).await?;
            if controller && sharing_route(state, id, true).await? != route { return Err(CHANGED.into()); }
            Ok((socket, active, features))
        };
        let (socket, channel, features) = timeout(SETUP, setup).await
            .map_err(|_| "Sharing request expired. Start a new request.")??;
        state.sharing.update(session, |s| { s.phase = "active"; s.code.clear(); })?;
        let (tx, outgoing) = mpsc::channel(16);
        let (incoming, rx) = mpsc::channel(16);
        // Keep native handles on a single thread. Dropping the pump closes
        // both queues, including on cancellation, timeout or loss of the peer.
        let worker = tokio::task::spawn_blocking(move || devices(controller, features, tx, rx));
        tokio::select! {
            biased;
            result = worker => result.map_err(|_| "The Windows sharing worker stopped.")?,
            result = channel.pump(socket, outgoing, incoming) => result,
        }
    };
    tokio::select! { result = monitor(state, id, &route) => result, result = exchange => result }
}

#[cfg(windows)]
fn devices(controller: bool, features: Features, tx: mpsc::Sender<Data>,
           mut rx: mpsc::Receiver<Data>) -> Result<(), String> {
    use std::time::Instant;
    if tx.is_closed() { return Ok(()); }
    let mut clip = features.clipboard.then(clipboard::Clipboard::new).transpose()?;
    let mut capture = (controller && features.microphone).then(audio::Capture::start).transpose()?;
    let mut playback = (!controller && features.microphone).then(audio::Playback::start).transpose()?;
    let mut last = Instant::now();
    while !tx.is_closed() {
        if let Some(c) = clip.as_mut() {
            if last.elapsed() >= Duration::from_millis(90) {
                last = Instant::now();
                if let Some(text) = c.poll()? {
                    tx.try_send(Data::Text(text)).map_err(|_| "Clipboard sharing is too slow. Reconnect.")?;
                }
            }
        }
        while !tx.is_closed() {
            match rx.try_recv() {
                Ok(Data::Text(text)) => clip.as_mut().ok_or(GONE)?.apply(&text)?,
                Ok(Data::Voice(frame)) => playback.as_mut().ok_or(GONE)?.play(&frame)?,
                Err(mpsc::error::TryRecvError::Disconnected) => return Ok(()),
                Err(mpsc::error::TryRecvError::Empty) => break,
            }
        }
        if let Some(mic) = capture.as_mut() {
            if let Some(frame) = mic.poll()? {
                // Drop late voice packets rather than delaying subsequent audio.
                let _ = tx.try_send(Data::Voice(frame));
            }
        }
        std::thread::sleep(Duration::from_millis(if features.microphone { 4 } else { 20 }));
    }
    Ok(())
}

#[cfg(not(windows))]
fn devices(_: bool, _: Features, _: mpsc::Sender<Data>, _: mpsc::Receiver<Data>) -> Result<(), String> {
    Err("Session sharing requires Windows.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restrict_approval_to_current_host_review_and_require_cable_for_voice() {
        let sessions = Sessions::default();
        assert!(sessions.reserve(Some(Features::default())).is_err());
        let both = Features { clipboard: true, microphone: true };
        let (old, first) = sessions.reserve(Some(both)).unwrap();
        assert!(sessions.reserve(None).is_err());
        assert!(sessions.approve(&old, true).is_err());
        sessions.stop();
        assert!(*first.borrow() == Permit::Stop);
        let (id, second) = sessions.reserve(None).unwrap();
        assert!(sessions.approve(&id, true).is_err());
        sessions.update(&id, |s| {
            s.phase = "review"; s.microphone = true; s.code = "123456".into();
        }).unwrap();
        sessions.finish(&old, "old error".into());
        assert!(sessions.approve(&old, true).is_err());
        assert!(sessions.approve(&id, false).is_err());
        assert!(*second.borrow() == Permit::Pending);
        sessions.approve(&id, true).unwrap();
        assert!(*second.borrow() == Permit::Approved);
        assert!(sessions.approve(&id, true).is_err());
    }

    #[test]
    fn text_only_review_needs_no_audio_device() {
        let sessions = Sessions::default();
        let (id, _rx) = sessions.reserve(None).unwrap();
        sessions.update(&id, |s| {
            s.phase = "review"; s.clipboard = true; s.code = "123456".into();
        }).unwrap();
        sessions.approve(&id, false).unwrap();
        sessions.stop();
        assert!(sessions.update(&id, |s| s.phase = "active").is_err());
    }
}
