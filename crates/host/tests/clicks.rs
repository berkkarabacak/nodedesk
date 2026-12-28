//! How long it takes from a click until its result stands on the phone: the real host, the real viewer and the real
//! `video.rs` of the phone app, over real connections. Only the screen of the PC and the decoder of the phone are
//! pretended, and the time that everything needs on its way.
//!
//! A table for all kinds of decoders, near and far, about six minutes:
//! `cargo test --locked --test clicks -- --ignored --nocapture`

mod log {
    pub fn say(line: &str) {
        println!("Phone: {line}");
    }
}

/// With it come its own tests. They run here a second time, on a clock of their own and so in no time.
#[path = "../../../apps/android/core/src/video.rs"]
mod video;

use iroh::address_lookup::memory::MemoryLookup;
use nodedesk_account::pretend::Server;
use nodedesk_account::{Account, Me};
use nodedesk_host::desk::{Desk, Hands, Screen, Sound, Voice};
use nodedesk_host::{Host, Log};
use nodedesk_link::{new_key, Link, Net};
use nodedesk_screen::{Encoded, Part, ScreenError, Still};
use nodedesk_viewer::{Memory, Stage, Viewer, Want};
use nodedesk_wire::files::Target;
use nodedesk_wire::{Button, Display, Input, Picture, SoundFormat, SoundPacket, ToHost, ToViewer};
use std::collections::VecDeque;
use std::io::ErrorKind::Unsupported;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::mpsc::{channel, sync_channel, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};
use video::{Broken, Decoder, Headers, Order, Tell};

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// What happens on both devices. Everything that changes the screen of the PC gets the next number.
#[derive(Default)]
struct Scene {
    newest: AtomicU32,
    /// The numbers that clicks got, one after the other.
    clicked: Mutex<Vec<u32>>,
    /// What the phone showed, and when.
    shown: Mutex<Vec<(u32, Instant)>>,
    /// How many decoders the phone started, and how often it asked for a key picture.
    decoders: AtomicU32,
    asked: AtomicU32,
}

impl Scene {
    fn change(&self) -> u32 {
        self.newest.fetch_add(1, SeqCst) + 1
    }

    /// When the phone showed the result of this click.
    fn seen(&self, click: usize) -> Option<Instant> {
        let number = *self.clicked.lock().unwrap().get(click)?;
        self.shown.lock().unwrap().iter().find(|(shown, _)| *shown >= number).map(|(_, at)| *at)
    }
}

/// A PC on which every click and every turn of the wheel changes something at once, and nothing else does.
struct Pc(Arc<Scene>);

impl Desk for Pc {
    fn displays(&self) -> Vec<Display> {
        vec![Display { id: 1, name: "Screen".into(), width: 1920, height: 1200, primary: true }]
    }

    fn screen(&self, _: u32, _: (u32, u32), _: u32, _: u32) -> Result<Box<dyn Screen>, ScreenError> {
        let scene = self.0.clone();
        Ok(Box::new(Page { scene, drawn: None, key: false, better: false, push: false, repeated: 0 }))
    }

    fn still(&self, _: u32, _: Option<Part>) -> Result<Still, ScreenError> {
        Err(ScreenError::Off)
    }

    fn hands(&self, _: u32) -> Box<dyn Hands> {
        Box::new(Finger(self.0.clone()))
    }

    fn sound(&self) -> Result<Box<dyn Sound>, String> {
        Err("none".into())
    }

    fn microphone(&self) -> bool {
        false
    }

    fn voice(&self, _: u32) -> Result<Box<dyn Voice>, String> {
        Err("none".into())
    }

    fn locked(&self) -> bool {
        false
    }

    fn awake(&self, _: bool, _: bool) {}

    fn save(&self, _: &str, _: u64) -> std::io::Result<Box<dyn Target>> {
        Err(Unsupported.into())
    }

    fn arrived(&self, _: &str, _: &[String]) {}
}

struct Finger(Arc<Scene>);

impl Hands for Finger {
    fn show(&mut self, _: u32) {}

    fn person_acts(&mut self, _: bool) {}

    fn apply(&mut self, input: &Input) {
        match input {
            Input::Wheel { .. } => drop(self.0.change()),
            Input::Button { button: Button::Left, down: true } => {
                let number = self.0.change();
                self.0.clicked.lock().unwrap().push(number);
            }
            _ => {}
        }
    }

