//! Everything the window asks for: this PC with the devices of its account, and the
//! connections to other PCs, one for each tab. All use one link with one permanent key.

use crate::board::{Board, Item, Shown, What};
use crate::apart::Apart;
use crate::handover::Handover;
use crate::home::Home;
use crate::signin::{sentence, Membership};
use crate::vault::{Vault, KEY};
use crate::visits::{self, Book};
use crate::ways::{Page, Ways, FORMAT, PICTURE, RESTART, SOUND};
use crate::{admin, autostart, choices, files, guard, helper, key, log, post, rightclick, toast, tray, window};
use nodedesk_account::{Device, Problem, Safe, State as Signed, Status as Account, Visitor};
use nodedesk_controls::pasted::Promise;
use nodedesk_controls::quick::Quick;
use nodedesk_controls::{clipboard, desk};
use nodedesk_files::Files;
use nodedesk_host::desk::ThisPc;
use nodedesk_host::{Host, Log};
use nodedesk_link::{id_of, Link, Net};
use nodedesk_viewer::{Fetch, Here, Other, Overview, Stage, Viewer, Voice, Want};
use nodedesk_wire::files::{clean, Landing, Target};
use nodedesk_wire::{Entry, Picture, SoundFormat, SoundPacket, ToHost, MAX_CLIPBOARD};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use tauri::async_runtime::spawn_blocking;
use tauri::ipc::{Channel, InvokeBody, InvokeResponseBody, Request};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tokio::time::{sleep, timeout};

const STARTING: &str = "NodeDesk is still starting. Try again in a moment.";
const CLOSED: &str = "This PC is not open any more.";
const STARTUP: &str =
    "Windows did not accept this. Check that the disk is not full, or look for startup apps in the Windows settings.";

/// What was copied in a tab may arrive so long after the person has gone to another one.
const ON_ITS_WAY: Duration = Duration::from_secs(2);

/// A screen that shows more pictures per second than this gains nothing that anybody sees.
const MOST_PICTURES: u32 = 120;

/// A device that comes back this soon does not need to be announced again.
pub const SHORT_BREAK: Duration = Duration::from_secs(60);

pub type Answer<T = ()> = Result<T, String>;
type ToPage = Channel<InvokeResponseBody>;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    #[serde(flatten)]
    pub host: nodedesk_host::Status,
    pub account: Account,
    /// The other devices of the account.
    pub devices: Vec<Other>,
    /// Browsers that somebody has signed in with. They are gone after an hour at most.
    pub visitors: Vec<Visitor>,
    /// The list was opened just now, and not all PCs have answered yet.
    pub asking: bool,
    pub keep_awake: bool,
    pub start_with_windows: bool,
    pub lid_sleeps: bool,
}

impl Status {
    /// What the person calls a device that is connected now. It may have been removed a moment ago.
    pub fn guest(&self, id: &str) -> &str {
        let device = self.devices.iter().find(|other| other.device.id == id).map(|other| &other.device.name);
        device.or_else(|| self.visitor(id).map(|visitor| &visitor.name)).map_or("A device", |name| name)
    }

    fn visitor(&self, id: &str) -> Option<&Visitor> {
        self.visitors.iter().find(|visitor| visitor.id == id)
    }

    /// What the person at this PC hears about somebody who has just connected.
    fn arrival(&self, id: &str) -> (String, &'static str) {
        if self.visitor(id).is_some() {
            let text = "Somebody signed in to your Google account there and can control this PC for up to an hour.";
            (format!("A browser connected to this PC: {}", self.guest(id)), text)
        } else {
            (format!("{} connected to this PC", self.guest(id)), "It can see and control this PC until it leaves.")
        }
    }
}

/// Who sent files, for the middle of a sentence. It may have been removed while they were on their way.
fn sender(devices: &[Device], id: &str) -> String {
    devices.iter().find(|device| device.id == id).map_or("another device", |device| &device.name).into()
}

/// The goodbye to a device takes a moment, but it can do nothing here any more.
fn settled(mut host: nodedesk_host::Status, account: &Account) -> nodedesk_host::Status {
    if !host.access || account.state != Signed::In {
        host.connected.clear();
        host.microphone = None;
    }
    host
}

struct Engine {
    link: Link,
    host: Host,
    /// Knows which PCs are there. Those that are open have one of their own, see [`Tab`].
    viewer: Viewer,
    files: Files,
}

/// Another PC that is open, as a tab or in a window of its own.
struct Tab {
    pc: String,
    /// The label of the window that shows it. The connection ends with this one.
    window: Mutex<String>,
    ways: Arc<Ways>,
    /// What the page before knew, for the one that goes on.
    known: Mutex<Option<Value>>,
    viewer: Viewer,
    /// Where text and pictures go that were copied on that PC.
    copied: Mutex<Option<Sender<Copied>>>,
    /// Knows after a short break of the connection what was copied meanwhile.
    seen: Mutex<Option<clipboard::Watch>>,
    /// What was copied last on one of the two PCs.
    board: Mutex<Option<Board>>,
    /// The microphone here, as long as that PC hears it.
    voice: Mutex<Option<Voice>>,
}

impl Tab {
    /// Something else was copied. The page asks for it if somebody wants to see it.
    fn shows(&self, board: Option<Board>) {
        *hold(&self.board) = board;
        self.ways.event(r#"{"e":"board"}"#.into());
    }
}

/// Something that was copied on the PC of a tab.
enum Copied {
    Text(String),
    /// As PNG. The answer says whether it can be pasted here now.
    Picture(Vec<u8>, Sender<bool>),
    /// They come when somebody pastes them. Something else was copied if there are none.
    Files(Vec<Entry>, Fetch),
}

/// Which tab the person looks at, in the window that they used last. Only that PC has the same clipboard as this one.
#[derive(Default)]
struct Front {
    /// Zero if it is none that shows a PC.
    tab: u32,
    before: Option<(u32, Instant)>,
    /// What the window with the tabs shows, also while it is not the one that was used last.
    main: u32,
    /// The PC whose own window was used last. `None`: that was the one with the tabs.
    own: Option<u32>,
}

impl Front {
    /// The window with the tabs shows this one now.
    fn shows(&mut self, tab: u32, at: Instant) {
        self.main = tab;
        if self.own.is_none() {
            self.turn(tab, at);
        }
    }

    /// The person goes on in this window.
    fn goes_to(&mut self, own: Option<u32>, at: Instant) {
        self.own = own;
        self.turn(own.unwrap_or(self.main), at);
    }

    fn turn(&mut self, tab: u32, at: Instant) {
        if tab != self.tab {
            self.before = Some((self.tab, at));
            self.tab = tab;
        }
    }

