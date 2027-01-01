//! Which devices belong to one person: all that are signed in with the same Google account.
//!
//! There is no server of NodeDesk. The list is in a hidden folder of the account that only NodeDesk can
//! see, with one empty file for each device. "Signing in" in docs/one-app.md has the rules.

mod browser;
mod google;
mod http;
mod list;
mod shared;
#[cfg(feature = "pretend")]
pub mod pretend;

pub use browser::{Browser, Client, Safe};
pub use google::{web, Google};
pub use list::Visitor;

use data_encoding::HEXLOWER;
use google::{File, Trouble, Web};
use list::{describe, Leaving, Saved};
use nodedesk_wire::store::Store;
use ring::digest::{digest, SHA256};
use shared::Shared;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::runtime::Handle;
use tokio::sync::{watch, Mutex as Turn, Notify};
use tokio::task::AbortHandle;
use tokio::time::{sleep, sleep_until, timeout, timeout_at, Instant};

/// How often the list is read while somebody looks at it.
const SEEN: Duration = Duration::from_secs(15);
/// How often a PC reads it otherwise, because it has to know who may connect.
const UNSEEN: Duration = Duration::from_secs(300);
/// Never more often than this, whoever asks.
const APART: Duration = Duration::from_secs(3);
/// The longest wait for the entry of a device that nobody knows yet. It gives up after ten seconds.
const NEWCOMER: Duration = Duration::from_secs(8);
/// The longest time for leaving the account at Google. Whoever signs in again meanwhile waits for it.
const LEAVE: Duration = Duration::from_secs(10);
/// A browser that was over for so long is surely over, also if the clock of this device is a little wrong.
const OVER: u64 = 24 * 60 * 60;
/// Strangers can make this device read the list so many times in so long.
const STRANGERS: (usize, Duration) = (20, Duration::from_secs(600));

/// In seconds since 1970.
fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs())
}

type Log = Box<dyn Fn(&str) + Send + Sync>;
pub type Wait<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// What this device says about itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Me {
    /// The public half of its permanent key.
    pub id: String,
    pub name: String,
    /// `windows` or `android`.
    pub platform: String,
    pub version: String,
    /// Stays the same when NodeDesk is installed again, so that the old entry can go.
    pub machine: String,
}

impl Me {
    /// Makes a machine out of anything that is always the same on it. Nobody can tell from it what that was.
    pub fn machine(anything: &str) -> String {
        HEXLOWER.encode(digest(&SHA256, anything.as_bytes()).as_ref().split_at(16).0)
    }
}

/// Another device of the account.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub name: String,
    pub platform: String,
    /// When this device was last connected to it, in seconds since 1970.
    #[serde(default)]
    pub used: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Out,
    /// The person is asked at the moment.
    Opening,
    In,
}

/// Why this device is not signed in, or why the last look at the list did not work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Problem {
    /// Google does not answer.
    NoInternet,
    /// The person did not allow it.
    Cancelled,
    /// Google wants the person to sign in again.
    Ended,
    /// Somebody removed this device from the list.
    Removed,
    /// This copy of NodeDesk or this phone cannot sign in at all.
    Unavailable,
    /// The Google account has no space left.
    Full,
    /// This device is signed out, but Google has not heard of it. It is still in the list of the others.
    Leaving,
    /// The log says more.
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub state: State,
    pub email: Option<String>,
    pub problem: Option<Problem>,
}

/// Lets this device into the account of the person.
pub trait Tokens: Send + Sync + 'static {
    /// A token that counts now, for the account with this address or, while that is not known, for the one that
    /// the person has just allowed. `refused` is one that Google did not accept any more, so it must not come
    /// again. [`Problem::Ended`] means that only the person can help, and signs this device out.
    fn token<'a>(&'a self, email: Option<&'a str>, refused: Option<&'a str>) -> Wait<'a, Result<String, Problem>>;

    /// This device leaves the account. The other devices must stay signed in.
    fn forget(&self);
}

