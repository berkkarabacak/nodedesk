//! Opens the account and the link, and passes on the calls of the app. Calls that
//! come before both are open wait here and are never lost.

use crate::door;
use crate::key;
use crate::log::say;
use crate::news::{source, News};
use crate::post::Desk;
use nodedesk_account::{Account, Google, Me, Problem, State as Signed, Status, Tokens};
use nodedesk_files::{Files, Thing};
use nodedesk_link::{id_of, Link, Net};
use nodedesk_viewer::{Event, Job, Memory, Overview, Stage, Viewer, Want};
use nodedesk_wire::files::Source;
use nodedesk_wire::ToHost;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;
use tokio::runtime::{Builder, Runtime};

type Call = Box<dyn FnOnce(&Account, &Viewer, &Files) + Send>;

enum State {
    Opening(Vec<Call>),
    Open(Viewer, Files),
}

/// What the engine gets from the app.
pub struct Outside {
    /// Holds the key of this phone, the last list of devices and what the PCs answered last.
    pub folder: PathBuf,
    /// What this phone calls itself.
    pub name: String,
    /// Stays the same when the app is installed again.
    pub machine: String,
    /// The Downloads folder. `None`: this version of Android does not let the app save files there.
    pub downloads: Option<PathBuf>,
    pub google: Google,
    pub tokens: Arc<dyn Tokens>,
    pub net: Net,
    /// Hears about everything that is not about one PC.
    pub stage: Arc<dyn Stage>,
    /// Makes what shows the PC with this id.
    pub screen: MakeScreen,
}

pub type MakeScreen = Box<dyn Fn(&str) -> Arc<dyn Stage> + Send + Sync>;

/// The PCs that were opened since the app began, each with a connection of its own. One that is closed stays here, so that
/// the end of its last connection always comes before the beginning of the next one.
#[derive(Default)]
struct Screens {
    desk: OnceLock<Arc<Desk>>,
    open: Mutex<HashMap<String, Viewer>>,
}

impl Screens {
    fn find(&self, pc: &str) -> Option<Viewer> {
        hold(&self.open).get(pc).cloned()
    }

    fn make(&self, first: &Viewer, pc: &str, screen: &MakeScreen) -> Option<Viewer> {
        let desk = self.desk.get()?;
        let new = || first.another(Arc::new(desk.shown(pc, screen(pc))));
        Some(hold(&self.open).entry(pc.into()).or_insert_with(new).clone())
    }
}

/// There is one, and it lives as long as the process.
pub struct App {
    runtime: Runtime,
    outside: Outside,
    /// There as soon as the key of this phone is, which is nearly always at once.
    account: OnceLock<(Account, Memory)>,
    state: Mutex<State>,
    screens: Arc<Screens>,
    news: Arc<News>,
}

