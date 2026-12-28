//! Opens the account and the link, and passes on the calls of the app. Calls that
//! come before both are open wait here and are never lost.

use crate::key;
use crate::log::say;
use nodedesk_account::{Account, Google, Me, Problem, State as Signed, Status, Tokens};
use nodedesk_link::{id_of, Link, Net};
use nodedesk_viewer::{Event, Job, Memory, Overview, Stage, Viewer, Want};
use nodedesk_wire::files::Source;
use nodedesk_wire::ToHost;
use serde_json::json;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;
use tokio::runtime::{Builder, Runtime};

type Call = Box<dyn FnOnce(&Account, &Viewer) + Send>;

enum State {
    Opening(Vec<Call>),
    Open(Viewer),
}

/// What the engine gets from the app.
pub struct Outside {
    /// Holds the key of this phone, the last list of devices and what the PCs answered last.
    pub folder: PathBuf,
    /// What this phone calls itself.
    pub name: String,
    /// Stays the same when the app is installed again.
    pub machine: String,
    pub google: Google,
    pub tokens: Arc<dyn Tokens>,
    pub net: Net,
    pub stage: Arc<dyn Stage>,
}

/// There is one, and it lives as long as the process.
pub struct App {
    runtime: Runtime,
    outside: Outside,
    /// There as soon as the key of this phone is, which is nearly always at once.
    account: OnceLock<(Account, Memory)>,
    state: Mutex<State>,
}

/// What a panic elsewhere left behind is still good.
pub fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Nobody connects to a phone. Strangers, and late packets that look like one,
/// would pile up in the link if nobody turned them away.
async fn turn_away(link: Link) {
    while link.accept().await.is_some() {}
}

impl App {
    pub fn start(outside: Outside) -> std::io::Result<&'static Self> {
        let runtime = Builder::new_multi_thread().worker_threads(3).thread_name("nodedesk").enable_all().build()?;
        let state = Mutex::new(State::Opening(vec![]));
        let app: &Self = Box::leak(Box::new(Self { runtime, outside, account: OnceLock::new(), state }));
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
            (Account::open(folder, me, google.clone(), tokens.clone(), say), Memory::open(folder))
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
        tokio::spawn(turn_away(link.clone()));
        let mut state = hold(&self.state);
        let viewer = Viewer::open(link, account.clone(), memory.clone(), self.outside.stage.clone());
        if let State::Opening(calls) = std::mem::replace(&mut *state, State::Open(viewer.clone())) {
            calls.into_iter().for_each(|call| call(account, &viewer));
        }
    }

    pub fn when_open(&self, call: impl FnOnce(&Account, &Viewer) + Send + 'static) {
        let _inside = self.runtime.enter();
        match (&mut *hold(&self.state), self.account.get()) {
            (State::Open(viewer), Some((account, _))) => call(account, viewer),
            (State::Opening(calls), _) => calls.push(Box::new(call)),
            // Without an account there is no viewer.
            (State::Open(_), None) => {}
        }
    }

    /// What the event `account` says.
    pub fn account(&self) -> String {
        let overview = match (&*hold(&self.state), self.account.get()) {
            (State::Open(viewer), _) => viewer.overview(),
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

    /// The person has allowed it, so there is a token now.
    pub fn sign_in(&self) {
        self.when_open(|account, _| account.sign_in(async { Ok(()) }));
    }

    pub fn sign_out(&self) {
        self.when_open(|account, viewer| {
            viewer.disconnect();
            account.sign_out();
        });
    }

    /// Somebody can see the list of devices, or cannot any more.
    pub fn look(&self, yes: bool) {
        self.when_open(move |_, viewer| viewer.watched(yes));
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

    pub fn connect(&self, id: String, want: Want) {
        self.when_open(move |_, viewer| viewer.connect(&id, want));
    }

    pub fn send(&self, message: ToHost) {
        self.when_open(move |_, viewer| viewer.send(message));
    }

    pub fn give(&self, files: Vec<Source>) {
        self.when_open(move |_, viewer| viewer.give(files));
    }

    pub fn save(&self, offer: u32) {
        self.when_open(move |_, viewer| viewer.save(offer));
    }

    pub fn stop(&self, job: Job) {
        self.when_open(move |_, viewer| viewer.stop(job));
    }

    pub fn disconnect(&self) {
        self.when_open(|_, viewer| viewer.disconnect());
    }

    pub fn network_changed(&self, other: bool) {
        self.when_open(move |_, viewer| {
            let viewer = viewer.clone();
            tokio::spawn(async move { viewer.network_changed(other).await });
        });
    }
}

/// Tells what became of a change to another device.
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
        let (sender, events) = channel();
        let app = App::start(Outside {
            folder: folder.into(),
            name: "Phone".into(),
            machine: "m1".into(),
            google,
            tokens: Arc::new(Person("ann@example.com".into())),
            net: Net::Only(Default::default()),
            stage: Arc::new(Notes(Mutex::new(sender))),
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
            let answer = tokio::time::timeout(Duration::from_secs(5), stranger.connect(&same)).await;
            assert!(answer.expect("an answer").is_err());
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
        app.disconnect();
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
            let end = json!({ "e": "link", "state": "ended", "why": "closed" });
            said.contains(&end) && said.iter().any(|event| event["problem"] == "noInternet")
        };
        while !there(&said) {
            said.push(serde_json::from_str(&events.recv_timeout(Duration::from_secs(20)).unwrap()).unwrap());
        }
        let link: Vec<_> = said.iter().filter(|event| event["e"] == "link").map(|event| &event["state"]).collect();
        assert_eq!(link, ["connecting", "ended"]);
        app.connect("nobody".into(), Want { width: 0, height: 0, fps: 0, sound: false });
        assert_eq!(next(&events, "link")["state"], "connecting");
        app.disconnect();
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
