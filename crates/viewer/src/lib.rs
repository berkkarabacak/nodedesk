//! What a NodeDesk viewer does, the same on the phone and on the PC: it knows
//! which PCs of the account are there, connects to one, comes back after a
//! lost connection and reports what happens as JSON events.
//!
//! The platform supplies a [`Stage`] that shows pictures and plays sound.

mod files;
mod memory;
mod overview;
mod speech;
mod voice;
mod wake;

pub use files::{Going, Job, Progress};
pub use memory::{Last, Memory};
pub use overview::{Here, Other, Overview};
pub use speech::Speech;
pub use voice::Voice;

use nodedesk_account::Account;
pub use nodedesk_link::pasted::Fetch;
use nodedesk_link::{copied, pasted, ConnectError, Link, Reader, Session, Writer};
use files::{Batch, Files};
use nodedesk_wire::files::{clean, Source, Target};
use nodedesk_wire::ground::{self, Detour, Ground};
use nodedesk_wire::{
    frame, parse, Button, Cable, End, Entry, FileInfo, Input, News, Pace, Picture, Quality, SoundFormat, SoundPacket, ToHost,
    ToViewer, COPIED, FILES, FIRST_COPIED, MAX_FILES, PASTED, PICTURES, SOUND, VERSION, Room,
};
use overview::Watch;
use serde::Serialize;
use std::collections::VecDeque;
use std::future::Future;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{interval, sleep, timeout, MissedTickBehavior};

/// How long to look for a PC that was never reached.
const FIRST_TRY: Duration = Duration::from_secs(20);
/// The same for one that has to be woken.
const FIRST_WAKE: Duration = Duration::from_secs(55);
/// How long to look for a PC after a lost connection.
const COME_BACK: Duration = Duration::from_secs(60);
/// A PC takes up to eight seconds to find out about a device that signed in just now.
const ANSWER: Duration = Duration::from_secs(10);
/// How long one try to connect may take.
const TRY: Duration = Duration::from_secs(12);
/// Tries that got no answer wait longer and longer before they knock again,
/// so another one starts beside them.
const NEXT_TRY: Duration = Duration::from_secs(3);
/// After so many seconds in which the PC said nothing, a new connection is
/// made. An old one can stay blocked for much longer than the network was gone.
const DEAD: u32 = 4;
/// So often, in seconds, this device looks whether something about its network is different.
const GROUND: u64 = 10;

/// Shows what arrives. Every method is called from network threads and must return quickly.
pub trait Stage: Send + Sync + 'static {
    /// An [`Event`] as JSON.
    fn event(&self, json: String);
    /// The pictures start again with a key picture.
    fn restart(&self);
    /// Answer with [`Viewer::shown`] once the picture is on the screen.
    fn picture(&self, picture: Picture);
    /// What makes this device quick, for as long as it is connected or tries to be.
    fn quick(&self) -> Option<Box<dyn Send>> {
        None
    }
    /// Comes before the first packet and again whenever the format changes.
    fn sound_format(&self, format: SoundFormat);
    fn sound(&self, packet: SoundPacket);
    /// A place for a file from the PC, in the Downloads folder. The name comes from there. May take a while.
    fn save(&self, name: &str, size: u64) -> std::io::Result<Box<dyn Target>>;
    /// Whether a picture that was copied on the PC may come here now. Asked before each of them.
    fn takes_copied(&self) -> bool {
        false
    }
    /// Whether files that were copied on the PC can be pasted on this device, see [`Stage::offered`].
    fn pastes(&self) -> bool {
        false
    }
    /// These were copied on the PC and can be pasted here now, or something else was if there are none. `fetch` brings
    /// what is in one of them.
    fn offered(&self, _files: Vec<Entry>, _fetch: Fetch) {}
    /// Somebody copied this picture on the PC, as PNG. Returns whether it can be pasted here now. May take a while.
    fn copied(&self, _png: Vec<u8>) -> bool {
        false
    }
}

