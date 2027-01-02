//! What the viewer says about the account and the PCs in it, and what it says to a PC. The PCs are only links that
//! answer.

use iroh::address_lookup::memory::MemoryLookup;
use nodedesk_account::pretend::{Fault, Person, Server};
use nodedesk_account::{Account, Me, Problem};
use nodedesk_link::{new_key, Link, Net, Reader, Session, Writer};
use nodedesk_viewer::{Here, Last, Memory, Overview, Stage, Viewer, Want};
use nodedesk_wire::files::Target;
use nodedesk_wire::{frame, parse, Display, End, Picture, Quality, SoundFormat, SoundPacket, ToHost, ToViewer, VERSION};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::sync::watch;
use tokio::time::{sleep, timeout};

const ANN: &str = "ann@example.com";

struct Events(UnboundedSender<Value>);

impl Stage for Events {
    fn event(&self, json: String) {
        self.0.send(serde_json::from_str(&json).unwrap()).ok();
    }
    fn restart(&self) {}
    fn picture(&self, _: Picture) {}
    fn sound_format(&self, _: SoundFormat) {}
    fn sound(&self, _: SoundPacket) {}
    fn save(&self, _: &str, _: u64) -> std::io::Result<Box<dyn Target>> {
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

struct World {
    net: Net,
    folder: PathBuf,
    google: Server,
}

impl World {
    async fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("nodedesk-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&folder).ok();
        Self { net: Net::Only(MemoryLookup::new()), folder, google: Server::start(0).await.unwrap() }
    }

    async fn device(&self, name: &str, platform: &str) -> (Link, Account) {
        let link = Link::open(&new_key(), self.net.clone()).await.unwrap();
        let folder = self.folder.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        let me = Me {
            id: link.id(),
            name: name.into(),
            platform: platform.into(),
            version: "2.0.0".into(),
            machine: name.into(),
        };
        let account = self.google.sign_in(&folder, me, ANN).await;
        (link, account)
    }

    async fn pc(&self, name: &str, answer: End) -> Pc {
        let (link, account) = self.device(name, "windows").await;
        let (answer, asked) = (Arc::new(Mutex::new(answer)), Arc::new(AtomicUsize::new(0)));
        let (door, says, count) = (link.clone(), answer.clone(), asked.clone());
        let (wake, awake) = watch::channel(true);
        let (let_in, visits) = unbounded_channel();
        tokio::spawn(async move {
            while let Some(arrival) = door.accept().await {
                let knock = arrival.knock().await.unwrap();
                if !knock.only_asks() {
                    let (session, out, inn) = knock.welcome().await.unwrap();
                    let_in.send(Visit { session, out, inn }).ok();
                    continue;
                }
                count.fetch_add(1, SeqCst);
                let (says, mut awake) = (says.clone(), awake.clone());
                tokio::spawn(async move {
                    awake.wait_for(|awake| *awake).await.ok();
                    knock.end(*says.lock().unwrap());
                });
            }
        });
        Pc { link, _account: account, answer, asked, wake, visits }
    }

    async fn phone(&self) -> Phone {
        let (link, account) = self.device("Phone", "android").await;
        let memory = Memory::open(&self.folder.join("Phone"));
        let (tell, events) = unbounded_channel();
        let viewer = Viewer::open(link, account.clone(), memory.clone(), Arc::new(Events(tell)));
        Phone { viewer, account, memory, events }
    }

    /// The phone has saved this.
    async fn saved(&self, what: &str, is: impl Fn(&Value) -> bool) {
        let file = self.folder.join("Phone").join("seen.json");
        let search = async {
            while !std::fs::read(&file).is_ok_and(|bytes| serde_json::from_slice(&bytes).is_ok_and(|json| is(&json))) {
                sleep(Duration::from_millis(20)).await;
            }
        };
        timeout(Duration::from_secs(20), search).await.unwrap_or_else(|_| panic!("never saved: {what}"));
    }
}

impl Drop for World {
    fn drop(&mut self) {
        // Something may be saved there at this very moment.
        for _ in 0..20 {
            if std::fs::remove_dir_all(&self.folder).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

struct Pc {
    link: Link,
    _account: Account,
    answer: Arc<Mutex<End>>,
    asked: Arc<AtomicUsize>,
    /// While it sleeps, it takes the question and says nothing.
    wake: watch::Sender<bool>,
    /// Whoever connects. The test does the talking.
    visits: UnboundedReceiver<Visit>,
}

struct Visit {
    session: Session,
    out: Writer,
    inn: Reader,
}

impl Pc {
    async fn visit(&mut self) -> Visit {
        timeout(Duration::from_secs(20), self.visits.recv()).await.unwrap().unwrap()
    }
}

impl Visit {
    /// What the viewer says next, apart from the regular signs of life.
    async fn hears(&mut self) -> ToHost {
        let hear = async {
            loop {
                match parse(&self.inn.next().await.unwrap()).unwrap() {
                    ToHost::Ack { .. } => {}
                    message => return message,
                }
            }
        };
        timeout(Duration::from_secs(20), hear).await.unwrap()
    }

    async fn welcome(&mut self) {
        let displays = vec![Display { id: 1, name: "One".into(), width: 1000, height: 1000, primary: true }];
        let name = "Laptop".into();
        let welcome = ToViewer::Welcome { version: VERSION, name, displays, display: 1, files: false, microphone: false, door: false, copied: false, quiet: false, dark: false, check: false, mends: false, wake: vec![], cable: false, speech: vec![], marked: false, fit: false, unseen: false, film: false };
        self.out.send(&frame(&welcome)).await.unwrap();
    }
}

const WANT: Want = Want { width: 1000, height: 800, fps: 60, sound: true };

struct Phone {
    viewer: Viewer,
    account: Account,
    memory: Memory,
    events: UnboundedReceiver<Value>,
}

/// What an event says about the PC with this name.
fn of<'a>(event: &'a Value, name: &str) -> &'a Value {
    event["devices"].as_array().unwrap().iter().find(|device| device["name"] == name).unwrap()
}

/// The same event without the times, which are checked and taken out.
fn timeless(mut event: Value) -> Value {
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    for device in event["devices"].as_array_mut().unwrap() {
        for path in ["/last/at", "/seen"] {
            if let Some(time) = device.pointer_mut(path).filter(|time| !time.is_null()) {
                assert!((now - 60..=now).contains(&time.as_u64().unwrap()), "{time}");
                *time = "now".into();
            }
        }
    }
    event
}

/// The next event that is so.
async fn until(events: &mut UnboundedReceiver<Value>, what: &str, is: impl Fn(&Value) -> bool) -> Value {
    let search = async {
        loop {
            let event = events.recv().await.unwrap();
            if is(&event) {
                return event;
            }
        }
    };
    timeout(Duration::from_secs(20), search).await.unwrap_or_else(|_| panic!("never: {what}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn the_event_has_the_account_and_every_other_device() {
    let world = World::new("event").await;
    let pc = world.pc("Laptop", End::Closed).await;
    let (tablet, _account) = world.device("Tablet", "android").await;
    let Phone { viewer, account, memory, mut events } = world.phone().await;
    let mut expected = json!({
        "e": "account", "state": "in", "email": ANN, "problem": null, "name": "Phone", "asking": false,
        "devices": [
            {
                "id": pc.link.id(), "name": "Laptop", "platform": "windows", "used": null,
                "here": null, "last": null, "seen": null,
            },
            {
                "id": tablet.id(), "name": "Tablet", "platform": "android", "used": null,
                "here": null, "last": null, "seen": null,
            },
        ],
    });
    assert_eq!(until(&mut events, "the first one", |_| true).await, expected);
    assert_eq!(viewer.overview(), Overview::of(&account, &memory));
    viewer.watched(true);
    expected["asking"] = true.into();
    assert_eq!(until(&mut events, "a question", |_| true).await, expected);
    // It comes again after a look at the account, if that is done before the PC answers.
    let question = expected.clone();
    expected["asking"] = false.into();
    expected["devices"][0]["here"] = "yes".into();
    expected["devices"][0]["last"] = json!({ "here": "yes", "at": "now" });
    expected["devices"][0]["seen"] = "now".into();
    assert_eq!(timeless(until(&mut events, "an answer", |event| *event != question).await), expected);

    account.sign_out();
    let out = json!({
        "e": "account", "state": "out", "email": null, "problem": null, "name": "Phone", "devices": [], "asking": false,
    });
    assert_eq!(until(&mut events, "signed out", |e| e["state"] == "out").await, out);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_attempt_to_sign_in_that_changes_nothing_is_told_too() {
    let world = World::new("attempt").await;
    let Phone { account, mut events, .. } = world.phone().await;
    account.sign_out();
    for _ in 0..2 {
        account.sign_in(async { Err(Problem::Cancelled) });
        until(&mut events, "the end of it", |e| e["state"] == "out" && e["problem"] == "cancelled").await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn pcs_are_asked_only_while_somebody_looks_and_new_ones_at_once() {
    let world = World::new("asking").await;
    let first = world.pc("First", End::Off).await;
    let Phone { viewer, account, mut events, .. } = world.phone().await;
    sleep(Duration::from_secs(1)).await;
    assert_eq!(first.asked.load(SeqCst), 0);
    viewer.watched(true);
    let here = |viewer: &Viewer| viewer.overview().devices.iter().map(|other| other.here).collect::<Vec<_>>();
    until(&mut events, "off", |e| e["devices"][0]["here"] == "off").await;
    assert_eq!(here(&viewer), [Some(Here::Off)]);

    // The list is read again and there is one more. Only this one is asked, and once more because it does not
    // know this phone yet.
    let second = world.pc("Second", End::Removed).await;
    account.refresh();
    until(&mut events, "the new one", |e| e["devices"][1]["name"] == "Second").await;
    while second.asked.load(SeqCst) == 0 {
        sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(here(&viewer), [Some(Here::Off), None]);
    *second.answer.lock().unwrap() = End::Closed;
    until(&mut events, "yes from the new one", |e| e["devices"][1]["here"] == "yes").await;
    assert_eq!((first.asked.load(SeqCst), second.asked.load(SeqCst)), (1, 2));

    // Nobody looks. The next look asks both again.
    viewer.watched(false);
    *first.answer.lock().unwrap() = End::Closed;
    sleep(Duration::from_secs(1)).await;
    assert_eq!(here(&viewer), [Some(Here::Off), Some(Here::Yes)]);
    viewer.watched(true);
    until(&mut events, "yes", |e| e["devices"][0]["here"] == "yes").await;
    assert_eq!(first.asked.load(SeqCst), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_silent_pc_does_not_hold_up_the_others_and_nobody_waits_for_it_forever() {
    let world = World::new("silent").await;
    let gone = world.pc("Gone", End::Closed).await;
    gone.link.close().await;
    let names = ["One", "Two", "Three", "Four"];
    let mut others = vec![];
    for name in names {
        others.push(world.pc(name, End::Closed).await);
    }
    let Phone { viewer, mut events, .. } = world.phone().await;
    viewer.watched(true);
    let four = |e: &Value| names.iter().all(|name| of(e, name)["here"] == "yes");
    let event = until(&mut events, "four answers", four).await;
    assert_eq!((&of(&event, "Gone")["here"], &event["asking"]), (&Value::Null, &json!(true)));
    // The first silence is not sure yet, so it is not remembered.
    let event = until(&mut events, "a silence", |e| of(e, "Gone")["here"] == "no").await;
    assert_eq!((&of(&event, "Gone")["last"], &event["asking"]), (&Value::Null, &json!(true)));
    let event = until(&mut events, "the end of asking", |e| e["asking"] == false).await;
    let gone = of(&event, "Gone");
    assert_eq!((&gone["here"], &gone["last"]["here"], &gone["seen"]), (&json!("no"), &json!("no"), &Value::Null));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_pcs_answered_is_known_after_a_restart_but_only_to_the_same_account() {
    let world = World::new("restart").await;
    let (_on, off) = (world.pc("On", End::Closed).await, world.pc("Off", End::Off).await);
    // It does not know this phone, so there is nothing to remember. That is an answer too.
    let _shy = world.pc("Shy", End::Removed).await;
    let mut phone = world.phone().await;
    phone.viewer.watched(true);
    let event = until(&mut phone.events, "all answers", |e| of(e, "Off")["here"] == "off" && e["asking"] == false).await;
    assert_eq!((&of(&event, "On")["here"], &of(&event, "Shy")["last"]), (&json!("yes"), &Value::Null));
    world.saved("two answers", |file| file["pcs"].as_object().is_some_and(|pcs| pcs.len() == 2)).await;
    phone.viewer.watched(false);

    let mut again = world.phone().await;
    let first = until(&mut again.events, "the first event", |_| true).await;
    for (name, here) in [("On", "yes"), ("Off", "off")] {
        let (before, now) = (of(&event, name), of(&first, name));
        assert_eq!((&now["here"], &now["last"]["here"]), (&Value::Null, &json!(here)));
        assert_eq!((&now["last"], &now["seen"]), (&before["last"], &before["seen"]));
    }

    // Whoever is removed is forgotten, and so is everything when this phone leaves the account.
    again.account.remove(&off.link.id()).await.unwrap();
    world.saved("one is gone", |file| file["pcs"].as_object().is_some_and(|pcs| pcs.len() == 1)).await;
    again.account.sign_out();
    world.saved("nothing", |file| *file == json!({ "email": null, "pcs": {}, "wake": {} })).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refresh_asks_again_and_loses_no_question_that_is_under_way() {
    let world = World::new("refresh").await;
    let (quick, slow) = (world.pc("Quick", End::Off).await, world.pc("Slow", End::Closed).await);
    slow.wake.send_replace(false);
    let Phone { viewer, mut events, .. } = world.phone().await;
    viewer.watched(true);
    until(&mut events, "off", |e| of(e, "Quick")["here"] == "off").await;
    while slow.asked.load(SeqCst) == 0 {
        sleep(Duration::from_millis(10)).await;
    }
    *quick.answer.lock().unwrap() = End::Closed;
    viewer.refresh();
    assert!(viewer.overview().asking);
    let event = until(&mut events, "yes", |e| of(e, "Quick")["here"] == "yes").await;
    assert_eq!((&of(&event, "Slow")["here"], &event["asking"]), (&Value::Null, &json!(true)));
    slow.wake.send_replace(true);
    let event = until(&mut events, "the end of asking", |e| e["asking"] == false).await;
    assert_eq!(of(&event, "Slow")["here"], "yes");
    assert_eq!((quick.asked.load(SeqCst), slow.asked.load(SeqCst)), (2, 1));

    // Everybody has answered. Now both are asked, and the end is told although nothing is different.
    viewer.refresh();
    until(&mut events, "the end of asking", |e| e["asking"] == false).await;
    assert_eq!((quick.asked.load(SeqCst), slow.asked.load(SeqCst)), (3, 2));

    // Whoever does not look at the list does not wait for anything.
    viewer.watched(false);
    viewer.refresh();
    assert!(!viewer.overview().asking);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_same_answers_again_are_neither_told_nor_written() {
    let world = World::new("same").await;
    let pc = world.pc("Laptop", End::Closed).await;
    let Phone { viewer, mut events, .. } = world.phone().await;
    viewer.watched(true);
    let event = until(&mut events, "yes", |e| of(e, "Laptop")["here"] == "yes" && e["asking"] == false).await;
    let before = of(&event, "Laptop")["seen"].as_u64();
    world.saved("yes", |file| file["pcs"].as_object().is_some_and(|pcs| pcs.len() == 1)).await;
    let read = || std::fs::read(world.folder.join("Phone").join("seen.json")).unwrap();
    let file = read();
    // Both are what happens every 30 seconds: the PCs are asked and Google is.
    sleep(Duration::from_millis(1100)).await;
    while events.try_recv().is_ok() {}
    viewer.network_changed(false).await;
    while viewer.overview().devices[0].seen == before {
        sleep(Duration::from_millis(20)).await;
    }
    sleep(Duration::from_millis(500)).await;
    assert_eq!((pc.asked.load(SeqCst), events.try_recv().ok()), (2, None));
    assert!(read() == file);

    // The next real change has the newest times.
    *pc.answer.lock().unwrap() = End::Off;
    viewer.network_changed(false).await;
    let event = until(&mut events, "off", |e| of(e, "Laptop")["here"] == "off").await;
    assert!(of(&event, "Laptop")["seen"].as_u64() > before);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pc_that_answers_is_there_although_google_is_not() {
    let world = World::new("google").await;
    let _pc = world.pc("Laptop", End::Closed).await;
    let Phone { viewer, mut events, .. } = world.phone().await;
    world.google.fault(Fault::Broken);
    viewer.watched(true);
    let both = |e: &Value| !e["problem"].is_null() && of(e, "Laptop")["here"] == "yes";
    let event = until(&mut events, "a problem and an answer", both).await;
    assert_eq!((&event["state"], &event["asking"]), (&json!("in"), &json!(false)));
    let Last { here, .. } = viewer.overview().devices[0].last.unwrap();
    assert_eq!(here, Here::Yes);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_person_changes_before_the_welcome_is_told_after_it() {
    let world = World::new("changes").await;
    let mut pc = world.pc("Laptop", End::Closed).await;
    let Phone { viewer, mut events, .. } = world.phone().await;
    viewer.connect(&pc.link.id(), WANT);
    let mut first = pc.visit().await;
    assert!(matches!(first.hears().await, ToHost::Hello { paused: false, quality: Quality::Auto, .. }));
    first.welcome().await;
    until(&mut events, "connected", |e| e["state"] == "connected").await;
    let changes = [ToHost::Quality { level: Quality::Sharp }, ToHost::Pause { on: true }];
    for change in &changes {
        viewer.send(change.clone());
        assert_eq!(first.hears().await, *change);
    }

    // The connection comes back. The person is there again after the greeting and before the answer.
    first.session.end(End::Closing);
    let mut second = pc.visit().await;
    assert!(matches!(second.hears().await, ToHost::Hello { paused: true, quality: Quality::Sharp, .. }));
    let changes = [
        ToHost::Size { width: 555, height: 444 },
        ToHost::Sound { on: false },
        ToHost::Quality { level: Quality::Auto },
        ToHost::Pause { on: false },
        ToHost::Quiet { on: true },
    ];
    for change in &changes {
        viewer.send(change.clone());
    }
    // There is nothing to wait for: the viewer has said all that it will say.
    sleep(Duration::from_millis(200)).await;
    second.welcome().await;
    for change in changes {
        assert_eq!(second.hears().await, change);
    }

    // The next greeting has all of it but one, so only this is left to say.
    second.session.end(End::Closing);
    let mut third = pc.visit().await;
    let greeting = third.hears().await;
    let right = matches!(greeting, ToHost::Hello { width: 555, height: 444, sound: false, paused: false, .. });
    assert!(right, "{greeting:?}");
    third.welcome().await;
    until(&mut events, "connected", |e| e["state"] == "connected").await;
    assert_eq!(third.hears().await, ToHost::Quiet { on: true });
    viewer.send(ToHost::Fields { on: true });
    assert_eq!(third.hears().await, ToHost::Fields { on: true });
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pc_that_ends_it_because_it_is_turned_off_is_off_in_the_list_at_once() {
    let world = World::new("turned-off").await;
    let mut pc = world.pc("Laptop", End::Closed).await;
    let Phone { viewer, mut events, .. } = world.phone().await;
    viewer.watched(true);
    until(&mut events, "yes", |e| of(e, "Laptop")["here"] == "yes" && e["asking"] == false).await;
    viewer.watched(false);
    viewer.connect(&pc.link.id(), WANT);
    let mut visit = pc.visit().await;
    visit.hears().await;
    visit.welcome().await;
    until(&mut events, "connected", |e| e["state"] == "connected").await;
    visit.session.end(End::Off);
    until(&mut events, "the end", |e| e["why"] == "off").await;
    // Nobody has asked it.
    let off = |e: &Value| of(e, "Laptop")["here"] == "off" && of(e, "Laptop")["last"]["here"] == "off";
    until(&mut events, "a new list", |e| e["e"] == "account" && off(e)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pc_whose_connection_broke_is_not_there_for_sure() {
    let world = World::new("broken").await;
    let mut pc = world.pc("Laptop", End::Closed).await;
    let Phone { viewer, mut events, .. } = world.phone().await;
    viewer.watched(true);
    until(&mut events, "yes", |e| of(e, "Laptop")["here"] == "yes" && e["asking"] == false).await;
    viewer.watched(false);
    viewer.connect(&pc.link.id(), WANT);
    let mut visit = pc.visit().await;
    visit.hears().await;
    visit.welcome().await;
    until(&mut events, "connected", |e| e["state"] == "connected").await;
    visit.session.end(End::Closing);
    until(&mut events, "a break", |e| e["state"] == "reconnecting").await;
    let event = until(&mut events, "a new list", |e| e["e"] == "account" && of(e, "Laptop")["here"] != "yes").await;
    assert_eq!((&of(&event, "Laptop")["here"], &of(&event, "Laptop")["last"]["here"]), (&Value::Null, &json!("yes")));

    // What it answers from now on counts, also after the next tries that do not work.
    viewer.watched(true);
    until(&mut events, "an answer", |e| e["e"] == "account" && of(e, "Laptop")["here"] == "yes").await;
    for _ in 0..2 {
        pc.visit().await.session.end(End::Closing);
        until(&mut events, "another try", |e| e["state"] == "reconnecting").await;
    }
    assert_eq!(viewer.overview().devices[0].here, Some(Here::Yes));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_pc_answered_before_a_connection_does_not_come_back_after_it() {
    let world = World::new("before").await;
    let mut pc = world.pc("Laptop", End::Off).await;
    let Phone { viewer, mut events, .. } = world.phone().await;
    viewer.watched(true);
    until(&mut events, "off", |e| of(e, "Laptop")["here"] == "off" && e["asking"] == false).await;
    viewer.watched(false);
    // Somebody has turned it on meanwhile.
    viewer.connect(&pc.link.id(), WANT);
    let mut visit = pc.visit().await;
    visit.hears().await;
    visit.welcome().await;
    until(&mut events, "connected", |e| e["state"] == "connected").await;
    viewer.disconnect();
    until(&mut events, "the end", |e| e["why"] == "closed").await;
    // The list hears of it a moment after the page.
    let gone = |e: &Value| of(e, "Laptop")["here"] != "yes";
    let event = until(&mut events, "a new list", |e| e["e"] == "account" && gone(e)).await;
    assert_eq!((&of(&event, "Laptop")["here"], &of(&event, "Laptop")["last"]["here"]), (&Value::Null, &json!("yes")));
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn a_list_that_cannot_be_read_at_the_start_does_not_cost_the_answers_of_before() {
    use std::os::windows::fs::OpenOptionsExt;
    let world = World::new("held").await;
    let _pc = world.pc("Laptop", End::Closed).await;
    let Phone { viewer, mut events, account, .. } = world.phone().await;
    viewer.watched(true);
    until(&mut events, "yes", |e| of(e, "Laptop")["here"] == "yes" && e["asking"] == false).await;
    world.saved("yes", |file| file["pcs"].as_object().is_some_and(|pcs| pcs.len() == 1)).await;
    let (me, folder) = (account.me().clone(), world.folder.join("Phone"));
    let held = loop {
        match std::fs::OpenOptions::new().read(true).share_mode(0).open(folder.join("account.json")) {
            Ok(file) => break file,
            Err(_) => sleep(Duration::from_millis(20)).await,
        }
    };
    // Another program holds the file while the phone starts again.
    let link = Link::open(&new_key(), world.net.clone()).await.unwrap();
    let account = Account::open(&folder, me, world.google.google(), Arc::new(Person(ANN.into())), |_| ());
    let (tell, mut events) = unbounded_channel();
    let _viewer = Viewer::open(link, account, Memory::open(&folder), Arc::new(Events(tell)));
    until(&mut events, "nobody is signed in", |e| e["state"] == "out").await;
    // Long enough to save that nothing is known.
    sleep(Duration::from_millis(300)).await;
    drop(held);
    let event = until(&mut events, "the list", |e| e["state"] == "in").await;
    assert_eq!(of(&event, "Laptop")["last"]["here"], "yes");
}