    /// Whether something that was copied on the PC of this tab still comes here.
    fn takes(&self, tab: u32, at: Instant) -> bool {
        let just_now = |(before, left): (u32, Instant)| before == tab && at.saturating_duration_since(left) < ON_ITS_WAY;
        self.tab == tab || self.before.is_some_and(just_now)
    }
}

pub struct Remote {
    pub home: Home,
    app: AppHandle,
    /// Empty until the key of this PC is found.
    member: OnceLock<Membership>,
    /// Empty until the network could be opened.
    engine: OnceLock<Engine>,
    /// Somebody can see the list of devices at the moment.
    looking: Mutex<bool>,
    /// A new status of the host, or nothing if something else changed.
    news: Sender<Option<nodedesk_host::Status>>,
    /// The PCs that are open, by the number that the page gave them.
    tabs: Mutex<HashMap<u32, Arc<Tab>>>,
    front: Mutex<Front>,
    /// The PCs that have a window of their own.
    pub apart: Apart,
    /// Whoever holds this may tell the host about the helper.
    helping: Mutex<()>,
    /// The one before NodeDesk ends.
    pub question: post::Question,
    /// Who was connected to this PC.
    pub visits: Book,
    /// What the lock screen needs.
    pub guard: guard::Guard,
}

/// A panic in one place must not take the whole app down with it.
pub fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Starts everything that also runs without the window.
pub fn start(app: &AppHandle, home: Home) {
    let (news, inbox) = channel();
    app.manage(Remote {
        visits: Book::open(&home.data),
        home,
        app: app.clone(),
        member: OnceLock::new(),
        engine: OnceLock::new(),
        looking: Mutex::new(false),
        news,
        tabs: Mutex::default(),
        front: Mutex::default(),
        apart: Apart::default(),
        helping: Mutex::default(),
        question: post::Question::default(),
        guard: guard::Guard::default(),
    });
    guard::start(app);
    let (teller, opener) = (app.clone(), app.clone());
    std::thread::Builder::new().name("news".into()).spawn(move || tell(&teller, inbox)).ok();
    tauri::async_runtime::spawn(async move {
        opener.state::<Remote>().open().await;
        admin::by_itself(&opener).await;
        let remote = opener.state::<Remote>();
        guard::renew(&remote).await;
        remote.guard.changed();
    });
}

/// Passes on every change, in order, to the window, the icon and the person.
fn tell(app: &AppHandle, inbox: Receiver<Option<nodedesk_host::Status>>) {
    let remote = app.state::<Remote>();
    let (mut visits, mut reach) = (Visits::default(), Reach::default());
    let (mut pause, mut signing_in, mut told) = (Duration::MAX, false, None);
    loop {
        let news = match inbox.recv_timeout(pause) {
            Ok(news) => news,
            // The taskbar did not take the icon.
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let (Some(member), Some(status)) = (remote.member.get(), remote.status(news)) else { continue };
        if let Ok(files) = remote.files() {
            reach.wakes(&status, |device| files.there(device));
        }
        // Whoever is here now stands directly in the menu of files.
        rightclick::refresh(app);
        choices::look(app);
        remote.guard.changed();
        for id in visits.begin(&status.host.connected, Instant::now()) {
            let (title, text) = status.arrival(id);
            toast::show(app, &title, text);
        }
        // Before the account is read, this PC only seems to be signed out.
        let changed = if status.account.state == Signed::Out && member.account.is_read() {
            remote.visits.forget()
        } else {
            remote.visits.note(&status.host.connected, |id| status.guest(id).into(), visits::now())
        };
        if changed {
            visits::show(app, &remote.visits);
        }
        if let Some(id) = status.host.microphone.as_deref().filter(|id| visits.speaks(id)) {
            let text = "Programs on this PC hear it in place of the PC's own microphone.";
            toast::show(app, &format!("The microphone of {} is on", status.guest(id)), text);
        }
        for device in member.account.newcomers() {
            let title = format!("{} was added to your devices", device.name);
            toast::show(app, &title, newcomer(status.host.access));
        }
        let problem = status.account.problem;
        // The person is still in the browser. Whoever said no there knows how it went.
        let done = status.account.state == Signed::In || problem.is_some_and(|problem| problem != Problem::Cancelled);
        if signing_in && done {
            window::open(app);
        }
        // The window is usually closed, and the person finds out when they are far away.
        let out = problem.filter(|problem| matches!(problem, Problem::Ended | Problem::Removed));
        if let Some(problem) = out.filter(|_| out != told) {
            toast::show(app, "Your devices cannot connect to this PC any more", &sentence(problem));
        }
        told = out;
        signing_in = status.account.state == Signed::Opening;
        pause = if tray::show(app, &status) { Duration::MAX } else { Duration::from_secs(5) };
        app.emit("remote-changed", &status).ok();
    }
}

/// Whoever gets into the account of the person can control this PC, so they have to hear of it.
fn newcomer(access: bool) -> &'static str {
    if access {
        "It can control this PC now. If this was not you, remove it in NodeDesk and secure your Google account."
    } else {
        "If this was not you, remove it in NodeDesk and secure your Google account."
    }
}

/// Which devices can be reached, so that files that wait for one go on at once.
#[derive(Default)]
struct Reach {
    online: bool,
    there: HashSet<String>,
}

impl Reach {
    /// Tells about every device that was not there before. `None`: it may be any.
    fn wakes(&mut self, status: &Status, mut tell: impl FnMut(Option<&str>)) {
        if !std::mem::replace(&mut self.online, status.host.online) && status.host.online {
            tell(None);
        }
        let there = status.devices.iter().filter(|other| other.here == Some(Here::Yes)).map(|other| other.device.id.clone());
        let there: HashSet<_> = there.chain(status.host.connected.clone()).collect();
        for device in there.difference(&self.there) {
            tell(Some(device));
        }
        self.there = there;
    }
}

/// Remembers who was here, so that a short break is not announced as a new visit.
#[derive(Default)]
struct Visits(HashMap<String, Visit>);

#[derive(Default)]
struct Visit {
    /// Since when the device is not here any more.
    left: Option<Instant>,
    /// The person knows already that programs hear this device.
    heard: bool,
}

impl Visits {
    /// Whose visit has just begun.
    fn begin<'a>(&mut self, connected: &'a [String], at: Instant) -> Vec<&'a str> {
        self.0.retain(|id, visit| {
            if !connected.contains(id) {
                return at.saturating_duration_since(*visit.left.get_or_insert(at)) < SHORT_BREAK;
            }
            visit.left.take().is_none_or(|left| at.saturating_duration_since(left) < SHORT_BREAK)
        });
        let fresh = connected.iter().filter(|id| !self.0.contains_key(*id));
        let fresh: Vec<_> = fresh.map(String::as_str).collect();
        self.0.extend(fresh.iter().map(|id| ((*id).into(), Visit::default())));
        fresh
    }

    /// Whether to say that programs hear this device. The microphone goes off and on again with every pause of the
    /// phone, so this is true only once in a visit.
    fn speaks(&mut self, id: &str) -> bool {
        self.0.get_mut(id).is_some_and(|visit| !std::mem::replace(&mut visit.heard, true))
    }
}