    fn write(&mut self, _: &str, _: &dyn Fn() -> bool) {}

    fn paste(&mut self, _: &str) {}

    fn look(&mut self) -> Vec<ToViewer> {
        vec![]
    }

    fn copied(&mut self) -> Option<Vec<PathBuf>> {
        None
    }

    fn lines(&mut self) -> Vec<&'static str> {
        vec![]
    }

    fn release(&mut self) {}
}

/// The screen of the PC. The last bytes of a picture are the number of what it shows. The sizes are about those of
/// real pictures of 1920x1200.
struct Page {
    scene: Arc<Scene>,
    /// The number in the last picture.
    drawn: Option<u32>,
    key: bool,
    better: bool,
    push: bool,
    repeated: usize,
}

/// The size and the way of packing that begin a key picture, as short as can be.
const HEADERS: [u8; 15] = [0, 0, 1, 0x67, 1, 0, 0, 1, 0x68, 1, 0, 0, 1, 0x65, 1];

impl Screen for Page {
    fn size(&self) -> (u32, u32) {
        (1920, 1200)
    }

    fn size_within(&self, _: (u32, u32)) -> (u32, u32) {
        self.size()
    }

    fn next(&mut self, wait: Duration) -> Result<Option<Encoded>, ScreenError> {
        let begun = Instant::now();
        let (better, push) = (std::mem::take(&mut self.better), std::mem::take(&mut self.push));
        let (number, new) = loop {
            let number = self.scene.newest.load(SeqCst);
            let new = self.drawn != Some(number);
            if new || better || push {
                break (number, new);
            }
            if begun.elapsed() >= wait {
                return Ok(None);
            }
            sleep(ms(1));
        };
        let (key, at) = (self.drawn.is_none() || std::mem::take(&mut self.key), nodedesk_screen::now());
        // Reading and packing it.
        sleep(ms(6));
        self.repeated = if new || key { 0 } else { self.repeated + usize::from(better) };
        let bytes = match () {
            _ if key => 90_000,
            _ if new => 12_000,
            _ if better => (16_000 / (self.repeated + 1)).max(1000),
            _ => 100,
        };
        self.drawn = Some(number);
        let mut data = if key { HEADERS.to_vec() } else { vec![0, 0, 1, 0x41, 1] };
        data.resize(bytes - 4, 0x55);
        data.extend(number.to_be_bytes());
        Ok(Some(Encoded { key, new, at, data }))
    }

    fn refresh(&mut self, key: bool) {
        self.better = true;
        self.key |= key;
    }

    fn push(&mut self) {
        self.push = true;
    }

    fn set_bitrate(&mut self, _: u32) {}

    fn set_fps(&mut self, _: u32) {}

    fn steps(&self) -> String {
        "no steps".into()
    }

    fn describe(&self) -> String {
        "pretended".into()
    }
}

/// How the decoder of a phone behaves.
#[derive(Debug, Clone, Copy)]
struct Kind {
    /// So many pictures stay inside until more come.
    keeps: usize,
    /// Key pictures too. Otherwise they come out at once.
    keys: bool,
    /// How long it works on each picture, one after the other.
    needs: Duration,
}

struct Glass(Arc<Scene>, Kind);

impl PartialEq for Glass {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

struct Chip {
    scene: Arc<Scene>,
    kind: Kind,
    /// The id, the number of what it shows, when it is finished, and whether it is a key picture.
    inside: VecDeque<(u32, u32, Instant, bool)>,
    /// When it is finished with all of them.
    free: Instant,
}

impl Decoder for Chip {
    type Surface = Glass;
    const WAYS: usize = 3;

    fn open(Glass(scene, kind): &Glass, _: &Headers, way: usize) -> Result<Self, Broken> {
        // As long as a real one needs.
        sleep(ms(120));
        scene.decoders.fetch_add(1, SeqCst);
        // The last way is Android's own decoder, which keeps nothing.
        let keeps = if way == 2 { 0 } else { kind.keeps };
        let (kind, free) = (Kind { keeps, ..*kind }, Instant::now());
        Ok(Self { scene: scene.clone(), kind, inside: VecDeque::new(), free })
    }