/// What the screen of this viewer can use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Want {
    /// The largest picture, in pixels.
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub sound: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Connecting,
    Connected,
    Reconnecting,
    Ended,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Why {
    /// The person left.
    Closed,
    Unreachable,
    NoInternet,
    /// The PC does not know this device.
    Removed,
    OldVersion,
    Off,
    Replaced,
    EndedThere,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "e", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Event {
    /// Comes at the beginning, after every change and after [`Viewer::refresh`]. Not only because time went on.
    Account(Overview),
    Link {
        state: State,
        #[serde(skip_serializing_if = "Option::is_none")]
        why: Option<Why>,
    },
    /// The PC does not answer, and it can be woken. Everybody near it is asked to do that from now on, until the next
    /// [`Event::Link`].
    Waking,
    Message { message: ToViewer },
    /// Several times a second while files move.
    Files(Progress),
    /// Whether the last picture of [`Viewer::copied`] can be pasted on the PC now. Nothing is said about one that
    /// something newer took the place of.
    Copied { there: bool },
    /// Once a second while connected. `ms` is the time to the PC and back. `detour`: there is still no direct way, and
    /// perhaps this is why.
    Stats {
        fps: u32,
        ms: u32,
        direct: bool,
        kbps: u32,
        #[serde(skip_serializing_if = "Option::is_none")]
        detour: Option<Detour>,
    },
}

enum Order {
    Say(ToHost),
    Give(Vec<Source>),
    Save(u32),
    Stop(Job),
    Speak(voice::Words),
    Dictate(speech::Said),
    Copied(Option<Arc<[u8]>>),
    Offer(Option<Vec<PathBuf>>),
    Leave,
}

struct Running {
    id: String,
    orders: mpsc::UnboundedSender<Order>,
    task: JoinHandle<()>,
}

struct Inner {
    begun: Instant,
    link: Link,
    account: Account,
    memory: Memory,
    watch: Arc<Watch>,
    /// Everybody who came from the same [`Viewer::open`].
    all: Arc<Mutex<Vec<Weak<Inner>>>>,
    stage: Arc<dyn Stage>,
    running: Mutex<Option<Running>>,
    pictures: Mutex<Pictures>,
    shown: AtomicU32,
    received: AtomicU32,
    /// The number of the next file on its way.
    files: AtomicU32,
}

/// The pictures of this connection.
#[derive(Default)]
struct Pictures {
    newest: u32,
    shown: u32,
    /// How fast those came in that were not shown yet.
    paces: VecDeque<(u32, Pace)>,
}

/// Cheap to clone. All methods except the async ones return at once.
#[derive(Clone)]
pub struct Viewer(Arc<Inner>);

/// A panic in one place must not take the whole app down with it.
fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Viewer {
    /// Must be called inside the runtime, and works for as long as that runs.
    pub fn open(link: Link, account: Account, memory: Memory, stage: Arc<dyn Stage>) -> Self {
        let viewer = Self::new(link, account, memory, Arc::default(), Arc::default(), stage);
        tokio::spawn(viewer.clone().report());
        tokio::spawn(viewer.clone().ask());
        tokio::spawn(viewer.clone().keep());
        viewer
    }

    /// Holds a connection of its own, beside those of this one, to another PC. Both know the same devices, but only the
    /// stage of the first one hears about them, with [`Event::Account`].
    pub fn another(&self, stage: Arc<dyn Stage>) -> Self {
        let Inner { link, account, memory, watch, all, .. } = &*self.0;
        Self::new(link.clone(), account.clone(), memory.clone(), watch.clone(), all.clone(), stage)
    }

    fn new(
        link: Link, account: Account, memory: Memory, watch: Arc<Watch>, all: Arc<Mutex<Vec<Weak<Inner>>>>, stage: Arc<dyn Stage>,
    ) -> Self {
        let viewer = Self(Arc::new(Inner {
            begun: Instant::now(),
            link,
            account,
            memory,
            watch,
            all: all.clone(),
            stage,
            running: Mutex::new(None),
            pictures: Mutex::default(),
            shown: AtomicU32::new(0),
            received: AtomicU32::new(0),
            files: AtomicU32::new(1),
        }));
        let mut all = hold(&all);
        all.retain(|one| one.strong_count() > 0);
        all.push(Arc::downgrade(&viewer.0));
        drop(all);
        viewer
    }

    /// Leaves the current PC, if any, and connects to this one. Must be called inside the runtime.
    pub fn connect(&self, id: &str, want: Want) {
        let mut running = hold(&self.0.running);
        let before = running.take();
        let (orders, inbox) = mpsc::unbounded_channel();
        let run = Run {
            viewer: self.clone(),
            id: id.to_string(),
            wish: Wish { want, quality: Quality::Auto, display: None, paused: false, quiet: false, dark: false, fit: None, fields: false },
            inbox,
            waker: None,
        };
        let task = tokio::spawn(async move {
            // The old connection says its last word before the new one says its first.
            if let Some(Running { id, orders, mut task }) = before {
                orders.send(Order::Leave).ok();
                if timeout(Duration::from_secs(2), &mut task).await.is_err() {
                    task.abort();
                    run.viewer.connection(&id, State::Ended, None);
                }
            }
            run.go().await;
        });
        *running = Some(Running { id: id.into(), orders, task });
    }

    /// Sends a message to the PC. Without a connection only settings are remembered.
    pub fn send(&self, mut message: ToHost) {
        if let ToHost::Input { at, .. } = &mut message {
            // Zero would mean that the time is not known.
            *at = (self.0.begun.elapsed().as_millis() as u32).max(1);
        }
        self.order(Order::Say(message));
    }

    fn order(&self, order: Order) {
        if let Some(running) = &*hold(&self.0.running) {
            running.orders.send(order).ok();
        }
    }

    /// Sends files to the PC, after those that are on their way already.
    pub fn give(&self, files: Vec<Source>) {
        if !files.is_empty() {
            self.order(Order::Give(files));
        }
    }

    /// Saves everything in this [`ToViewer::Files`]. Nothing happens if the PC has a newer one.
    pub fn save(&self, offer: u32) {
        self.order(Order::Save(offer));
    }

    /// The person does not want the files on their way any more.
    pub fn stop(&self, job: Job) {
        self.order(Order::Stop(job));
    }

    /// Somebody copied this picture here, as PNG. It goes onto the clipboard of the PC, and [`Event::Copied`] says
    /// when it is there. `None` if something else was copied: a picture that is still on its way does not arrive then.
    pub fn copied(&self, png: Option<Arc<[u8]>>) {
        self.order(Order::Copied(png));
    }

    /// Somebody copied these files and folders here, or something else if there are none. They can be pasted on the PC now.
    /// `None` if the person does not want to share what is copied here any more.
    pub fn offer(&self, paths: Option<Vec<PathBuf>>) {
        self.order(Order::Offer(paths));
    }

    /// Turns the microphone on, with so many samples per second. A new connection begins without one.
    pub fn speak(&self, rate: u32) -> Voice {
        let (voice, words) = voice::pair(rate);
        self.order(Order::Speak(words));
        voice
    }

    /// The PC turns what is said from now on into text and answers with [`ToViewer::Speech`] and this number. The one
    /// before ends at once.
    pub fn dictate(&self, turn: u32, language: &str) -> Speech {
        let (speech, said) = speech::pair(turn, language);
        self.order(Order::Dictate(said));
        speech
    }

    /// The picture with this id is on the screen, and so is everything before it.
    pub fn shown(&self, id: u32) {
        let mut sum = Pace::default();
        {
            let mut pictures = hold(&self.0.pictures);
            // A late one from the connection before.
            if id > pictures.newest {
                return;
            }
            pictures.shown = pictures.shown.max(id);
            while let Some((_, pace)) = pictures.paces.pop_front_if(|(n, _)| *n <= id) {
                sum = sum.and(pace);
            }
        }
        self.0.shown.fetch_add(1, Relaxed);
        self.send(ToHost::Ack { id, bytes: sum.bytes, micros: sum.time.as_micros() as u32 });
    }

    /// Another page or window goes on with this connection, and nobody shows the pictures that were on their way to
    /// the one before. The PC must not wait for them.
    pub fn all_shown(&self) {
        let newest = hold(&self.0.pictures).newest;
        if newest > 0 {
            self.shown(newest);
        }
    }

    fn arrived(&self, id: u32, pace: Pace) {
        let mut pictures = hold(&self.0.pictures);
        pictures.newest = id;
        pictures.paces.push_back((id, pace));
    }

    pub fn disconnect(&self) {
        self.order(Order::Leave);
    }

    pub fn connected_or_trying(&self) -> bool {
        hold(&self.0.running).as_ref().is_some_and(|r| !r.task.is_finished())
    }

    fn all(&self) -> Vec<Self> {
        hold(&self.0.all).iter().filter_map(Weak::upgrade).map(Self).collect()
    }

    /// Leaves every PC, also those of [`Viewer::another`].
    pub fn disconnect_all(&self) {
        self.all().iter().for_each(Self::disconnect);
    }

    /// Whether there is a connection to any PC, or somebody tries to make one.
    pub fn any_connected_or_trying(&self) -> bool {
        self.all().iter().any(Self::connected_or_trying)
    }

    /// This device is on another network now or has one again. If `other` is false, something is different about the
    /// one it had, for example its address. Windows needs none of this, the link sees it there by itself.
    pub async fn network_changed(&self, other: bool) {
        if other {
            self.0.link.renew().await;
        } else {
            self.0.link.network_changed().await;
        }
        self.0.account.refresh();
        self.0.watch.again();
    }

    fn tell(&self, event: Event) {
        // These types always serialize.
        self.0.stage.event(serde_json::to_string(&event).unwrap_or_default());
    }
}

/// What the person chose. It stays the same when the connection comes back.
#[derive(Clone)]
struct Wish {
    want: Want,
    quality: Quality,
    display: Option<u32>,
    paused: bool,
    /// The loudspeakers of the PC stay silent.
    quiet: bool,
    /// The screens of the PC are black.
    dark: bool,
    /// The screen of the PC has the shape of this viewer. The whole [`ToHost::Fit`], or nothing.
    fit: Option<ToHost>,
    /// It wants to hear when a click went into a field for text.
    fields: bool,
}

impl Wish {
    fn note(&mut self, message: &ToHost) {
        match message {
            ToHost::Size { width, height } => (self.want.width, self.want.height) = (*width, *height),
            ToHost::Sound { on } => self.want.sound = *on,
            ToHost::Quality { level } => self.quality = *level,
            ToHost::Display { id } => self.display = Some(*id),
            ToHost::Pause { on } => self.paused = *on,
            ToHost::Quiet { on } => self.quiet = *on,
            ToHost::Dark { on } => self.dark = *on,
            ToHost::Fit { on, .. } => self.fit = on.then(|| message.clone()),
            ToHost::Fields { on } => self.fields = *on,
            _ => {}
        }
    }

    fn hello(&self, account: &Account, again: bool, pastes: bool) -> ToHost {
        ToHost::Hello {
            version: VERSION,
            name: account.name(),
            platform: account.me().platform.clone(),
            width: self.want.width,
            height: self.want.height,
            fps: self.want.fps,
            sound: self.want.sound,
            again,
            files: true,
            quality: self.quality,
            display: self.display,
            paused: self.paused,
            copied: true,
            pastes,
            mends: true,
            fit: match self.fit {
                Some(ToHost::Fit { width, height, dots, size, scale, unseen, .. }) => Some(Room { width, height, dots, size, scale, unseen }),
                _ => None,
            },
        }
    }

    /// What a new connection must be told on top of the greeting, which said `told`. The person may have changed
    /// their mind since then. An older PC does not find quality, display and pause in there, and for a newer one
    /// they change nothing.
    /// `unseen`: the PC knows that in [`ToHost::Fit`], and then it also finds the whole wish in the greeting.
    fn rest(&self, told: &Self, unseen: bool) -> Vec<ToHost> {
        let mut out = vec![];
        let Want { width, height, sound, .. } = self.want;
        if (width, height) != (told.want.width, told.want.height) {
            out.push(ToHost::Size { width, height });
        }
        if sound != told.want.sound {
            out.push(ToHost::Sound { on: sound });
        }
        if self.quality != Quality::Auto || told.quality != Quality::Auto {
            out.push(ToHost::Quality { level: self.quality });
        }
        if let Some(id) = self.display {
            out.push(ToHost::Display { id });
        }
        if self.paused || told.paused {
            out.push(ToHost::Pause { on: self.paused });
        }
        if self.quiet {
            out.push(ToHost::Quiet { on: true });
        }
        if self.dark {
            out.push(ToHost::Dark { on: true });
        }
        if !unseen || self.fit != told.fit {
            out.extend(self.fit.clone().filter(|fit| known(fit, unseen)));
            if self.fit.is_none() && told.fit.is_some() {
                out.push(ToHost::Fit { on: false, width: 0, height: 0, dots: 0, size: None, scale: None, unseen: false });
            }
        }
        if self.fields {
            out.push(ToHost::Fields { on: true });
        }
        out
    }
}

/// An older PC would change a screen that somebody sees.
fn known(message: &ToHost, unseen: bool) -> bool {
    unseen || !matches!(message, ToHost::Fit { unseen: true, .. })
}

struct Run {
    viewer: Viewer,
    id: String,
    wish: Wish,
    inbox: mpsc::UnboundedReceiver<Order>,
    /// Wakes the PC, until there is a connection.
    waker: Option<Helper>,
}

enum Outcome {
    Final(Why),
    /// Worth another try. The reason counts if nothing helps.
    Again(Why),
}

/// Stops a helper task when the connection it belongs to is over.
struct Helper(JoinHandle<()>);

impl Drop for Helper {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Run {
    async fn go(mut self) {
        self.state(State::Connecting, None);
        let _quick = self.viewer.0.stage.quick();
        let wakes = self.viewer.can_wake(&self.id);
        self.waker = wakes.then(|| Helper(tokio::spawn(self.viewer.clone().wake(self.id.clone()))));
        let mut since = Instant::now();
        let mut again = false;
        let mut pause = Duration::from_millis(300);
        let why = loop {
            if !self.viewer.signed_in() {
                break Why::Closed;
            }
            let mut connected = false;
            let outcome = self.once(again, &mut connected).await;
            if connected {
                since = Instant::now();
                again = true;
                pause = Duration::from_millis(300);
            }
            let patience = if again { COME_BACK } else if wakes { FIRST_WAKE } else { FIRST_TRY };
            match outcome {
                Outcome::Final(why) => break why,
                Outcome::Again(why) if since.elapsed() >= patience => break why,
                Outcome::Again(_) => {}
            }
            if again {
                self.state(State::Reconnecting, None);
            }
            if self.unless_left(sleep(pause)).await.is_none() {
                break Why::Closed;
            }
            pause = (pause * 2).min(Duration::from_secs(4));
        };
        self.waker = None;
        self.state(State::Ended, Some(why));
        if why == Why::Removed {
            // Perhaps this device itself was removed.
            self.viewer.0.account.refresh();
        }
    }

    fn state(&self, state: State, why: Option<Why>) {
        self.viewer.tell(Event::Link { state, why });
        self.viewer.connection(&self.id, state, why);
    }

    /// Waits for `future`. `None` if the person left in the meantime. Clicks
    /// and keys are dropped here: they were meant for a screen that is gone.
    async fn unless_left<T>(&mut self, future: impl Future<Output = T>) -> Option<T> {
        tokio::pin!(future);
        loop {
            tokio::select! {
                value = &mut future => return Some(value),
                order = self.inbox.recv() => match order {
                    Some(Order::Say(message)) => self.wish.note(&message),
                    Some(Order::Give(files)) => {
                        // It tells the person that there is no connection.
                        Batch::new(&self.viewer, Job::Send).add(files.iter().map(|file| (file.name.as_str(), file.size)));
                    }
                    Some(Order::Copied(Some(_))) => self.viewer.tell(Event::Copied { there: false }),
                    Some(Order::Save(_) | Order::Stop(_) | Order::Speak(_) | Order::Dictate(_) | Order::Copied(None) | Order::Offer(_)) => {}
                    Some(Order::Leave) | None => return None,
                },
            }
        }
    }

    /// One connection from beginning to end. `again` if the person did not ask for it just now.
    async fn once(&mut self, again: bool, connected: &mut bool) -> Outcome {
        let search = search(self.viewer.0.link.clone(), self.id.clone());
        let found = self.unless_left(timeout(TRY, search)).await;
        let (session, mut out, mut inn) = match found {
            None => return Outcome::Final(Why::Closed),
            Some(Ok(Ok(parts))) => parts,
            Some(Ok(Err(ConnectError::Refused(why)))) => return outcome(Some(why)),
            Some(Ok(Err(ConnectError::NoInternet))) => return Outcome::Again(Why::NoInternet),
            Some(Ok(Err(ConnectError::Unreachable)) | Err(_)) => return Outcome::Again(Why::Unreachable),
        };
        let told = self.wish.clone();
        let hello = frame(&self.wish.hello(&self.viewer.0.account, again, self.viewer.0.stage.pastes()));
        let first = self
            .unless_left(async {
                out.send(&hello).await.ok();
                timeout(ANSWER, inn.next()).await
            })
            .await;
        let welcome = match first {
            None => {
                session.end(End::Closed);
                return Outcome::Final(Why::Closed);
            }
            Some(Ok(Ok(record))) => parse::<ToViewer>(&record),
            Some(Ok(Err(_))) => return ended(&session).await,
            Some(Err(_)) => None,
        };
        let Some(ToViewer::Welcome { version, name, displays, display, files, microphone, door, copied, quiet, dark, check, mends, wake, cable, speech, marked, fit, unseen, .. }) = welcome else {
            session.end(End::Closed);
            return Outcome::Again(Why::Unreachable);
        };
        // The numbers of the network cards stay in here.
        let message = ToViewer::Welcome { version, name, displays, display, files, microphone, door, copied, quiet, dark, check, mends, wake: vec![], cable, speech, marked, fit, unseen, film: false };
        if mends {
            session.mend();
        }
        *connected = true;
        self.waker = None;
        *hold(&self.viewer.0.pictures) = Pictures::default();
        let (viewer, id) = (self.viewer.clone(), self.id.clone());
        // Saving takes a moment that the first picture should not wait for.
        tokio::task::spawn_blocking(move || viewer.0.account.used(&id));
        self.viewer.0.stage.restart();
        self.state(State::Connected, None);
        self.viewer.0.memory.note_wakers(&self.id, wake);
        self.viewer.tell(Event::Message { message });
        for message in self.wish.rest(&told, unseen) {
            out.send(&frame(&message)).await.ok();
        }
        let (say, said) = mpsc::unbounded_channel();
        let (coming, streams) = mpsc::unbounded_channel();
        let (arriving, pictures) = mpsc::unbounded_channel();
        let (pasting, pasted) = mpsc::unbounded_channel();
        let _media = Helper(tokio::spawn(media(self.viewer.clone(), session.clone(), coming, arriving, pasting.clone())));
        let _pasting = {
            let (say, stage, orders) = (say.clone(), self.viewer.0.stage.clone(), pasting.clone());
            let offered = move |offer, files: Vec<Entry>| stage.offered(files.clone(), pasted::fetch(orders.clone(), offer, files));
            Helper(tokio::spawn(pasted::share(session.clone(), pasted, move |what| drop(say.send(ToHost::Paste { what })), offered)))
        };
        let files = files.then(|| Files::start(&self.viewer, &session, say.clone(), streams));
        let copies = copied.then(|| Copies::start(&self.viewer, &session, say, pictures));
        self.talk(&session, &mut out, &mut inn, (files, copies, pasting), said, microphone, unseen).await
    }

    #[allow(clippy::too_many_arguments)]
    async fn talk(
        &mut self,
        session: &Session,
        out: &mut Writer,
        inn: &mut Reader,
        (files, copies, pasting): (Option<Files>, Option<Copies>, mpsc::UnboundedSender<pasted::Order>),
        mut said: mpsc::UnboundedReceiver<ToHost>,
        mut microphone: bool,
        unseen: bool,
    ) -> Outcome {
        // The microphone of this device, as long as it is on.
        let mut speaking: Option<Helper> = None;
        // What the PC turns into text at the moment.
        let mut dictating: Option<Helper> = None;
        // The files that the PC offers at the moment.
        let mut offer: Option<(u32, Vec<FileInfo>)> = None;
        // When the person last pressed the left button, on the clock of `at`.
        let mut clicked = None;
        let mut second = interval(Duration::from_secs(1));
        second.set_missed_tick_behavior(MissedTickBehavior::Delay);
        second.tick().await;
        self.viewer.0.shown.store(0, Relaxed);
        self.viewer.0.received.store(0, Relaxed);
        let mut measured = Instant::now();
        // The seconds in which the PC said nothing.
        let (mut heard, mut quiet) = (session.heard(), 0);
        // What both sides know about their networks, and whether they found a direct way.
        let (begun, mut watch) = (Instant::now(), ground::Watch::default());
        let (mut here, mut there) = (None::<Ground>, None);
        loop {
            tokio::select! {
                order = self.inbox.recv() => match order {
                    Some(Order::Say(message)) => {
                        self.wish.note(&message);
                        if self.wish.paused {
                            (speaking, dictating) = (None, None);
                        }
                        if let ToHost::Input { event: Input::Button { button: Button::Left, down: true }, at } = message {
                            clicked = Some(at);
                        }
                        if known(&message, unseen) && out.send(&frame(&message)).await.is_err() {
                            return ended(session).await;
                        }
                    }
                    Some(Order::Give(list)) => {
                        if let Some(files) = &files {
                            files.order(Job::Send, files::Order::Give(list));
                        }
                    }
                    Some(Order::Save(number)) => {
                        if let (Some(files), Some((_, list))) = (&files, offer.as_ref().filter(|offer| offer.0 == number)) {
                            files.order(Job::Save, files::Order::Save(number, list.clone()));
                        }
                    }
                    Some(Order::Stop(job)) => {
                        if let Some(files) = &files {
                            files.order(job, files::Order::Stop);
                        }
                    }
                    Some(Order::Copied(picture)) => match &copies {
                        Some(copies) => drop(copies.pictures.send(picture)),
                        None if picture.is_some() => self.viewer.tell(Event::Copied { there: false }),
                        None => {}
                    },
                    Some(Order::Offer(paths)) => {
                        pasting.send(paths.map_or(pasted::Order::Forget, pasted::Order::Copied)).ok();
                    }
                    Some(Order::Speak(words)) => {
                        // The one before ends first.
                        drop(speaking.take());
                        if microphone && !self.wish.paused {
                            speaking = Some(Helper(tokio::spawn(words.send(session.clone()))));
                        }
                    }
                    Some(Order::Dictate(said)) => {
                        drop(dictating.take());
                        if !self.wish.paused {
                            dictating = Some(Helper(tokio::spawn(said.send(session.clone()))));
                        }
                    }
                    Some(Order::Leave) | None => {
                        session.end(End::Closed);
                        return Outcome::Final(Why::Closed);
                    }
                },
                Some(message) = said.recv() => {
                    if out.send(&frame(&message)).await.is_err() {
                        return ended(session).await;
                    }
                }
                record = inn.next() => match record {
                    Ok(record) => match parse::<ToViewer>(&record) {
                        Some(ToViewer::Alive | ToViewer::Unknown) | None => {}
                        Some(ToViewer::Ground { ground }) => there = Some(ground),
                        Some(ToViewer::File { id, news }) if id >= FIRST_COPIED => {
                            if let Some(copies) = &copies {
                                copies.news.send((id, news)).ok();
                            }
                        }
                        Some(ToViewer::File { id, news }) => {
                            if let Some(files) = &files {
                                files.news(id, news);
                            }
                        }
                        Some(ToViewer::Paste { what }) => drop(pasting.send(pasted::Order::Heard(what))),
                        Some(ToViewer::Files { offer: number, files: mut list, folders, more }) => {
                            // The person reads the names, and nobody knows what the PC sends.
                            list.truncate(MAX_FILES);
                            list.iter_mut().for_each(|file| file.name = clean(&file.name));
                            offer = Some((number, list.clone()));
                            let message = ToViewer::Files { offer: number, files: list, folders, more };
                            self.viewer.tell(Event::Message { message });
                        }
                        // About a click before the last one: the person is somewhere else by now.
                        Some(ToViewer::Field { at, .. }) if !self.wish.fields || clicked != Some(at) => {}
                        Some(ToViewer::Field { at, area }) => {
                            // Nobody knows what the PC sends.
                            let area = area.filter(|area| area.left <= area.right && area.top <= area.bottom);
                            self.viewer.tell(Event::Message { message: ToViewer::Field { at, area } });
                        }
                        Some(message) => {
                            if message == (ToViewer::Microphone { on: false }) {
                                speaking = None;
                            }
                            if message == (ToViewer::Cable { state: Cable::Ready }) {
                                microphone = true;
                            }
                            if message == (ToViewer::Dark { on: false }) {
                                // Somebody at the PC wants to see it. That also counts after a break.
                                self.wish.dark = false;
                            }
                            self.viewer.tell(Event::Message { message });
                        }
                    },
                    Err(_) => return ended(session).await,
                },
                _ = second.tick() => {
                    let seconds = measured.elapsed().as_secs_f64().max(0.1);
                    measured = Instant::now();
                    let per_second = |count: &AtomicU32| f64::from(count.swap(0, Relaxed)) / seconds;
                    let way = session.way();
                    let now = begun.elapsed();
                    if watch.look(way.direct, now) || here.is_none() || now.as_secs() % GROUND == 0 {
                        let ground = self.viewer.0.link.ground();
                        if here.as_ref() != Some(&ground) {
                            here = Some(ground.clone());
                            out.send(&frame(&ToHost::Ground { ground })).await.ok();
                        }
                    }
                    self.viewer.tell(Event::Stats {
                        fps: per_second(&self.viewer.0.shown).round() as u32,
                        ms: way.trip.as_millis() as u32,
                        direct: way.direct,
                        kbps: (per_second(&self.viewer.0.received) * 8.0 / 1000.0).round() as u32,
                        detour: watch.far().then(|| here.as_ref().map_or(Detour::Other, |here| here.detour(there.as_ref()))),
                    });
                    let before = std::mem::replace(&mut heard, session.heard());
                    quiet = if heard == before && !self.wish.paused { quiet + 1 } else { 0 };
                    if quiet >= DEAD {
                        session.end(End::Closed);
                        return Outcome::Again(Why::Unreachable);
                    }
                    if !self.wish.paused {
                        // The PC says something back.
                        let id = hold(&self.viewer.0.pictures).shown;
                        out.send(&frame(&ToHost::Ack { id, bytes: 0, micros: 0 })).await.ok();
                    }
                }
            }
        }
    }
}

/// Looks for a PC. While a try gets no answer, another one starts beside it.
async fn search(link: Link, id: String) -> Result<(Session, Writer, Reader), ConnectError> {
    let mut tries = JoinSet::new();
    let mut next = interval(NEXT_TRY);
    loop {
        tokio::select! {
            _ = next.tick() => {
                let (link, id) = (link.clone(), id.clone());
                tries.spawn(async move { link.connect(&id).await });
            }
            Some(result) = tries.join_next() => match result {
                Ok(Ok(found)) => return Ok(found),
                Ok(Err(why @ ConnectError::Refused(_))) => return Err(why),
                Ok(Err(why)) if tries.is_empty() => return Err(why),
                _ => {}
            }
        }
    }
}

/// Reads why the other side ended the connection.
async fn ended(session: &Session) -> Outcome {
    // A stream breaks a moment before the reason is known.
    let reason = timeout(Duration::from_secs(15), session.ended()).await.unwrap_or(None);
    session.end(End::Closed);
    outcome(reason)
}

fn outcome(reason: Option<End>) -> Outcome {
    match reason {
        Some(End::Removed) => Outcome::Final(Why::Removed),
        Some(End::OldVersion) => Outcome::Final(Why::OldVersion),
        Some(End::Off) => Outcome::Final(Why::Off),
        Some(End::Replaced) => Outcome::Final(Why::Replaced),
        Some(End::EndedThere) => Outcome::Final(Why::EndedThere),
        // NodeDesk or the PC restarts, or the network is gone.
        Some(End::Closing | End::Closed) | None => Outcome::Again(Why::Unreachable),
    }
}

/// Copied pictures in both directions.
struct Copies {
    pictures: mpsc::UnboundedSender<Option<Arc<[u8]>>>,
    news: mpsc::UnboundedSender<(u32, News)>,
    _helpers: [Helper; 2],
}

impl Copies {
    /// `say` leads to the PC, and `streams` brings the pictures that were copied there.
    fn start(viewer: &Viewer, session: &Session, say: mpsc::UnboundedSender<ToHost>, streams: mpsc::UnboundedReceiver<Reader>) -> Self {
        let ((pictures, waiting), (news, heard)) = (mpsc::unbounded_channel(), mpsc::unbounded_channel());
        let there = { let viewer = viewer.clone(); move |there| viewer.tell(Event::Copied { there }) };
        let tell = move |id, news| drop(say.send(ToHost::File { id, news }));
        let (stage, asked) = (viewer.0.stage.clone(), viewer.0.stage.clone());
        let put = move |png| {
            let stage = stage.clone();
            async move { tokio::task::spawn_blocking(move || stage.copied(png)).await.unwrap_or(false) }
        };
        let helpers = [
            Helper(tokio::spawn(copied::send(session.clone(), waiting, heard, there))),
            Helper(tokio::spawn(copied::receive(streams, move || asked.takes_copied(), tell, put))),
        ];
        Self { pictures, news, _helpers: helpers }
    }
}

/// Passes on pictures, sound and files until the connection ends.
async fn media(
    viewer: Viewer, session: Session, files: mpsc::UnboundedSender<Reader>, copied: mpsc::UnboundedSender<Reader>,
    pasting: mpsc::UnboundedSender<pasted::Order>,
) {
    let mut readers: Vec<Helper> = vec![];
    while let Ok((kind, reader)) = session.next_stream().await {
        if kind == PASTED {
            pasting.send(pasted::Order::Comes(reader)).ok();
            continue;
        }
        if let Some(to) = match kind { FILES => Some(&files), COPIED => Some(&copied), _ => None } {
            to.send(reader).ok();
            continue;
        }
        readers.retain(|r| !r.0.is_finished());
        readers.push(Helper(tokio::spawn(listen(viewer.clone(), kind, reader))));
    }
}

async fn listen(viewer: Viewer, kind: u8, mut reader: Reader) {
    let stage = &viewer.0.stage;
    if kind == SOUND {
        match reader.next().await.ok().and_then(|record| parse(&record)) {
            Some(format) => stage.sound_format(format),
            None => return,
        }
    }
    while let Ok((record, pace)) = reader.measured().await {
        viewer.0.received.fetch_add(record.len() as u32, Relaxed);
        match kind {
            PICTURES => match Picture::from_body(&record) {
                Some(picture) => {
                    viewer.arrived(picture.id, pace);
                    stage.picture(picture);
                }
                None => return,
            },
            SOUND => match SoundPacket::from_body(&record) {
                Some(packet) => stage.sound(packet),
                None => return,
            },
            // A newer PC may send more. It is read and dropped so that nothing blocks.
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nodedesk_account::{Device, Problem, State as Signed, Status};
    use serde_json::{to_value, Value};
    use std::collections::BTreeSet;

    /// The names of all fields, also of those inside. For a list those of all its entries.
    fn names(json: &Value, before: &str, all: &mut BTreeSet<String>) {
        match json {
            Value::Object(fields) => fields.iter().for_each(|(name, value)| {
                let name = format!("{before}.{name}");
                names(value, &name, all);
                all.insert(name);
            }),
            Value::Array(list) => list.iter().for_each(|value| names(value, before, all)),
            _ => {}
        }
    }

    #[test]
    fn the_examples_know_every_event() {
        let examples: Vec<Value> = serde_json::from_str(include_str!("../../wire/tests/messages.json")).unwrap();
        let device = Device { id: "b2".into(), name: "Laptop".into(), platform: "windows".into(), used: Some(1) };
        let last = Some(Last { here: Here::Yes, at: 1 });
        let account = Status { state: Signed::Out, email: None, problem: Some(Problem::Ended) };
        let devices = vec![Other { device, here: Some(Here::Yes), last, seen: Some(1) }];
        let progress = Progress {
            job: Job::Send, state: Going::Failed, name: "a".into(), nth: 1, count: 1, bytes: 0, size: 1,
            why: Some(nodedesk_wire::Trouble::Lost),
        };
        let events = [
            Event::Account(Overview { account, name: "Phone".into(), devices, asking: true }),
            Event::Link { state: State::Ended, why: Some(Why::Off) },
            Event::Message { message: ToViewer::Picture { width: 1, height: 1 } },
            Event::Files(progress),
            Event::Copied { there: true },
            Event::Waking,
            Event::Stats { fps: 1, ms: 1, direct: false, kbps: 1, detour: Some(Detour::Other) },
        ];
        for event in events {
            let event = to_value(event).unwrap();
            let (mut mine, mut theirs) = (BTreeSet::new(), BTreeSet::new());
            names(&event, "", &mut mine);
            for line in examples.iter().filter(|line| line["to"] == "app" && line["json"]["e"] == event["e"]) {
                names(&line["json"], "", &mut theirs);
            }
            assert_eq!(mine, theirs, "crates/wire/tests/messages.json about {}", event["e"]);
        }
    }
}
