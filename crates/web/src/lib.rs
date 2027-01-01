#![cfg(target_family = "wasm")]

//! One temporary viewer connection for JavaScript. The key never leaves memory.

use js_sys::Function;
use n0_future::task::{spawn, AbortHandle};
use n0_future::time::{sleep, timeout, Instant};
use nodedesk_link::{ConnectError, Link, Net, Reader, Session, Writer};
use nodedesk_wire::{
    frame, parse, End, Pace, Picture, SoundFormat, SoundPacket, ToHost, ToViewer, PICTURES, SOUND,
};
use serde_json::json;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;
use wasm_bindgen::prelude::*;

const TRY: Duration = Duration::from_secs(20);
const ANSWER: Duration = Duration::from_secs(10);
/// A page that has just been opened needs a moment until it has found a forwarding server.
const INTERNET: Duration = Duration::from_secs(10);
const GOODBYE: Duration = Duration::from_secs(15);
const PICTURE: u8 = 1;
const SOUND_RECORD: u8 = 2;
const FORMAT: u8 = 3;
const RESTART: u8 = 4;

#[derive(Clone)]
struct Callbacks {
    message: Function,
    media: Function,
    link: Function,
}

struct Running {
    number: u64,
    out: tokio::sync::mpsc::UnboundedSender<ToHost>,
    task: AbortHandle,
}

#[derive(Default)]
struct Pictures {
    newest: u32,
    shown: u32,
    paces: VecDeque<(u32, Pace)>,
}

#[derive(Default)]
struct Inner {
    link: Option<Link>,
    running: Option<Running>,
    session: Option<Session>,
    callbacks: Option<Callbacks>,
    number: u64,
    pictures: Pictures,
}

/// A key and a link that belong to one JavaScript object.
#[wasm_bindgen]
pub struct WebLink {
    key: [u8; 32],
    begun: Instant,
    inner: Rc<RefCell<Inner>>,
}

impl Default for WebLink {
    fn default() -> Self {
        Self::new()
    }
}

#[wasm_bindgen]
impl WebLink {
    /// Makes a fresh key. It is never written to storage.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self { key: nodedesk_link::new_key(), begun: Instant::now(), inner: Rc::default() }
    }

    /// Opens the network. This can be called again after it succeeded.
    pub async fn open(&self) -> Result<(), JsValue> {
        if self.inner.borrow().link.is_some() {
            return Ok(());
        }
        let link = Link::open(&self.key, Net::Public)
            .await
            .map_err(|_| JsValue::from_str("The network could not be opened. Try again in a moment."))?;
        self.inner.borrow_mut().link = Some(link);
        Ok(())
    }

    /// The public id of the temporary key.
    pub fn id(&self) -> String {
        nodedesk_link::id_of(&self.key)
    }

    /// Sets where messages, media records and connection states go.
    pub fn listen(&self, message: Function, media: Function, link: Function) {
        self.inner.borrow_mut().callbacks = Some(Callbacks { message, media, link });
    }

    /// Connects in the background. Send `hello` next, as a `ToHost` JSON message.
    pub fn connect(&self, id: String) -> Result<(), JsValue> {
        let link = self.inner.borrow().link.clone().ok_or_else(|| JsValue::from_str("Open the network first."))?;
        self.stop(true);
        let (out, inbox) = tokio::sync::mpsc::unbounded_channel();
        let number = {
            let mut inner = self.inner.borrow_mut();
            inner.number += 1;
            inner.number
        };
        let task = spawn(run(link, id, out.clone(), inbox, self.inner.clone(), number));
        self.inner.borrow_mut().running = Some(Running { number, out, task: task.abort_handle() });
        Ok(())
    }

    /// Sends one `ToHost` message as JSON text.
    pub fn send(&self, text: String) -> Result<(), JsValue> {
        self.order(self.read(&text)?)
    }

    /// The same message with the time of now, for another way to the PC.
    pub fn dated(&self, text: String) -> Result<String, JsValue> {
        Ok(serde_json::to_string(&self.read(&text)?).unwrap_or_default())
    }

    fn read(&self, text: &str) -> Result<ToHost, JsValue> {
        let mut message: ToHost = serde_json::from_str(text).map_err(|_| JsValue::from_str("The message could not be understood."))?;
        if let ToHost::Input { at, .. } = &mut message {
            *at = (self.begun.elapsed().as_millis() as u32).max(1);
        }
        Ok(message)
    }

    /// Answers that a picture is on the screen or was dropped, with the pace of unacknowledged pictures.
    pub fn shown(&self, id: u32) -> Result<(), JsValue> {
        let message = {
            let mut inner = self.inner.borrow_mut();
            let pictures = &mut inner.pictures;
            if id > pictures.newest {
                return Ok(());
            }
            pictures.shown = pictures.shown.max(id);
            let mut sum = Pace::default();
            while let Some((_, pace)) = pictures.paces.pop_front_if(|(number, _)| *number <= id) {
                sum = sum.and(pace);
            }
            ToHost::Ack { id, bytes: sum.bytes, micros: sum.time.as_micros() as u32 }
        };
        self.order(message)
    }

    /// Ends the connection. The state callback hears `closed` if one was open.
    pub fn close(&self) {
        self.stop(true);
    }

    fn order(&self, message: ToHost) -> Result<(), JsValue> {
        let out = self.inner.borrow().running.as_ref().map(|running| running.out.clone());
        out.and_then(|out| out.send(message).ok()).ok_or_else(|| JsValue::from_str("This PC is not connected."))
    }

    fn stop(&self, tell: bool) {
        let (running, session) = {
            let mut inner = self.inner.borrow_mut();
            (inner.running.take(), inner.session.take())
        };
        if let Some(running) = running {
            running.task.abort();
            if tell {
                link_event(&self.inner, "ended", Some("closed"));
            }
        }
        if let Some(session) = session {
            session.end(End::Closed);
        }
        self.inner.borrow_mut().pictures = Pictures::default();
    }
}

