//! A PC and its viewers, connected for real on one computer. Only the PC's
//! screen, hands and sound are pretended, and the Google that all sign in to.

use iroh::address_lookup::memory::MemoryLookup;
use nodedesk_account::pretend::{Fault, Server};
use nodedesk_account::{Account, Me};
use nodedesk_host::desk::{Desk, Hands, Screen, Sound};
use nodedesk_host::{Host, Log, Status};
use nodedesk_link::{new_key, ConnectError, Link, Net, Reader, Session, Writer};
use nodedesk_screen::{Encoded, ScreenError};
use nodedesk_viewer::{Here, Stage, Viewer, Want};
use nodedesk_wire::{
    frame, parse, Button, Display, End, Input, Picture, Quality, SoundFormat, SoundPacket, ToHost, ToViewer,
    VERSION,
};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::time::{sleep, timeout};

const ANN: &str = "ann@example.com";
const BOB: &str = "bob@example.com";
const SOON: Duration = Duration::from_secs(20);
const WANT: Want = Want { width: 2712, height: 2712, fps: 60, sound: true };

/// The id, the largest picture and the pictures per second of an opened screen.
type Opened = (u32, (u32, u32), u32);

/// A PC with two screens. Every byte of a picture is the id of its screen.
#[derive(Default)]
struct Pretend {
    locked: AtomicBool,
    /// Something moves on the screen all the time.
    busy: AtomicBool,
    unplugged: AtomicBool,
    /// The next picture crashes the thread that makes it.
    crash: AtomicBool,
    /// The next picture never comes.
    hang: AtomicBool,
    /// Windows needs this many milliseconds for one click or key.
    slow: AtomicU32,
    applied: Mutex<Vec<Input>>,
    pasted: Mutex<Vec<String>>,
    copied: Mutex<Option<String>>,
    released: AtomicU32,
    awake: Mutex<Vec<(bool, bool)>>,
    opened: Mutex<Vec<Opened>>,
}

struct PretendDesk(Arc<Pretend>);

impl Desk for PretendDesk {
    fn displays(&self) -> Vec<Display> {
        let display = |id, width, height, primary| Display { id, name: format!("Screen {id}"), width, height, primary };
        let mut all = vec![display(1, 2880, 1800, true)];
        if !self.0.unplugged.load(SeqCst) {
            all.push(display(2, 1280, 1024, false));
        }
        all
    }

    fn screen(&self, id: u32, limit: (u32, u32), fps: u32, _: u32) -> Result<Box<dyn Screen>, ScreenError> {
        let shown = self.displays().into_iter().find(|d| d.id == id).ok_or(ScreenError::Off)?;
        self.0.opened.lock().unwrap().push((id, limit, fps));
        let size = nodedesk_wire::fit((shown.width, shown.height), limit);
        Ok(Box::new(PretendScreen { pc: self.0.clone(), id, size, fresh: true, key: true, again: false, drawn: 0 }))
    }

    fn hands(&self, _: u32) -> Box<dyn Hands> {
        Box::new(PretendHands(self.0.clone()))
    }

    fn sound(&self) -> Result<Box<dyn Sound>, String> {
        Ok(Box::new(PretendSound))
    }

    fn locked(&self) -> bool {
        self.0.locked.load(SeqCst)
    }

    fn awake(&self, wanted: bool, session: bool) {
        self.0.awake.lock().unwrap().push((wanted, session));
    }
}

struct PretendScreen {
    pc: Arc<Pretend>,
    id: u32,
    size: (u32, u32),
    fresh: bool,
    key: bool,
    again: bool,
    drawn: u32,
}

impl Screen for PretendScreen {
    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn next(&mut self, wait: Duration) -> Result<Option<Encoded>, ScreenError> {
        if self.pc.locked.load(SeqCst) {
            return Err(ScreenError::Locked);
        }
        assert!(!self.pc.crash.swap(false, SeqCst), "a crash on purpose");
        if self.pc.hang.swap(false, SeqCst) {
            std::thread::sleep(Duration::from_secs(25));
        }
        let changed = std::mem::take(&mut self.fresh) || self.pc.busy.load(SeqCst);
        if !changed && !self.again {
            std::thread::sleep(wait);
            return Ok(None);
        }
        // Every repeat of the same content needs less data.
        self.drawn = if changed { 0 } else { self.drawn + 1 };
        self.again = false;
        let size = if self.key { 30_000 } else { 12_000 >> self.drawn.min(8) };
        Ok(Some(Encoded { key: std::mem::take(&mut self.key), at: 1, data: vec![self.id as u8; size.max(200)] }))
    }

    fn refresh(&mut self, key: bool) {
        self.again = true;
        self.key |= key;
    }

    fn set_bitrate(&mut self, _: u32) {}

    fn describe(&self) -> String {
        "pretended".into()
    }
}

struct PretendHands(Arc<Pretend>);

impl Hands for PretendHands {
    fn show(&mut self, _: u32) {}

    fn apply(&mut self, input: &Input) {
        std::thread::sleep(Duration::from_millis(self.0.slow.load(SeqCst).into()));
        self.0.applied.lock().unwrap().push(input.clone());
    }

    fn write(&mut self, text: &str, go_on: &dyn Fn() -> bool) {
        for piece in text.as_bytes().chunks(100).take_while(|_| go_on()) {
            self.apply(&Input::Text { text: String::from_utf8_lossy(piece).into() });
        }
    }

