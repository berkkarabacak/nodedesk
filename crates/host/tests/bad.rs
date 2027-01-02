//! What a person sees when the network is bad: the real host and the real viewer over a pretended line that loses
//! packets, stands still or gets slow. Only the screen and the decoder are pretended.
//!
//! The whole table, about a minute:
//! `cargo test --release --locked --test bad -- --ignored --nocapture`

#[path = "bad/air.rs"]
mod air;

use air::{Air, Weather};
use iroh::address_lookup::memory::MemoryLookup;
use nodedesk_account::pretend::Server;
use nodedesk_account::{Account, Me};
use nodedesk_host::desk::{Desk, Hands, Screen, Sound, Voice};
use nodedesk_host::{Host, Log};
use nodedesk_link::{id_of, new_key, Link, Net, Rules, NO_PATCHES};
use nodedesk_screen::{Encoded, Part, ScreenError, Still};
use nodedesk_viewer::{Memory, Stage, Viewer, Want};
use nodedesk_wire::files::Target;
use nodedesk_wire::{Button, Display, Input, Picture, SoundFormat, SoundPacket, ToHost, ToViewer};
use noq_proto::congestion::CubicConfig;
use std::io::ErrorKind::Unsupported;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// What stands on the screen of the PC, and what the viewer saw of it.
struct Scene {
    begun: Instant,
    /// Everything moves all the time. Otherwise it is a page on which only clicks change something.
    film: bool,
    clicks: AtomicU32,
    /// When a picture was made and when it was seen, in microseconds, and the last click in it.
    seen: Mutex<Vec<(u64, u64, u32)>>,
    bytes: AtomicU64,
}

impl Scene {
    fn now(&self) -> u64 {
        self.begun.elapsed().as_micros() as u64
    }
}

struct Pc(Arc<Scene>);

impl Desk for Pc {
    fn displays(&self) -> Vec<Display> {
        vec![Display { id: 1, name: "Screen".into(), width: 1920, height: 1200, primary: true }]
    }