    fn name(&self) -> String {
        format!("pretended, {:?}", self.kind)
    }

    fn put(&mut self, picture: &Picture) -> Result<bool, Broken> {
        if self.inside.len() >= 16 {
            return Ok(false);
        }
        let number = picture.data.last_chunk().map_or(0, |bytes| u32::from_be_bytes(*bytes));
        self.free = self.free.max(Instant::now()) + self.kind.needs;
        self.inside.push_back((picture.id, number, self.free, picture.key));
        Ok(true)
    }

    fn show(&mut self, wait: Duration) -> Result<Option<u32>, Broken> {
        let begun = Instant::now();
        loop {
            let now = Instant::now();
            let done = self.inside.iter().take_while(|(_, _, at, _)| *at <= now).count();
            let free = |(.., key): &(u32, u32, Instant, bool)| *key && !self.kind.keys;
            let key = self.inside.iter().take(done).rposition(free).map_or(0, |n| n + 1);
            let count = key.max(done.min(self.inside.len().saturating_sub(self.kind.keeps)));
            if let Some((id, number, ..)) = self.inside.drain(..count).next_back() {
                self.scene.shown.lock().unwrap().push((number, now));
                return Ok(Some(id));
            }
            if begun.elapsed() >= wait {
                return Ok(None);
            }
            sleep(Duration::from_micros(500));
        }
    }
}

/// One direction between the two devices. Everything arrives in the order in which it left, but later.
#[derive(Clone)]
struct Way(Duration, Sender<(Instant, Thing)>);

type Thing = Box<dyn FnOnce() + Send>;

impl Way {
    fn new(delay: Duration) -> Self {
        let (put, coming) = channel::<(Instant, Thing)>();
        spawn(move || {
            for (at, thing) in coming {
                sleep(at.saturating_duration_since(Instant::now()));
                thing();
            }
        });
        Self(delay, put)
    }

    fn send(&self, thing: impl FnOnce() + Send + 'static) {
        self.1.send((Instant::now() + self.0, Box::new(thing))).ok();
    }
}

/// The phone app around the viewer, like `apps/android/core/src/android/mod.rs`. Pictures need their time to get here.
struct Phone(Sender<Order<Glass>>, Way);

impl Stage for Phone {
    fn event(&self, json: String) {
        let event: serde_json::Value = serde_json::from_str(&json).unwrap();
        if event["e"] == "link" && event["state"] == "ended" {
            self.0.send(Order::Stop).ok();
        }
    }

    fn restart(&self) {
        let orders = self.0.clone();
        self.1.send(move || drop(orders.send(Order::Restart)));
    }

    fn picture(&self, picture: Picture) {
        let orders = self.0.clone();
        self.1.send(move || drop(orders.send(Order::Picture(picture, Instant::now()))));
    }

    fn sound_format(&self, _: SoundFormat) {}

    fn sound(&self, _: SoundPacket) {}

    fn save(&self, _: &str, _: u64) -> std::io::Result<Box<dyn Target>> {
        Err(Unsupported.into())
    }
}

/// What the person does before each click, and for how long.
#[derive(Debug, Clone, Copy)]
struct Habit {
    rounds: u64,
    /// So many turns of the wheel, one every 17 ms.
    scrolls: u64,
    /// The time between scrolling and the click, and after its result. Never quite the same.
    rests: u64,
    /// After that so many clicks 100 ms apart, whatever is shown. As if something small moved all the time. Only
    /// these count then.
    moves: usize,
}

struct Took {
    kind: Kind,
    /// From the wish to connect until the first picture was there.
    first: Duration,
    /// From each click until its result was there. Sorted.
    clicks: Vec<Duration>,
    decoders: u32,
    asked: u32,
}

impl Took {
    fn middle(&self) -> Duration {
        self.clicks[self.clicks.len() / 2]
    }

    fn worst(&self) -> Duration {
        self.clicks[self.clicks.len() - 1]
    }