/// The account that this device is signed in to, and the devices in it. Cheap to clone.
#[derive(Clone)]
pub struct Account {
    inner: Arc<Inner>,
    _life: Arc<Life>,
}

/// Ends the regular looks at the list with the last [`Account`].
struct Life(AbortHandle);

impl Drop for Life {
    fn drop(&mut self) {
        self.0.abort();
    }
}

struct Inner {
    me: Me,
    web: Web,
    tokens: Arc<dyn Tokens>,
    saved: Store<Saved>,
    /// The settings of the person.
    shared: Store<Shared>,
    moment: Mutex<Moment>,
    /// Held while something at Google is read and changed, so that nothing comes in between.
    turn: Turn<()>,
    changed: watch::Sender<()>,
    /// The looks at the list that are over.
    looks: watch::Sender<usize>,
    seen: watch::Sender<bool>,
    /// Told when the person does not want to rename or remove a device after all.
    stops: watch::Sender<()>,
    wanted: Notify,
    knocked: Notify,
    runtime: Handle,
    log: Log,
}

/// What is not saved.
#[derive(Default)]
struct Moment {
    /// Signing in, while it waits for the person or for Google.
    asking: Option<AbortHandle>,
    /// Counts what the person did about signing in and out. Only the last thing counts.
    turns: u64,
    problem: Option<Problem>,
    /// Google did not answer while this device was leaving the account.
    late: bool,
    newcomers: Vec<Device>,
    /// Files that were deleted here. Google may still show them for a moment.
    gone: Vec<String>,
    /// The files with settings that the last look has found, until somebody has read them.
    settings: Option<Vec<File>>,
}

impl Account {
    /// Must be called inside a runtime. Works without a network: the last list is saved in `folder`.
    pub fn open(
        folder: &Path, me: Me, google: Google, tokens: Arc<dyn Tokens>, log: impl Fn(&str) + Send + Sync + 'static,
    ) -> Self {
        let inner = Arc::new(Inner {
            me,
            web: Web::new(google),
            tokens,
            saved: Store::open(&folder.join("account.json")),
            shared: Store::open(&folder.join("shared.json")),
            moment: Mutex::default(),
            turn: Turn::new(()),
            changed: watch::Sender::new(()),
            looks: watch::Sender::new(0),
            seen: watch::Sender::new(false),
            stops: watch::Sender::new(()),
            wanted: Notify::new(),
            knocked: Notify::new(),
            runtime: Handle::current(),
            log: Box::new(log),
        });
        let leaving = inner.leaving().is_some();
        inner.moment().late = leaving;
        if inner.signed_in() || leaving {
            inner.wanted.notify_one();
        } else if inner.saved.is_read() {
            // Signing out may have been cut off.
            inner.tokens.forget();
        }
        let life = tokio::spawn(keep_up(inner.clone())).abort_handle();
        Self { inner, _life: Arc::new(Life(life)) }
    }

    pub fn me(&self) -> &Me {
        &self.inner.me
    }

    /// What the others call this device.
    pub fn name(&self) -> String {
        self.inner.saved.read().called.clone().unwrap_or_else(|| self.inner.me.name.clone())
    }

    pub fn status(&self) -> Status {
        let moment = self.inner.moment();
        let saved = self.inner.saved.read();
        let state = match (&moment.asking, saved.signed_in) {
            (Some(_), _) => State::Opening,
            (None, true) => State::In,
            (None, false) => State::Out,
        };
        let problem = match moment.problem {
            // More important than that the person did not want to sign in again.
            None | Some(Problem::Cancelled) if state == State::Out && moment.late && saved.leaving.is_some() => {
                Some(Problem::Leaving)
            }
            other => other,
        };
        Status { state, email: saved.email.clone(), problem }
    }