    fn screen(&self, _: u32, _: (u32, u32), fps: u32, rate: u32) -> Result<Box<dyn Screen>, ScreenError> {
        let next = Instant::now();
        Ok(Box::new(Page { scene: self.0.clone(), clicks: None, key: true, better: None, push: false, fps, rate, made: None, next }))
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
        if matches!(input, Input::Button { button: Button::Left, down: true }) {
            self.0.clicks.fetch_add(1, SeqCst);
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

/// An encoder that keeps to the rate it is told.
struct Page {
    scene: Arc<Scene>,
    /// The clicks in the last picture.
    clicks: Option<u32>,
    key: bool,
    /// How often the page was made better since the last change, if it is to happen again now.
    better: Option<u32>,
    push: bool,
    fps: u32,
    rate: u32,
    /// When the last picture was made, and when the film goes on.
    made: Option<Instant>,
    next: Instant,
}

impl Screen for Page {
    fn size(&self) -> (u32, u32) {
        (1920, 1200)
    }

    fn size_within(&self, _: (u32, u32)) -> (u32, u32) {
        self.size()
    }

    fn next(&mut self, wait: Duration) -> Result<Option<Encoded>, ScreenError> {
        let begun = Instant::now();
        let (new, push) = loop {
            let film = self.scene.film && Instant::now() >= self.next;
            if self.key || film || self.clicks != Some(self.scene.clicks.load(SeqCst)) {
                break (true, false);
            }
            if self.better.is_some() || self.push {
                break (false, self.better.is_none());
            }
            if begun.elapsed() >= wait {
                return Ok(None);
            }
            sleep(ms(1));
        };
        let made = self.scene.now();
        let clicks = self.scene.clicks.load(SeqCst);
        // As in `budget.rs`: what the line could have carried since the last picture.
        let time = self.made.replace(Instant::now()).map_or(0.017, |at| at.elapsed().as_secs_f64());
        let share = (f64::from(self.rate) / 8.0 * time.min(0.045)) as usize;
        let bytes = match () {
            _ if self.key => (self.rate as usize / 32).clamp(20_000, 120_000),
            _ if new && self.scene.film => share,
            _ if new => 12_000,
            _ if push => 100,
            _ => 5_000,
        };
        sleep(ms(5));
        self.next = (self.next + Duration::from_secs(1) / self.fps.max(1)).max(Instant::now() - ms(20));
        self.clicks = Some(clicks);
        let key = std::mem::take(&mut self.key);
        (self.better, self.push) = (None, false);
        let mut data = vec![0x55; bytes.max(100)];
        data[..8].copy_from_slice(&made.to_be_bytes());
        data[8..12].copy_from_slice(&clicks.to_be_bytes());
        Ok(Some(Encoded { key, new, at: nodedesk_screen::now(), data }))
    }

    fn refresh(&mut self, key: bool) {
        self.better = Some(0);
        self.key |= key;
    }

    fn push(&mut self) {
        self.push = true;
    }

    fn set_bitrate(&mut self, rate: u32) {
        self.rate = rate;
    }

    fn set_fps(&mut self, fps: u32) {
        self.fps = fps;
    }

    fn steps(&self) -> String {
        "no steps".into()
    }

    fn describe(&self) -> String {
        "pretended".into()
    }
}

/// Shows every picture after the time that a decoder needs.
struct Eyes(Sender<(Picture, Instant)>, Lines);

type Lines = Arc<Mutex<Vec<String>>>;

impl Stage for Eyes {
    fn event(&self, event: String) {
        self.1.lock().unwrap().push(event);
    }

    fn restart(&self) {}

    fn picture(&self, picture: Picture) {
        self.0.send((picture, Instant::now())).ok();
    }

    fn sound_format(&self, _: SoundFormat) {}

    fn sound(&self, _: SoundPacket) {}

    fn save(&self, _: &str, _: u64) -> std::io::Result<Box<dyn Target>> {
        Err(Unsupported.into())
    }
}

async fn sign_in(google: &Server, folder: &Path, link: &Link, platform: &str) -> Account {
    std::fs::create_dir_all(folder).unwrap();
    let (id, version) = (link.id(), "2.0.0".into());
    let me = Me { id: id.clone(), name: platform.into(), platform: platform.into(), version, machine: id };
    google.sign_in(folder, me, "ann@example.com").await
}

/// What happens on the line while somebody looks.
#[derive(Debug, Clone, Copy)]
enum Event {
    Nothing,
    /// Nothing gets through for so long, every five seconds.
    Breaks(Duration),
    /// For eight seconds in the middle the line carries only so many bits per second.
    Slow(f64),
}

#[derive(Debug, Clone, Copy)]
struct Case {
    name: &'static str,
    forwarded: bool,
    weather: Weather,
    event: Event,
}

const fn case(name: &'static str, mbps: f64, delay: u64, loss: f64, event: Event) -> Case {
    Case { name, forwarded: false, weather: Weather { rate: mbps * 1e6, delay: ms(delay), loss, queue: ms(120) }, event }
}

const CASES: [Case; 12] = [
    case("at home", 300.0, 2, 0.0, Event::Nothing),
    // Cards that save power between two packets.
    case("at home, dozing", 300.0, 12, 0.0, Event::Nothing),
    case("good Wi-Fi", 50.0, 4, 0.0, Event::Nothing),
    case("1 % lost", 30.0, 12, 0.01, Event::Nothing),
    case("3 % lost", 30.0, 12, 0.03, Event::Nothing),
    case("5 % lost", 30.0, 12, 0.05, Event::Nothing),
    case("mobile, 2 % lost", 10.0, 40, 0.02, Event::Nothing),
    case("far, 1 % lost", 20.0, 65, 0.01, Event::Nothing),
    case("slow, 2 % lost", 2.0, 30, 0.02, Event::Nothing),
    case("breaks of 0.4 s", 30.0, 15, 0.0, Event::Breaks(ms(400))),
    case("suddenly 1.5 Mbit/s", 20.0, 20, 0.0, Event::Slow(1.5e6)),
    // A forwarding server that lets nothing wait: whatever is too much gets lost.
    Case {
        name: "strict server",
        forwarded: true,
        weather: Weather { rate: 4e6, delay: ms(55), loss: 0.005, queue: ms(12) },
        event: Event::Nothing,
    },
];

/// How long somebody looks for a table. The first seconds do not count.
const LOOK: Duration = ms(24_000);
const FIRST: Duration = ms(4_000);

struct Took {
    /// How old the newest picture was, looked at every 5 ms, in milliseconds and sorted.
    ages: Vec<u64>,
    /// How long clicks took to be seen, sorted.
    clicks: Vec<u64>,
    /// The times without a new picture that a person notices.
    stops: Vec<u64>,
    kbps: u64,
    fps: u64,
    lost: (u64, u64),
    /// The log of the PC, and what the viewer told its app.
    said: Vec<String>,
    events: Vec<String>,
}

impl Took {
    fn line(&self) -> String {
        let three = |sorted| [0.5, 0.95, 1.0].map(|of| format!("{:4}", part(sorted, of))).join(" ");
        format!(
            "click {} ms | age {} ms | stops {:3}, {:5} ms | {:5} kbit/s {:2} fps | lost {:.1} %",
            three(&self.clicks),
            three(&self.ages),
            self.stops.len(),
            self.stops.iter().sum::<u64>(),
            self.kbps,
            self.fps,
            self.lost.1 as f64 * 100.0 / self.lost.0.max(1) as f64,
        )
    }
}

fn part(sorted: &[u64], of: f64) -> u64 {
    sorted.get(((sorted.len() as f64 - 1.0) * of) as usize).copied().unwrap_or(0)
}

async fn look(case: Case, film: bool, rules: Option<Rules>, time: Duration) -> Took {
    static NUMBER: AtomicU32 = AtomicU32::new(0);
    let number = NUMBER.fetch_add(1, SeqCst);
    let folder = std::env::temp_dir().join(format!("nodedesk-bad-{}-{number}", std::process::id()));
    let google = Server::start(0).await.unwrap();
    let (clicks, seen, bytes) = Default::default();
    let scene = Arc::new(Scene { begun: Instant::now(), film, clicks, seen, bytes });

    let air = Air { forwarded: case.forwarded, ..Air::default() };
    let list = MemoryLookup::new();
    let (pc_key, phone_key) = (new_key(), new_key());
    let net = |key, dice| Net::Through(list.clone(), air.device(&id_of(key), case.weather, dice), rules.clone());
    let pc = Link::open(&pc_key, net(&pc_key, 0x9e37_79b9_7f4a_7c15)).await.unwrap();
    let phone = Link::open(&phone_key, net(&phone_key, 0xd1b5_4a32_d192_ed03)).await.unwrap();
    // The library tells nobody about lines like these.
    for link in [&pc, &phone] {
        list.add_endpoint_info(air.address(&link.id()));
    }
    let (pc_folder, phone_folder) = (folder.join("pc"), folder.join("phone"));
    let phone_account = sign_in(&google, &phone_folder, &phone, "android").await;
    let pc_account = sign_in(&google, &pc_folder, &pc, "windows").await;
    let loud = std::env::var_os("LOUD").is_some();
    let (said, events) = (Lines::default(), Lines::default());
    let log = Log::new({
        let said = said.clone();
        move |line| {
            said.lock().unwrap().push(line.into());
            if loud {
                println!("{}: {line}", case.name);
            }
        }
    });
    let host = Host::start(pc.clone(), &pc_folder, pc_account, Arc::new(Pc(scene.clone())), log, |_| ());
    let (put, coming) = channel::<(Picture, Instant)>();
    let (pc_id, phone_id) = (pc.id(), phone.id());
    let viewer = Viewer::open(phone, phone_account, Memory::open(&phone_folder), Arc::new(Eyes(put, events.clone())));
    spawn({
        let (scene, viewer) = (scene.clone(), viewer.clone());
        move || {
            for (picture, at) in coming {
                sleep((at + ms(8)).saturating_duration_since(Instant::now()));
                let made = u64::from_be_bytes(picture.data[..8].try_into().unwrap());
                let clicks = u32::from_be_bytes(picture.data[8..12].try_into().unwrap());
                scene.bytes.fetch_add(picture.data.len() as u64, SeqCst);
                scene.seen.lock().unwrap().push((made, scene.now(), clicks));
                viewer.shown(picture.id);
            }
        }
    });
    viewer.connect(&pc_id, Want { width: 1920, height: 1920, fps: 60, sound: false });

    let person = {
        let (scene, viewer, air) = (scene.clone(), viewer.clone(), air.clone());
        move || {
            while scene.seen.lock().unwrap().is_empty() {
                assert!(scene.begun.elapsed() < ms(30_000), "{}: no picture", case.name);
                sleep(ms(5));
            }
            let start = Instant::now();
            sleep(FIRST);
            let (from, before) = (scene.now(), scene.bytes.load(SeqCst));
            let mut clicked = vec![];
            let mut broke = Instant::now();
            for round in 0u64.. {
                let since = start.elapsed();
                if since >= time {
                    break;
                }
                match case.event {
                    Event::Breaks(time) if broke.elapsed() >= ms(5000) => {
                        broke = Instant::now();
                        air.stops(time);
                    }
                    Event::Slow(rate) => {
                        let now = (ms(9000)..ms(17_000)).contains(&since);
                        air.becomes(|weather| weather.rate = if now { rate } else { case.weather.rate });
                    }
                    _ => {}
                }
                clicked.push(scene.now());
                for down in [true, false] {
                    viewer.send(ToHost::Input { event: Input::Button { button: Button::Left, down }, at: 0 });
                }
                sleep(ms(330 + round * 53 % 200));
            }
            let (to, after) = (scene.now(), scene.bytes.load(SeqCst));
            sleep(ms(1500));
            (from, to, after - before, clicked)
        }
    };
    let (from, to, bytes, clicked) = tokio::task::spawn_blocking(person).await.unwrap();
    viewer.disconnect();
    let lost = air.count(&phone_id);
    tokio::time::sleep(ms(200)).await;
    drop(host);
    std::fs::remove_dir_all(&folder).ok();

    let seen = scene.seen.lock().unwrap();
    let mut clicks: Vec<u64> = clicked
        .iter()
        .enumerate()
        .map(|(n, at)| seen.iter().find(|(_, _, clicks)| *clicks > n as u32).map_or(9999, |s| (s.1 - at) / 1000))
        .collect();
    clicks.sort_unstable();
    let (mut ages, mut next) = (vec![], 0);
    for time in (from..to).step_by(5000) {
        while seen.get(next + 1).is_some_and(|(_, at, _)| *at <= time) {
            next += 1;
        }
        ages.push((time - seen[next].0) / 1000);
    }
    ages.sort_unstable();
    let within: Vec<_> = seen.iter().filter(|(_, at, _)| (from..to).contains(at)).collect();
    let stops = within.windows(2).map(|two| (two[1].1 - two[0].1) / 1000).filter(|gap| *gap > 150).collect();
    let (kbps, fps) = (bytes * 8000 / (to - from), within.len() as u64 * 1_000_000 / (to - from));
    let (said, events) = (said.lock().unwrap().clone(), events.lock().unwrap().clone());
    Took { ages, clicks, stops, kbps, fps, lost, said, events }
}

/// To see how it was up to version 2.7.0.
fn before() -> bool {
    std::env::var_os("BEFORE").is_some()
}

async fn table(film: bool) {
    // As in the real thing. The pretended line keeps its own time.
    let _quick = std::env::var_os("USUAL").is_none().then(nodedesk_controls::quick::Quick::new);
    NO_PATCHES.store(before(), SeqCst);
    let rules = before().then(|| Rules(Arc::new(CubicConfig::default())));
    let runs: Vec<_> = CASES.iter().map(|case| (case.name, tokio::spawn(look(*case, film, rules.clone(), LOOK)))).collect();
    for (name, run) in runs {
        println!("{} | {name:20} | {}", if film { "film" } else { "page" }, run.await.unwrap().line());
    }
}

/// Half a minute. `BEFORE=1` shows how it was up to version 2.7.0, `USUAL=1` how it is without precise timers.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "only prints a table"]
async fn table_with_a_film() {
    table(true).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "only prints a table"]
async fn table_with_a_page() {
    table(false).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn both_sides_say_that_there_is_no_direct_way() {
    let case = Case { forwarded: true, ..case("forwarded", 30.0, 12, 0.0, Event::Nothing) };
    let took = look(case, true, None, ms(12_000)).await;
    let about: Vec<_> = took.said.iter().filter(|line| line.contains("irect")).collect();
    // The other side has said by then what it knows.
    assert!(about[0].starts_with("No direct way after 1") && about[0].contains("There: "), "{about:?}");
    assert!(about.len() == 2 && about[1].starts_with("Direct for 0 of 1"), "{about:?}");
    // Once by itself, also if there was a direct way.
    assert_eq!(took.said.iter().filter(|line| line.starts_with("Here: ")).count(), 1, "{:?}", took.said);
    let stats: Vec<_> = took.events.iter().filter(|event| event.contains(r#""e":"stats""#)).collect();
    let far = |event: &String| event.contains(r#""detour":""#);
    assert!(!far(stats[5]) && far(stats[stats.len() - 1]), "{stats:?}");
}

/// Up to version 2.7.0 this gave a tenth of the pictures' data, and every loss held up the pictures after it.
#[tokio::test(flavor = "multi_thread")]
async fn lost_packets_do_not_hold_up_the_pictures() {
    let case = case("5 % lost, far", 30.0, 40, 0.05, Event::Nothing);
    let took = look(case, true, None, ms(12_000)).await;
    println!("{}", took.line());
    // Without repairs a loss costs one more trip of 80 ms.
    assert!(took.kbps > 4_000 && took.fps > 40 && part(&took.ages, 0.5) < 120, "{}", took.line());
}