    fn line(&self) -> String {
        format!(
            "keeps {}, {} | middle {:4} ms, worst {:4} ms | first picture {:4} ms | decoders started: {}, key \
             pictures asked for: {}",
            self.kind.keeps,
            if self.kind.keys { "key pictures too " } else { "no key pictures  " },
            self.middle().as_millis(),
            self.worst().as_millis(),
            self.first.as_millis(),
            self.decoders,
            self.asked
        )
    }
}

/// Longer than anything that a person would wait for.
const NEVER: Duration = Duration::from_secs(8);

async fn sign_in(google: &Server, folder: &Path, link: &Link, platform: &str) -> Account {
    std::fs::create_dir_all(folder).unwrap();
    let (id, version) = (link.id(), "2.0.0".into());
    let me = Me { id: id.clone(), name: platform.into(), platform: platform.into(), version, machine: id };
    google.sign_in(folder, me, "ann@example.com").await
}

/// One phone and one PC, from the first picture to the last click. Everything needs `delay` in each direction.
async fn clicks(kind: Kind, delay: Duration, habit: Habit) -> Took {
    static NUMBER: AtomicU32 = AtomicU32::new(0);
    let name = format!("nodedesk-clicks-{}-{}", std::process::id(), NUMBER.fetch_add(1, SeqCst));
    let folder = std::env::temp_dir().join(name);
    let google = Server::start(0).await.unwrap();
    let scene = Arc::new(Scene::default());

    let net = Net::Only(MemoryLookup::new());
    let pc = Link::open(&new_key(), net.clone()).await.unwrap();
    let phone = Link::open(&new_key(), net).await.unwrap();
    let (pc_folder, phone_folder) = (folder.join("pc"), folder.join("phone"));
    let phone_account = sign_in(&google, &phone_folder, &phone, "android").await;
    let pc_account = sign_in(&google, &pc_folder, &pc, "windows").await;
    let log = Log::new(|line| println!("PC: {line}"));
    let host = Host::start(pc.clone(), &pc_folder, pc_account, Arc::new(Pc(scene.clone())), log, |_| ());
    let (orders, coming) = channel();
    let (to_pc, to_phone) = (Way::new(delay), Way::new(delay));
    let stage = Arc::new(Phone(orders.clone(), to_phone));
    let viewer = Viewer::open(phone, phone_account, Memory::open(&phone_folder), stage);
    spawn({
        let (scene, viewer, to_pc) = (scene.clone(), viewer.clone(), to_pc.clone());
        move || {
            video::run::<Chip>(&coming, |news| {
                let viewer = viewer.clone();
                match news {
                    Tell::Shown(id) => to_pc.send(move || viewer.shown(id)),
                    Tell::NeedKey => {
                        scene.asked.fetch_add(1, SeqCst);
                        to_pc.send(move || viewer.send(ToHost::NeedKey));
                    }
                }
            })
        }
    });
    let (done, _answer) = sync_channel(1);
    orders.send(Order::Surface(Some(Glass(scene.clone(), kind)), done)).ok();
    let begun = Instant::now();
    viewer.connect(&pc.id(), Want { width: 2712, height: 2712, fps: 60, sound: false });

    let person = {
        let (scene, viewer) = (scene.clone(), viewer.clone());
        move || {
            let act = |event| {
                let viewer = viewer.clone();
                to_pc.send(move || viewer.send(ToHost::Input { event, at: 0 }));
            };
            let until = |time: Duration, done: &dyn Fn() -> Option<Instant>| {
                let start = Instant::now();
                loop {
                    match done() {
                        Some(at) => return at,
                        None if start.elapsed() >= time => return start + time,
                        None => sleep(ms(5)),
                    }
                }
            };
            let first = until(NEVER * 2, &|| scene.shown.lock().unwrap().first().map(|(_, at)| *at)) - begun;
            sleep(ms(1000));
            let mut clicks = vec![];
            for round in 0..habit.rounds {
                for _ in 0..habit.scrolls {
                    act(Input::Wheel { dx: 0, dy: -120 });
                    sleep(ms(17));
                }
                sleep(ms(habit.rests + round * 53 % 400));
                let clicked = Instant::now();
                for down in [true, false] {
                    act(Input::Button { button: Button::Left, down });
                }
                clicks.push(until(NEVER, &|| scene.seen(round as usize)) - clicked);
                sleep(ms(habit.rests + round * 97 % 400));
            }
            if habit.moves > 0 {
                let mut moved = vec![];
                for _ in 0..habit.moves {
                    moved.push(Instant::now());
                    act(Input::Button { button: Button::Left, down: true });
                    sleep(ms(100));
                }
                let before = habit.rounds as usize;
                clicks = moved.iter().enumerate().map(|(n, at)| until(NEVER, &|| scene.seen(before + n)) - *at).collect();
            }
            clicks.sort_unstable();
            (first, clicks)
        }
    };
    let (first, clicks) = tokio::task::spawn_blocking(person).await.unwrap();
    viewer.disconnect();
    // The PC writes its last line then.
    tokio::time::sleep(ms(500)).await;
    drop(host);
    std::fs::remove_dir_all(&folder).ok();
    let (decoders, asked) = (scene.decoders.load(SeqCst), scene.asked.load(SeqCst));
    Took { kind, first, clicks, decoders, asked }
}

/// The same with all these decoders at the same time.
async fn with(kinds: &[(usize, bool)], needs: Duration, delay: Duration, habit: Habit) -> Vec<Took> {
    let all: Vec<_> = kinds.iter().map(|(keeps, keys)| Kind { keeps: *keeps, keys: *keys, needs }).collect();
    let all: Vec<_> = all.into_iter().map(|kind| tokio::spawn(clicks(kind, delay, habit))).collect();
    let mut took = vec![];
    for one in all {
        took.push(one.await.unwrap());
    }
    took.iter().for_each(|took| println!("{}", took.line()));
    took
}

/// In one direction, at home and on a mobile network.
const NEAR: Duration = ms(5);
const FAR: Duration = ms(60);

/// How long the decoder of a phone needs for a picture.
const QUICK: Duration = ms(8);
const SLOW: Duration = ms(30);

const SHORT: Habit = Habit { rounds: 12, scrolls: 20, rests: 350, moves: 0 };

/// Two seconds were the fault: so long the phone waited for a picture that its decoder kept to itself.
#[tokio::test(flavor = "multi_thread")]
async fn a_click_shows_soon_whatever_the_decoder_keeps() {
    let kinds = [(0, false), (1, false), (2, false), (4, false), (1, true)];
    let (near, far) = tokio::join!(with(&kinds, QUICK, NEAR, SHORT), with(&kinds[..2], QUICK, FAR, SHORT));
    for took in near {
        let most = if took.kind.keeps < 2 { ms(150) } else { ms(400) };
        assert!(took.middle() < most && took.worst() < ms(1000), "{}", took.line());
        assert_eq!((took.decoders, took.asked), (1, 0), "{}", took.line());
    }
    for took in far {
        assert!(took.middle() < ms(500) && took.worst() < ms(1500), "{}", took.line());
        assert_eq!((took.decoders, took.asked), (1, 0), "{}", took.line());
    }
}

/// The small pushes that let a picture out of a decoder must not keep a slow one busy until the next change.
#[tokio::test(flavor = "multi_thread")]
async fn what_moves_all_the_time_shows_soon() {
    let habit = Habit { rounds: 5, scrolls: 0, rests: 300, moves: 60 };
    let kinds = [(0, false), (1, false), (2, false)];
    let (slow, quick) = tokio::join!(with(&kinds[..2], SLOW, NEAR, habit), with(&kinds, QUICK, NEAR, habit));
    for took in slow.into_iter().chain(quick) {
        let most = if took.kind.keeps < 2 { ms(100) } else { ms(200) };
        assert!(took.middle() < most, "{}", took.line());
        assert_eq!((took.decoders, took.asked), (1, 0), "{}", took.line());
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "takes minutes and only prints a table"]
async fn the_whole_table() {
    let kinds = [(0, false), (1, false), (2, false), (4, false), (1, true), (2, true), (4, true)];
    let scrolling = Habit { rounds: 12, scrolls: 60, rests: 900, moves: 0 };
    let moving = Habit { rounds: 5, scrolls: 0, rests: 300, moves: 60 };
    for (delay, needs) in [(NEAR, QUICK), (NEAR, SLOW), (FAR, QUICK), (FAR, SLOW)] {
        for (what, habit) in [("scrolling and clicks", scrolling), ("something moves all the time", moving)] {
            println!("{} ms in each direction, {} ms for a picture, {what}", delay.as_millis(), needs.as_millis());
            with(&kinds, needs, delay, habit).await;
        }
    }
}