    /// False as long as another program holds the saved list since the start. Until then nobody can tell whether
    /// this device is signed in, and it seems not to be. [`Account::changes`] tells when that is over.
    pub fn is_read(&self) -> bool {
        self.inner.saved.is_read()
    }

    /// The other devices, last used first.
    pub fn devices(&self) -> Vec<Device> {
        self.inner.saved.read().devices.clone()
    }

    /// The devices that were added since the last call.
    pub fn newcomers(&self) -> Vec<Device> {
        std::mem::take(&mut self.inner.moment().newcomers)
    }

    /// True if this device is signed in and the other one was in the last list.
    pub fn knows(&self, id: &str) -> bool {
        self.inner.knows(id)
    }

    /// The browsers that somebody has signed in with and whose time is not over.
    pub fn visitors(&self) -> Vec<Visitor> {
        let (saved, now) = (self.inner.saved.read(), now());
        saved.visitors.iter().filter(|visitor| saved.signed_in && visitor.counts(now)).cloned().collect()
    }

    /// The browser with this key, if somebody has signed in with it and its time is not over.
    pub fn visitor(&self, id: &str) -> Option<Visitor> {
        self.visitors().into_iter().find(|visitor| visitor.id == id)
    }

    /// The same as [`Self::knows`] for a device or a browser that may have signed in just now. Asks Google and takes up to eight seconds.
    pub async fn finds(&self, id: &str) -> bool {
        let begin = Instant::now();
        let mut looks = self.inner.looks.subscribe();
        for pause in [0, 2, 5] {
            sleep_until(begin + Duration::from_secs(pause)).await;
            if self.knows(id) || self.visitor(id).is_some() || !self.inner.signed_in() {
                break;
            }
            self.inner.knocked.notify_one();
            timeout_at(begin + NEWCOMER, looks.changed()).await.ok();
        }
        self.knows(id) || self.visitor(id).is_some()
    }

    /// Tells after every change of the status, the name, the devices or the settings.
    pub fn changes(&self) -> watch::Receiver<()> {
        self.inner.changed.subscribe()
    }

    /// Reads the list again soon, for example because the network is back.
    pub fn refresh(&self) {
        self.inner.wanted.notify_one();
    }

    /// Somebody looks at the list, or does not any more.
    pub fn watched(&self, yes: bool) {
        if self.inner.seen.send_replace(yes) != yes && yes {
            self.refresh();
        }
    }

    /// This device is connected to the other one now.
    pub fn used(&self, id: &str) {
        let now = now();
        self.inner.saved.change(|saved| {
            if let Some(at) = saved.devices.iter().position(|device| device.id == id) {
                let device = saved.devices.remove(at);
                saved.devices.insert(0, Device { used: Some(now), ..device });
            }
        });
        self.inner.tell();
    }

    /// `ask` gets the permission of the person first, for example [`Browser::ask`]. It ends when
    /// [`Account::status`] says something else than [`State::Opening`]. A second call ends the first.
    /// Does nothing if this device is signed in.
    pub fn sign_in(&self, ask: impl Future<Output = Result<(), Problem>> + Send + 'static) {
        let inner = &self.inner;
        let mut moment = inner.moment();
        if inner.signed_in() {
            return;
        }
        moment.turns += 1;
        moment.problem = None;
        let (this, turn) = (inner.clone(), moment.turns);
        let task = inner.runtime.spawn(async move { this.enter(ask, turn).await });
        if let Some(before) = moment.asking.replace(task.abort_handle()) {
            before.abort();
        }
        drop(moment);
        inner.tell();
    }

    /// The person does not want to sign in after all. Takes effect at once, the rest is as with
    /// [`Account::sign_out`].
    pub fn cancel(&self) {
        let mut moment = self.inner.moment();
        let Some(asking) = moment.asking.take() else { return };
        asking.abort();
        moment.turns += 1;
        self.inner.saved.change(|saved| {
            // If this is still there, the person has not allowed anything new.
            saved.leaving.get_or_insert_with(|| Leaving { cut_off: true, ..Leaving::default() });
        });
        drop(moment);
        self.inner.tell();
        self.leave();
    }