/// What a panic elsewhere left behind is still good.
pub fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl App {
    pub fn start(outside: Outside) -> std::io::Result<&'static Self> {
        let runtime = Builder::new_multi_thread().worker_threads(3).thread_name("nodedesk").enable_all().build()?;
        let state = Mutex::new(State::Opening(vec![]));
        let news = News::new(outside.stage.clone());
        let app: &Self = Box::leak(Box::new(Self { runtime, outside, account: OnceLock::new(), state, screens: Arc::default(), news }));
        {
            // The first page of the app already shows whether somebody is signed in, and what is known about the PCs.
            let _inside = app.runtime.enter();
            app.enter().ok();
        }
        app.runtime.spawn(app.open());
        Ok(app)
    }

    /// Reads the key of this phone and opens the account with it, which works without a network.
    fn enter(&self) -> std::io::Result<([u8; 32], &(Account, Memory))> {
        let Outside { folder, name, machine, google, tokens, .. } = &self.outside;
        let key = key::load(folder)?;
        let known = self.account.get_or_init(|| {
            let me = Me {
                id: id_of(&key),
                name: name.clone(),
                platform: "android".into(),
                version: env!("CARGO_PKG_VERSION").into(),
                machine: machine.clone(),
            };
            let account = Account::open(folder, me, google.clone(), tokens.clone(), say);
            self.runtime.spawn(settings_change(account.clone(), self.outside.stage.clone()));
            (account, Memory::open(folder))
        });
        Ok((key, known))
    }

    /// Tries until it works, so that a phone without any network or with a full disk needs no restart.
    async fn open(&self) {
        let mut pause = Duration::from_millis(500);
        let (link, (account, memory)) = loop {
            match self.enter() {
                Ok((key, known)) => match Link::open(&key, self.outside.net.clone()).await {
                    Ok(link) => break (link, known),
                    Err(_) => say("The link does not open"),
                },
                Err(_) => say("The key of this phone cannot be read or written"),
            }
            tokio::time::sleep(pause).await;
            pause = (pause * 2).min(Duration::from_secs(4));
        };
        say("The link is open");
        let downloads = self.outside.downloads.clone();
        let takes = downloads.is_some();
        let desk = Arc::new(Desk::new(self.outside.stage.clone(), downloads));
        let files = Files::start(link.clone(), account.clone(), &self.outside.folder, desk.clone(), say);
        desk.open(files.clone());
        self.screens.desk.set(desk.clone()).ok();
        tokio::spawn(door::guard(link.clone(), account.clone(), files.clone(), takes));
        let mut state = hold(&self.state);
        let viewer = Viewer::open(link, account.clone(), memory.clone(), desk);
        if let State::Opening(calls) = std::mem::replace(&mut *state, State::Open(viewer.clone(), files.clone())) {
            calls.into_iter().for_each(|call| call(account, &viewer, &files));
        }
    }

    pub fn when_open(&self, call: impl FnOnce(&Account, &Viewer) + Send + 'static) {
        self.when_all(|account, viewer, _| call(account, viewer));
    }

    fn when_all(&self, call: impl FnOnce(&Account, &Viewer, &Files) + Send + 'static) {
        let _inside = self.runtime.enter();
        match (&mut *hold(&self.state), self.account.get()) {
            (State::Open(viewer, files), Some((account, _))) => call(account, viewer, files),
            (State::Opening(calls), _) => calls.push(Box::new(call)),
            // Without an account there is no viewer.
            (State::Open(..), None) => {}
        }
    }

    /// What the event `account` says.
    pub fn account(&self) -> String {
        let overview = match (&*hold(&self.state), self.account.get()) {
            (State::Open(viewer, _), _) => viewer.overview(),
            (State::Opening(_), Some((account, memory))) => Overview::of(account, memory),
            (State::Opening(_), None) => Overview {
                account: Status { state: Signed::Out, email: None, problem: None },
                name: self.outside.name.clone(),
                devices: vec![],
                asking: false,
            },
        };
        serde_json::to_string(&Event::Account(overview)).unwrap_or_default()
    }

    /// The settings that are the same on all devices of the person: whether this phone takes part, and all of them.
    /// These are `null` until those of the account are known. It is what counts at this very moment.
    pub fn settings(&self) -> String {
        match self.account.get() {
            Some((account, _)) if account.is_read() => json!({ "on": account.shares(), "all": account.settings() }).to_string(),
            // Nobody can tell yet, and that is not the same as signed out.
            _ => "{}".into(),
        }
    }

    /// The person has changed these. `null` is one that was put back.
    pub fn keep_settings(&self, changes: BTreeMap<String, Value>) {
        if let Some((account, _)) = self.account.get() {
            account.keep(changes);
        }
    }

    pub fn share_settings(&self, on: bool) {
        if let Some((account, _)) = self.account.get() {
            account.share(on);
        }
    }

    /// The person has allowed it, so there is a token now.
    pub fn sign_in(&self) {
        self.when_open(|account, _| account.sign_in(async { Ok(()) }));
    }

    pub fn sign_out(&self) {
        self.when_open(|account, viewer| {
            viewer.disconnect_all();
            account.sign_out();
        });
    }

    /// Somebody can see the list of devices, or cannot any more.
    pub fn look(&self, yes: bool) {
        self.when_all(move |_, viewer, files| {
            viewer.watched(yes);
            if yes {
                files.there(None);
            }
        });
    }

    /// Reads the list now and asks all PCs again. `asking` in the event `account` says how long that takes.
    pub fn refresh(&self) {
        self.when_open(|_, viewer| viewer.refresh());
    }

    /// The answer is an event.
    pub fn rename(&self, id: String, name: String) {
        let stage = self.outside.stage.clone();
        self.when_open(move |account, _| {
            let change = account.rename(&id, &name);
            tokio::spawn(async move { answer(&*stage, &id, change.await) });
        });
    }

    /// The answer is an event.
    pub fn remove(&self, id: String) {
        let stage = self.outside.stage.clone();
        self.when_open(move |account, _| {
            let change = account.remove(&id);
            tokio::spawn(async move { answer(&*stage, &id, change.await) });
        });
    }

    /// The person does not want to rename or remove a device after all.
    pub fn stop_changes(&self) {
        self.when_open(|account, _| account.stop_changes());
    }

    /// Opens this PC beside those that are open. If it is one of them, it begins anew.
    pub fn connect(&'static self, id: String, want: Want) {
        self.when_open(move |_, viewer| {
            if let Some(viewer) = self.screens.make(viewer, &id, &self.outside.screen) {
                viewer.connect(&id, want);
            }
        });
    }

    /// The connection to this PC. `None` if it was never opened.
    pub fn viewer(&self, pc: &str) -> Option<Viewer> {
        self.screens.find(pc)
    }

    /// Does something with the connection to this PC, if there is one.
    fn with(&self, pc: String, call: impl FnOnce(&Viewer) + Send + 'static) {
        let screens = self.screens.clone();
        self.when_open(move |_, _| {
            if let Some(viewer) = screens.find(&pc) {
                call(&viewer);
            }
        });
    }

    /// The person looks at this PC now, or at none.
    pub fn front(&self, pc: Option<String>) {
        let screens = self.screens.clone();
        self.when_open(move |_, _| {
            if let Some(desk) = screens.desk.get() {
                desk.turn(pc);
            }
        });
    }

    pub fn send(&self, pc: String, message: ToHost) {
        self.with(pc, move |viewer| viewer.send(message));
    }

    pub fn give(&self, pc: String, files: Vec<Source>) {
        self.with(pc, move |viewer| viewer.give(files));
    }

    /// Somebody wants to paste this picture on the PC, as PNG, or `None` if it is something else now.
    pub fn copied(&self, pc: String, png: Option<Arc<[u8]>>) {
        self.with(pc, move |viewer| viewer.copied(png));
    }

    pub fn save(&self, pc: String, offer: u32) {
        self.with(pc, move |viewer| viewer.save(offer));
    }

    pub fn stop(&self, pc: String, job: Job) {
        self.with(pc, move |viewer| viewer.stop(job));
    }

    /// Sends files to a PC whose screen does not have to be shown. How that goes is in the event `post`.
    pub fn give_files(&self, to: String, things: Vec<Thing>) {
        self.when_all(move |_, _, files| {
            if let Err(why) = files.send(&to, things) {
                say(&format!("Files: not taken: {why:?}"));
            }
        });
    }

    pub fn cancel_giving(&self, id: String) {
        self.when_all(move |_, _, files| files.cancel(&id));
    }

    pub fn give_again(&self, id: String) {
        self.when_all(move |_, _, files| files.again(&id));
    }

    /// `on`: it waits until the person wants it to go on.
    pub fn pause_giving(&self, id: String, on: bool) {
        self.when_all(move |_, _, files| files.pause(&id, on));
    }

    /// Also without a direct way, however much it is.
    pub fn give_anyway(&self, id: String) {
        self.when_all(move |_, _, files| files.anyway(&id));
    }

    /// Empties the list of what was sent.
    pub fn clear_files(&self) {
        self.when_all(|_, _, files| files.clear());
    }

    /// Looks for a newer version of this app, which needs neither an account nor a link. The answer is an event.
    pub fn news(&self, mine: &str, sdk: u32, address: Option<String>, key: Option<String>) {
        let _inside = self.runtime.enter();
        self.news.look(mine, sdk, source(address, key));
    }

    /// Loads the newest version. How that goes is in the events `news`.
    pub fn fetch_news(&self, folder: PathBuf) {
        let _inside = self.runtime.enter();
        self.news.load(folder);
    }

    pub fn stop_news(&self, forget: bool) {
        self.news.stop(forget);
    }

    pub fn disconnect(&self, pc: String) {
        self.with(pc, |viewer| viewer.disconnect());
    }

    pub fn network_changed(&self, other: bool) {
        self.when_all(move |_, viewer, files| {
            let (viewer, files) = (viewer.clone(), files.clone());
            tokio::spawn(async move {
                viewer.network_changed(other).await;
                files.there(None);
            });
        });
    }
}