impl Drop for WebLink {
    fn drop(&mut self) {
        self.stop(false);
    }
}

fn callbacks(inner: &Rc<RefCell<Inner>>) -> Option<Callbacks> {
    inner.borrow().callbacks.clone()
}

fn say(call: &Function, value: JsValue) {
    call.call1(&JsValue::NULL, &value).ok();
}

fn link_event(inner: &Rc<RefCell<Inner>>, state: &str, why: Option<&str>) {
    if let Some(callbacks) = callbacks(inner) {
        let event = json!({ "e": "link", "state": state, "why": why });
        say(&callbacks.link, JsValue::from_str(&event.to_string()));
    }
}

fn message(inner: &Rc<RefCell<Inner>>, message: &ToViewer) {
    if let Some(callbacks) = callbacks(inner) {
        let text = serde_json::to_string(message).unwrap_or_default();
        say(&callbacks.message, JsValue::from_str(&text));
    }
}

fn media(inner: &Rc<RefCell<Inner>>, kind: u8, record: &[u8]) {
    if let Some(callbacks) = callbacks(inner) {
        say(&callbacks.media, js_sys::Uint8Array::from(&[&[kind], record].concat()[..]).into());
    }
}

fn without_length(record: &[u8]) -> &[u8] {
    record.get(4..).unwrap_or_default()
}

fn current(inner: &Rc<RefCell<Inner>>, number: u64) -> bool {
    inner.borrow().running.as_ref().is_some_and(|running| running.number == number)
}

fn keep_session(inner: &Rc<RefCell<Inner>>, number: u64, session: &Session) -> bool {
    if !current(inner, number) {
        return false;
    }
    inner.borrow_mut().session = Some(session.clone());
    true
}

async fn run(
    link: Link,
    id: String,
    out: tokio::sync::mpsc::UnboundedSender<ToHost>,
    mut inbox: tokio::sync::mpsc::UnboundedReceiver<ToHost>,
    inner: Rc<RefCell<Inner>>,
    number: u64,
) {
    link_event(&inner, "connecting", None);
    let online = async {
        while !link.has_internet() {
            sleep(Duration::from_millis(50)).await;
        }
    };
    // Without it the attempt says itself what is wrong.
    timeout(INTERNET, online).await.ok();
    let found = timeout(TRY, link.connect(&id)).await;
    let (session, mut writer, mut reader) = match found {
        Ok(Ok(parts)) => parts,
        Ok(Err(error)) => return finish(inner, number, connect_why(error)),
        Err(_) => return finish(inner, number, "unreachable"),
    };
    if !keep_session(&inner, number, &session) {
        session.end(End::Closed);
        return;
    }
    let hello = timeout(TRY, inbox.recv()).await.ok().flatten();
    let Some(hello @ ToHost::Hello { .. }) = hello else {
        session.end(End::Closed);
        return finish(inner, number, "unreachable");
    };
    if writer.send(&frame(&hello)).await.is_err() {
        let why = ended_why(&session).await;
        session.end(End::Closed);
        return finish(inner, number, why);
    }
    let first = timeout(ANSWER, reader.next()).await;
    let welcome = match first {
        Ok(Ok(record)) => parse::<ToViewer>(&record),
        Ok(Err(_)) => {
            let why = ended_why(&session).await;
            session.end(End::Closed);
            return finish(inner, number, why);
        }
        Err(_) => None,
    };
    let Some(welcome @ ToViewer::Welcome { .. }) = welcome else {
        session.end(End::Closed);
        return finish(inner, number, "unreachable");
    };
    if matches!(&welcome, ToViewer::Welcome { mends: true, .. }) {
        session.mend();
    }
    media(&inner, RESTART, &[]);
    link_event(&inner, "connected", None);
    message(&inner, &welcome);
    let streams = spawn(media_loop(session.clone(), inner.clone(), number));
    let why = talk(&session, &mut writer, &mut reader, &mut inbox, &inner).await;
    streams.abort();
    session.end(End::Closed);
    drop(out);
    finish(inner, number, why);
}