    /// Takes effect at once. The entry at Google is deleted in the background. If Google does not answer within ten
    /// seconds, the status says [`Problem::Leaving`], and this device tries again until it is gone.
    pub fn sign_out(&self) {
        let inner = &self.inner;
        let mut moment = inner.moment();
        let asking = moment.asking.take();
        if let Some(asking) = &asking {
            asking.abort();
        }
        moment.turns += 1;
        inner.clear(&mut moment, None, |before| {
            let new = Leaving { email: before.email, own: before.own, cut_off: asking.is_some() };
            Some(before.leaving.unwrap_or(new))
        });
        drop(moment);
        inner.say("Signed out");
        inner.tell();
        self.leave();
    }

    fn leave(&self) {
        let inner = self.inner.clone();
        self.inner.runtime.spawn(async move {
            let _turn = inner.turn.lock().await;
            // Somebody was quicker and needs the entry.
            if !inner.signed_in() && !inner.finish_leaving().await {
                inner.wanted.notify_one();
            }
        });
    }

    /// Gives a device another name for everybody. Without a name it gets its own back.
    pub fn rename(&self, id: &str, name: &str) -> Wait<'static, Result<(), Problem>> {
        let (inner, id, name) = (self.inner.clone(), id.to_string(), list::tidy(name));
        self.unless_stopped(async move {
            let called = if name.is_empty() { Value::Null } else { name.as_str().into() };
            inner.change(&id, &called, &name).await
        })
    }

    /// Signs a device out from here. It notices by itself.
    pub fn remove(&self, id: &str) -> Wait<'static, Result<(), Problem>> {
        if id == self.inner.me.id {
            self.sign_out();
            return Box::pin(std::future::ready(Ok(())));
        }
        let (inner, id) = (self.inner.clone(), id.to_string());
        self.unless_stopped(async move { inner.delete(&id).await })
    }

    /// Ends every [`Account::rename`] and [`Account::remove`] that is not finished with [`Problem::Cancelled`].
    /// What Google has not heard by then does not happen. If it has, the list shows it soon.
    pub fn stop_changes(&self) {
        self.inner.stops.send_replace(());
    }

    fn unless_stopped(
        &self, change: impl Future<Output = Result<(), Problem>> + Send + 'static,
    ) -> Wait<'static, Result<(), Problem>> {
        // From now on, and not only once somebody waits for it.
        let (inner, mut stops) = (self.inner.clone(), self.inner.stops.subscribe());
        Box::pin(async move {
            tokio::select! {
                biased;
                _ = stops.changed() => {
                    inner.wanted.notify_one();
                    Err(Problem::Cancelled)
                }
                done = change => done,
            }
        })
    }
}

impl Inner {
    fn moment(&self) -> MutexGuard<'_, Moment> {
        self.moment.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn signed_in(&self) -> bool {
        self.saved.read().signed_in
    }

    fn leaving(&self) -> Option<Leaving> {
        self.saved.read().leaving.clone()
    }

    fn knows(&self, id: &str) -> bool {
        let saved = self.saved.read();
        saved.signed_in && saved.devices.iter().any(|device| device.id == id)
    }

    fn tell(&self) {
        self.changed.send_replace(());
    }

    fn say(&self, line: &str) {
        (self.log)(line);
    }

    /// Asks Google with a token, and once more with a fresh one if it does not count any more.
    async fn ask<T, F>(&self, request: impl Fn(String) -> F) -> Result<T, Problem>
    where
        F: Future<Output = Result<T, Trouble>>,
    {
        let email = self.saved.read().email.clone();
        self.ask_as(email.as_deref(), request).await
    }

