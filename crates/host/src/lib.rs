//! Lets the other devices of the account see and control this PC.
//!
//! [`Host`] decides who gets in, one device at a time. Everything about the PC
//! itself is behind [`desk::Desk`].

mod delay;
pub mod desk;
mod files;
mod hands;
mod late;
mod place;
mod serve;
mod settings;
mod show;
mod voice;

pub use nodedesk_helper as helper;

use desk::Desk;
use helper::{Helper, Service};
use nodedesk_account::{Account, State};
use nodedesk_link::{Knock, Link, Session};
use nodedesk_wire::End;
use serde::Serialize;
use settings::Settings;
use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::sync::{oneshot, watch, Semaphore};
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};

/// So many may be on their way to the door at the same time. When more come,
/// the first of them have to give up.
const CROWD: usize = 500;
/// So many devices that are not in the list may wait at the same time.
const STRANGERS: usize = 8;
/// How long one of them waits for an answer if it only asks. It gives up after six seconds.
const ANSWER: Duration = Duration::from_secs(4);

/// Everything a window needs to show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// What the others call this PC.
    pub name: String,
    /// The other devices of the account may connect.
    pub access: bool,
    /// This PC can be reached from the internet.
    pub online: bool,
    /// The device that is connected now.
    pub connected: Option<String>,
    /// The programs on this PC hear the microphone of that device in place of the own one.
    pub microphone: bool,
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

struct Current {
    device: String,
    session: Session,
    task: JoinHandle<()>,
}