    fn paste(&mut self, text: &str) {
        self.0.pasted.lock().unwrap().push(text.into());
    }

    fn look(&mut self) -> Vec<ToViewer> {
        self.0.copied.lock().unwrap().take().map(|text| ToViewer::Clipboard { text }).into_iter().collect()
    }

    fn release(&mut self) {
        self.0.released.fetch_add(1, SeqCst);
    }
}

struct PretendSound;

impl Sound for PretendSound {
    fn format(&self) -> SoundFormat {
        SoundFormat { rate: 48_000, channels: 2, config: "EZA=".into() }
    }

    fn next(&mut self, _: Duration) -> Result<Option<SoundPacket>, String> {
        std::thread::sleep(Duration::from_millis(20));
        Ok(Some(SoundPacket { at: 1, data: vec![7; 100] }))
    }
}

#[derive(Debug)]
enum Seen {
    Event(Value),
    Restart,
    Picture(Picture),
    Format(SoundFormat),
    Sound,
}

struct Collect(UnboundedSender<Seen>);

impl Stage for Collect {
    fn event(&self, json: String) {
        self.0.send(Seen::Event(serde_json::from_str(&json).unwrap())).ok();
    }

    fn restart(&self) {
        self.0.send(Seen::Restart).ok();
    }

    fn picture(&self, picture: Picture) {
        self.0.send(Seen::Picture(picture)).ok();
    }

    fn sound_format(&self, format: SoundFormat) {
        self.0.send(Seen::Format(format)).ok();
    }

    fn sound(&self, _: SoundPacket) {
        self.0.send(Seen::Sound).ok();
    }
}

struct World {
    net: Net,
    folder: PathBuf,
    google: Server,
}

static NUMBER: AtomicU32 = AtomicU32::new(0);

impl World {
    async fn new() -> Self {
        let name = format!("nodedesk-whole-{}-{}", std::process::id(), NUMBER.fetch_add(1, SeqCst));
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        Self { net: Net::Only(MemoryLookup::new()), folder, google: Server::start(0).await.unwrap() }
    }

    async fn device(&self) -> Link {
        Link::open(&new_key(), self.net.clone()).await.unwrap()
    }