/// What the host keeps in its file. The window shows it until the host runs.
#[derive(Deserialize)]
#[serde(default)]
struct Kept {
    access: bool,
    browsers: bool,
    awake: bool,
}

impl Default for Kept {
    fn default() -> Self {
        Self { access: true, browsers: false, awake: true }
    }
}

/// If the file cannot be read, connections that the person turned off would be on.
fn choices_can_be_read(folder: &Path) -> Answer {
    match std::fs::read(folder.join("devices.json")) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error.to_string()),
        _ => Ok(()),
    }
}

impl Remote {
    /// Tries until the network can be opened. The window shows what is saved meanwhile.
    async fn open(&self) {
        let mut pause = Duration::from_secs(1);
        let link = loop {
            match self.link().await {
                Ok(link) => break link,
                Err(error) => log::say(&format!("Not ready yet: {error}")),
            }
            // Only once, and not for a problem that is gone after some seconds.
            if pause == Duration::from_secs(8) {
                let text = "It tries again by itself. If that does not help, check that the disk is not full and restart this PC.";
                toast::show(&self.app, "NodeDesk could not start completely", text);
            }
            sleep(pause).await;
            pause = (pause * 2).min(Duration::from_secs(60));
        };
        // Without the key of this PC there is no link either.
        let Some(Membership { account, memory, .. }) = self.member.get() else { return };
        let viewer = Viewer::open(link.clone(), account.clone(), memory.clone(), Arc::new(List(self.app.clone())));
        let news = self.news.clone();
        let changed = move |status| {
            news.send(Some(status)).ok();
        };
        let teller = self.app.clone();
        let known = account.clone();
        let arrived = move |device: &str, names: &[String]| {
            let home = &teller.state::<Remote>().home;
            if home.settings().quiet {
                return;
            }
            let (title, text) = files::arrival(names, &sender(&known.devices(), device), &home.downloads_name());
            toast::show_with(&teller, &title, &text, files::show_downloads);
        };
        let app = self.app.clone();
        let downloads = move || app.state::<Remote>().home.downloads(&app);
        let app = self.app.clone();
        let shares = move || app.state::<Remote>().home.shares_clipboard();
        let desk = ThisPc::new(&self.home.data, downloads, shares, arrived);
        let desk = match crate::cable::tools() {
            Some(tools) => desk.with_tools(tools),
            None => desk,
        };
        // A NodeDesk that is being tested must not change the screens of this PC.
        let desk = Arc::new(if self.home.test { desk } else { desk.with_light(log::say) });
        let log = Log::new(log::say);
        let host = Host::start(link.clone(), &self.home.data, account.clone(), desk, log, changed);
        host.keep_awake(host.keeps_awake());
        let files = post::start(&self.app, link.clone(), account.clone(), &host);
        // The window may have been open for a while.
        let looking = hold(&self.looking);
        viewer.watched(*looking);
        self.engine.set(Engine { link, host, viewer, files }).ok();
        rightclick::start(&self.app);
        self.help();
        self.refresh();
    }

    /// Passes the settings of the helper on, as soon as there is somebody to pass them to.
    pub fn help(&self) {
        // Whoever reads them last also passes them on last.
        let _turn = hold(&self.helping);
        if let Some(engine) = self.engine.get() {
            engine.host.help(helper::service(&self.home));
        }
    }

    async fn link(&self) -> Answer<Link> {
        let vault = Vault(KEY.into());
        let safe: Option<&dyn Safe> = if self.home.test { None } else { Some(&vault) };
        let key = key::find(safe, &self.home.data.join("key")).map_err(|error| error.to_string())?;
        // The account needs no network, so the window has it at once.
        self.member.get_or_init(|| {
            let member = Membership::open(&self.home, id_of(&key));
            let (mut changes, news) = (member.account.changes(), self.news.clone());
            tokio::spawn(async move { while changes.changed().await.is_ok() && news.send(None).is_ok() {} });
            member
        });
        self.refresh();
        choices_can_be_read(&self.home.data)?;
        tokio::task::block_in_place(|| self.guard.begin(&self.home, key));
        Link::open(&key, Net::Public).await
    }

    /// There as soon as the key of this PC is.
    pub fn account(&self) -> Option<&nodedesk_account::Account> {
        self.member.get().map(|member| &member.account)
    }

    fn member(&self) -> Answer<&Membership> {
        self.member.get().ok_or_else(|| STARTING.into())
    }

    fn tab(&self, tab: u32) -> Answer<Arc<Tab>> {
        hold(&self.tabs).get(&tab).cloned().ok_or_else(|| CLOSED.into())
    }

    /// What holds the connection of this tab.
    pub fn viewer(&self, tab: u32) -> Answer<Viewer> {
        Ok(self.tab(tab)?.viewer.clone())
    }

    /// How the PC of this tab is called.
    pub fn name(&self, tab: u32) -> Answer<String> {
        Ok(sender(&self.devices(), &self.tab(tab)?.pc))
    }

    pub fn files(&self) -> Answer<&Files> {
        Ok(&self.engine()?.files)
    }

    /// Others may connect to this PC, so files can come in.
    pub fn open_to_others(&self) -> Answer<bool> {
        Ok(self.engine()?.host.status().access)
    }

    /// The other devices of the account.
    pub fn devices(&self) -> Vec<Device> {
        self.member.get().map(|member| member.account.devices()).unwrap_or_default()
    }

    fn engine(&self) -> Answer<&Engine> {
        self.engine.get().ok_or_else(|| STARTING.into())
    }

    /// `None` until the key of this PC is found.
    fn status(&self, host: Option<nodedesk_host::Status>) -> Option<Status> {
        let Membership { account, memory, .. } = self.member.get()?;
        let (host, overview, keep_awake) = match self.engine.get() {
            Some(Engine { host: running, viewer, .. }) => {
                (host.unwrap_or_else(|| running.status()), viewer.overview(), running.keeps_awake())
            }
            None => {
                let file = std::fs::read(self.home.data.join("devices.json")).unwrap_or_default();
                let kept: Kept = serde_json::from_slice(&file).unwrap_or_default();
                // Nobody knows yet whether there is a connection to the internet.
                let (name, access) = (account.name(), kept.access);
                let (browsers, connected) = (access && kept.browsers, vec![]);
                let host = nodedesk_host::Status { name, access, browsers, online: true, connected, microphone: None };
                (host, Overview::of(account, memory), kept.awake)
            }
        };
        Some(Status {
            host: settled(host, &overview.account),
            account: overview.account,
            devices: overview.devices,
            visitors: account.visitors(),
            asking: overview.asking,
            keep_awake,
            start_with_windows: autostart::is_on(&self.home),
            lid_sleeps: desk::lid_sleeps(),
        })
    }

