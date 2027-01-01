//! Lets the other devices of the account see and control this PC.
//!
//! [`Host`] decides who gets in. Several devices can see the screen at the same time, each with pictures, pointer and
//! keyboard of its own. Everything about the PC itself is behind [`desk::Desk`].

mod delay;
pub mod desk;
mod files;
#[cfg(windows)]
mod film;
#[cfg(not(windows))]
#[path = "no_film.rs"]
mod film;
mod hands;
mod late;
mod place;
mod serve;
mod settings;
mod show;
mod check;
mod speech;
mod voice;

pub use nodedesk_helper as helper;

use desk::Desk;
use helper::{Helper, Service};
use nodedesk_account::{Account, State};
use nodedesk_link::{Knock, Link, Reader, Session, Writer};
use nodedesk_wire::End;
use serde::Serialize;
pub use settings::access;
use settings::Settings;
use std::collections::{HashSet, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::{oneshot, watch, Semaphore};
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};
use voice::Floor;

/// So many may be on their way to the door at the same time. When more come,
/// the first of them have to give up.
const CROWD: usize = 500;
/// While a browser is here, the list is read so often, to see whether somebody took its entry away.
const VISITED: Duration = Duration::from_secs(20);
/// So many devices that are not in the list may wait at the same time.
const STRANGERS: usize = 8;
/// How long one of them waits for an answer if it only asks. It gives up after six seconds.
const ANSWER: Duration = Duration::from_secs(4);
/// So many devices may see the screen at the same time.
const GUESTS: usize = 8;
/// So many may bring files.
const POSTS: usize = 8;

/// Everything a window needs to show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// What the others call this PC.
    pub name: String,
    /// The other devices of the account may connect.
    pub access: bool,
    /// Browsers too, see [`Host::allow_browsers`].
    pub browsers: bool,
    /// This PC can be reached from the internet.
    pub online: bool,
    /// The devices that see the screen now, in the order in which they came.
    pub connected: Vec<String>,
    /// The programs on this PC hear the microphone of this one of them in place of the own one.
    pub microphone: Option<String>,
}

/// Writes one line into the log file. Lines never contain addresses, keys, text or names.
#[derive(Clone)]
pub struct Log(Arc<dyn Fn(&str) + Send + Sync>);

impl Log {
    pub fn new(write: impl Fn(&str) + Send + Sync + 'static) -> Self {
        Self(Arc::new(write))
    }

    pub(crate) fn say(&self, line: &str) {
        (self.0)(line);
    }
}

/// A device that sees the screen.
struct Guest {
    /// No other connection had it. A device that comes back is another guest.
    number: u64,
    device: String,
    session: Session,
    task: JoinHandle<()>,
}

type Take = Arc<dyn Fn(Session, Writer, Reader) + Send + Sync>;
type Notice = Arc<dyn Fn(&str) + Send + Sync>;

/// The connections for files, or those for looking into folders. They have nothing to do with those that see the screen.
#[derive(Default)]
struct Posts {
    /// Whoever takes care of them. `None`: NodeDesk is starting or closing.
    take: Option<Take>,
    /// Hears about every device that asks for this PC, because files may wait for it here.
    notice: Option<Notice>,
    /// One for each device. Some of them may be over.
    open: Vec<(String, Session)>,
}

impl Posts {
    /// Nobody has time for another connection of this device.
    fn full(&mut self, device: &str) -> Option<End> {
        self.open.retain(|(_, session)| !session.over());
        let others = self.open.iter().filter(|(id, _)| id != device).count();
        (self.take.is_none() || others >= POSTS).then_some(End::Closing)
    }
}

struct Inner {
    link: Link,
    account: Account,
    desk: Arc<dyn Desk>,
    log: Log,
    helper: Helper,
    settings: Settings,
    /// Everybody who is served. Each task takes its guest off the list when it is over.
    guests: Mutex<Vec<Guest>>,
    /// Held by whoever comes in. The connection before of the same device has to be over first.
    entry: tokio::sync::Mutex<()>,
    /// Counts the guests.
    count: AtomicU64,
    /// Which of them the programs hear.
    floor: Floor,
    /// The last connections of these devices were ended here, so they must be asked for again.
    sent_away: Mutex<HashSet<String>>,
    /// The places for devices that are not in the list.
    strangers: Semaphore,
    online: Mutex<bool>,
    changed: Box<dyn Fn(Status) + Send + Sync>,
    /// Held while something is told, so that the newest is also the last to be heard.
    telling: Mutex<()>,
    posts: Mutex<Posts>,
    looks: Mutex<Posts>,
}