    /// Signs in. The folder of a device has the name of its id.
    async fn account(&self, link: &Link, name: &str, platform: &str, person: &str) -> Account {
        let (id, folder) = (link.id(), self.folder.join(link.id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (name, platform, version, machine) = (name.into(), platform.into(), "2.0.0".into(), id.clone());
        self.google.sign_in(&folder, Me { id, name, platform, version, machine }, person).await
    }

    /// A PC of Ann. It knows all devices that she signed in before.
    async fn pc(&self, key: &[u8; 32]) -> Pc {
        let pretend = Arc::new(Pretend::default());
        let link = Link::open(key, self.net.clone()).await.unwrap();
        let account = self.account(&link, "Laptop", "windows", ANN).await;
        let log = Log::new(|line| println!("PC: {line}"));
        let latest = Arc::new(Mutex::new(None));
        let changed = { let latest = latest.clone(); move |status: Status| *latest.lock().unwrap() = Some(status) };
        let (folder, desk) = (self.folder.join(link.id()), Arc::new(PretendDesk(pretend.clone())));
        let host = Host::start(link.clone(), &folder, account.clone(), desk, log, changed);
        Pc { host, link, account, pretend, latest }
    }

    /// A phone of Ann.
    async fn phone(&self, name: &str) -> Phone {
        self.phone_of(ANN, name).await
    }

    async fn phone_of(&self, person: &str, name: &str) -> Phone {
        let link = self.device().await;
        let account = self.account(&link, name, "android", person).await;
        let (tell, seen) = unbounded_channel();
        let viewer = Viewer::open(link.clone(), account.clone(), Arc::new(Collect(tell)));
        Phone { viewer, link, account, seen, answer: true }
    }

    /// A PC and a phone that it knows.
    async fn both(&self) -> (Pc, Phone) {
        let phone = self.phone("Phone").await;
        (self.pc(&new_key()).await, phone)
    }
}

impl Drop for World {
    fn drop(&mut self) {
        // Something may be saved there at this very moment.
        for _ in 0..20 {
            if std::fs::remove_dir_all(&self.folder).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// A viewer or a PC that only says what a test tells it to.
struct Bare {
    session: Session,
    out: Writer,
    inn: Reader,
}

impl Bare {
    /// How the PC ended this connection.
    async fn refused(&self) -> Option<End> {
        timeout(SOON, self.session.ended()).await.unwrap()
    }

    async fn hear<T: serde::de::DeserializeOwned>(&mut self) -> T {
        parse(&timeout(SOON, self.inn.next()).await.unwrap().unwrap()).unwrap()
    }

    async fn welcomed(&mut self) -> bool {
        matches!(self.hear().await, ToViewer::Welcome { .. })
    }
}

fn input(event: Input) -> ToHost {
    ToHost::Input { event, at: 0 }
}

struct Pc {
    host: Host,
    link: Link,
    account: Account,
    pretend: Arc<Pretend>,
    latest: Arc<Mutex<Option<Status>>>,
}

struct Phone {
    viewer: Viewer,
    link: Link,
    account: Account,
    seen: UnboundedReceiver<Seen>,
    /// Tells the PC that every picture was shown.
    answer: bool,
}

/// Why the PC sends this device away before it has said anything.
async fn refused(link: &Link, pc: &str) -> Option<End> {
    match link.connect(pc).await {
        Ok((session, _out, _inn)) => timeout(SOON, session.ended()).await.unwrap(),
        Err(ConnectError::Refused(why)) => Some(why),
        Err(other) => panic!("{other:?}"),
    }
}

impl Phone {
    fn connect(&self, pc: &Pc) {
        self.viewer.connect(&pc.link.id(), WANT);
    }

    /// Says hello without the viewer around it. `again` as if a lost connection came back.
    async fn greet(&self, pc: &Pc, again: bool) -> Bare {
        let (session, mut out, inn) = self.link.connect(&pc.link.id()).await.unwrap();
        let (name, platform) = ("Phone".into(), "android".into());
        let hello =
            ToHost::Hello { version: VERSION, name, platform, width: 1280, height: 1280, fps: 30, sound: false, again };
        out.send(&frame(&hello)).await.unwrap();
        Bare { session, out, inn }
    }

    /// The next thing that `pick` accepts. Everything before it is dropped.
    async fn wait<T>(&mut self, what: &str, mut pick: impl FnMut(&Seen) -> Option<T>) -> T {
        let search = async {
            loop {
                let seen = self.seen.recv().await.unwrap();
                if let (Seen::Picture(p), true) = (&seen, self.answer) {
                    self.viewer.shown(p.id);
                }
                if let Some(found) = pick(&seen) {
                    return found;
                }
            }
        };
        timeout(SOON, search).await.unwrap_or_else(|_| panic!("never saw {what}"))
    }

    async fn link(&mut self, state: &str) -> Option<String> {
        self.wait(state, |seen| match seen {
            Seen::Event(e) if e["e"] == "link" && e["state"] == state => Some(e["why"].as_str().map(str::to_string)),
            _ => None,
        })
        .await
    }

    async fn message(&mut self, kind: &str) -> Value {
        self.wait(kind, |seen| message(seen, kind).cloned()).await
    }

    async fn picture(&mut self) -> Picture {
        self.wait("a picture", |seen| match seen {
            Seen::Picture(p) => Some(p.clone()),
            _ => None,
        })
        .await
    }

    /// Waits until each of these was seen. Messages and pictures travel separately, so their order is open.
    async fn all(&mut self, what: &str, checks: &[&dyn Fn(&Seen) -> bool]) {
        let mut seen = vec![false; checks.len()];
        self.wait(what, |new| {
            for (seen, check) in seen.iter_mut().zip(checks) {
                *seen |= check(new);
            }
            seen.iter().all(|s| *s).then_some(())
        })
        .await;
    }

    /// Everything that arrives within `time`.
    async fn listen(&mut self, time: Duration) -> Vec<Seen> {
        let end = Instant::now() + time;
        let mut all = vec![];
        while let Ok(Some(seen)) = timeout(end.saturating_duration_since(Instant::now()), self.seen.recv()).await {
            if let (Seen::Picture(p), true) = (&seen, self.answer) {
                self.viewer.shown(p.id);
            }
            all.push(seen);
        }
        all
    }
}

/// What the viewer says about the account.
fn account(seen: &Seen) -> Option<&Value> {
    match seen {
        Seen::Event(e) if e["e"] == "account" => Some(e),
        _ => None,
    }
}

/// What the PC said, if it is of this kind.
fn message<'a>(seen: &'a Seen, kind: &str) -> Option<&'a Value> {
    match seen {
        Seen::Event(e) if e["e"] == "message" && e["message"]["t"] == kind => Some(&e["message"]),
        _ => None,
    }
}

fn sized(seen: &Seen, width: u32, height: u32) -> bool {
    message(seen, "picture").is_some_and(|m| m["width"] == width && m["height"] == height)
}

async fn until<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(found) = check() {
            return found;
        }
        assert!(start.elapsed() < SOON, "never got {what}");
        sleep(Duration::from_millis(20)).await;
    }
}

fn pictures(seen: &[Seen]) -> Vec<&Picture> {
    seen.iter().filter_map(|s| if let Seen::Picture(p) = s { Some(p) } else { None }).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_sees_and_controls_a_pc_of_the_same_account() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    assert_eq!(phone.link("connected").await, None);
    let welcome = phone.message("welcome").await;
    assert_eq!((&welcome["display"], welcome["displays"].as_array().unwrap().len()), (&1.into(), 2));
    assert_eq!((welcome["name"].as_str(), pc.host.status().name.as_str()), (Some("Laptop"), "Laptop"));
    // The phone's long edge is larger than what is worth sending without asking for more.
    let first = |s: &Seen| matches!(s, Seen::Picture(p) if p.key && p.id == 1 && p.data[0] == 1);
    phone.all("the first picture", &[&|s| sized(s, 1920, 1200), &first]).await;
    assert_eq!(pc.host.status().connected, Some(phone.link.id()));
    until("the time of this connection", || pc.account.devices()[0].used).await;

    let sent = vec![
        Input::Move { x: 100, y: 200 },
        Input::Button { button: Button::Left, down: true },
        Input::Button { button: Button::Left, down: false },
        Input::Text { text: "Merhaba dünya 👋".into() },
        Input::Key { vk: 13, down: true },
    ];
    for event in &sent {
        phone.viewer.send(input(event.clone()));
    }
    until("every input in order", || (*pc.pretend.applied.lock().unwrap() == sent).then_some(())).await;
    phone.viewer.send(ToHost::Clipboard { text: "from the phone".into() });
    until("the pasted text", || (pc.pretend.pasted.lock().unwrap().first()? == "from the phone").then_some(())).await;
    *pc.pretend.copied.lock().unwrap() = Some("from the PC".into());
    assert_eq!(phone.message("clipboard").await["text"], "from the PC");
    let stats = phone.wait("stats", |s| match s { Seen::Event(e) if e["e"] == "stats" => Some(e.clone()), _ => None }).await;
    assert!(stats["direct"].as_bool().unwrap() && stats["kbps"].as_u64().unwrap() > 0, "{stats}");

    phone.viewer.disconnect();
    assert_eq!(phone.link("ended").await.as_deref(), Some("closed"));
    until("released keys", || (pc.pretend.released.load(SeqCst) == 1).then_some(())).await;
    until("no connection", || pc.host.status().connected.is_none().then_some(())).await;
    assert_eq!(*pc.pretend.awake.lock().unwrap(), [(true, true), (true, false)]);
    assert_eq!(pc.latest.lock().unwrap().as_ref().map(|s| s.connected.is_none()), Some(true));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_still_screen_gets_sharp_and_then_costs_nothing() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.viewer.connect(&pc.link.id(), Want { sound: false, ..WANT });
    phone.picture().await;
    let seen = phone.listen(Duration::from_secs(3)).await;
    let sizes: Vec<_> = pictures(&seen).iter().map(|p| p.data.len()).collect();
    assert!((3..=12).contains(&sizes.len()), "{sizes:?}");
    assert!(sizes.is_sorted_by(|a, b| a >= b), "{sizes:?}");
    assert!(pictures(&phone.listen(Duration::from_secs(2)).await).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn moving_pictures_keep_coming_and_wait_for_a_slow_viewer() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    pc.pretend.busy.store(true, SeqCst);
    phone.connect(&pc);
    phone.picture().await;
    let seen = phone.listen(Duration::from_secs(2)).await;
    let ids: Vec<_> = pictures(&seen).iter().map(|p| p.id).collect();
    assert!(ids.len() > 40, "only {} pictures in 2 seconds", ids.len());
    assert!(ids.windows(2).all(|w| w[1] == w[0] + 1), "pictures got lost");
    // A viewer that stops answering gets a few more pictures and then none.
    phone.answer = false;
    phone.listen(Duration::from_millis(700)).await;
    assert!(pictures(&phone.listen(Duration::from_secs(1)).await).is_empty());
    // Asking for a key picture starts everything again.
    phone.viewer.send(ToHost::NeedKey);
    phone.answer = true;
    assert!(phone.picture().await.key);
    let again = pictures(&phone.listen(Duration::from_secs(1)).await).len();
    assert!(again > 20, "only {again} pictures in the second after the key picture");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_lock_screen_is_announced_and_the_picture_comes_back() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    assert_eq!(phone.message("screen").await["state"], "shown");
    pc.pretend.locked.store(true, SeqCst);
    assert_eq!(phone.message("screen").await["state"], "locked");
    sleep(Duration::from_millis(600)).await;
    pc.pretend.locked.store(false, SeqCst);
    let shown = |s: &Seen| message(s, "screen").is_some_and(|m| m["state"] == "shown");
    phone.all("the screen again", &[&shown, &|s| matches!(s, Seen::Picture(p) if p.key)]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn choosing_a_screen_and_a_quality() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    phone.picture().await;
    phone.viewer.send(ToHost::Display { id: 2 });
    let told = |s: &Seen| message(s, "displays").is_some_and(|m| m["display"] == 2);
    let second = |s: &Seen| matches!(s, Seen::Picture(p) if p.key && p.data[0] == 2);
    phone.all("the second screen", &[&told, &|s| sized(s, 1280, 1024), &second]).await;
    phone.viewer.send(ToHost::Display { id: 9 });
    // The screen is unplugged: the main one takes its place.
    pc.pretend.unplugged.store(true, SeqCst);
    assert_eq!(phone.message("displays").await["display"], 1);
    phone.viewer.send(ToHost::Quality { level: Quality::Saver });
    phone.all("a small picture", &[&|s| sized(s, 1280, 800)]).await;
    assert_eq!(pc.pretend.opened.lock().unwrap().last(), Some(&(1, (1280, 1280), 24)));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_in_the_background_gets_nothing() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    pc.pretend.busy.store(true, SeqCst);
    phone.connect(&pc);
    phone.picture().await;
    phone.viewer.send(ToHost::Pause { on: true });
    phone.listen(Duration::from_millis(600)).await;
    // A key that was held down when the app went away does not stay down.
    assert_eq!(*pc.pretend.applied.lock().unwrap(), [Input::Release]);
    let quiet = phone.listen(Duration::from_secs(1)).await;
    assert!(!quiet.iter().any(|s| matches!(s, Seen::Picture(_) | Seen::Sound)), "{quiet:?}");
    phone.viewer.send(ToHost::Pause { on: false });
    let back = phone.listen(Duration::from_secs(2)).await;
    assert!(pictures(&back)[0].key);
    let format = back.iter().position(|s| matches!(s, Seen::Format(f) if f.rate == 48_000));
    let sound = back.iter().position(|s| matches!(s, Seen::Sound));
    assert!(format.is_some() && format < sound, "the format must come before the sound: {format:?} {sound:?}");
    phone.viewer.send(ToHost::Sound { on: false });
    phone.listen(Duration::from_millis(400)).await;
    assert!(!phone.listen(Duration::from_millis(500)).await.iter().any(|s| matches!(s, Seen::Sound)));
}

#[tokio::test(flavor = "multi_thread")]
async fn another_device_takes_over() {
    let world = World::new().await;
    let mut tablet = world.phone("Tablet").await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    phone.picture().await;
    tablet.connect(&pc);
    tablet.picture().await;
    assert_eq!(phone.link("ended").await.as_deref(), Some("replaced"));
    until("both sessions counted", || (pc.pretend.released.load(SeqCst) == 1).then_some(())).await;
    assert_eq!(pc.host.status().connected, Some(tablet.link.id()));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_pc_decides_who_stays() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    phone.picture().await;
    pc.host.end_session().await;
    assert_eq!(phone.link("ended").await.as_deref(), Some("endedThere"));

    pc.host.allow(false).await;
    phone.connect(&pc);
    assert_eq!(phone.link("ended").await.as_deref(), Some("off"));
    pc.host.allow(true).await;
    phone.connect(&pc);
    phone.picture().await;

    pc.account.remove(&phone.link.id()).await.unwrap();
    assert_eq!(phone.link("ended").await.as_deref(), Some("removed"));
    until("no connection", || pc.host.status().connected.is_none().then_some(())).await;
    // The phone finds out by itself what that means.
    let signed_out = |s: &Seen| account(s).is_some_and(|e| e["state"] == "out" && e["problem"] == "removed");
    phone.all("signed out", &[&signed_out]).await;
    // From now on it does not even try, and the PC would not have it.
    phone.connect(&pc);
    assert_eq!(phone.link("ended").await.as_deref(), Some("closed"));
    assert_eq!(refused(&phone.link, &pc.link.id()).await, Some(End::Removed));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removed_device_does_not_go_on_typing() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    phone.picture().await;
    pc.pretend.slow.store(20, SeqCst);
    // Twelve seconds of typing, so that a busy PC cannot pass for an endless one.
    let text = "x".repeat(400 * 600);
    phone.viewer.send(input(Input::Text { text }));
    for x in 0..200 {
        phone.viewer.send(input(Input::Move { x, y: 0 }));
    }
    until("the first input", || (pc.pretend.applied.lock().unwrap().len() > 2).then_some(())).await;
    let begun = Instant::now();
    pc.account.remove(&phone.link.id()).await.unwrap();
    until("released keys", || (pc.pretend.released.load(SeqCst) == 1).then_some(())).await;
    assert!(begun.elapsed() < Duration::from_secs(6), "removing took {:?}", begun.elapsed());
    let applied = pc.pretend.applied.lock().unwrap().len();
    sleep(Duration::from_millis(500)).await;
    assert_eq!(pc.pretend.applied.lock().unwrap().len(), applied);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_phone_comes_back_after_a_part_crashed() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    pc.pretend.busy.store(true, SeqCst);
    phone.connect(&pc);
    phone.picture().await;
    pc.pretend.crash.store(true, SeqCst);
    phone.link("reconnecting").await;
    phone.link("connected").await;
    assert!(phone.picture().await.key);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slow_pc_skips_old_moves_but_no_click() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    phone.picture().await;
    pc.pretend.slow.store(5, SeqCst);
    let click = |down| Input::Button { button: Button::Left, down };
    for x in 0..5000 {
        phone.viewer.send(input(Input::Move { x, y: 0 }));
        if x == 3000 {
            phone.viewer.send(input(click(true)));
            phone.viewer.send(input(click(false)));
        }
    }
    let last = Input::Move { x: 4999, y: 0 };
    until("the last move", || (pc.pretend.applied.lock().unwrap().last()? == &last).then_some(())).await;
    let applied = pc.pretend.applied.lock().unwrap();
    assert!(applied.len() < 2000, "{} moves", applied.len());
    // The click is still where it was made.
    let at = applied.iter().position(|i| *i == click(true)).unwrap();
    assert_eq!((&applied[at - 1], &applied[at + 1]), (&Input::Move { x: 3000, y: 0 }, &click(false)));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_of_another_account_is_refused() {
    let world = World::new().await;
    let mut stranger = world.phone_of(BOB, "Stranger").await;
    let pc = world.pc(&new_key()).await;
    stranger.connect(&pc);
    assert_eq!(stranger.link("ended").await.as_deref(), Some("removed"));
    assert!(pc.pretend.awake.lock().unwrap().is_empty() && pc.pretend.opened.lock().unwrap().is_empty());
    assert_eq!(stranger.link.here(&pc.link.id()).await, Some(End::Removed));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_that_signed_in_just_now_gets_in_although_google_is_late() {
    let world = World::new().await;
    let pc = world.pc(&new_key()).await;
    world.google.fault(Fault::Late(Duration::from_secs(3)));
    let mut phone = world.phone("Phone").await;
    let begun = Instant::now();
    phone.connect(&pc);
    phone.link("connected").await;
    let took = begun.elapsed().as_secs_f32();
    assert!((1.0..9.0).contains(&took), "{took} s");
    assert!(phone.picture().await.key);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_that_was_removed_elsewhere_is_thrown_out() {
    let world = World::new().await;
    let tablet = world.phone("Tablet").await;
    let (pc, mut phone) = world.both().await;
    let id = phone.link.id();
    assert!(tablet.account.finds(&id).await);
    // At the beginning the PC reads the list twice.
    sleep(Duration::from_secs(4)).await;
    tablet.account.remove(&id).await.unwrap();
    // Now it does not know about this yet. It opens the door at once, looks at the list, and closes it again.
    assert!(pc.account.knows(&id));
    let begun = Instant::now();
    phone.connect(&pc);
    phone.link("connected").await;
    assert!(begun.elapsed() < Duration::from_secs(3), "{:?}", begun.elapsed());
    assert_eq!(phone.link("ended").await.as_deref(), Some("removed"));
    assert!(begun.elapsed() < Duration::from_secs(8), "{:?}", begun.elapsed());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pc_that_signs_out_lets_nobody_in() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    phone.picture().await;
    pc.account.sign_out();
    let begun = Instant::now();
    assert_eq!(phone.link("ended").await.as_deref(), Some("removed"));
    assert_eq!(refused(&phone.link, &pc.link.id()).await, Some(End::Removed));
    assert_eq!(phone.link.here(&pc.link.id()).await, Some(End::Removed));
    // Nobody had to wait for an answer of Google.
    assert!(begun.elapsed() < Duration::from_secs(3), "{:?}", begun.elapsed());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_signs_out_does_not_go_on_seeing_the_pc() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    phone.picture().await;
    phone.account.sign_out();
    let begun = Instant::now();
    assert_eq!(phone.link("ended").await.as_deref(), Some("closed"));
    until("nobody is connected", || pc.host.status().connected.is_none().then_some(())).await;
    assert!(begun.elapsed() < Duration::from_secs(3), "{:?}", begun.elapsed());
}

#[tokio::test(flavor = "multi_thread")]
async fn without_google_the_list_of_before_counts() {
    let world = World::new().await;
    let (key, mut phone, stranger) = (new_key(), world.phone("Phone").await, world.phone_of(BOB, "Stranger").await);
    let pc = world.pc(&key).await;
    world.google.fault(Fault::Silent);
    phone.connect(&pc);
    phone.picture().await;
    pc.host.stop().await;
    pc.link.close().await;
    phone.link("reconnecting").await;
    let again = world.pc(&key).await;
    phone.link("connected").await;
    assert_eq!(refused(&stranger.link, &again.link.id()).await, Some(End::Removed));
    assert_eq!(again.host.status().connected, Some(phone.link.id()));
}

#[tokio::test(flavor = "multi_thread")]
async fn strangers_neither_stand_in_the_way_nor_bother_google() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    let mut strangers = vec![];
    for _ in 0..40 {
        strangers.push(world.device().await);
    }
    let before = world.google.asked();
    let (id, begun) = (pc.link.id(), Instant::now());
    let mut crowd = tokio::task::JoinSet::new();
    for stranger in strangers {
        let id = id.clone();
        crowd.spawn(async move { refused(&stranger, &id).await });
    }
    // All are at the door by now, and those that may wait do so for eight seconds.
    sleep(Duration::from_secs(1)).await;
    let known = Instant::now();
    assert_eq!(phone.link.here(&id).await, Some(End::Closed));
    phone.connect(&pc);
    phone.link("connected").await;
    assert!(known.elapsed() < Duration::from_secs(3), "{:?}", known.elapsed());
    let mut answers = vec![];
    while let Some(why) = timeout(SOON, crowd.join_next()).await.unwrap() {
        answers.push(why.unwrap());
    }
    let count = |end| answers.iter().filter(|why| **why == Some(end)).count();
    assert_eq!((count(End::Removed), count(End::Closing)), (8, 32), "{answers:?}");
    let looks = world.google.asked() - before;
    assert!(looks <= 5, "{looks} looks in {:?}", begun.elapsed());
    assert!(!phone.listen(Duration::from_millis(300)).await.iter().any(|s| matches!(s, Seen::Event(e) if e["e"] == "link")));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pc_tells_its_devices_whether_they_could_connect() {
    let world = World::new().await;
    let (mut tablet, stranger) = (world.phone("Tablet").await, world.phone_of(BOB, "Stranger").await);
    let (pc, phone) = world.both().await;
    let id = pc.link.id();
    assert_eq!(phone.link.here(&id).await, Some(End::Closed));
    // Asking disturbs nobody.
    tablet.connect(&pc);
    tablet.picture().await;
    assert_eq!(phone.link.here(&id).await, Some(End::Closed));
    assert_eq!(stranger.link.here(&id).await, Some(End::Removed));
    let disturbed = |s: &Seen| matches!(s, Seen::Event(e) if e["e"] == "link");
    assert!(!tablet.listen(Duration::from_millis(500)).await.iter().any(disturbed));
    assert_eq!(pc.host.status().connected, Some(tablet.link.id()));
    pc.host.allow(false).await;
    assert_eq!(phone.link.here(&id).await, Some(End::Off));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_phone_shows_which_pcs_are_there() {
    let world = World::new().await;
    let _tablet = world.phone("Tablet").await;
    let (on, off, gone) = (world.pc(&new_key()).await, world.pc(&new_key()).await, world.pc(&new_key()).await);
    off.host.allow(false).await;
    gone.link.close().await;
    let mut phone = world.phone("Phone").await;
    let ids = [&on, &off, &gone].map(|pc| pc.link.id());
    let here = |phone: &Phone| {
        let devices = phone.viewer.overview().devices;
        let here = |id: &String| devices.iter().find(|other| other.device.id == *id).unwrap().here;
        assert!(devices.iter().filter(|other| other.device.platform == "android").all(|other| other.here.is_none()));
        ids.each_ref().map(here)
    };
    assert_eq!((phone.viewer.overview().devices.len(), here(&phone)), (4, [None, None, None]));
    phone.viewer.watched(true);
    let expected = [Some(Here::Yes), Some(Here::Off), Some(Here::No)];
    until("three answers", || (here(&phone) == expected).then_some(())).await;
    // The event says the same.
    let told = |s: &Seen| {
        account(s).is_some_and(|e| {
            let of = |id: &String| e["devices"].as_array().unwrap().iter().find(|d| d["id"] == *id).unwrap()["here"].clone();
            ids.each_ref().map(of) == ["yes", "off", "no"]
        })
    };
    phone.all("the same as an event", &[&told]).await;
    // After a change of the network everybody is asked again at once, whether it is another one or not.
    for (other, allowed, answer) in [(false, true, Here::Yes), (true, false, Here::Off)] {
        off.host.allow(allowed).await;
        phone.viewer.network_changed(other).await;
        until("another answer", || (here(&phone)[1] == Some(answer)).then_some(())).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pc_that_missed_the_first_question_is_not_off_for_long() {
    let (world, key) = (World::new().await, new_key());
    let pc = world.pc(&key).await;
    let id = pc.link.id();
    pc.host.stop().await;
    pc.link.close().await;
    let phone = world.phone("Phone").await;
    let here = || phone.viewer.overview().devices.iter().find(|other| other.device.id == id).unwrap().here;
    phone.viewer.watched(true);
    sleep(Duration::from_secs(4)).await;
    let _again = world.pc(&key).await;
    let start = Instant::now();
    until("it is there", || (here() == Some(Here::Yes)).then_some(())).await;
    // Everybody is asked again only after half a minute.
    assert!(start.elapsed() < Duration::from_secs(12), "{:?}", start.elapsed());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_name_is_everywhere() {
    let world = World::new().await;
    let pc = world.pc(&new_key()).await;
    let mut phone = world.phone("Phone").await;
    phone.account.rename(&pc.link.id(), "Office").await.unwrap();
    pc.account.refresh();
    until("the new name", || (pc.latest.lock().unwrap().as_ref()?.name == "Office").then_some(())).await;
    phone.connect(&pc);
    assert_eq!(phone.message("welcome").await["name"], "Office");
    let named = |s: &Seen| account(s).is_some_and(|e| e["devices"][0]["name"] == "Office" && e["devices"][0]["here"] == "yes");
    phone.all("the PC that it is connected to", &[&named]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_phone_comes_back_after_a_fresh_start_of_its_link() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    pc.pretend.busy.store(true, SeqCst);
    phone.connect(&pc);
    phone.picture().await;
    let begun = Instant::now();
    phone.link.renew().await;
    phone.link("reconnecting").await;
    // It did not have to notice that nothing comes any more.
    assert!(begun.elapsed() < Duration::from_secs(3), "{:?}", begun.elapsed());
    phone.link("connected").await;
    assert!(phone.picture().await.key);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_phone_comes_back_after_nodedesk_restarts_on_the_pc() {
    let world = World::new().await;
    let key = new_key();
    let mut phone = world.phone("Phone").await;
    let pc = world.pc(&key).await;
    phone.connect(&pc);
    phone.picture().await;
    phone.viewer.send(ToHost::Display { id: 2 });
    phone.message("displays").await;
    pc.host.stop().await;
    pc.link.close().await;
    phone.link("reconnecting").await;
    // Clicks meant for the picture from before must not arrive later.
    phone.viewer.send(input(Input::Button { button: Button::Left, down: true }));
    let again = world.pc(&key).await;
    phone.link("connected").await;
    // The chosen screen is still chosen.
    let shown = phone.wait("screen 2", |s| match s { Seen::Picture(p) if p.data[0] == 2 => Some(p.key), _ => None }).await;
    assert!(shown);
    assert!(again.pretend.applied.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lost_phone_that_comes_back_does_not_disturb_anybody() {
    let world = World::new().await;
    let mut tablet = world.phone("Tablet").await;
    let (pc, phone) = world.both().await;
    // Somebody took over while the phone was gone.
    tablet.connect(&pc);
    tablet.picture().await;
    assert_eq!(phone.greet(&pc, true).await.refused().await, Some(End::Replaced));
    assert!(pictures(&tablet.listen(Duration::from_millis(300)).await).iter().all(|p| !p.key));
    // One who asks for the connection gets it.
    let mut asked = phone.greet(&pc, false).await;
    assert!(asked.welcomed().await);
    assert_eq!(tablet.link("ended").await.as_deref(), Some("replaced"));
    // The person at the PC ended it, and that counts until it is asked for again.
    pc.host.end_session().await;
    assert_eq!(asked.refused().await, Some(End::EndedThere));
    assert_eq!(phone.greet(&pc, true).await.refused().await, Some(End::EndedThere));
    assert!(phone.greet(&pc, false).await.welcomed().await);
    assert!(phone.greet(&pc, true).await.welcomed().await);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_newer_phone_is_told_and_nonsense_is_ignored() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    phone.picture().await;
    // Neither a newer version nor silence ends the connection that runs.
    let (newer, mut out, _inn) = phone.link.connect(&pc.link.id()).await.unwrap();
    out.send(&frame(&serde_json::json!({ "t": "hello", "version": VERSION + 1, "name": "", "platform": "", "width": 1, "height": 1, "fps": 1, "sound": false }))).await.unwrap();
    assert_eq!(timeout(SOON, newer.ended()).await.unwrap(), Some(End::OldVersion));
    let (_silent, mut nothing, _inn) = phone.link.connect(&pc.link.id()).await.unwrap();
    nothing.send(&[0, 0]).await.unwrap();
    assert!(!phone.listen(Duration::from_secs(1)).await.iter().any(|s| matches!(s, Seen::Event(e) if e["e"] == "link")));

    let mut bare = phone.greet(&pc, false).await;
    assert!(bare.welcomed().await);
    for nonsense in ["17", "{}", "{\"t\":\"input\"}"] {
        let mut record = (nonsense.len() as u32).to_be_bytes().to_vec();
        record.extend(nonsense.as_bytes());
        bare.out.send(&record).await.unwrap();
    }
    // The PC answers every second in which it heard something, and no other.
    let answered = async { while bare.hear::<ToViewer>().await != ToViewer::Alive {} };
    timeout(Duration::from_secs(3), answered).await.unwrap();
    let silent = async { while bare.hear::<ToViewer>().await != ToViewer::Alive {} };
    assert!(timeout(Duration::from_millis(2500), silent).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_phone_leaves_a_connection_that_went_deaf() {
    let world = World::new().await;
    let mut phone = world.phone("Phone").await;
    // A PC that welcomes the phone and never says anything again.
    let deaf = world.device().await;
    phone.viewer.connect(&deaf.id(), WANT);
    let (session, out, inn) = deaf.accept().await.unwrap().knock().await.unwrap().welcome().await.unwrap();
    let mut pc = Bare { session, out, inn };
    assert!(matches!(pc.hear().await, ToHost::Hello { again: false, .. }));
    pc.out.send(&frame(&ToViewer::Welcome { version: VERSION, name: "PC".into(), displays: vec![], display: 1 })).await.unwrap();
    phone.link("connected").await;
    let begun = Instant::now();
    phone.viewer.send(input(Input::Release));
    sleep(Duration::from_millis(1500)).await;
    phone.viewer.send(input(Input::Release));
    phone.link("reconnecting").await;
    assert!((4..7).contains(&begun.elapsed().as_secs()), "{:?}", begun.elapsed());
    let mut times = vec![];
    while let Ok(record) = pc.inn.next().await {
        if let Some(ToHost::Input { event: Input::Release, at }) = parse(&record) {
            times.push(at);
        }
    }
    // The PC could tell that the first one is much older than the second.
    assert!(matches!(times[..], [first, second] if (1400..2500).contains(&(second - first))), "{times:?}");
    // The next try says that nobody asked for it.
    let (_session, _out, mut inn) = deaf.accept().await.unwrap().knock().await.unwrap().welcome().await.unwrap();
    assert!(matches!(parse(&inn.next().await.unwrap()), Some(ToHost::Hello { again: true, .. })));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_phone_comes_back_when_the_pictures_hang() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    phone.picture().await;
    pc.pretend.hang.store(true, SeqCst);
    let begun = Instant::now();
    // Nobody waits this long for a test, so only the rest of the time is limited.
    sleep(Duration::from_secs(15)).await;
    phone.link("reconnecting").await;
    assert!((19..25).contains(&begun.elapsed().as_secs()), "{:?}", begun.elapsed());
    phone.link("connected").await;
    assert!(phone.picture().await.key);
}

#[tokio::test(flavor = "multi_thread")]
async fn clicks_that_come_much_too_late_are_dropped() {
    let world = World::new().await;
    let (pc, phone) = world.both().await;
    let mut bare = phone.greet(&pc, false).await;
    assert!(bare.welcomed().await);
    let click = |button, down| Input::Button { button, down };
    let text = |text: &str| Input::Text { text: text.into() };
    let at = |event: Input, at| ToHost::Input { event, at };
    let (left, right, middle) = (Button::Left, Button::Right, Button::Middle);
    let all = [
        at(click(left, true), 9000),
        // Happened four seconds before the first one and arrives after it.
        at(click(right, true), 5000),
        at(click(right, false), 5100),
        // Was meant for the place of that click.
        at(text("a"), 8000),
        at(click(middle, true), 9001),
        at(text("b"), 9002),
        // The clock of a phone stands still while it sleeps, so this one only looks late.
        ToHost::Pause { on: true },
        ToHost::Pause { on: false },
        at(click(left, true), 5000),
    ];
    for message in all {
        bare.out.send(&frame(&message)).await.unwrap();
    }
    let expected = [
        click(left, true),
        click(right, false),
        click(middle, true),
        text("b"),
        Input::Release,
        click(left, true),
    ];
    until("all but the late ones", || (*pc.pretend.applied.lock().unwrap() == expected).then_some(())).await;
}