    /// Something changed that the host does not know about.
    pub fn refresh(&self) {
        self.news.send(None).ok();
    }

    /// Somebody is connected in either direction or just signing in, so NodeDesk must not end now.
    pub fn in_use(&self) -> bool {
        let signing_in = self.member.get().is_some_and(|member| member.account.status().state == Signed::Opening);
        let connected = self.engine.get().is_some_and(|engine| {
            !engine.host.status().connected.is_empty() || engine.viewer.any_connected_or_trying()
        });
        signing_in || connected
    }

    /// The devices that are connected to this PC now.
    pub fn guests(&self) -> Vec<String> {
        self.engine.get().map(|engine| engine.host.status().connected).unwrap_or_default()
    }

    /// Files moved in the last minute. They go on by themselves after a restart, so they hold less up than a screen.
    pub fn moves_files(&self) -> bool {
        self.engine.get().is_some_and(|engine| engine.files.moving())
    }

    fn look(&self, yes: bool) {
        let mut looking = hold(&self.looking);
        let before = std::mem::replace(&mut *looking, yes);
        if let Some(engine) = self.engine.get() {
            engine.viewer.watched(yes);
            if yes && !before {
                engine.files.there(None);
            }
        }
    }

    /// This window is gone, and with it the connections to the PCs that it showed. Devices stay connected to this PC.
    pub fn leave(&self, window: &str) {
        let own = window::number(window);
        if own.is_none() {
            self.look(false);
        }
        let gone: Vec<_> = hold(&self.tabs).values().filter(|tab| *hold(&tab.window) == window).cloned().collect();
        gone.iter().for_each(|tab| tab.viewer.disconnect());
        if own.is_some() && hold(&self.front).own == own {
            self.goes_to(window::MAIN);
        }
    }

    /// The person goes on in this window. That says whose clipboard is the same as this one, and who hears them.
    pub fn goes_to(&self, window: &str) {
        self.fronts(|front| front.goes_to(window::number(window), Instant::now()));
    }

    fn fronts(&self, change: impl FnOnce(&mut Front)) {
        let mut front = hold(&self.front);
        let before = front.tab;
        change(&mut front);
        let tab = front.tab;
        drop(front);
        if tab != before {
            self.app.emit("computer-front", tab).ok();
        }
    }

    /// From now on this connection ends with this window. Without a name it waits for the next page.
    pub fn belongs(&self, tab: u32, window: &str) {
        if let Ok(tab) = self.tab(tab) {
            *hold(&tab.window) = window.into();
        }
    }

    /// The page of this tab hears nothing any more, and the connection goes on. False if there is nothing to go on with.
    pub fn let_go(&self, tab: u32) -> bool {
        let Ok(tab) = self.tab(tab) else { return false };
        // The PC must not wait for pictures that nobody will show.
        tab.viewer.connected_or_trying() && tab.ways.let_go() && {
            tab.viewer.all_shown();
            true
        }
    }

    /// Keeps what the page knew, and says which PC it is and how it is called.
    pub fn keep(&self, number: u32, known: Option<Value>) -> Answer<(String, String)> {
        let tab = self.tab(number)?;
        *hold(&tab.known) = known;
        Ok((tab.pc.clone(), self.name(number)?))
    }

    /// This page goes on with what the one before knew. False if there is nothing to go on with.
    pub fn take(&self, number: u32, window: &str, page: Page) -> bool {
        let Ok(tab) = self.tab(number) else { return false };
        let Some(known) = hold(&tab.known).take() else { return false };
        *hold(&tab.window) = window.into();
        tab.ways.go_on(page, &known);
        true
    }

    /// Shows the change at once and not only after the goodbye to a device.
    fn allow(&self, host: &Host, on: bool) {
        host.allow(on);
        self.refresh();
    }

    pub fn switch_access(&self) {
        let app = self.app.clone();
        tauri::async_runtime::spawn(async move {
            let remote = app.state::<Self>();
            if let Some(engine) = remote.engine.get() {
                remote.allow(&engine.host, !engine.host.status().access);
            }
            // The click has already changed the check mark, whether it worked or not.
            remote.refresh();
        });
    }

    /// Ends all connections within three seconds. The other sides learn why.
    pub async fn goodbye(&self) {
        let Some(Engine { link, host, viewer, files }) = self.engine.get() else { return };
        viewer.disconnect_all();
        // Beside each other, because there is not enough time for one after the other.
        tokio::join!(timeout(Duration::from_millis(1500), host.stop()), files.stop()).0.ok();
        timeout(Duration::from_millis(1000), link.close()).await.ok();
    }

    /// Does what this side has to do by itself when something happens on the PC of this tab.
    fn notice(&self, number: u32, event: &str) {
        // The last words of a tab that is closed already.
        let Ok(tab) = self.tab(number) else { return };
        match Notice::of(event) {
            Notice::Connected => {
                let (sender, inbox) = channel();
                *hold(&tab.copied) = Some(sender);
                let app = self.app.clone();
                let turn = move || {
                    let remote = app.state::<Self>();
                    let front = hold(&remote.front).tab == number;
                    if !remote.home.shares_clipboard() { Turn::Off } else if front { Turn::Front } else { Turn::Behind }
                };
                std::thread::Builder::new().name("clipboard".into()).spawn(move || share(&tab, inbox, turn)).ok();
                self.refresh();
            }
            Notice::Copied(text) => _ = self.copied(number, Copied::Text(text)),
            Notice::Lost => *hold(&tab.copied) = None,
            Notice::Nothing => {}
        }
    }

    /// Whether something that is copied now on the PC of this tab comes here.
    fn takes_copied(&self, number: u32) -> bool {
        self.home.shares_clipboard() && hold(&self.front).takes(number, Instant::now())
    }

    /// Puts something on the clipboard that was copied on the PC of this tab, if it comes here. Does not wait for it.
    fn copied(&self, number: u32, copied: Copied) -> Option<()> {
        let tab = self.tab(number).ok()?;
        let there = hold(&tab.copied);
        there.as_ref().filter(|_| self.takes_copied(number))?.send(copied).ok()
    }
}