/// Tells what became of a change to another device.
/// Only says that they are different. The app asks for them when it gets to that, and so it never sees old ones.
async fn settings_change(account: Account, stage: Arc<dyn Stage>) {
    let (mut changes, mut before) = (account.changes(), (account.shares(), account.settings()));
    while changes.changed().await.is_ok() {
        let now = (account.shares(), account.settings());
        if now != before {
            stage.event(json!({ "e": "settings" }).to_string());
        }
        before = now;
    }
}

fn answer(stage: &dyn Stage, id: &str, done: Result<(), Problem>) {
    stage.event(json!({ "e": "changed", "id": id, "problem": done.err() }).to_string());
}

#[cfg(test)]
mod tests {
    use super::*;
    use nodedesk_account::pretend::{Fault, Person, Server};
    use nodedesk_wire::files::Target;
    use nodedesk_wire::{Picture, SoundFormat, SoundPacket};
    use serde_json::Value;
    use std::path::Path;
    use std::sync::mpsc::{channel, Receiver, Sender};

    struct Notes(Mutex<Sender<String>>);

    impl Stage for Notes {
        fn event(&self, json: String) {
            hold(&self.0).send(json).ok();
        }
        fn restart(&self) {}
        fn picture(&self, _: Picture) {}
        fn sound_format(&self, _: SoundFormat) {}
        fn sound(&self, _: SoundPacket) {}
        fn save(&self, _: &str, _: u64) -> std::io::Result<Box<dyn Target>> {
            Err(std::io::ErrorKind::Unsupported.into())
        }
    }