    async fn ask_as<T, F>(&self, email: Option<&str>, request: impl Fn(String) -> F) -> Result<T, Problem>
    where
        F: Future<Output = Result<T, Trouble>>,
    {
        let token = self.tokens.token(email, None).await?;
        let mut answer = request(token.clone()).await;
        if let Err(Trouble::Token) = answer {
            answer = request(self.tokens.token(email, Some(&token)).await?).await;
        }
        answer.map_err(|trouble| self.trouble(&trouble))
    }

    fn trouble(&self, trouble: &Trouble) -> Problem {
        // A device without a network would fill the log.
        if self.moment().problem != Some(trouble.problem()) {
            self.say(&format!("Google: {trouble:?}"));
        }
        trouble.problem()
    }

    async fn files(&self) -> Result<Vec<File>, Problem> {
        let mut files = self.ask(|token| async move { self.web.list(&token).await }).await?;
        let gone = self.moment().gone.clone();
        files.retain(|file| !gone.contains(&file.id));
        Ok(files)
    }

    async fn drop_file(&self, file: &str) -> Result<(), Problem> {
        self.ask(|token| async move { self.web.delete(&token, file).await }).await?;
        self.moment().gone.push(file.to_string());
        Ok(())
    }

    /// Deletes what is left at Google and only then lets go of the permission. False if it has to be tried again.
    /// To be called while this device is signed out.
    async fn finish_leaving(&self) -> bool {
        let Some(leaving) = self.leaving() else { return true };
        let turns = self.moment().turns;
        let done = timeout(LEAVE, self.delete_own(&leaving)).await.unwrap_or(Err(Problem::NoInternet));
        let mut moment = self.moment();
        // Without the permission there is nothing that this device could still do.
        let over = matches!(done, Ok(()) | Err(Problem::Ended | Problem::Unavailable));
        let told = moment.late != !over;
        moment.late = !over;
        if over {
            self.saved.change(|saved| saved.leaving = None);
            // Whoever waits to sign in again gets a new one.
            if moment.turns == turns {
                self.tokens.forget();
            }
        }
        drop(moment);
        if told {
            self.say(if over { "Gone from the account" } else { "Still in the account, because Google does not answer" });
            self.tell();
        }
        over
    }

    /// Deletes the entry of this device in the account that it has left.
    async fn delete_own(&self, leaving: &Leaving) -> Result<(), Problem> {
        let mut own: Vec<_> = leaving.own.iter().cloned().collect();
        if leaving.cut_off {
            let files = self.files().await?;
            own.extend(files.into_iter().filter(|file| file.device() == Some(self.me.id.as_str())).map(|file| file.id));
        }
        for own in own {
            let file = &own;
            self.ask_as(leaving.email.as_deref(), |token| async move { self.web.delete(&token, file).await }).await?;
            // Google may still show it to somebody who signs in again at once.
            self.moment().gone.push(own);
        }
        Ok(())
    }

    async fn enter(&self, ask: impl Future<Output = Result<(), Problem>>, turn: u64) {
        let _turn = self.turn.lock().await;
        // The new permission takes the place of the old one, so this is the last chance.
        self.finish_leaving().await;
        let done = match ask.await {
            Ok(()) => {
                self.saved.change(|saved| saved.leaving = None);
                self.join().await
            }
            Err(problem) => Err(problem),
        };
        let mut moment = self.moment();
        // The person may have cancelled at this very moment.
        if moment.turns != turn {
            return;
        }
        moment.asking = None;
        moment.problem = done.as_ref().err().copied();
        let signed_in = done.map(|saved| self.saved.change(|before| *before = saved)).is_ok();
        drop(moment);
        if signed_in {
            self.wanted.notify_one();
        } else if self.leaving().is_none() {
            self.tokens.forget();
        }
        self.say(if signed_in { "Signed in" } else { "Signing in did not work" });
        self.tell();
    }