/// What the clipboard of this PC has to do with the PC of a tab at the moment.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Turn {
    Front,
    /// Another tab is in front. What is copied now goes to that PC, and to this one as soon as the person comes back.
    Behind,
    /// The person turned the shared clipboard off. What is copied now never goes over.
    Off,
}

/// Keeps the clipboards of both PCs the same until the connection is gone.
fn share(tab: &Tab, copied_there: Receiver<Copied>, turn: impl Fn() -> Turn) {
    let mut clipboard = hold(&tab.seen).take().unwrap_or_default();
    let mut shared = true;
    // What was copied there and can be pasted here, until the connection is gone.
    let mut promise = None;
    loop {
        match copied_there.recv_timeout(Duration::from_millis(50)) {
            // The person sees at once whether it worked, and can simply copy again.
            Ok(Copied::Text(text)) => {
                clipboard.set(&text).ok();
                tab.shows(Some(Board::new(false, What::Text(text))));
            }
            Ok(Copied::Picture(png, there)) => {
                tab.shows(Some(Board::new(false, What::Picture(png.clone().into()))));
                clipboard.set_picture(png, move |good| _ = there.send(good));
            }
            Ok(Copied::Files(files, fetch)) => {
                let old = matches!(&*hold(&tab.board), Some(Board { here: false, what: What::Files(_), .. }));
                if !files.is_empty() {
                    tab.shows(Some(Board::new(false, What::Files(top(&files)))));
                } else if old {
                    // Something that stays there was copied since.
                    tab.shows(None);
                }
                // The old one would take the new one off the clipboard.
                drop(promise.take());
                promise = Promise::make(files, fetch);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                // Until a dead line is noticed, it seems to take everything.
                clipboard.lost(nodedesk_link::SILENCE + Duration::from_secs(3));
                *hold(&tab.seen) = Some(clipboard);
                return;
            }
        }
        match turn() {
            Turn::Front => shared = true,
            Turn::Behind => continue,
            Turn::Off => {
                if std::mem::replace(&mut shared, false) {
                    tab.viewer.offer(None);
                    tab.shows(None);
                    promise = None;
                }
                clipboard.skip();
                continue;
            }
        }
        let copied = clipboard.changed();
        if let Some(copied) = &copied {
            if let Some(what) = goes(copied, clipboard.own()) {
                tab.shows(Some(Board::new(true, what)));
            }
            tab.viewer.offer(Some(if let clipboard::Copied::Files(paths) = copied { paths.clone() } else { vec![] }));
        }
        match copied {
            Some(clipboard::Copied::Picture(png)) => tab.viewer.copied(Some(png.into())),
            Some(copied) => {
                // A picture that is still on its way would take the place of what is newer.
                tab.viewer.copied(None);
                match copied {
                    // Half of a long text would look like all of it.
                    clipboard::Copied::Text(text) if text.len() <= MAX_CLIPBOARD => tab.viewer.send(ToHost::Clipboard { text }),
                    _ => {}
                }
            }
            None => {}
        }
    }
}

/// What of it the other PC gets. `None` if NodeDesk itself put it on the clipboard.
fn goes(copied: &clipboard::Copied, own: bool) -> Option<What> {
    Some(match copied {
        _ if own => return None,
        clipboard::Copied::Text(text) if text.len() > MAX_CLIPBOARD => What::Long,
        clipboard::Copied::Text(text) => What::Text(text.clone()),
        clipboard::Copied::Files(paths) => What::Files(paths.iter().map(|path| Item::Here(path.clone())).collect()),
        clipboard::Copied::Picture(png) => What::Picture(Arc::from(&png[..])),
        clipboard::Copied::Other => What::Kept,
    })
}

/// The files and folders that somebody copied, without what is in the folders.
fn top(files: &[Entry]) -> Vec<Item> {
    files.iter().filter(|file| !file.name.contains(['/', '\\'])).map(|file| Item::There {
        name: clean(&file.name), size: (!file.folder).then_some(file.size),
    }).collect()
}

#[derive(Debug, PartialEq)]
enum Notice {
    Connected,
    Copied(String),
    Lost,
    Nothing,
}

impl Notice {
    fn of(event: &str) -> Self {
        let event: Value = serde_json::from_str(event).unwrap_or_default();
        let message = &event["message"];
        match (event["e"].as_str(), event["state"].as_str(), message["t"].as_str()) {
            (Some("link"), Some("connected"), _) => Self::Connected,
            (Some("link"), ..) => Self::Lost,
            (_, _, Some("clipboard")) => Self::Copied(message["text"].as_str().unwrap_or_default().into()),
            _ => Self::Nothing,
        }
    }
}

/// Hears that something in the list of devices is different. It never connects.
struct List(AppHandle);

impl Stage for List {
    fn event(&self, _: String) {
        self.0.state::<Remote>().refresh();
    }
    fn restart(&self) {}
    fn picture(&self, _: Picture) {}
    fn sound_format(&self, _: SoundFormat) {}
    fn sound(&self, _: SoundPacket) {}
    fn save(&self, _: &str, _: u64) -> std::io::Result<Box<dyn Target>> {
        Err(ErrorKind::Unsupported.into())
    }
}

/// Hands on what comes from the other PC to the page that shows it.
struct Screen {
    app: AppHandle,
    tab: u32,
    ways: Arc<Ways>,
}

/// The page knows how long a record is.
fn without_length(record: &[u8]) -> &[u8] {
    record.get(4..).unwrap_or_default()
}

impl Stage for Screen {
    fn event(&self, json: String) {
        self.app.state::<Remote>().notice(self.tab, &json);
        self.ways.event(json);
    }

    fn quick(&self) -> Option<Box<dyn Send>> {
        Some(Box::new(Quick::new()))
    }

    fn picture(&self, picture: Picture) {
        let id = picture.id;
        if !self.ways.media(PICTURE, without_length(&picture.to_bytes())) {
            // Nobody shows it, and the PC must not wait for that.
            self.app.state::<Remote>().viewer(self.tab).map(|viewer| viewer.shown(id)).ok();
        }
    }

    fn sound(&self, packet: SoundPacket) {
        self.ways.media(SOUND, without_length(&packet.to_bytes()));
    }

    fn sound_format(&self, format: SoundFormat) {
        self.ways.media(FORMAT, &serde_json::to_vec(&format).unwrap_or_default());
    }

    fn restart(&self) {
        self.ways.media(RESTART, &[]);
    }

    fn save(&self, name: &str, size: u64) -> std::io::Result<Box<dyn Target>> {
        let folder = self.app.state::<Remote>().home.downloads(&self.app);
        Ok(Box::new(Landing::begin(&folder, name, size)?))
    }

    fn takes_copied(&self) -> bool {
        self.app.state::<Remote>().takes_copied(self.tab)
    }