async fn talk(
    session: &Session,
    writer: &mut Writer,
    reader: &mut Reader,
    inbox: &mut tokio::sync::mpsc::UnboundedReceiver<ToHost>,
    inner: &Rc<RefCell<Inner>>,
) -> &'static str {
    loop {
        tokio::select! {
            message = inbox.recv() => match message {
                Some(message) if writer.send(&frame(&message)).await.is_ok() => {}
                _ => return ended_why(session).await,
            },
            record = reader.next() => match record {
                Ok(record) => match parse::<ToViewer>(&record) {
                    Some(ToViewer::Alive | ToViewer::Ground { .. } | ToViewer::Unknown) | None => {}
                    Some(heard) => message(inner, &heard),
                },
                Err(_) => return ended_why(session).await,
            },
        }
    }
}

async fn media_loop(session: Session, inner: Rc<RefCell<Inner>>, number: u64) {
    let mut readers = vec![];
    while let Ok((kind, reader)) = session.next_stream().await {
        if !current(&inner, number) {
            return;
        }
        readers.retain(|task: &AbortHandle| !task.is_finished());
        readers.push(spawn(read_stream(kind, reader, inner.clone())).abort_handle());
    }
}

async fn read_stream(kind: u8, mut reader: Reader, inner: Rc<RefCell<Inner>>) {
    if kind == SOUND {
        match reader.next().await.ok().and_then(|record| parse::<SoundFormat>(&record)) {
            Some(format) => media(&inner, FORMAT, &serde_json::to_vec(&format).unwrap_or_default()),
            None => return,
        }
    }
    if !matches!(kind, PICTURES | SOUND) {
        let mut buffer = vec![0; 64 * 1024];
        while reader.raw(&mut buffer).await.ok().flatten().is_some() {}
        return;
    }
    while let Ok((record, pace)) = reader.measured().await {
        match kind {
            PICTURES => match Picture::from_body(&record) {
                Some(picture) => {
                    let id = picture.id;
                    {
                        let mut inner = inner.borrow_mut();
                        inner.pictures.newest = id;
                        inner.pictures.paces.push_back((id, pace));
                    }
                    media(&inner, PICTURE, without_length(&picture.to_bytes()));
                }
                None => return,
            },
            SOUND => match SoundPacket::from_body(&record) {
                Some(packet) => media(&inner, SOUND_RECORD, without_length(&packet.to_bytes())),
                None => return,
            },
            _ => {}
        }
    }
}

async fn ended_why(session: &Session) -> &'static str {
    timeout(GOODBYE, session.ended()).await.ok().flatten().map_or("unreachable", end_why)
}

fn connect_why(error: ConnectError) -> &'static str {
    match error {
        ConnectError::NoInternet => "noInternet",
        ConnectError::Unreachable => "unreachable",
        ConnectError::Refused(why) => end_why(why),
    }
}

fn end_why(why: End) -> &'static str {
    match why {
        End::Removed => "removed",
        End::OldVersion => "oldVersion",
        End::Off => "off",
        End::Replaced => "replaced",
        End::EndedThere => "endedThere",
        End::Closing | End::Closed => "unreachable",
    }
}

fn finish(inner: Rc<RefCell<Inner>>, number: u64, why: &'static str) {
    let was_current = {
        let mut borrowed = inner.borrow_mut();
        if borrowed.running.as_ref().is_some_and(|running| running.number == number) {
            borrowed.running = None;
            borrowed.session = None;
            borrowed.pictures = Pictures::default();
            true
        } else {
            false
        }
    };
    if was_current {
        link_event(&inner, "ended", Some(why));
    }
}