    /// Puts this device into the list, right after the person has allowed it.
    async fn join(&self) -> Result<Saved, Problem> {
        let email = self.ask(|token| async move { self.web.email(&token).await }).await?;
        let mut files = self.files().await?;
        let me = &self.me;
        // NodeDesk was installed again on this device and has a new key.
        let old = |file: &File| file.get("machine") == me.machine && file.device() != Some(me.id.as_str());
        for file in files.iter().filter(|file| old(file)) {
            self.drop_file(&file.id).await?;
        }
        files.retain(|file| !old(file));
        let own = self.own(&files, None).await?;
        Ok(Saved { signed_in: true, email, ..Saved::default() }.after(&files, &me.id, &own, now()))
    }

    /// Reads the list and keeps the own entry in it right.
    async fn look(&self) -> Result<(), Problem> {
        let known = self.known()?;
        let files = self.files().await?;
        self.follow(&files, known).await?;
        // A browser whose tab was closed in a hurry leaves its entry behind. It counts for nobody any more.
        let over = |file: &&File| file.visitor().is_some_and(|visitor| visitor.until + OVER < now());
        for file in files.iter().filter(over) {
            self.drop_file(&file.id).await.ok();
        }
        self.moment().settings = Some(shared::among(&files));
        Ok(())
    }

    /// The file with the entry of this device. To be read before the first question, and fails if this device is
    /// signed out: whoever signs out meanwhile would seem to have no entry, and get a new one.
    fn known(&self) -> Result<Option<String>, Problem> {
        let saved = self.saved.read();
        if saved.signed_in { Ok(saved.own.clone()) } else { Err(Problem::Ended) }
    }

    /// The entry of this device. `known` is the file that it had before.
    async fn own(&self, files: &[File], known: Option<String>) -> Result<File, Problem> {
        let me = describe(&self.me);
        let mut own: Vec<_> = files.iter().filter(|file| file.device() == Some(self.me.id.as_str())).collect();
        own.sort_by(|a, b| b.modified.cmp(&a.modified));
        let Some((newest, rest)) = own.split_first() else {
            let Some(file) = known else {
                let id = self.ask(|token| { let me = &me; async move { self.web.create(&token, me).await } }).await?;
                return Ok(File { id, ..File::default() });
            };
            // The list can be behind. The file itself tells for sure.
            let there = self.ask(|token| { let file = &file; async move { self.web.exists(&token, file).await } }).await?;
            let called = self.saved.read().called.clone();
            let properties = called.map(|name| ("called".to_string(), name)).into_iter().collect();
            return if there { Ok(File { id: file, properties, ..File::default() }) } else { Err(Problem::Removed) };
        };
        for file in rest {
            self.drop_file(&file.id).await?;
        }
        if !newest.describes(&self.me) {
            let (file, me) = (&newest.id, &me);
            self.ask(|token| async move { self.web.change(&token, file, me).await }).await?;
        }
        Ok((*newest).clone())
    }

    /// Saves what is new in the list and tells about it.
    fn take_in(&self, files: &[File], own: &File) {
        let same = {
            let saved = self.saved.read();
            saved.after(files, &self.me.id, own, now()) == *saved
        };
        if same {
            return;
        }
        let newcomers = self.saved.change(|saved| {
            // Somebody may have signed out while Google was asked.
            if !saved.signed_in {
                return vec![];
            }
            let before = std::mem::replace(saved, saved.after(files, &self.me.id, own, now()));
            let new = |device: &&Device| before.devices.iter().all(|old| old.id != device.id);
            saved.devices.iter().filter(new).cloned().collect()
        });
        self.moment().newcomers.extend(newcomers);
        self.tell();
    }

    async fn change(&self, id: &str, called: &Value, name: &str) -> Result<(), Problem> {
        let _turn = self.turn.lock().await;
        let known = self.known()?;
        let mut files = self.files().await?;
        let properties = json!({ "called": called });
        for file in files.iter_mut().filter(|file| file.device() == Some(id)) {
            let (at, properties) = (&file.id, &properties);
            self.ask(|token| async move { self.web.change(&token, at, properties).await }).await?;
            file.properties.insert("called".into(), name.into());
        }
        self.follow(&files, known).await
    }