/// Cheap to clone.
#[derive(Clone)]
pub struct Host(Arc<Inner>);

/// A panic in one place must not take the whole app down with it.
fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Host {
    /// Starts to answer. `folder` holds the settings. `changed` is called with
    /// every new [`Status`] and must return quickly. Must be called inside the
    /// runtime.
    pub fn start(
        link: Link,
        folder: &Path,
        account: Account,
        desk: Arc<dyn Desk>,
        log: Log,
        changed: impl Fn(Status) + Send + Sync + 'static,
    ) -> Self {
        let changes = account.changes();
        let lines = log.clone();
        let host = Self(Arc::new(Inner {
            link,
            account,
            desk,
            log,
            helper: Helper::start(move |line| lines.say(line)),
            settings: Settings::open(&folder.join("devices.json")),
            guests: Mutex::default(),
            entry: tokio::sync::Mutex::default(),
            count: AtomicU64::new(0),
            floor: Floor::default(),
            sent_away: Mutex::default(),
            strangers: Semaphore::new(STRANGERS),
            online: Mutex::new(false),
            changed: Box::new(changed),
            telling: Mutex::default(),
            posts: Mutex::default(),
            looks: Mutex::default(),
        }));
        tokio::spawn(host.clone().doors());
        tokio::spawn(host.clone().follow(changes));
        tokio::spawn(host.clone().weather());
        host
    }

    pub fn status(&self) -> Status {
        let connected: Vec<_> = {
            let guests = hold(&self.0.guests);
            guests.iter().filter(|guest| !guest.session.over()).map(|guest| guest.device.clone()).collect()
        };
        Status {
            name: self.0.account.name(),
            access: self.0.settings.access(),
            browsers: self.0.settings.browsers(),
            online: *hold(&self.0.online),
            microphone: self.0.floor.heard().filter(|device| connected.contains(device)),
            connected,
        }
    }

    /// A browser is connected.
    fn has_visitor(&self) -> bool {
        hold(&self.0.guests).iter().any(|guest| !guest.session.over() && self.0.account.visitor(&guest.device).is_some())
    }

    fn tell(&self) {
        let _turn = hold(&self.0.telling);
        (self.0.changed)(self.status());
    }

    /// Keeps this PC on as long as somebody is here, and tells who that is.
    fn count(&self) {
        {
            let _turn = hold(&self.0.telling);
            let here = !hold(&self.0.guests).is_empty();
            self.0.desk.awake(self.0.settings.awake(), here);
        }
        self.tell();
    }

    /// Turns connections to this PC on or off. Off ends the running ones.
    pub fn allow(&self, on: bool) {
        self.0.settings.allow(on);
        self.check();
        self.tell();
    }

    /// Lets somebody in who signed in with a browser, or not any more. It is off at first. A browser has less rights
    /// than a device, and has to leave after an hour at most.
    pub fn allow_browsers(&self, on: bool) {
        self.0.settings.allow_browsers(on);
        self.check();
        self.tell();
    }

    /// Whoever takes care of files from now on. Before that, the door for files says [`End::Closing`]. `take` must
    /// return quickly. The device has proved who it is and may be here, but nothing that it said was read yet. Each
    /// connection has to be ended with [`Session::end`], because letting go of it is not enough.
    pub fn files_go_to(&self, take: impl Fn(Session, Writer, Reader) + Send + Sync + 'static) {
        hold(&self.0.posts).take = Some(Arc::new(take));
    }

    /// The same for devices that look into the folders of this PC. Before that, their door says [`End::Closing`].
    pub fn folders_go_to(&self, take: impl Fn(Session, Writer, Reader) + Send + Sync + 'static) {
        hold(&self.0.looks).take = Some(Arc::new(take));
    }

    /// Windows shows its lock screen, so nobody can see anything of this PC.
    pub fn locked(&self) -> bool {
        self.0.desk.locked()
    }

    /// Who hears which device has just asked whether this PC is there. A phone does that when its list is opened, and
    /// nothing else tells that it can be reached now. Only for devices of the account. `notice` must return quickly.
    pub fn asked_by(&self, notice: impl Fn(&str) + Send + Sync + 'static) {
        hold(&self.0.posts).notice = Some(Arc::new(notice));
    }

    /// Files are on their way in either direction, so this PC must not fall asleep.
    pub fn busy(&self, on: bool) {
        self.0.desk.busy(on);
    }

    /// Ends the connection of this device that sees the screen, or of all. They may connect again, but not by
    /// themselves. Their files go on.
    pub async fn end_session(&self, device: Option<&str>) {
        let leaving = self.say_goodbye(End::EndedThere, |guest| device.is_none_or(|device| guest.device == device));
        let _entry = self.0.entry.lock().await;
        finish(self.take_out(|guest| leaving.contains(&guest.number)), End::EndedThere).await;
    }

    /// Ends the connections of these guests without waiting for anything, and says who they were.
    fn say_goodbye(&self, why: End, which: impl Fn(&Guest) -> bool) -> Vec<u64> {
        let guests = hold(&self.0.guests);
        let leaving = guests.iter().filter(|guest| which(guest));
        let gone = |guest: &Guest| {
            if why == End::EndedThere {
                hold(&self.0.sent_away).insert(guest.device.clone());
            }
            guest.session.end(why);
            guest.number
        };
        leaving.map(gone).collect()
    }

    /// Takes these guests off the list. Whoever does that has to end them.
    fn take_out(&self, which: impl Fn(&Guest) -> bool) -> Vec<Guest> {
        hold(&self.0.guests).extract_if(.., |guest| which(guest)).collect()
    }

    /// Says goodbye before NodeDesk closes.
    pub async fn stop(&self) {
        for all in [&self.0.posts, &self.0.looks] {
            let all = std::mem::take(&mut *hold(all));
            for (_, session) in all.open {
                session.end(End::Closing);
            }
        }
        // Another program may hold the file for a moment. What was turned off must stay off after a restart.
        for _ in 0..5 {
            if self.0.settings.settle() {
                break;
            }
            sleep(Duration::from_millis(50)).await;
        }
        self.say_goodbye(End::Closing, |_| true);
        // Whoever is just coming in would stay otherwise.
        let _entry = self.0.entry.lock().await;
        finish(self.take_out(|_| true), End::Closing).await;
    }

    /// Ends the running connections whose devices must not be here any more. Waits for nothing.
    fn check(&self) {
        for all in [&self.0.posts, &self.0.looks] {
            hold(all).open.retain(|(device, session)| match self.objection(device) {
                Some(why) => {
                    session.end(why);
                    false
                }
                None => !session.over(),
            });
        }
        for guest in hold(&self.0.guests).iter().filter(|guest| !guest.session.over()) {
            if let Some(why) = self.objection(&guest.device) {
                guest.session.end(why);
            }
        }
    }

    /// Whoever is gone from the account has to leave at once.
    async fn follow(self, mut changes: watch::Receiver<()>) {
        while changes.changed().await.is_ok() {
            if self.0.account.status().state != State::In {
                self.0.helper.forget();
            }
            self.check();
            self.tell();
        }
    }

    /// Keeps track of the internet connection and of the disk.
    async fn weather(self) {
        let (mut unsaved, mut looked) = (false, Instant::now());
        loop {
            let before = std::mem::replace(&mut unsaved, !self.0.settings.settle());
            if unsaved && !before {
                self.0.log.say("The settings cannot be saved");
            } else if before && !unsaved {
                // Perhaps they could be read only now.
                self.check();
                self.keep_awake(self.keeps_awake());
            }
            // The time of a browser may be over, or somebody took its entry away.
            self.check();
            if looked.elapsed() > VISITED && self.has_visitor() {
                looked = Instant::now();
                self.0.account.refresh();
            }
            let online = self.0.link.has_internet();
            let before = std::mem::replace(&mut *hold(&self.0.online), online);
            if before != online {
                self.0.log.say(if online { "Online" } else { "Offline" });
                if online {
                    self.0.account.refresh();
                }
                self.tell();
            }
            sleep(Duration::from_secs(if online { 5 } else { 1 })).await;
        }
    }

    /// Answers everybody at the door.
    async fn doors(self) {
        // Whoever is taken off this list has to leave, unless the door was opened already.
        let mut coming = VecDeque::new();
        while let Some(arrival) = self.0.link.accept().await {
            let (stay, leave) = oneshot::channel::<()>();
            let host = self.clone();
            tokio::spawn(async move {
                let knock = tokio::select! {
                    knock = arrival.knock() => knock,
                    _ = leave => None,
                };
                if let Some(knock) = knock {
                    host.answer(knock).await;
                }
            });
            coming.push_back(stay);
            if coming.len() > CROWD {
                coming.pop_front();
            }
        }
    }

    /// Why this device must stay outside, if there is a reason.
    fn objection(&self, device: &str) -> Option<End> {
        let (account, settings) = (&self.0.account, &self.0.settings);
        let may = if account.knows(device) {
            settings.access()
        } else if account.visitor(device).is_some() {
            settings.browsers()
        } else {
            return Some(End::Removed);
        };
        (!may).then_some(End::Off)
    }

    fn is_browser(&self, device: &str) -> bool {
        !self.0.account.knows(device)
    }

    /// The same for one that is at the door. Only a device that is not in the list has to wait.
    async fn judge(&self, knock: &Knock) -> Option<End> {
        let (account, device) = (&self.0.account, knock.id());
        if !account.knows(&device) && account.visitor(&device).is_none() {
            // Too many strangers are in the way of each other, but of nobody else.
            let Ok(_place) = self.0.strangers.try_acquire() else { return Some(End::Closing) };
            // It may have signed in just now.
            let search = account.finds(&device);
            if knock.only_asks() {
                timeout(ANSWER, search).await.ok();
            } else {
                search.await;
            }
        } else if !knock.only_asks() {
            // It gets in with the list of before, and has to leave if it is gone from the new one.
            account.refresh();
        }
        self.objection(&device)
    }

    /// Why a device that nobody asked to come back must stay outside, if there is a reason.
    fn unasked(&self, device: &str) -> Option<End> {
        if hold(&self.0.sent_away).contains(device) {
            Some(End::EndedThere)
        } else if self.others(device).len() >= GUESTS {
            Some(End::Replaced)
        } else {
            None
        }
    }

    /// The numbers of all guests but this device. The one that is here for the longest time comes first.
    fn others(&self, device: &str) -> Vec<u64> {
        let guests = hold(&self.0.guests);
        guests.iter().filter(|guest| guest.device != device && !guest.session.over()).map(|guest| guest.number).collect()
    }

    async fn answer(self, knock: Knock) {
        let device = knock.id();
        // Until the settings are read, connections only seem to be on. Whoever hears this comes again by itself.
        let known = self.0.settings.is_read();
        // Without its list this PC does not know its devices, and "removed" would end a delivery for good.
        if !known || (knock.brings_files() || knock.looks()) && !self.0.account.is_read() {
            return knock.end(End::Closing);
        }
        // Decided before anything the device says is read.
        let objection = self.judge(&knock).await;
        if knock.only_asks() {
            let notice = hold(&self.0.posts).notice.clone();
            if let Some(notice) = notice.filter(|_| self.0.account.knows(&device)) {
                notice(&device);
            }
            return knock.end(objection.unwrap_or(End::Closed));
        }
        // A browser sees and controls this PC, and that is all.
        let more = knock.asks_to_wake() || knock.brings_files() || knock.looks();
        if objection.is_none() && more && self.is_browser(&device) {
            return knock.end(End::Off);
        }
        if knock.asks_to_wake() {
            if let (None, Some(cards)) = (objection, knock.cards().await) {
                self.0.log.say("Calls a PC that is asleep, because another device wants to connect to it");
                self.0.link.wake(&cards).await;
            }
            return knock.end(objection.unwrap_or(End::Closed));
        }
        if knock.brings_files() {
            return self.take_in(knock, objection, &self.0.posts).await;
        }
        if knock.looks() {
            return self.take_in(knock, objection, &self.0.looks).await;
        }
        if let Some(why) = objection {
            if why != End::Closing {
                self.0.log.say(&format!("Refused a device: {why:?}"));
            }
            return knock.end(why);
        }
        let Ok((session, out, mut inn)) = knock.welcome().await else { return };
        let hello = match serve::greeting(&mut inn, self.is_browser(&device)).await {
            Ok(hello) => hello,
            Err(why) => return session.end(why),
        };
        // One after the other, because the same device has to be gone before it comes back.
        let _entry = self.0.entry.lock().await;
        let refused = |why| {
            self.0.log.say(&format!("Refused a device: {why:?}"));
            session.end(why);
        };
        if let Some(why) = self.unasked(&device).filter(|_| hello.again) {
            return refused(why);
        }
        // The newest wins, which also covers a device that comes back before its lost connection was noticed.
        let others = self.others(&device);
        let many = (others.len() + 1).saturating_sub(GUESTS);
        let too_many = &others[..many];
        let leaving = self.take_out(|guest| guest.device == device || too_many.contains(&guest.number));
        finish(leaving, End::Replaced).await;
        {
            // The last look and the place in the list belong together. A device that is removed in between would stay.
            let mut guests = hold(&self.0.guests);
            if let Some(why) = self.objection(&device) {
                return refused(why);
            }
            hold(&self.0.sent_away).remove(&device);
            let number = self.0.count.fetch_add(1, Relaxed) + 1;
            let (id, line) = (device.clone(), session.clone());
            let task = tokio::spawn(self.clone().serve(number, id, line, hello, (out, inn)));
            guests.push(Guest { number, device, session, task });
        }
        self.count();
    }

    /// From the greeting of a device until it is gone.
    async fn serve(self, number: u64, device: String, session: Session, hello: serve::Greeting, ways: (Writer, Reader)) {
        let (again, kind) = (if hello.again { " again" } else { "" }, if hello.browser { "a browser" } else if hello.phone { "a phone" } else { "a PC" });
        self.0.log.say(&format!("Connected{again}: {kind}"));
        let (host, id) = (self.clone(), device.clone());
        // Saving takes a moment that the first picture should not wait for.
        tokio::task::spawn_blocking(move || host.0.account.used(&id));
        let Inner { desk, log, helper, account, floor, link, .. } = &*self.0;
        let listener = self.clone();
        let mouth = floor.mouth(number, &device, move || listener.tell());
        let door = hold(&self.0.posts).take.is_some();
        serve::serve(desk, log, helper, &account.name(), door, &session, link, hello, ways, mouth).await;
        session.end(End::Closed);
        let (sent, lost) = session.losses();
        self.0.log.say(&format!("Packets sent: {sent}, lost on the way: {lost}"));
        self.0.log.say(&format!("Disconnected: {}", session.fate()));
        hold(&self.0.guests).retain(|guest| guest.number != number);
        self.count();
    }

    /// Lets in a device that brings files or looks into folders. Whoever sees the screen does not notice. `all`: the
    /// others at the same door.
    async fn take_in(&self, knock: Knock, objection: Option<End>, all: &Mutex<Posts>) {
        let device = knock.id();
        let refused = |why| {
            if why != End::Closing {
                self.0.log.say(&format!("Files: refused a device: {why:?}"));
            }
        };
        if let Some(why) = objection.or_else(|| hold(all).full(&device)) {
            refused(why);
            return knock.end(why);
        }
        // One that says nothing gets no place, and has to leave after ten seconds.
        let Ok((session, out, inn)) = knock.welcome().await else { return };
        let answer = {
            // The last look and the place in the list belong together. A device that is removed in between would stay.
            let mut posts = hold(all);
            match (self.objection(&device).or_else(|| posts.full(&device)), posts.take.clone()) {
                (None, Some(take)) => {
                    // The old one is often lost already, and only this side has not noticed.
                    for (_, old) in posts.open.extract_if(.., |(id, _)| *id == device) {
                        old.end(End::Replaced);
                    }
                    posts.open.push((device, session.clone()));
                    Ok(take)
                }
                (why, _) => Err(why.unwrap_or(End::Closing)),
            }
        };
        match answer {
            Ok(take) => take(session, out, inn),
            Err(why) => {
                refused(why);
                session.end(why);
            }
        }
    }

    /// Keep this PC awake all the time, not only while someone is connected.
    pub fn keep_awake(&self, on: bool) {
        self.0.settings.keep_awake(on);
        self.count();
    }

    pub fn keeps_awake(&self) -> bool {
        self.0.settings.awake()
    }

    /// Lets the devices that control this PC give orders to an AI, or not any more. It is off at first.
    pub fn help(&self, service: Option<Service>) {
        self.0.helper.set(service);
    }
}

/// Ends these connections and waits until every key is released and the screen is free.
async fn finish(leaving: Vec<Guest>, why: End) {
    for guest in &leaving {
        guest.session.end(why);
    }
    for guest in leaving {
        timeout(Duration::from_secs(5), guest.task).await.ok();
    }
}