    /// A phone of Ann that nobody has signed in yet, and what it says.
    fn phone(folder: &Path, google: Google) -> (&'static App, Receiver<String>) {
        phone_in(folder, google, Net::Only(Default::default()), true)
    }

    /// `takes`: this version of Android lets the app save files.
    fn phone_in(folder: &Path, google: Google, net: Net, takes: bool) -> (&'static App, Receiver<String>) {
        let (sender, events) = channel();
        let notes = Arc::new(Notes(Mutex::new(sender)));
        let app = App::start(Outside {
            folder: folder.into(),
            name: "Phone".into(),
            machine: "m1".into(),
            downloads: takes.then(|| folder.join("Downloads")),
            google,
            tokens: Arc::new(Person("ann@example.com".into())),
            net,
            stage: notes.clone(),
            screen: Box::new(move |_| notes.clone()),
        });
        (app.unwrap(), events)
    }

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("nodedesk-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&folder).ok();
        folder
    }

    /// The next event of this kind.
    fn next(events: &Receiver<String>, kind: &str) -> Value {
        loop {
            let event: Value = serde_json::from_str(&events.recv_timeout(Duration::from_secs(20)).expect(kind)).unwrap();
            if event["e"] == kind {
                return event;
            }
        }
    }

    fn until(events: &Receiver<String>, right: impl Fn(&Value) -> bool) -> Value {
        loop {
            let account = next(events, "account");
            if right(&account) {
                return account;
            }
        }
    }

    /// Nobody answers there.
    fn nowhere() -> Google {
        Google::at("http://127.0.0.1:1")
    }