    async fn delete(&self, id: &str) -> Result<(), Problem> {
        let _turn = self.turn.lock().await;
        let known = self.known()?;
        let mut files = self.files().await?;
        for file in files.iter().filter(|file| file.device() == Some(id)) {
            self.drop_file(&file.id).await?;
        }
        files.retain(|file| file.device() != Some(id));
        self.follow(&files, known).await
    }

    async fn follow(&self, files: &[File], known: Option<String>) -> Result<(), Problem> {
        let own = self.own(files, known).await?;
        self.take_in(files, &own);
        Ok(())
    }

    /// Forgets the account on this device. `leaving` says what is left to do at Google.
    fn clear(&self, moment: &mut Moment, problem: Option<Problem>, leaving: impl FnOnce(Saved) -> Option<Leaving>) {
        moment.problem = problem;
        moment.late = false;
        moment.newcomers.clear();
        moment.settings = None;
        self.shared.change(|shared| *shared = shared.alone());
        self.saved.change(|saved| saved.leaving = leaving(std::mem::take(saved)));
    }

    /// One look at the list, with everything that can follow from it. False if it has to be tried again soon.
    async fn look_and_follow(&self) -> bool {
        let _turn = self.turn.lock().await;
        if !self.signed_in() {
            return self.finish_leaving().await;
        }
        let problem = self.look().await.err();
        let mut moment = self.moment();
        // The person may have signed out in the meantime.
        if !self.signed_in() {
            return true;
        }
        if let Some(Problem::Ended | Problem::Removed) = problem {
            self.clear(&mut moment, problem, |_| None);
            drop(moment);
            self.say(if problem == Some(Problem::Removed) { "This device was removed" } else { "Google ended the sign-in" });
            self.tokens.forget();
            self.tell();
        } else if std::mem::replace(&mut moment.problem, problem) != problem {
            drop(moment);
            self.tell();
        }
        problem.is_none()
    }
}

/// Reads the list for as long as there is an [`Account`].
async fn keep_up(account: Arc<Inner>) {
    if !account.saved.is_read() {
        while !account.saved.is_read() {
            sleep(Duration::from_secs(1)).await;
            account.saved.settle();
        }
        account.wanted.notify_one();
        account.tell();
    }
    let mut seen = account.seen.subscribe();
    let mut last: Option<Instant> = None;
    let mut strangers = VecDeque::new();
    let mut failed = 0;
    let guard = account.me.platform == "windows";
    loop {
        // A phone does not need it while nobody looks, because nobody connects to a phone.
        let pause = if *seen.borrow_and_update() { SEEN } else if guard { UNSEEN } else { Duration::MAX };
        let pause = if (guard || account.leaving().is_some()) && failed > 0 { pause.min(SEEN * failed) } else { pause };
        let next = last.unwrap_or_else(Instant::now).checked_add(pause);
        let regular = async {
            match next {
                Some(next) => sleep_until(next).await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            () = account.wanted.notified() => {}
            () = account.knocked.notified(), if may_ask(&mut strangers) => strangers.push_back(Instant::now()),
            _ = seen.changed() => continue,
            () = regular => {}
        }
        if let Some(last) = last {
            sleep_until(last + APART).await;
        }
        last = Some(Instant::now());
        account.saved.settle();
        let seen_all = account.look_and_follow().await;
        // Whoever waits for a new device does not wait for the settings too.
        account.looks.send_modify(|looks| *looks = looks.wrapping_add(1));
        failed = if account.follow_settings().await && seen_all { 0 } else { (failed + 1).min(20) };
    }
}

/// Whether a stranger may cause another look at the list.
fn may_ask(before: &mut VecDeque<Instant>) -> bool {
    let (most, time) = STRANGERS;
    while before.front().is_some_and(|first| first.elapsed() > time) {
        before.pop_front();
    }
    before.len() < most
}