    fn pastes(&self) -> bool {
        true
    }

    fn offered(&self, files: Vec<Entry>, fetch: Fetch) {
        self.app.state::<Remote>().copied(self.tab, Copied::Files(files, fetch));
    }

    fn copied(&self, png: Vec<u8>) -> bool {
        let (good, there) = channel();
        self.app.state::<Remote>().copied(self.tab, Copied::Picture(png, good));
        there.recv().unwrap_or(false)
    }
}

#[tauri::command]
pub async fn remote_status(app: AppHandle, remote: State<'_, Remote>) -> Answer<Status> {
    post::page_listens(&app);
    // The key of this PC is found within milliseconds, unless something is wrong.
    for _ in 0..100 {
        if let Some(status) = remote.status(None) {
            return Ok(status);
        }
        sleep(Duration::from_millis(30)).await;
    }
    Err(STARTING.into())
}

#[tauri::command]
pub fn remote_looking(remote: State<'_, Remote>, yes: bool) {
    remote.look(yes);
}

#[tauri::command]
pub async fn account_sign_in(remote: State<'_, Remote>) -> Answer {
    remote.member()?.sign_in();
    Ok(())
}

#[tauri::command]
pub async fn account_cancel(remote: State<'_, Remote>) -> Answer {
    remote.member()?.account.cancel();
    Ok(())
}

#[tauri::command]
pub async fn account_sign_out(remote: State<'_, Remote>) -> Answer {
    remote.member()?.account.sign_out();
    Ok(())
}

#[tauri::command]
pub async fn device_rename(remote: State<'_, Remote>, id: String, name: String) -> Answer {
    remote.member()?.account.rename(&id, &name).await.map_err(sentence)
}

#[tauri::command]
pub async fn device_remove(remote: State<'_, Remote>, id: String) -> Answer {
    remote.member()?.account.remove(&id).await.map_err(sentence)
}

#[tauri::command]
pub async fn device_cancel(remote: State<'_, Remote>) -> Answer {
    remote.member()?.account.stop_changes();
    Ok(())
}

#[tauri::command]
pub async fn remote_access(remote: State<'_, Remote>, on: bool) -> Answer {
    remote.allow(&remote.engine()?.host, on);
    Ok(())
}

/// Lets somebody in who signed in with a browser, or not any more.
#[tauri::command]
pub async fn remote_browsers(remote: State<'_, Remote>, on: bool) -> Answer {
    remote.engine()?.host.allow_browsers(on);
    Ok(())
}

#[tauri::command]
pub async fn remote_end(remote: State<'_, Remote>, device: Option<String>) -> Answer {
    remote.engine()?.host.end_session(device.as_deref()).await;
    Ok(())
}

#[tauri::command]
pub async fn remote_settings(remote: State<'_, Remote>, keep_awake: bool, start_with_windows: bool) -> Answer {
    remote.engine()?.host.keep_awake(keep_awake);
    let mut result = Ok(());
    if autostart::is_on(&remote.home) != start_with_windows {
        result = autostart::set(&remote.home, start_with_windows);
    }
    remote.refresh();
    result.map_err(|error| {
        log::say(&format!("Starting with Windows could not be changed: {error}"));
        STARTUP.into()
    })
}

#[tauri::command]
pub async fn remote_lid(remote: State<'_, Remote>) -> Answer {
    let result = desk::stay_on_with_lid_closed();
    remote.refresh();
    result
}

/// Opens another PC in this tab, which has a number other than zero.
#[tauri::command]
#[allow(clippy::too_many_arguments)] // This is how the page passes them.
pub async fn computer_connect(
    app: AppHandle,
    remote: State<'_, Remote>,
    window: WebviewWindow,
    tab: u32,
    id: String,
    width: u32,
    height: u32,
    fps: u32,
    sound: bool,
    events: ToPage,
    media: ToPage,
) -> Answer {
    let first = &remote.engine()?.viewer;
    // A PC is open only once, and a tab has one PC. The goodbye to a PC comes before the next hello to it.
    let old = |tabs: &HashMap<u32, Arc<Tab>>| -> Vec<_> {
        let same = |(number, open): &(&u32, &Arc<Tab>)| **number == tab || open.pc == id;
        tabs.iter().filter(same).map(|(_, open)| open.viewer.clone()).collect()
    };
    let old = old(&hold(&remote.tabs));
    old.iter().for_each(Viewer::disconnect);
    for _ in 0..100 {
        if !old.iter().any(Viewer::connected_or_trying) {
            break;
        }
        sleep(Duration::from_millis(25)).await;
    }
    let fps = fps.max(window::pictures_per_second(&window).min(MOST_PICTURES));
    let media = Handover::new(app.clone(), window.label(), media);
    let ways = Arc::new(Ways::to(Page { events, media }));
    let viewer = first.another(Arc::new(Screen { app, tab, ways: ways.clone() }));
    // People copy something, connect, and then want to paste it there.
    let seen = Mutex::new(Some(clipboard::Watch::fresh()));
    let new = Tab {
        pc: id.clone(), window: Mutex::new(window.label().into()), ways, known: Mutex::default(), viewer: viewer.clone(),
        copied: Mutex::default(), seen, board: Mutex::default(), voice: Mutex::default(),
    };
    // All at once, otherwise the next tab could take this one for one that is over.
    let mut tabs = hold(&remote.tabs);
    tabs.retain(|_, open| open.viewer.connected_or_trying());
    tabs.insert(tab, Arc::new(new));
    viewer.connect(&id, Want { width, height, fps, sound });
    Ok(())
}

/// The window with the tabs shows this one now. Zero: none that shows a PC. A window with only one PC says nothing.
#[tauri::command]
pub fn computer_front(remote: State<'_, Remote>, tab: u32) {
    remote.fronts(|front| front.shows(tab, Instant::now()));
}

// The next three are quick enough for the main thread. That saves every key and
// every picture a detour. The page waits for one message before it sends the next.

#[tauri::command]
pub fn computer_send(remote: State<'_, Remote>, tab: u32, message: ToHost) -> Answer {
    remote.viewer(tab)?.send(message);
    Ok(())
}

#[tauri::command]
pub fn computer_shown(remote: State<'_, Remote>, tab: u32, id: u32) -> Answer {
    remote.viewer(tab)?.shown(id);
    Ok(())
}

#[tauri::command]
pub fn computer_disconnect(remote: State<'_, Remote>, tab: u32) -> Answer {
    remote.viewer(tab)?.disconnect();
    Ok(())
}