struct Inner {
    link: Link,
    account: Account,
    desk: Arc<dyn Desk>,
    log: Log,
    helper: Helper,
    settings: Settings,
    connected: Mutex<Option<String>>,
    microphone: AtomicBool,
    /// The last connection of this device was ended here, so it must be asked for again.
    sent_away: Mutex<Option<String>>,
    /// The places for devices that are not in the list.
    strangers: Semaphore,
    online: Mutex<bool>,
    changed: Box<dyn Fn(Status) + Send + Sync>,
    current: tokio::sync::Mutex<Option<Current>>,
    /// Counts the connections, so that one that takes long to end does not
    /// undo what the next one did.
    turn: AtomicU64,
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
            connected: Mutex::new(None),
            microphone: AtomicBool::new(false),
            sent_away: Mutex::new(None),
            strangers: Semaphore::new(STRANGERS),
            online: Mutex::new(false),
            changed: Box::new(changed),
            current: tokio::sync::Mutex::new(None),
            turn: AtomicU64::new(0),
        }));
        tokio::spawn(host.clone().doors());
        tokio::spawn(host.clone().follow(changes));
        tokio::spawn(host.clone().weather());
        host
    }

    pub fn status(&self) -> Status {
        Status {
            name: self.0.account.name(),
            access: self.0.settings.access(),
            online: *hold(&self.0.online),
            connected: hold(&self.0.connected).clone(),
            microphone: self.0.microphone.load(Relaxed),
        }
    }

    fn tell(&self) {
        (self.0.changed)(self.status());
    }

    /// Turns connections to this PC on or off. Off ends the running one.
    pub async fn allow(&self, on: bool) {
        self.0.settings.allow(on);
        self.check().await;
        self.tell();
    }

    /// Ends the running connection. The device may connect again, but not by itself.
    pub async fn end_session(&self) {
        *hold(&self.0.sent_away) = hold(&self.0.connected).clone();
        self.end(End::EndedThere).await;
    }

    /// Says goodbye before NodeDesk closes.
    pub async fn stop(&self) {
        // Another program may hold the file for a moment. What was turned off must stay off after a restart.
        for _ in 0..5 {
            if self.0.settings.settle() {
                break;
            }
            sleep(Duration::from_millis(50)).await;
        }
        self.end(End::Closing).await;
    }

    async fn end(&self, why: End) {
        let mut current = self.0.current.lock().await;
        if let Some(old) = current.take() {
            finish(old, why).await;
        }
    }

    /// Ends the running connection if its device must not be here any more.
    async fn check(&self) {
        let mut current = self.0.current.lock().await;
        let Some(why) = current.as_ref().and_then(|c| self.objection(&c.device)) else { return };
        if let Some(old) = current.take() {
            finish(old, why).await;
        }
    }

    /// Whoever is gone from the account has to leave at once.
    async fn follow(self, mut changes: watch::Receiver<()>) {
        while changes.changed().await.is_ok() {
            if self.0.account.status().state != State::In {
                self.0.helper.forget();
            }
            self.check().await;
            self.tell();
        }
    }

    /// Keeps track of the internet connection and of the disk.
    async fn weather(self) {
        let mut unsaved = false;
        loop {
            let before = std::mem::replace(&mut unsaved, !self.0.settings.settle());
            if unsaved && !before {
                self.0.log.say("The settings cannot be saved");
            } else if before && !unsaved {
                // Perhaps they could be read only now.
                self.check().await;
                self.keep_awake(self.keeps_awake());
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
        if !self.0.account.knows(device) {
            Some(End::Removed)
        } else if !self.0.settings.access() {
            Some(End::Off)
        } else {
            None
        }
    }

    /// The same for one that is at the door. Only a device that is not in the list has to wait.
    async fn judge(&self, knock: &Knock) -> Option<End> {
        let (account, device) = (&self.0.account, knock.id());
        if !account.knows(&device) {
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
    fn unasked(&self, device: &str, running: Option<&str>) -> Option<End> {
        if hold(&self.0.sent_away).as_deref() == Some(device) {
            Some(End::EndedThere)
        } else if running.is_some_and(|other| other != device) {
            Some(End::Replaced)
        } else {
            None
        }
    }

    async fn answer(self, knock: Knock) {
        let device = knock.id();
        // Decided before anything the device says is read.
        let objection = self.judge(&knock).await;
        if knock.only_asks() {
            return knock.end(objection.unwrap_or(End::Closed));
        }
        if let Some(why) = objection {
            if why != End::Closing {
                self.0.log.say(&format!("Refused a device: {why:?}"));
            }
            return knock.end(why);
        }
        let Ok((session, out, mut inn)) = knock.welcome().await else { return };
        let hello = match serve::greeting(&mut inn).await {
            Ok(hello) => hello,
            Err(why) => return session.end(why),
        };
        let mut current = self.0.current.lock().await;
        // Things may have changed while it waited for its turn.
        let mut objection = self.objection(&device);
        if hello.again {
            let running = current.as_ref().filter(|c| !c.session.over()).map(|c| c.device.as_str());
            objection = objection.or(self.unasked(&device, running));
        }
        if let Some(why) = objection {
            self.0.log.say(&format!("Refused a device: {why:?}"));
            return session.end(why);
        }
        hold(&self.0.sent_away).take();
        // One device at a time. The newest wins, which also covers a device
        // that comes back before its lost connection was noticed.
        if let Some(old) = current.take() {
            finish(old, End::Replaced).await;
        }
        let turn = self.0.turn.fetch_add(1, Relaxed) + 1;
        let (host, id, line, again) = (self.clone(), device.clone(), session.clone(), hello.again);
        let task = tokio::spawn(async move {
            host.0.desk.awake(host.0.settings.awake(), true);
            *hold(&host.0.connected) = Some(id.clone());
            host.0.log.say(if again { "Connected again" } else { "Connected" });
            host.tell();
            let known = host.clone();
            // Saving takes a moment that the first picture should not wait for.
            tokio::task::spawn_blocking(move || known.0.account.used(&id));
            let Inner { desk, log, helper, account, .. } = &*host.0;
            let listener = host.clone();
            let heard = move |yes| {
                if listener.0.turn.load(Relaxed) == turn {
                    listener.0.microphone.store(yes, Relaxed);
                    listener.tell();
                }
            };
            serve::serve(desk, log, helper, &account.name(), &line, hello, (out, inn), heard).await;
            line.end(End::Closed);
            host.0.log.say(&format!("Disconnected: {}", line.fate()));
            if host.0.turn.load(Relaxed) == turn {
                host.0.desk.awake(host.0.settings.awake(), false);
                *hold(&host.0.connected) = None;
                host.0.microphone.store(false, Relaxed);
                host.tell();
            }
        });
        *current = Some(Current { device, session, task });
    }

    /// Keep this PC awake all the time, not only while someone is connected.
    pub fn keep_awake(&self, on: bool) {
        self.0.settings.keep_awake(on);
        self.0.desk.awake(on, hold(&self.0.connected).is_some());
        self.tell();
    }

    pub fn keeps_awake(&self) -> bool {
        self.0.settings.awake()
    }

    /// Lets the devices that control this PC give orders to an AI, or not any more. It is off at first.
    pub fn help(&self, service: Option<Service>) {
        self.0.helper.set(service);
    }
}

/// Ends a connection and waits until every key is released and the screen is free.
async fn finish(old: Current, why: End) {
    old.session.end(why);
    timeout(Duration::from_secs(5), old.task).await.ok();
}
