//! What the viewer says about the account and the PCs in it. The PCs are only links that answer.

use iroh::address_lookup::memory::MemoryLookup;
use nodedesk_account::pretend::Server;
use nodedesk_account::{Account, Me, Problem};
use nodedesk_link::{new_key, Link, Net};
use nodedesk_viewer::{Here, Overview, Stage, Viewer};
use nodedesk_wire::files::Target;
use nodedesk_wire::{End, Picture, SoundFormat, SoundPacket};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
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
        tokio::spawn(async move {
            while let Some(arrival) = door.accept().await {
                let knock = arrival.knock().await.unwrap();
                assert!(knock.only_asks());
                count.fetch_add(1, SeqCst);
                knock.end(*says.lock().unwrap());
            }
        });
        Pc { link, _account: account, answer, asked }
    }
}

impl Drop for World {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.folder).ok();
    }
}

struct Pc {
    link: Link,
    _account: Account,
    answer: Arc<Mutex<End>>,
    asked: Arc<AtomicUsize>,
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
    let (link, account) = world.device("Phone", "android").await;
    let (tell, mut events) = unbounded_channel();
    let viewer = Viewer::open(link, account.clone(), Arc::new(Events(tell)));
    let mut expected = json!({
        "e": "account", "state": "in", "email": ANN, "problem": null, "name": "Phone",
        "devices": [
            { "id": pc.link.id(), "name": "Laptop", "platform": "windows", "used": null, "here": null },
            { "id": tablet.id(), "name": "Tablet", "platform": "android", "used": null, "here": null },
        ],
    });
    assert_eq!(until(&mut events, "the first one", |_| true).await, expected);
    assert_eq!(viewer.overview(), Overview::of(&account));
    viewer.watched(true);
    expected["devices"][0]["here"] = "yes".into();
    assert_eq!(until(&mut events, "an answer", |_| true).await, expected);

    account.sign_out();
    let out = json!({ "e": "account", "state": "out", "email": null, "problem": null, "name": "Phone", "devices": [] });
    assert_eq!(until(&mut events, "signed out", |e| e["state"] == "out").await, out);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_attempt_to_sign_in_that_changes_nothing_is_told_too() {
    let world = World::new("attempt").await;
    let (link, account) = world.device("Phone", "android").await;
    account.sign_out();
    let (tell, mut events) = unbounded_channel();
    let _viewer = Viewer::open(link, account.clone(), Arc::new(Events(tell)));
    for _ in 0..2 {
        account.sign_in(async { Err(Problem::Cancelled) });
        until(&mut events, "the end of it", |e| e["state"] == "out" && e["problem"] == "cancelled").await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn pcs_are_asked_only_while_somebody_looks_and_new_ones_at_once() {
    let world = World::new("asking").await;
    let first = world.pc("First", End::Off).await;
    let (link, account) = world.device("Phone", "android").await;
    let (tell, mut events) = unbounded_channel();
    let viewer = Viewer::open(link, account.clone(), Arc::new(Events(tell)));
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