/// The PC of this tab hears the microphone here, with so many samples per second, or not any more. A new connection
/// begins without it.
#[tauri::command]
pub fn computer_speak(remote: State<'_, Remote>, tab: u32, rate: Option<u32>) -> Answer {
    let tab = remote.tab(tab)?;
    let mut voice = hold(&tab.voice);
    // The one before ends first.
    drop(voice.take());
    *voice = rate.map(|rate| tab.viewer.speak(rate));
    Ok(())
}

/// The next samples of the microphone. They are the body, with 16 bits each, and `tab` is a header. False if nobody
/// hears them any more.
#[tauri::command]
pub fn computer_words(remote: State<'_, Remote>, request: Request<'_>) -> Answer<bool> {
    let number = request.headers().get("tab").and_then(|tab| tab.to_str().ok()?.parse().ok());
    let (Some(number), InvokeBody::Raw(bytes)) = (number, request.body()) else { return Ok(false) };
    let samples: Vec<i16> = bytes.as_chunks::<2>().0.iter().map(|two| i16::from_le_bytes(*two)).collect();
    let tab = remote.tab(number)?;
    let heard = hold(&tab.voice).as_ref().is_some_and(|voice| voice.say(&samples));
    Ok(heard)
}

/// What is on the clipboard that both PCs share. Null if nothing was copied while this tab was open.
#[tauri::command]
pub async fn computer_board(remote: State<'_, Remote>, tab: u32) -> Answer<Option<Shown>> {
    let board = hold(&remote.tab(tab)?.board).clone();
    spawn_blocking(|| board.map(Board::show)).await.map_err(|error| error.to_string())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use nodedesk_viewer::{Event, Last, State as Is, Why};
    use nodedesk_wire::ToViewer;
    use serde_json::json;

    /// A phone is connected and one other PC is on the list.
    pub fn status() -> Status {
        let other = |id: &str, name: &str, platform: &str, used, here| Other {
            device: Device { id: id.into(), name: name.into(), platform: platform.into(), used },
            here,
            last: here.map(|here| Last { here, at: 5 }),
            seen: here.map(|_| 5),
        };
        Status {
            host: nodedesk_host::Status {
                name: "Desk".into(),
                access: true,
                browsers: false,
                online: true,
                connected: vec!["b".into()],
                microphone: Some("b".into()),
            },
            account: Account { state: Signed::In, email: Some("ann@example.com".into()), problem: None },
            devices: vec![
                other("c", "Laptop", "windows", Some(3), Some(Here::Yes)),
                other("b", "My phone", "android", None, None),
            ],
            visitors: vec![Visitor { id: "e".into(), name: "Edge on Windows".into(), until: 9 }],
            asking: true,
            keep_awake: true,
            start_with_windows: false,
            lid_sleeps: true,
        }
    }

    #[test]
    fn the_status_has_the_agreed_form() {
        assert_eq!(
            serde_json::to_value(status()).unwrap(),
            json!({
                "name": "Desk", "access": true, "browsers": false, "online": true,
                "account": { "state": "in", "email": "ann@example.com", "problem": null },
                "devices": [
                    {
                        "id": "c", "name": "Laptop", "platform": "windows", "used": 3,
                        "here": "yes", "last": { "here": "yes", "at": 5 }, "seen": 5,
                    },
                    {
                        "id": "b", "name": "My phone", "platform": "android", "used": null,
                        "here": null, "last": null, "seen": null,
                    },
                ],
                "visitors": [{ "id": "e", "name": "Edge on Windows", "until": 9 }],
                "asking": true,
                "connected": ["b"], "microphone": "b",
                "keepAwake": true, "startWithWindows": false, "lidSleeps": true,
            })
        );
    }

    #[test]
    fn the_connected_device_has_a_name_even_after_it_was_removed() {
        let mut now = status();
        assert_eq!(now.guest("b"), "My phone");
        assert_eq!(now.arrival("b").0, "My phone connected to this PC");
        assert_eq!(now.arrival("e").0, "A browser connected to this PC: Edge on Windows");
        now.devices.clear();
        assert_eq!(now.guest("b"), "A device");
    }

    #[test]
    fn files_go_on_as_soon_as_a_device_can_be_reached() {
        let (mut reach, mut now) = (Reach::default(), status());
        let mut wakes = |status: &Status| {
            let mut told = vec![];
            reach.wakes(status, |device| told.push(device.map(String::from)));
            told.sort();
            told
        };
        now.host.connected.clear();
        assert_eq!(wakes(&now), [None, Some("c".into())], "this PC has just come online");
        assert!(wakes(&now).is_empty(), "nothing is different");
        now.host.connected = vec!["b".into()];
        assert_eq!(wakes(&now), [Some("b".into())]);
        for here in [Some(Here::Off), Some(Here::No), None] {
            now.devices[0].here = here;
            assert!(wakes(&now).is_empty());
        }
        now.devices[0].here = Some(Here::Yes);
        assert_eq!(wakes(&now), [Some("c".into())]);
        now.host.online = false;
        assert!(wakes(&now).is_empty());
        now.host.online = true;
        assert_eq!(wakes(&now), [None]);
    }

    #[test]
    fn files_have_a_sender_even_after_it_was_removed() {
        let devices: Vec<_> = status().devices.into_iter().map(|other| other.device).collect();
        assert_eq!(sender(&devices, "b"), "My phone");
        assert_eq!(sender(&devices, "x"), "another device");
    }

    #[test]
    fn nobody_is_connected_while_connections_are_off_or_this_pc_is_signed_out() {
        let Status { mut host, mut account, .. } = status();
        assert_eq!(settled(host.clone(), &account).connected, ["b"]);
        account.state = Signed::Out;
        let out = settled(host.clone(), &account);
        assert_eq!((out.connected, out.microphone), (vec![], None));
        account.state = Signed::In;
        host.access = false;
        assert!(settled(host, &account).connected.is_empty());
    }

    #[test]
    fn records_for_the_page_come_without_their_length() {
        let picture = Picture { id: 0x0102_0304, key: true, at: 5, data: vec![0, 0, 0, 1, 0x67] };
        let record = picture.to_bytes();
        assert_eq!(without_length(&record), [1, 2, 3, 4, 1, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 1, 0x67]);
        let record = SoundPacket { at: 6, data: vec![9] }.to_bytes();
        assert_eq!(without_length(&record), [0, 0, 0, 0, 0, 0, 0, 6, 9]);
        assert!(without_length(&[1, 2]).is_empty());
    }

    /// What the person hears: whose visit begins, and whether they are told about the microphone.
    fn visits() -> impl FnMut(&str, Option<&str>, u64) -> (String, bool) {
        let (mut visits, start) = (Visits::default(), Instant::now());
        move |connected, microphone, seconds| {
            let connected: Vec<_> = connected.chars().map(String::from).collect();
            let begun = visits.begin(&connected, start + Duration::from_secs(seconds)).concat();
            (begun, microphone.is_some_and(|id| visits.speaks(id)))
        }
    }

    #[test]
    fn a_visit_is_announced_once() {
        let mut now = visits();
        let mut begins = |connected, seconds| now(connected, None, seconds).0;
        assert_eq!(begins("", 0), "");
        assert_eq!(begins("a", 1), "a");
        assert_eq!(begins("a", 2), "");
        assert_eq!(begins("", 100), "");
        assert_eq!(begins("a", 110), "", "a short break");
        assert_eq!(begins("ab", 120), "b", "a second one");
        assert_eq!(begins("b", 125), "");
        assert_eq!(begins("ba", 130), "", "a short break beside another one");
        assert_eq!(begins("a", 135), "");
        assert_eq!(begins("a", 170), "");
        assert_eq!(begins("abc", 200), "bc", "a new visit, and somebody new");
        assert_eq!(begins("", 210), "");
        assert_eq!(begins("a", 300), "a", "nothing was heard in between");
    }

    #[test]
    fn the_microphone_is_announced_once_in_a_visit() {
        let mut now = visits();
        let of = |begun: &str, speaks| (begun.to_string(), speaks);
        let a = Some("a");
        assert_eq!(now("", None, 0), of("", false));
        assert_eq!(now("a", None, 1), of("a", false));
        assert_eq!(now("a", a, 2), of("", true));
        assert_eq!(now("a", a, 3), of("", false), "nothing changed");
        assert_eq!(now("a", None, 100), of("", false), "the phone is in a pocket");
        assert_eq!(now("a", a, 900), of("", false), "and out of it again");
        assert_eq!(now("", None, 1000), of("", false), "the network is gone for a moment");
        assert_eq!(now("a", None, 1010), of("", false));
        assert_eq!(now("a", a, 1011), of("", false));
        assert_eq!(now("ab", a, 1020), of("b", false), "somebody else comes");
        assert_eq!(now("ab", Some("b"), 1030), of("", true), "and speaks");
        assert_eq!(now("ab", a, 1040), of("", false), "the first one again");
        assert_eq!(now("b", None, 1050), of("", false));
        assert_eq!(now("ba", a, 1200), of("a", true), "a new visit");
    }

    #[test]
    fn events_are_understood() {
        let of = |event: Event| Notice::of(&serde_json::to_string(&event).unwrap());
        assert_eq!(of(Event::Link { state: Is::Connecting, why: None }), Notice::Lost);
        assert_eq!(of(Event::Link { state: Is::Connected, why: None }), Notice::Connected);
        assert_eq!(of(Event::Link { state: Is::Reconnecting, why: None }), Notice::Lost);
        assert_eq!(of(Event::Link { state: Is::Ended, why: Some(Why::Off) }), Notice::Lost);
        let text = "connected \"ended\" \u{1F642}".to_string();
        assert_eq!(of(Event::Message { message: ToViewer::Clipboard { text: text.clone() } }), Notice::Copied(text));
        assert_eq!(of(Event::Stats { fps: 60, ms: 5, direct: true, kbps: 900, detour: None }), Notice::Nothing);
        assert_eq!(Notice::of("damaged"), Notice::Nothing);
    }

    #[test]
    fn only_the_pc_in_front_shares_the_clipboard() {
        let (mut front, start) = (Front::default(), Instant::now());
        let at = |milliseconds| start + Duration::from_millis(milliseconds);
        assert!(!front.takes(1, at(0)));
        front.turn(1, at(0));
        assert!(front.takes(1, at(9000)) && !front.takes(2, at(9000)));
        front.turn(2, at(10_000));
        assert!(front.takes(2, at(10_000)) && front.takes(1, at(11_900)), "copied, and then quickly to the other PC");
        assert!(!front.takes(1, at(12_100)));
        front.turn(2, at(60_000));
        assert!(!front.takes(1, at(60_001)), "nothing has changed");
        front.turn(0, at(61_000));
        assert!(!front.takes(2, at(64_000)));
        front.goes_to(Some(7), at(70_000));
        front.shows(3, at(71_000));
        assert!(front.takes(7, at(80_000)) && !front.takes(3, at(80_000)), "the window of a PC was used last");
        front.goes_to(None, at(81_000));
        assert!(front.takes(3, at(90_000)) && !front.takes(7, at(90_000)));
    }

    #[test]
    fn what_goes_over_can_be_seen_and_a_password_cannot() {
        use clipboard::Copied as Here;
        assert_eq!(goes(&Here::Text("a".into()), false), Some(What::Text("a".into())));
        assert_eq!(goes(&Here::Text("a".repeat(MAX_CLIPBOARD + 1)), false), Some(What::Long));
        assert_eq!(goes(&Here::Files(vec![r"C:\Secret\a.txt".into()]), false), Some(What::Files(vec![Item::Here(r"C:\Secret\a.txt".into())])));
        assert_eq!(goes(&Here::Other, false), Some(What::Kept));
        // It came from the other PC a moment ago.
        assert_eq!(goes(&Here::Other, true), None);
        let entry = |name: &str, folder| Entry { name: name.into(), size: if folder { 0 } else { 7 }, folder };
        let item = |name: &str, size| Item::There { name: name.into(), size };
        assert_eq!(top(&[entry("Trip", true), entry("Trip/a.jpg", false), entry("b.txt", false)]), [item("Trip", None), item("b.txt", Some(7))]);
    }

    #[test]
    fn every_problem_is_a_finished_sentence() {
        for text in [STARTING, CLOSED, STARTUP, newcomer(true), newcomer(false)] {
            assert!(text.ends_with('.') && text.starts_with(char::is_uppercase), "{text}");
        }
    }

    #[test]
    fn the_file_of_the_host_is_understood() {
        let kept = |file: &str| serde_json::from_str::<Kept>(file).unwrap();
        assert!(kept("{}").access && kept("{}").awake);
        let full = kept(r#"{"access":false,"awake":false}"#);
        assert!(!full.access && !full.awake);
    }

    #[test]
    fn choices_that_cannot_be_read_are_waited_for() {
        use std::os::windows::fs::OpenOptionsExt;
        let folder = std::env::temp_dir().join(format!("nodedesk-choices-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert_eq!(choices_can_be_read(&folder), Ok(()), "the first start");
        let file = folder.join("devices.json");
        std::fs::write(&file, "{}").unwrap();
        let other = std::fs::OpenOptions::new().read(true).share_mode(0).open(&file).unwrap();
        assert!(choices_can_be_read(&folder).is_err(), "another program holds the file");
        drop(other);
        assert_eq!(choices_can_be_read(&folder), Ok(()));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