    #[test]
    fn whoever_connects_to_a_phone_is_turned_away_at_once() {
        let folder = folder("door");
        let (app, _events) = phone(&folder, nowhere());
        let (open, opened) = channel();
        app.when_open(move |_, _| open.send(()).unwrap());
        opened.recv_timeout(Duration::from_secs(20)).unwrap();
        app.runtime.block_on(async {
            let same = id_of(&key::load(&folder).unwrap());
            let stranger = Link::open(&nodedesk_link::new_key(), app.outside.net.clone()).await.unwrap();
            let turned = async {
                if let Ok((session, _out, _in)) = stranger.connect(&same).await {
                    // The phone may answer a moment after the connection is there.
                    session.ended().await;
                }
            };
            tokio::time::timeout(Duration::from_secs(5), turned).await.expect("nobody gets in");
        });
        std::fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn calls_before_the_link_is_open_are_kept_in_order() {
        let folder = folder("app");
        // Something in place of the key keeps everything from opening.
        std::fs::create_dir_all(folder.join("key")).unwrap();
        let (app, events) = phone(&folder, nowhere());
        app.look(true);
        app.refresh();
        app.connect("nobody".into(), Want { width: 100, height: 100, fps: 60, sound: true });
        app.disconnect("nobody".into());
        app.sign_in();
        app.network_changed(true);
        let start = json!({
            "e": "account", "state": "out", "email": null, "problem": null, "name": "Phone", "devices": [],
            "asking": false,
        });
        assert_eq!(serde_json::from_str::<Value>(&app.account()).unwrap(), start);
        assert!(events.recv_timeout(Duration::from_millis(100)).is_err(), "nothing is open yet");
        std::fs::remove_dir(folder.join("key")).unwrap();
        // The order of the two kinds of events is not fixed.
        let mut said: Vec<Value> = vec![];
        let there = |said: &[Value]| {
            let end = json!({ "e": "link", "state": "ended", "why": "closed", "pc": "nobody" });
            said.contains(&end) && said.iter().any(|event| event["problem"] == "noInternet")
        };
        while !there(&said) {
            said.push(serde_json::from_str(&events.recv_timeout(Duration::from_secs(20)).unwrap()).unwrap());
        }
        let link: Vec<_> = said.iter().filter(|event| event["e"] == "link").map(|event| &event["state"]).collect();
        assert_eq!(link, ["connecting", "ended"]);
        app.connect("nobody".into(), Want { width: 0, height: 0, fps: 0, sound: false });
        assert_eq!(next(&events, "link")["state"], "connecting");
        app.disconnect("nobody".into());
        assert_eq!(next(&events, "link")["why"], "closed");
        std::fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn the_first_page_has_the_saved_list_and_what_the_pcs_answered_last() {
        let folder = folder("remembered");
        std::fs::create_dir_all(&folder).unwrap();
        let [office, attic, new] = ["a", "b", "c"].map(|id| id.repeat(64));
        let device = |id: &str, name: &str| json!({ "id": id, "name": name, "platform": "windows", "used": null });
        let devices = [device(&office, "Office"), device(&attic, "Attic"), device(&new, "New")];
        let saved = json!({ "signedIn": true, "email": "ann@example.com", "own": "file", "devices": devices });
        std::fs::write(folder.join("account.json"), saved.to_string()).unwrap();
        let mut pcs = json!({});
        pcs[&office] = json!({ "last": { "here": "yes", "at": 1000 }, "seen": 1000 });
        pcs[&attic] = json!({ "last": { "here": "no", "at": 2000 }, "seen": 500 });
        let seen = json!({ "email": "ann@example.com", "pcs": pcs });
        std::fs::write(folder.join("seen.json"), seen.to_string()).unwrap();

        let (app, events) = phone(&folder, nowhere());
        let mut account: Value = serde_json::from_str(&app.account()).unwrap();
        let expected = |device: &Value, last: Value, seen: Value| {
            let mut device = device.clone();
            (device["here"], device["last"], device["seen"]) = (Value::Null, last, seen);
            device
        };
        let expected = [
            expected(&devices[0], json!({ "here": "yes", "at": 1000 }), 1000.into()),
            expected(&devices[1], json!({ "here": "no", "at": 2000 }), 500.into()),
            expected(&devices[2], Value::Null, Value::Null),
        ];
        assert_eq!((&account["state"], &account["asking"]), (&json!("in"), &json!(false)));
        assert_eq!(account["devices"].take(), json!(expected));
        assert_eq!(next(&events, "account")["devices"], json!(expected), "the first event says the same");
        std::fs::remove_dir_all(&folder).ok();
    }

    /// Downloads of a pretended PC.
    struct Pc(PathBuf);

    impl nodedesk_files::Place for Pc {
        fn downloads(&self) -> Option<PathBuf> {
            Some(self.0.clone())
        }
        fn free(&self, _: &Path) -> Option<u64> {
            Some(1 << 40)
        }
        fn hide(&self, _: &Path) {}
        fn busy(&self, _: bool) {}
        fn alone(&self) -> bool {
            true
        }
        fn changed(&self) {}
        fn over(&self, _: &nodedesk_files::Past) {}
    }

    #[test]
    fn a_pc_sends_files_to_a_phone() {
        let (folder, home, old) = (folder("takes"), folder("takes-pc"), folder("takes-old"));
        std::fs::create_dir_all(home.join("Photos")).unwrap();
        let runtime = Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let _inside = runtime.enter();
        let server = runtime.block_on(Server::start(0)).unwrap();
        let net = Net::Only(Default::default());
        let link = runtime.block_on(Link::open(&nodedesk_link::new_key(), net.clone())).unwrap();
        let me = Me { id: link.id(), name: "Office".into(), platform: "windows".into(), version: "2".into(), machine: "m2".into() };
        let account = runtime.block_on(server.sign_in(&home, me, "ann@example.com"));
        let pc = Files::start(link.clone(), account.clone(), &home, Arc::new(Pc(home.join("Downloads"))), say);

        let (app, events) = phone_in(&folder, server.google(), net.clone(), true);
        app.sign_in();
        until(&events, |account| account["state"] == "in" && account["devices"] != json!([]));
        let known = |id: &str| {
            account.refresh();
            for _ in 0..1000 {
                if account.knows(id) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            panic!("the phone is not in the list");
        };
        let id = id_of(&key::load(&folder).unwrap());
        known(&id);
        std::fs::write(home.join("Photos/a.txt"), b"first").unwrap();
        std::fs::write(home.join("b.txt"), b"second").unwrap();
        pc.send(&id, vec![Thing::At(home.join("Photos")), Thing::At(home.join("b.txt"))]).unwrap();
        let post = loop {
            let post = next(&events, "post");
            if post["past"] != json!([]) {
                break post;
            }
        };
        let past = &post["past"][0];
        assert_eq!((&past["out"], &past["with"]["name"], &past["files"], &past["state"]), (&json!(false), &json!("Office"), &json!(2), &json!("done")));
        assert_eq!(std::fs::read(folder.join("Downloads/Photos/a.txt")).unwrap(), b"first");
        assert_eq!(std::fs::read(folder.join("Downloads/b.txt")).unwrap(), b"second");
        // Its screen is nothing for anybody, and a stranger does not get in at all.
        runtime.block_on(async {
            assert_eq!(link.here(&id).await, Some(nodedesk_wire::End::Off));
            let stranger = Link::open(&nodedesk_link::new_key(), net.clone()).await.unwrap();
            assert_eq!(stranger.here(&id).await, Some(nodedesk_wire::End::Removed));
        });

        // An older version of Android. The files wait there, and the PC says why.
        let (app, events) = phone_in(&old, server.google(), net, false);
        app.sign_in();
        until(&events, |account| account["state"] == "in" && account["devices"] != json!([]));
        let id = id_of(&key::load(&old).unwrap());
        known(&id);
        pc.send(&id, vec![Thing::At(home.join("b.txt"))]).unwrap();
        let waits = (0..1000).any(|_| {
            std::thread::sleep(Duration::from_millis(20));
            pc.now().jobs.iter().any(|job| job.why == Some(nodedesk_files::Wait::Off) && job.with.phone)
        });
        assert!(waits, "{:?}", pc.now());
        for folder in [folder, home, old] {
            std::fs::remove_dir_all(folder).ok();
        }
    }

    /// An open file as Android hands it over.
    fn open(folder: &Path, name: &str, content: &[u8]) -> Thing {
        let path = folder.join(String::from_utf8_lossy(content).as_ref());
        std::fs::write(&path, content).unwrap();
        let file = std::fs::File::open(&path).unwrap();
        Thing::Open { name: name.into(), size: content.len() as u64, file }
    }

    #[test]
    fn a_phone_sends_files_to_a_pc_that_it_does_not_show() {
        let (folder, home) = (folder("gives"), folder("gives-pc"));
        let downloads = home.join("Downloads");
        std::fs::create_dir_all(&downloads).unwrap();
        let runtime = Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let _inside = runtime.enter();
        let server = runtime.block_on(Server::start(0)).unwrap();
        let net = Net::Only(Default::default());
        let link = runtime.block_on(Link::open(&nodedesk_link::new_key(), net.clone())).unwrap();
        let id = link.id();
        let me = Me { id: id.clone(), name: "Office".into(), platform: "windows".into(), version: "2".into(), machine: "m2".into() };
        let account = runtime.block_on(server.sign_in(&home, me, "ann@example.com"));

        let (app, events) = phone_in(&folder, server.google(), net, true);
        app.sign_in();
        until(&events, |account| account["state"] == "in" && account["devices"] != json!([]));
        let post = |right: &dyn Fn(&Value) -> bool| loop {
            let post = next(&events, "post");
            if right(&post) {
                return post;
            }
        };
        // The PC is not there yet. The files wait, and one of them is not wanted any more.
        app.give_files(id.clone(), vec![open(&folder, "a.txt", b"first"), open(&folder, "a.txt", b"second")]);
        let waiting = post(&|post| post["jobs"][0]["state"] == "waiting" && post["jobs"][0]["why"] != Value::Null);
        assert_eq!((&waiting["jobs"][0]["with"]["name"], &waiting["jobs"][0]["files"]), (&json!("Office"), &json!(2)));
        app.give_files(id.clone(), vec![open(&folder, "b.txt", b"never")]);
        let two = post(&|post| post["jobs"].as_array().is_some_and(|jobs| jobs.len() == 2 && jobs[1]["state"] == "waiting"));
        app.cancel_giving(two["jobs"][1]["id"].as_str().unwrap().into());
        let cancelled = post(&|post| post["past"] != json!([]));
        assert_eq!((&cancelled["past"][0]["name"], &cancelled["past"][0]["state"]), (&json!("b.txt"), &json!("cancelled")));

        let files = Files::start(link.clone(), account.clone(), &home, Arc::new(Pc(downloads.clone())), say);
        let door = link.clone();
        runtime.spawn(async move {
            while let Some(arrival) = door.accept().await {
                let Some(knock) = arrival.knock().await else { continue };
                if !knock.brings_files() || !(account.knows(&knock.id()) || account.finds(&knock.id()).await) {
                    knock.end(nodedesk_wire::End::Removed);
                } else if let Ok((session, out, inn)) = knock.welcome().await {
                    files.came(session, out, inn);
                }
            }
        });
        app.network_changed(true);
        let done = post(&|post| post["past"].as_array().is_some_and(|past| past.len() == 2));
        assert_eq!((&done["jobs"], &done["past"][0]["state"], &done["past"][0]["failed"]), (&json!([]), &json!("done"), &json!(0)));
        assert_eq!(std::fs::read(downloads.join("a.txt")).unwrap(), b"first");
        assert_eq!(std::fs::read(downloads.join("a (2).txt")).unwrap(), b"second");
        app.clear_files();
        assert_eq!(post(&|post| post["past"] == json!([]))["jobs"], json!([]));

        // Nobody has this one, and nothing begins.
        app.give_files("nobody".into(), vec![open(&folder, "c.txt", b"lost")]);
        app.give_again("0".repeat(32));
        app.pause_giving("0".repeat(32), true);
        app.give_anyway("0".repeat(32));
        app.sign_out();
        until(&events, |account| account["state"] == "out");
        for folder in [folder, home] {
            std::fs::remove_dir_all(folder).ok();
        }
    }

    #[test]
    fn a_phone_has_the_settings_of_the_others() {
        let folder = folder("settings");
        let runtime = Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let server = runtime.block_on(Server::start(0)).unwrap();
        let _inside = runtime.enter();
        server.add_settings("ann@example.com", r#"{"phone.touchpad":{"value":false,"at":5}}"#);
        let (app, events) = phone(&folder, server.google());
        let settings = || serde_json::from_str::<Value>(&app.settings()).unwrap();
        assert_eq!(settings(), json!({ "on": true, "all": null }));
        app.sign_in();
        next(&events, "settings");
        assert_eq!(settings(), json!({ "on": true, "all": { "phone.touchpad": false } }));
        // The app knows at once what it has changed itself, and hears nothing about it.
        app.keep_settings([("mine".to_string(), json!("[]")), ("phone.touchpad".into(), Value::Null)].into());
        let all = json!({ "mine": "[]", "phone.touchpad": null });
        assert_eq!(settings()["all"], all);
        app.share_settings(false);
        next(&events, "settings");
        assert_eq!(settings(), json!({ "on": false, "all": null }));
        app.sign_out();
        std::fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn a_phone_signs_in_and_changes_the_other_devices() {
        let folder = folder("sign-in");
        let runtime = Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let server = runtime.block_on(Server::start(0)).unwrap();
        let id = "b".repeat(64);
        let pc = json!({ "id": id, "name": "Office", "platform": "windows", "version": "2.0.0", "machine": "m2" });
        let done = json!({ "e": "changed", "id": id, "problem": null });
        let _inside = runtime.enter();
        server.add("ann@example.com", pc);
        let (app, events) = phone(&folder, server.google());
        assert_eq!(next(&events, "account")["state"], "out");
        app.sign_in();
        let signed_in = until(&events, |account| account["state"] == "in" && account["devices"] != json!([]));
        assert_eq!(signed_in["email"], "ann@example.com");
        assert_eq!(signed_in["devices"][0]["name"], "Office");
        assert_eq!(serde_json::from_str::<Value>(&app.account()).unwrap(), signed_in);

        // Two PCs at the same time. The end of one says nothing about the other one.
        let want = Want { width: 0, height: 0, fps: 0, sound: false };
        let link = |pc: &str, state: &str| {
            let mut link = json!({ "e": "link", "state": state, "pc": pc });
            if state == "ended" {
                link["why"] = "closed".into();
            }
            assert_eq!(next(&events, "link"), link);
        };
        app.connect("one".into(), want);
        link("one", "connecting");
        app.connect("two".into(), want);
        link("two", "connecting");
        app.disconnect("never opened".into());
        app.disconnect("one".into());
        link("one", "ended");
        assert!(app.viewer("two").unwrap().connected_or_trying() && app.viewer("never opened").is_none());
        app.connect("one".into(), want);
        link("one", "connecting");
        app.connect("one".into(), want);
        link("one", "ended");
        link("one", "connecting");
        app.disconnect("one".into());
        link("one", "ended");
        app.disconnect("two".into());
        link("two", "ended");

        app.rename(id.clone(), "Desk".into());
        assert_eq!(next(&events, "changed"), done);
        assert!(app.account().contains("\"Desk\""), "{}", app.account());
        app.remove(id.clone());
        assert_eq!(next(&events, "changed"), done);
        assert!(!app.account().contains("\"Desk\""), "{}", app.account());
        server.fault(Fault::Silent);
        app.remove(id.clone());
        app.stop_changes();
        assert_eq!(next(&events, "changed")["problem"], "cancelled");
        drop(server);
        app.remove(id);
        assert_eq!(next(&events, "changed")["problem"], "noInternet");

        // The first page after a restart shows the same.
        let (again, _events) = phone(&folder, nowhere());
        assert!(again.account().contains(r#""state":"in","email":"ann@example.com""#), "{}", again.account());
        app.sign_out();
        until(&events, |account| account["state"] == "out" && account["email"] == Value::Null);
        std::fs::remove_dir_all(&folder).ok();
    }
}
