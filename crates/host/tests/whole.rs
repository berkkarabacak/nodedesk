//! A PC and its viewers, connected for real on one computer. Only the PC's
//! screen, hands and sound are pretended, and the Google that all sign in to.

use iroh::address_lookup::memory::MemoryLookup;
use nodedesk_account::pretend::{Fault, Server};
use nodedesk_account::{Account, Me, State};
use nodedesk_host::desk::{Check, Dark, Desk, Fit, Hands, Heard, Quiet, Refused, Screen, Scribe, Shape, Sound, Voice, Wish};
use nodedesk_host::helper::{pretend, Service, MODELS};
use nodedesk_host::{Host, Log, Status};
use nodedesk_link::{new_key, ConnectError, Link, Net, Reader, Session, Writer};
use nodedesk_screen::{Encoded, Part, ScreenError, Still};
use nodedesk_viewer::{Fetch, Here, Job, Memory, Other, Stage, Viewer, Want};
use nodedesk_wire::files::{Landing, Source, Target};
use nodedesk_wire::{
    frame, parse, Area, Button, Cable, Display, End, Entry, FileHead, FileInfo, Input, News, Paste, Picture, Quality, SoundDevice, SoundFormat, SoundKind, SoundPacket,
    Order as Task, ScreenState, ToHost, ToViewer, Trouble, FILES, VERSION,
    VOICE,
};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::time::{sleep, timeout};

#[path = "whole/door.rs"]
mod door;
#[path = "whole/copied.rs"]
mod copied;
#[path = "whole/files.rs"]
mod files;
#[path = "whole/pasted.rs"]
mod pasted;
#[path = "whole/several.rs"]
mod several;
#[path = "whole/tabs.rs"]
mod tabs;

const ANN: &str = "ann@example.com";
const BOB: &str = "bob@example.com";
const SOON: Duration = Duration::from_secs(20);
const WANT: Want = Want { width: 2712, height: 2712, fps: 60, sound: true };

/// The id, the largest picture and the pictures per second of an opened screen.
type Opened = (u32, (u32, u32), u32);

/// A PC with two screens. Every byte of a picture is the id of its screen. Only in the last byte of one that shows
/// something is the number of clicks and turns that it shows.
#[derive(Default)]
struct Pretend {
    locked: AtomicBool,
    /// Something on the PC can look at the lock screen.
    guard: AtomicBool,
    /// Something moves on the screen all the time.
    busy: AtomicBool,
    /// A click and a turn of the wheel change something on the screen, and so often they did.
    reacts: AtomicBool,
    reactions: AtomicU32,
    unplugged: AtomicBool,
    /// The next picture crashes the thread that makes it.
    crash: AtomicBool,
    /// The next picture never comes.
    hang: AtomicBool,
    /// Windows needs this many milliseconds for one click or key.
    slow: AtomicU32,
    applied: Mutex<Vec<Input>>,
    /// What of it came from the helper.
    helped: Mutex<Vec<Input>>,
    person: AtomicBool,
    pasted: Mutex<Vec<String>>,
    copied: Mutex<Option<String>>,
    /// Somebody copies this picture on the PC.
    picture: Mutex<Option<Vec<u8>>>,
    /// The pictures that came from viewers.
    pictures: Mutex<Vec<Vec<u8>>>,
    /// The person turned the shared clipboard off.
    apart: AtomicBool,
    /// Somebody copies these files on the PC. An empty list is something else.
    files: Mutex<Option<Vec<PathBuf>>>,
    downloads: Disk,
    /// The files of each notice.
    arrived: Mutex<Vec<Vec<String>>>,
    /// Who sent them.
    senders: Mutex<Vec<String>>,
    released: AtomicU32,
    awake: Mutex<Vec<(bool, bool)>>,
    /// Whether files keep the PC awake, every time that this was said.
    files_move: Mutex<Vec<bool>>,
    opened: Mutex<Vec<Opened>>,
    /// So many screens are open at the moment.
    open: AtomicU32,
    /// A screen stays open for so many milliseconds while the viewer is in the background. 0 is the usual time.
    patience: AtomicU32,
    /// The PC has no virtual microphone.
    deaf: AtomicBool,
    /// The virtual microphone stops working.
    broken: AtomicBool,
    /// Nobody at the PC approves a virtual microphone.
    refuses: AtomicBool,
    /// What was turned into text: the language and the samples of each time.
    speech: Mutex<Vec<(String, Vec<i16>)>>,
    /// So many are being turned into text at the moment.
    scribes: AtomicU32,
    /// What the programs hear: the samples per second and the samples of each time that the microphone was on.
    heard: Mutex<Vec<(u32, Vec<i16>)>>,
    /// So many voices are open at the moment.
    voices: AtomicU32,
    /// The loudspeakers and microphones of the PC.
    devices: Mutex<(Vec<SoundDevice>, Vec<SoundDevice>)>,
    /// So many viewers look at them at the moment, and the microphone of the PC is open.
    checks: AtomicU32,
    /// So often the PC played the two tones.
    chimes: AtomicU32,
    /// So many viewers want the loudspeakers to be silent at the moment, and they are.
    silent: AtomicU32,
    /// So many viewers want the screens to be black at the moment, and they are.
    dark: AtomicU32,
    /// Every shape that a viewer wanted for a screen, and `None` when the screen got its own one back at once.
    shapes: Mutex<Vec<(u32, Option<Wish>)>>,
    /// Which screen is the virtual one, and which sizes it was told.
    unseen: AtomicU32,
    learned: Mutex<Vec<(u32, (u32, u32))>>,
    /// Another device has the screen in its shape.
    taken: AtomicBool,
    /// Files of a viewer that can be pasted here.
    promised: Mutex<Option<(Vec<Entry>, Fetch)>>,
    /// The network cards that may wake the PC.
    cards: Mutex<Vec<String>>,
    /// Somebody at the PC presses keys, so the screens cannot be black.
    pressed: AtomicBool,
    /// Every picture for the helper.
    stills: Mutex<Vec<(u32, Option<Part>)>>,
    /// What viewers said about wanting to hear of fields for text.
    fields: Mutex<Vec<bool>>,
    /// The times of the clicks for which programs would be asked.
    clicked: Mutex<Vec<u32>>,
    /// What is said next, such as an answer about a field.
    news: Mutex<Vec<ToViewer>>,
}

/// The Downloads folder of a device.
#[derive(Clone, Default)]
struct Disk(Arc<(Mutex<PathBuf>, AtomicBool, AtomicBool)>);

impl Disk {
    fn at(&self, folder: &Path) {
        *self.0 .0.lock().unwrap() = folder.join("downloads");
    }

    /// Every write takes its time.
    fn slow(&self, yes: bool) {
        self.0 .1.store(yes, SeqCst);
    }

    /// No byte fits any more.
    fn full(&self, yes: bool) {
        self.0 .2.store(yes, SeqCst);
    }

    fn save(&self, name: &str, size: u64) -> std::io::Result<Box<dyn Target>> {
        let landing = Box::new(Landing::begin(&self.0 .0.lock().unwrap(), name, size)?);
        Ok(Box::new(Saving { landing, disk: self.clone() }))
    }

    fn read(&self, name: &str) -> Vec<u8> {
        std::fs::read(self.0 .0.lock().unwrap().join(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    fn names(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(&*self.0 .0.lock().unwrap()) else { return vec![] };
        let mut names: Vec<_> = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    /// Nothing is left of a file that did not arrive, a moment later.
    async fn becomes(&self, names: &[&str]) {
        until(&format!("only {names:?} in Downloads"), || (self.names() == names).then_some(())).await;
    }
}

struct Saving {
    landing: Box<Landing>,
    disk: Disk,
}

impl Target for Saving {
    fn write(&mut self, data: &[u8]) -> std::io::Result<()> {
        if self.disk.0 .1.load(SeqCst) {
            std::thread::sleep(Duration::from_millis(30));
        }
        if self.disk.0 .2.load(SeqCst) {
            return Err(std::io::ErrorKind::StorageFull.into());
        }
        self.landing.write(data)
    }

    fn finish(self: Box<Self>) -> std::io::Result<String> {
        self.landing.finish()
    }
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
        self.0.open.fetch_add(1, SeqCst);
        let whole = (shown.width, shown.height);
        let (pc, size, dark) = (self.0.clone(), nodedesk_wire::fit(whole, limit), self.locked());
        Ok(Box::new(PretendScreen { pc, dark, id, whole, size, fresh: true, key: true, again: false, push: false, drawn: 0, reactions: 0 }))
    }

    fn still(&self, id: u32, part: Option<Part>) -> Result<Still, ScreenError> {
        self.0.stills.lock().unwrap().push((id, part));
        // The first bytes of a JPEG file.
        Ok(Still { size: (1000, 500), jpeg: vec![0xff, 0xd8, 0xff, 0xe0] })
    }

    fn hands(&self, _: u32) -> Box<dyn Hands> {
        Box::new(PretendHands(self.0.clone()))
    }

    fn sound(&self) -> Result<Box<dyn Sound>, String> {
        Ok(Box::new(PretendSound))
    }

    fn quiet(&self) -> Box<dyn Quiet> {
        Box::new(PretendQuiet(self.0.clone(), AtomicBool::new(false)))
    }

    fn dark(&self) -> Option<Box<dyn Dark>> {
        if self.0.pressed.load(SeqCst) {
            return None;
        }
        self.0.dark.fetch_add(1, SeqCst);
        Some(Box::new(PretendDark(self.0.clone())))
    }

    fn fit(&self, display: u32, wish: &Wish) -> Result<(Box<dyn Fit>, Shape), Refused> {
        if self.0.taken.load(SeqCst) {
            return Err(Refused::Taken);
        }
        let fit = PretendFit(self.0.clone(), display);
        let shape = fit.change(wish)?;
        Ok((Box::new(fit), shape))
    }

    fn unseen(&self, display: u32) -> bool {
        self.0.unseen.load(SeqCst) == display
    }

    fn learn(&self, display: u32, wish: &Wish) {
        self.0.learned.lock().unwrap().push((display, wish.room));
    }

    fn promise(&self, files: Vec<Entry>, fetch: Fetch) -> Option<Box<dyn Send>> {
        *self.0.promised.lock().unwrap() = Some((files, fetch));
        Some(Box::new(PretendPromise(self.0.clone())))
    }

    fn wakers(&self) -> Vec<String> {
        self.0.cards.lock().unwrap().clone()
    }

    fn microphone(&self) -> bool {
        !self.0.deaf.load(SeqCst)
    }

    fn voice(&self, rate: u32) -> Result<Box<dyn Voice>, String> {
        if self.0.broken.load(SeqCst) {
            return Err("broken".into());
        }
        assert_eq!(self.0.voices.fetch_add(1, SeqCst), 0, "only one at a time");
        self.0.heard.lock().unwrap().push((rate, vec![]));
        Ok(Box::new(PretendVoice(self.0.clone())))
    }

    fn wants_cable(&self) -> bool {
        self.0.deaf.load(SeqCst)
    }

    fn set_up_cable(&self) -> (Cable, &'static str) {
        std::thread::sleep(Duration::from_millis(100));
        if self.0.refuses.load(SeqCst) {
            return (Cable::Refused, "nobody approved it");
        }
        self.0.deaf.store(false, SeqCst);
        (Cable::Ready, "it is there")
    }

    fn languages(&self) -> Vec<String> {
        vec!["en".into(), "it".into(), "xx".into()]
    }

    fn scribe(&self, language: &str, heard: Box<dyn Fn(Heard) + Send>) -> Result<Box<dyn Scribe>, String> {
        if language == "xx" {
            return Err("damaged".into());
        }
        self.0.scribes.fetch_add(1, SeqCst);
        self.0.speech.lock().unwrap().push((language.into(), vec![]));
        heard(Heard::Ready);
        Ok(Box::new(PretendScribe(self.0.clone(), heard)))
    }

    fn check(&self) -> Result<Box<dyn Check>, String> {
        self.0.checks.fetch_add(1, SeqCst);
        Ok(Box::new(PretendCheck(self.0.clone())))
    }

    fn choose(&self, kind: SoundKind, id: &str) -> Result<(), String> {
        let mut devices = self.0.devices.lock().unwrap();
        let list = if kind == SoundKind::Speaker { &mut devices.0 } else { &mut devices.1 };
        if !list.iter().any(|one| one.id == id) {
            return Err("not there".into());
        }
        list.iter_mut().for_each(|one| one.used = one.id == id);
        Ok(())
    }

    fn chime(&self) {
        self.0.chimes.fetch_add(1, SeqCst);
    }

    fn locked(&self) -> bool {
        self.0.locked.load(SeqCst)
    }

    fn hidden(&self) -> bool {
        self.locked() && !self.0.guard.load(SeqCst)
    }

    fn patience(&self) -> Duration {
        match self.0.patience.load(SeqCst) {
            0 => Duration::from_secs(60),
            ms => Duration::from_millis(ms.into()),
        }
    }

    fn awake(&self, wanted: bool, session: bool) {
        self.0.awake.lock().unwrap().push((wanted, session));
    }

    fn busy(&self, on: bool) {
        self.0.files_move.lock().unwrap().push(on);
    }

    fn save(&self, name: &str, size: u64) -> std::io::Result<Box<dyn Target>> {
        self.0.downloads.save(name, size)
    }

    fn shares(&self) -> bool {
        !self.0.apart.load(SeqCst)
    }

    fn arrived(&self, device: &str, names: &[String]) {
        self.0.senders.lock().unwrap().push(device.into());
        self.0.arrived.lock().unwrap().push(names.into());
    }
}

struct PretendCheck(Arc<Pretend>);

impl Check for PretendCheck {
    fn devices(&mut self) -> (Vec<SoundDevice>, Vec<SoundDevice>) {
        self.0.devices.lock().unwrap().clone()
    }

    fn levels(&mut self) -> (u8, u8) {
        (40, 60)
    }
}

impl Drop for PretendCheck {
    fn drop(&mut self) {
        self.0.checks.fetch_sub(1, SeqCst);
    }
}

struct PretendScreen {
    /// It shows the lock screen.
    dark: bool,
    pc: Arc<Pretend>,
    id: u32,
    whole: (u32, u32),
    size: (u32, u32),
    fresh: bool,
    key: bool,
    again: bool,
    push: bool,
    drawn: u32,
    reactions: u32,
}

/// The bytes of a picture that changes nothing. All others are larger.
const PUSH: usize = 80;

impl Drop for PretendScreen {
    fn drop(&mut self) {
        self.pc.open.fetch_sub(1, SeqCst);
    }
}

impl Screen for PretendScreen {
    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn size_within(&self, limit: (u32, u32)) -> (u32, u32) {
        nodedesk_wire::fit(self.whole, limit)
    }

    fn next(&mut self, wait: Duration) -> Result<Option<Encoded>, ScreenError> {
        if self.pc.locked.load(SeqCst) != self.dark {
            return Err(if self.dark { ScreenError::Changed } else { ScreenError::Locked });
        }
        assert!(!self.pc.crash.swap(false, SeqCst), "a crash on purpose");
        if self.pc.hang.swap(false, SeqCst) {
            std::thread::sleep(Duration::from_secs(25));
        }
        let reactions = self.pc.reactions.load(SeqCst);
        let reacted = std::mem::replace(&mut self.reactions, reactions) != reactions;
        let changed = std::mem::take(&mut self.fresh) || self.pc.busy.load(SeqCst) || reacted;
        let push = std::mem::take(&mut self.push);
        if !changed && !self.again {
            if push {
                let data = vec![self.id as u8; PUSH];
                return Ok(Some(Encoded { key: false, new: false, at: nodedesk_screen::now(), data }));
            }
            std::thread::sleep(wait);
            return Ok(None);
        }
        // Every repeat of the same content needs less data.
        self.drawn = if changed { 0 } else { self.drawn + 1 };
        self.again = false;
        let size = if self.key { 30_000 } else { 12_000 >> self.drawn.min(8) };
        let (key, at) = (std::mem::take(&mut self.key), nodedesk_screen::now());
        let mut data = vec![self.id as u8; size.max(200)];
        *data.last_mut().unwrap() = reactions as u8;
        Ok(Some(Encoded { key, new: changed, at, data }))
    }

    fn refresh(&mut self, key: bool) {
        self.again = true;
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

struct PretendHands(Arc<Pretend>);

impl Hands for PretendHands {
    fn show(&mut self, _: u32) {}

    fn person_acts(&mut self, person: bool) {
        self.0.person.store(person, SeqCst);
    }

    fn apply(&mut self, input: &Input) {
        std::thread::sleep(Duration::from_millis(self.0.slow.load(SeqCst).into()));
        self.0.applied.lock().unwrap().push(input.clone());
        if matches!(input, Input::Button { down: true, .. } | Input::Wheel { .. }) && self.0.reacts.load(SeqCst) {
            self.0.reactions.fetch_add(1, SeqCst);
        }
        if !self.0.person.load(SeqCst) {
            self.0.helped.lock().unwrap().push(input.clone());
        }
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
        let mut news = std::mem::take(&mut *self.0.news.lock().unwrap());
        news.extend(self.0.copied.lock().unwrap().take().map(|text| ToViewer::Clipboard { text }));
        news
    }

    fn fields(&mut self, on: bool) {
        self.0.fields.lock().unwrap().push(on);
    }

    fn clicked(&mut self, at: u32) {
        let click = Input::Button { button: Button::Left, down: true };
        assert_eq!(self.0.applied.lock().unwrap().last(), Some(&click), "right after its click");
        assert!(self.0.person.load(SeqCst), "never for the helper");
        self.0.clicked.lock().unwrap().push(at);
    }

    fn copied(&mut self) -> Option<Vec<PathBuf>> {
        let picture = self.0.picture.lock().unwrap().is_some().then(Vec::new);
        self.0.files.lock().unwrap().take().or(picture)
    }

    fn picture(&mut self) -> Option<Vec<u8>> {
        self.0.picture.lock().unwrap().take()
    }

    fn paste_picture(&mut self, png: Vec<u8>, done: Box<dyn FnOnce(bool) + Send>) {
        let good = !png.is_empty();
        self.0.pictures.lock().unwrap().push(png);
        done(good);
    }

    fn lines(&mut self) -> Vec<&'static str> {
        vec![]
    }

    fn release(&mut self) {
        self.0.released.fetch_add(1, SeqCst);
    }
}

/// Understands how many samples there were. Italian makes it crash.
struct PretendScribe(Arc<Pretend>, Box<dyn Fn(Heard) + Send>);

impl Scribe for PretendScribe {
    fn hear(&mut self, samples: &[i16]) {
        let mut all = self.0.speech.lock().unwrap();
        let (language, said) = all.last_mut().unwrap();
        said.extend(samples);
        (self.1)(if language == "it" { Heard::End(Some("crashed".into())) } else { Heard::Perhaps(said.len().to_string()) });
    }

    fn finish(&mut self) {
        let count = self.0.speech.lock().unwrap().last().unwrap().1.len();
        (self.1)(Heard::Sure(format!("All {count}.")));
        (self.1)(Heard::End(None));
    }
}

impl Drop for PretendScribe {
    fn drop(&mut self) {
        self.0.scribes.fetch_sub(1, SeqCst);
    }
}

struct PretendVoice(Arc<Pretend>);

impl Voice for PretendVoice {
    fn play(&mut self, samples: &[i16]) -> Result<(), String> {
        if self.0.broken.load(SeqCst) {
            return Err("broken".into());
        }
        self.0.heard.lock().unwrap().last_mut().unwrap().1.extend_from_slice(samples);
        Ok(())
    }
}

impl Drop for PretendVoice {
    fn drop(&mut self) {
        self.0.voices.fetch_sub(1, SeqCst);
    }
}

/// Silent from the first look on.
struct PretendQuiet(Arc<Pretend>, AtomicBool);

impl Quiet for PretendQuiet {
    fn look(&self) -> Result<(), String> {
        if !self.1.swap(true, SeqCst) {
            self.0.silent.fetch_add(1, SeqCst);
        }
        Ok(())
    }
}

impl Drop for PretendQuiet {
    fn drop(&mut self) {
        if self.1.load(SeqCst) {
            self.0.silent.fetch_sub(1, SeqCst);
        }
    }
}

struct PretendPromise(Arc<Pretend>);

impl Drop for PretendPromise {
    fn drop(&mut self) {
        *self.0.promised.lock().unwrap() = None;
    }
}

struct PretendDark(Arc<Pretend>);

impl Dark for PretendDark {
    fn holds(&self) -> bool {
        !self.0.pressed.load(SeqCst)
    }
}

impl Drop for PretendDark {
    fn drop(&mut self) {
        self.0.dark.fetch_sub(1, SeqCst);
    }
}

struct PretendFit(Arc<Pretend>, u32);

impl Fit for PretendFit {
    fn change(&self, wish: &Wish) -> Result<Shape, Refused> {
        self.0.shapes.lock().unwrap().push((self.1, Some(wish.clone())));
        if wish.room.0 < 100 {
            return Err(Refused::Not("it is too small"));
        }
        let size = wish.size.unwrap_or(wish.room);
        Ok(Shape { size, scale: wish.scale.unwrap_or(200), sizes: vec![size, (800, 600)], scales: vec![100, 200] })
    }

    fn end(self: Box<Self>) {
        self.0.shapes.lock().unwrap().push((self.1, None));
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
    Copied(Vec<u8>),
    Offered(Vec<Entry>, Later),
}

/// Files that nobody has fetched yet.
struct Later(Fetch);

impl std::fmt::Debug for Later {
    fn fmt(&self, to: &mut std::fmt::Formatter) -> std::fmt::Result {
        to.write_str("Later")
    }
}

struct Collect(UnboundedSender<Seen>, Disk);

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

    fn save(&self, name: &str, size: u64) -> std::io::Result<Box<dyn Target>> {
        self.1.save(name, size)
    }

    fn takes_copied(&self) -> bool {
        true
    }

    fn pastes(&self) -> bool {
        true
    }

    fn offered(&self, files: Vec<Entry>, fetch: Fetch) {
        self.0.send(Seen::Offered(files, Later(fetch))).ok();
    }

    fn copied(&self, png: Vec<u8>) -> bool {
        self.0.send(Seen::Copied(png)).is_ok()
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
        let link = Link::open(key, self.net.clone()).await.unwrap();
        let account = self.account(&link, "Laptop", "windows", ANN).await;
        self.start(link, account)
    }

    fn start(&self, link: Link, account: Account) -> Pc {
        let pretend = Arc::new(Pretend::default());
        pretend.downloads.at(&self.folder.join(link.id()));
        let said = Arc::new(Mutex::new(vec![]));
        let log = {
            let said = said.clone();
            Log::new(move |line| {
                println!("PC: {line}");
                said.lock().unwrap().push(line.to_string());
            })
        };
        let latest = Arc::new(Mutex::new(None));
        let changed = { let latest = latest.clone(); move |status: Status| *latest.lock().unwrap() = Some(status) };
        let (folder, desk) = (self.folder.join(link.id()), Arc::new(PretendDesk(pretend.clone())));
        let host = Host::start(link.clone(), &folder, account.clone(), desk, log, changed);
        Pc { host, link, account, pretend, latest, said }
    }

    /// A phone of Ann.
    async fn phone(&self, name: &str) -> Phone {
        self.phone_of(ANN, name).await
    }

    async fn phone_of(&self, person: &str, name: &str) -> Phone {
        let link = self.device().await;
        let account = self.account(&link, name, "android", person).await;
        let (tell, seen) = unbounded_channel();
        let downloads = Disk::default();
        downloads.at(&self.folder.join(link.id()));
        let memory = Memory::open(&self.folder.join(link.id()));
        let viewer = Viewer::open(link.clone(), account.clone(), memory, Arc::new(Collect(tell, downloads.clone())));
        Phone { viewer, link, account, seen, downloads, answer: true }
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
    /// The log.
    said: Arc<Mutex<Vec<String>>>,
}

struct Phone {
    viewer: Viewer,
    link: Link,
    account: Account,
    seen: UnboundedReceiver<Seen>,
    downloads: Disk,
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
        self.greet_as(pc, again, false).await
    }

    /// `files` as if it could send and save files.
    async fn greet_as(&self, pc: &Pc, again: bool, files: bool) -> Bare {
        let (session, mut out, inn) = self.link.connect(&pc.link.id()).await.unwrap();
        let (name, platform) = ("Phone".into(), "android".into());
        let hello = ToHost::Hello {
            version: VERSION, name, platform, width: 1280, height: 1280, fps: 30, sound: false, again, files,
            quality: Quality::Auto, display: None, paused: false, copied: false, pastes: false, mends: true, fit: None,
        };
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
    assert_eq!(pc.host.status().connected, [phone.link.id()]);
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
    until("no connection", || pc.host.status().connected.is_empty().then_some(())).await;
    until("a PC that may sleep again", || (*pc.pretend.awake.lock().unwrap() == [(true, true), (true, false)]).then_some(())).await;
    assert_eq!(pc.latest.lock().unwrap().as_ref().map(|s| s.connected.is_empty()), Some(true));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_still_screen_gets_sharp_and_then_costs_nothing() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.viewer.connect(&pc.link.id(), Want { sound: false, ..WANT });
    phone.picture().await;
    let seen = phone.listen(Duration::from_secs(3)).await;
    let sizes: Vec<_> = pictures(&seen).iter().map(|p| p.data.len()).collect();
    // This phone shows the first one at once. On a slow PC a push or two still leave before its answer is there.
    let pushes = sizes.iter().take_while(|size| **size == PUSH).count();
    assert!(pushes <= 3, "{sizes:?}");
    let sizes = &sizes[pushes..];
    assert!((3..=12).contains(&sizes.len()) && !sizes.contains(&PUSH), "{sizes:?}");
    assert!(sizes.is_sorted_by(|a, b| a >= b), "{sizes:?}");
    assert!(pictures(&phone.listen(Duration::from_secs(2)).await).is_empty());
}

/// Some phones have a decoder that gives a picture out only when the next one comes. Only a key picture it shows at
/// once. The phone answers what it shows.
struct Keeping {
    phone: Phone,
    kept: Option<Picture>,
    newest: u32,
    /// The key pictures so far.
    keys: usize,
}

impl Keeping {
    /// What it shows within `time`, and when.
    async fn shows(&mut self, time: Duration) -> Vec<(Instant, Picture)> {
        let end = Instant::now() + time;
        let mut all = vec![];
        while let Ok(Some(seen)) = timeout(end.saturating_duration_since(Instant::now()), self.phone.seen.recv()).await {
            let Seen::Picture(picture) = seen else { continue };
            self.newest = picture.id;
            let shown = if picture.key {
                self.keys += 1;
                self.kept = None;
                Some(picture)
            } else {
                self.kept.replace(picture)
            };
            if let Some(shown) = shown {
                self.phone.viewer.shown(shown.id);
                all.push((Instant::now(), shown));
            }
        }
        all
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_decoder_that_keeps_the_newest_picture_shows_every_click_soon() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    pc.pretend.reacts.store(true, SeqCst);
    phone.answer = false;
    phone.viewer.connect(&pc.link.id(), Want { sound: false, ..WANT });
    phone.link("connected").await;
    let mut phone = Keeping { phone, kept: None, newest: 0, keys: 0 };
    phone.shows(Duration::from_secs(1)).await;
    let mut took = vec![];
    for _ in 0..12 {
        for _ in 0..10 {
            phone.phone.viewer.send(input(Input::Wheel { dx: 0, dy: -120 }));
            phone.shows(Duration::from_millis(16)).await;
        }
        phone.shows(Duration::from_millis(500)).await;
        let (before, clicked) = (phone.newest, Instant::now());
        click(&phone.phone);
        let shown = phone.shows(Duration::from_millis(400)).await;
        let result = shown.iter().find(|(_, picture)| picture.id > before && picture.data.len() == 12_000);
        took.push(result.map(|(at, _)| at.duration_since(clicked)));
    }
    println!("{took:?}");
    assert!(took.iter().all(|time| time.is_some_and(|time| time < Duration::from_millis(200))), "{took:?}");
    assert_eq!(phone.keys, 1);
    phone.phone.viewer.disconnect();
    pc.says("key pictures asked for: 0, ").await;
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
    phone.viewer.disconnect();
    pc.says("key pictures asked for: 1, ").await;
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
async fn with_a_guard_the_lock_screen_is_a_picture_like_the_others() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    pc.pretend.guard.store(true, SeqCst);
    phone.connect(&pc);
    phone.picture().await;
    for locked in [true, false] {
        pc.pretend.locked.store(locked, SeqCst);
        // The screen is opened again, so there is a new key picture, and nobody hears that something is missing.
        phone.wait("the picture of the other desktop", |seen| {
            assert!(message(seen, "screen").is_none_or(|m| m["state"] == "shown"), "it was announced");
            matches!(seen, Seen::Picture(p) if p.key).then_some(())
        })
        .await;
    }
    // It is turned off while the PC is locked.
    pc.pretend.locked.store(true, SeqCst);
    phone.picture().await;
    pc.pretend.guard.store(false, SeqCst);
    assert_eq!(phone.message("screen").await["state"], "locked");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_browser_gets_in_for_a_while_if_the_pc_wants_that_and_may_do_less() {
    let world = World::new().await;
    let pc = world.pc(&new_key()).await;
    let browser = world.device().await;
    let (here, there) = (browser.id(), pc.link.id());
    let now = || std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    let end = now() + 15;
    world.google.add(ANN, json!({ "browser": here, "name": "Edge", "until": end.to_string() }));
    assert_eq!(refused(&browser, &there).await, Some(End::Off), "it is off at first");

    pc.host.allow_browsers(true);
    pc.pretend.guard.store(true, SeqCst);
    let (session, mut out, mut inn) = browser.connect(&there).await.unwrap();
    let (name, platform) = ("Edge".into(), "windows".into());
    let hello = ToHost::Hello {
        version: VERSION, name, platform, width: 1280, height: 1280, fps: 30, sound: false, again: false, files: false,
        quality: Quality::Auto, display: None, paused: false, copied: false, pastes: false, mends: true, fit: None,
    };
    out.send(&frame(&hello)).await.unwrap();
    assert!(matches!(parse(&inn.next().await.unwrap()), Some(ToViewer::Welcome { .. })));
    until("the browser", || (pc.host.status().connected == [here.clone()]).then_some(())).await;
    assert!(pc.account.devices().is_empty() && pc.account.newcomers().is_empty(), "it is no device");

    // Neither programs that run as administrator, nor the lock screen.
    let click = Input::Button { button: Button::Left, down: true };
    let applied = |event: &Input| pc.pretend.applied.lock().unwrap().contains(event).then_some(());
    out.send(&frame(&input(click.clone()))).await.unwrap();
    until("the click", || applied(&click)).await;
    assert!(!pc.pretend.person.load(SeqCst));
    pc.pretend.locked.store(true, SeqCst);
    let key = Input::Key { vk: 65, down: true };
    out.send(&frame(&input(key.clone()))).await.unwrap();
    while !matches!(parse(&inn.next().await.unwrap()), Some(ToViewer::Screen { state: ScreenState::Locked })) {}
    sleep(Duration::from_millis(300)).await;
    assert!(applied(&key).is_none());

    // Its time is over.
    assert_eq!(timeout(Duration::from_secs(30), session.ended()).await.unwrap(), Some(End::Removed));
    assert!(now() >= end);
    assert_eq!(refused(&browser, &there).await, Some(End::Removed));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_browser_that_claims_everything_gets_no_files_and_no_microphone() {
    let world = World::new().await;
    let pc = world.pc(&new_key()).await;
    let browser = world.device().await;
    let (here, there) = (browser.id(), pc.link.id());
    let end = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() + 600;
    world.google.add(ANN, json!({ "browser": here, "name": "Edge", "until": end.to_string() }));
    pc.host.allow_browsers(true);
    let paths = files(&world, "pc", &[("secret.txt", b"secret")]);
    *pc.pretend.files.lock().unwrap() = Some(paths);
    *pc.pretend.picture.lock().unwrap() = Some(b"a picture".to_vec());

    let (session, mut out, mut inn) = browser.connect(&there).await.unwrap();
    let (name, platform) = ("Edge".into(), "android".into());
    let hello = ToHost::Hello {
        version: VERSION, name, platform, width: 1280, height: 1280, fps: 30, sound: false, again: false, files: true,
        quality: Quality::Auto, display: None, paused: false, copied: true, pastes: true, mends: true, fit: None,
    };
    out.send(&frame(&hello)).await.unwrap();
    assert!(matches!(parse(&inn.next().await.unwrap()), Some(ToViewer::Welcome { .. })));
    send(&session, 1, "evil.exe", 4, b"evil").await;
    if let Ok(mut voice) = session.open(VOICE).await {
        voice.send(&frame(&SoundFormat { rate: 16_000, channels: 1, config: "".into() })).await.ok();
        voice.send(&SoundPacket::plain(1, &[1; 320]).to_bytes()).await.ok();
    }
    let click = Input::Button { button: Button::Left, down: true };
    for order in [ToHost::Check { on: true }, ToHost::Chime, ToHost::Fetch { offer: 1, file: 0, id: 20 }, input(click.clone())] {
        out.send(&frame(&order)).await.unwrap();
    }
    until("the click", || pc.pretend.applied.lock().unwrap().contains(&click).then_some(())).await;
    let mut told = vec![];
    while let Ok(Ok(record)) = timeout(Duration::from_secs(3), inn.next()).await {
        told.extend(parse::<ToViewer>(&record));
        if told.len() > 60 {
            break;
        }
    }
    let wrong = |m: &&ToViewer| matches!(m, ToViewer::Files { .. } | ToViewer::File { .. } | ToViewer::Paste { .. } | ToViewer::Levels { .. });
    assert!(!told.iter().any(|m| wrong(&m)), "{told:?}");
    assert!(pc.pretend.downloads.names().is_empty());
    assert!(pc.pretend.heard.lock().unwrap().is_empty());

    // Somebody takes its entry away. Nothing tells the PC, so it has to look.
    world.google.remove_browser(ANN, &here);
    assert_eq!(timeout(Duration::from_secs(45), session.ended()).await.unwrap(), Some(End::Removed));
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

fn fit(width: u32, height: u32) -> ToHost {
    ToHost::Fit { on: true, width, height, dots: 367, size: None, scale: None, unseen: false }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_screen_takes_the_shape_of_the_phone() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    let who = phone.link.id();
    let wish = |width, height| Wish { who: who.clone(), room: (width, height), dots: 367, size: None, scale: None };
    let wanted = || std::mem::take(&mut *pc.pretend.shapes.lock().unwrap());
    let off = serde_json::json!({ "t": "fit", "on": false });
    phone.connect(&pc);
    assert_eq!(phone.message("welcome").await["fit"], cfg!(windows));
    phone.viewer.send(fit(2184, 1968));
    let sizes = [[2184, 1968], [800, 600]];
    let now = serde_json::json!({ "t": "fit", "on": true, "size": [2184, 1968], "scale": 200, "sizes": sizes, "scales": [100, 200] });
    assert_eq!(phone.message("fit").await, now);
    // Turned, and then the person chooses something.
    phone.viewer.send(fit(1968, 2184));
    assert_eq!(phone.message("fit").await["size"], serde_json::json!([1968, 2184]));
    let own = ToHost::Fit { on: true, width: 1968, height: 2184, dots: 367, size: Some((800, 600)), scale: Some(100), unseen: false };
    phone.viewer.send(own);
    let chosen = phone.message("fit").await;
    assert_eq!((&chosen["size"], &chosen["scale"]), (&serde_json::json!([800, 600]), &serde_json::json!(100)));
    let last = Wish { size: Some((800, 600)), scale: Some(100), ..wish(1968, 2184) };
    assert_eq!(wanted(), [(1, Some(wish(2184, 1968))), (1, Some(wish(1968, 2184))), (1, Some(last.clone()))]);

    // The other screen fits then, and the first one is as before.
    phone.viewer.send(ToHost::Display { id: 2 });
    assert_eq!(phone.message("fit").await["on"], true);
    assert_eq!(wanted(), [(1, None), (2, Some(last))]);
    phone.viewer.send(ToHost::Fit { on: false, width: 0, height: 0, dots: 0, size: None, scale: None, unseen: false });
    assert_eq!(phone.message("fit").await, off);
    assert_eq!(wanted(), [(2, None)]);

    // Windows refuses it, and nothing stays half done. Without a size nothing happens at all.
    phone.viewer.send(fit(300, 300));
    assert_eq!(phone.message("fit").await["on"], true);
    phone.viewer.send(fit(50, 50));
    assert_eq!(phone.message("fit").await, off);
    assert_eq!(wanted(), [(2, Some(wish(300, 300))), (2, Some(wish(50, 50))), (2, None)]);
    phone.viewer.send(fit(0, 900));
    pc.pretend.taken.store(true, SeqCst);
    phone.viewer.send(fit(300, 300));
    assert_eq!(phone.message("fit").await, serde_json::json!({ "t": "fit", "on": false, "taken": true }));
    assert_eq!(wanted(), []);
}

/// Nobody asked for it, so a real screen stays as it is.
#[tokio::test(flavor = "multi_thread")]
async fn a_screen_that_nobody_sees_takes_the_shape_by_itself() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    let off = serde_json::json!({ "t": "fit", "on": false });
    phone.connect(&pc);
    assert_eq!(phone.message("welcome").await["unseen"], cfg!(windows));
    let ToHost::Fit { on, width, height, dots, size, scale, .. } = fit(2184, 1968) else { unreachable!() };
    phone.viewer.send(ToHost::Fit { on, width, height, dots, size, scale, unseen: true });
    assert_eq!(phone.message("fit").await, off);
    assert!(pc.pretend.shapes.lock().unwrap().is_empty() && pc.pretend.learned.lock().unwrap().is_empty());
    // The lid is closed, and the virtual screen takes over.
    pc.pretend.unseen.store(2, SeqCst);
    phone.viewer.send(ToHost::Display { id: 2 });
    assert_eq!(phone.message("fit").await["on"], true);
    assert_eq!(*pc.pretend.learned.lock().unwrap(), [(2, (2184, 1968))]);
    // And opened again.
    phone.viewer.send(ToHost::Display { id: 1 });
    assert_eq!(phone.message("fit").await, off);
    assert!(pc.pretend.shapes.lock().unwrap().last().unwrap().1.is_none());
}

/// The phone says it in the greeting. So nobody sees the old shape first, and the screen is opened once.
#[tokio::test(flavor = "multi_thread")]
async fn the_first_picture_has_the_shape_already() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    pc.pretend.unseen.store(1, SeqCst);
    phone.connect(&pc);
    let ToHost::Fit { on, width, height, dots, size, scale, .. } = fit(2184, 1968) else { unreachable!() };
    phone.viewer.send(ToHost::Fit { on, width, height, dots, size, scale, unseen: true });
    phone.picture().await;
    assert_eq!(pc.pretend.shapes.lock().unwrap().len(), 1, "before the picture");
    phone.listen(Duration::from_millis(300)).await;
    assert_eq!(pc.pretend.shapes.lock().unwrap().len(), 1, "once is enough");
}

/// It would jump twice otherwise.
#[tokio::test(flavor = "multi_thread")]
async fn a_lost_connection_does_not_give_the_screen_back_at_once() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    phone.picture().await;
    phone.viewer.send(fit(2184, 1968));
    phone.message("fit").await;
    pc.pretend.crash.store(true, SeqCst);
    phone.link("reconnecting").await;
    assert_eq!(phone.message("fit").await["on"], true);
    let shapes = pc.pretend.shapes.lock().unwrap().clone();
    assert!(shapes.len() == 2 && shapes.iter().all(|(_, wish)| wish.is_some()), "{shapes:?}");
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

/// How the screen was opened so far.
fn opened(pc: &Pc) -> Vec<Opened> {
    pc.pretend.opened.lock().unwrap().clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_phone_wants_from_the_start_opens_the_screen_once() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    phone.viewer.send(ToHost::Quality { level: Quality::Sharp });
    phone.viewer.send(ToHost::Display { id: 2 });
    let welcome = phone.message("welcome").await;
    assert_eq!(welcome["display"], 2);
    let second = |s: &Seen| matches!(s, Seen::Picture(p) if p.key && p.data[0] == 2);
    phone.all("the second screen", &[&second]).await;
    phone.listen(Duration::from_secs(1)).await;
    assert_eq!(opened(&pc), [(2, (2712, 2712), 60)]);

    // It has gone since then, and nobody looks.
    pc.pretend.unplugged.store(true, SeqCst);
    phone.viewer.disconnect();
    until("no connection", || pc.host.status().connected.is_empty().then_some(())).await;
    phone.connect(&pc);
    phone.viewer.send(ToHost::Display { id: 2 });
    phone.viewer.send(ToHost::Pause { on: true });
    assert_eq!(phone.message("welcome").await["display"], 1);
    let quiet = phone.listen(Duration::from_secs(1)).await;
    assert!(!quiet.iter().any(|s| matches!(s, Seen::Picture(_) | Seen::Sound)), "{quiet:?}");
    assert_eq!((opened(&pc).len(), pc.pretend.open.load(SeqCst)), (1, 0));
    phone.viewer.send(ToHost::Pause { on: false });
    assert!(phone.picture().await.key);
    assert_eq!(opened(&pc)[1..], [(1, (1920, 1920), 60)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn another_size_with_the_same_picture_opens_nothing() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    phone.picture().await;
    // The phone is turned, and more than this is not sent in either position.
    phone.viewer.send(ToHost::Size { width: 2400, height: 2400 });
    // As wide as before, because the screen is wider than high.
    phone.viewer.send(ToHost::Size { width: 2000, height: 1300 });
    phone.listen(Duration::from_secs(1)).await;
    assert_eq!(opened(&pc).len(), 1);
    phone.viewer.send(ToHost::Size { width: 960, height: 2000 });
    phone.all("a smaller picture", &[&|s| sized(s, 960, 600)]).await;
    phone.listen(Duration::from_millis(500)).await;
    assert_eq!(opened(&pc)[1..], [(1, (960, 1920), 60)]);
    let why = "again because of the size";
    until("the reason in the log", || pc.said.lock().unwrap().iter().any(|line| line.contains(why)).then_some(())).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_short_look_at_another_app_keeps_the_screen_open() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    phone.picture().await;
    phone.listen(Duration::from_secs(2)).await;
    phone.viewer.send(ToHost::Pause { on: true });
    let quiet = phone.listen(Duration::from_secs(5)).await;
    assert!(pictures(&quiet).is_empty(), "{quiet:?}");
    phone.viewer.send(ToHost::Pause { on: false });
    let begun = Instant::now();
    assert!(phone.picture().await.key, "nothing changed on the screen meanwhile, and it is shown all the same");
    assert!(begun.elapsed() < Duration::from_secs(1), "{:?}", begun.elapsed());
    phone.viewer.send(ToHost::NeedKey);
    let back = phone.listen(Duration::from_secs(1)).await;
    assert!(pictures(&back).iter().filter(|p| p.key).count() <= 1, "{back:?}");
    assert_eq!(opened(&pc).len(), 1);

    // Another quality counts although it came in between, with one opening.
    phone.viewer.send(ToHost::Pause { on: true });
    phone.viewer.send(ToHost::Quality { level: Quality::Saver });
    phone.listen(Duration::from_millis(700)).await;
    assert_eq!(opened(&pc).len(), 1);
    phone.viewer.send(ToHost::Pause { on: false });
    phone.all("a small picture", &[&|s| sized(s, 1280, 800)]).await;
    assert_eq!(opened(&pc)[1..], [(1, (1280, 1280), 24)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_long_time_in_the_background_closes_the_screen() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    pc.pretend.patience.store(700, SeqCst);
    phone.connect(&pc);
    phone.picture().await;
    phone.viewer.send(ToHost::Pause { on: true });
    sleep(Duration::from_millis(300)).await;
    assert_eq!(pc.pretend.open.load(SeqCst), 1);
    until("a closed screen", || (pc.pretend.open.load(SeqCst) == 0).then_some(())).await;
    phone.listen(Duration::from_millis(300)).await;
    phone.viewer.send(ToHost::Pause { on: false });
    assert!(phone.picture().await.key);
    assert_eq!(opened(&pc).len(), 2);
    let why = "again because of the pause";
    until("the reason in the log", || pc.said.lock().unwrap().iter().any(|line| line.contains(why)).then_some(())).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_stays_open_for_a_phone_that_is_gone() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    let closed = || (pc.pretend.open.load(SeqCst) == 0).then_some(());
    phone.connect(&pc);
    phone.picture().await;
    phone.viewer.send(ToHost::Pause { on: true });
    phone.listen(Duration::from_millis(300)).await;
    assert_eq!(pc.pretend.open.load(SeqCst), 1);
    phone.viewer.disconnect();
    let begun = Instant::now();
    until("a closed screen", closed).await;
    until("no connection", || pc.host.status().connected.is_empty().then_some(())).await;

    phone.connect(&pc);
    phone.picture().await;
    phone.viewer.send(ToHost::Pause { on: true });
    phone.listen(Duration::from_millis(300)).await;
    pc.account.remove(&phone.link.id()).await.unwrap();
    until("a closed screen", closed).await;
    assert!(begun.elapsed() < Duration::from_secs(10), "{:?}", begun.elapsed());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_log_says_how_long_clicks_take() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    pc.pretend.busy.store(true, SeqCst);
    phone.connect(&pc);
    phone.picture().await;
    for down in [true, false, true, false] {
        phone.viewer.send(input(Input::Button { button: Button::Left, down }));
        phone.listen(Duration::from_millis(200)).await;
    }
    phone.viewer.send(input(Input::Text { text: "secret".into() }));
    phone.listen(Duration::from_millis(500)).await;
    phone.viewer.disconnect();
    let line = until("the line about clicks", || {
        pc.said.lock().unwrap().iter().find(|line| line.starts_with("3 clicks and keys")).cloned()
    });
    let line = line.await;
    assert!(line.contains(" direct, ") && line.contains("1920x1200") && !line.contains("secret"), "{line}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_pc_decides_who_stays() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    phone.picture().await;
    pc.host.end_session(None).await;
    assert_eq!(phone.link("ended").await.as_deref(), Some("endedThere"));

    pc.host.allow(false);
    phone.connect(&pc);
    assert_eq!(phone.link("ended").await.as_deref(), Some("off"));
    pc.host.allow(true);
    phone.connect(&pc);
    phone.picture().await;

    pc.account.remove(&phone.link.id()).await.unwrap();
    assert_eq!(phone.link("ended").await.as_deref(), Some("removed"));
    until("no connection", || pc.host.status().connected.is_empty().then_some(())).await;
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
    // The list can be so quick that the phone is out again before it says that it is in.
    let first = phone.wait("an answer", |seen| match seen {
        Seen::Event(e) if e["e"] == "link" && (e["state"] == "connected" || e["state"] == "ended") => Some(e.clone()),
        _ => None,
    });
    let first = first.await;
    assert!(begun.elapsed() < Duration::from_secs(3), "{:?}", begun.elapsed());
    let why = if first["state"] == "ended" { first["why"].as_str().map(str::to_string) } else { phone.link("ended").await };
    assert_eq!(why.as_deref(), Some("removed"));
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
    until("nobody is connected", || pc.host.status().connected.is_empty().then_some(())).await;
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
    assert_eq!(again.host.status().connected, [phone.link.id()]);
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
    // Files for the phone may wait here, so whoever takes care of them hears that it can be reached.
    let asked: Arc<Mutex<Vec<String>>> = Arc::default();
    let notes = asked.clone();
    pc.host.asked_by(move |device| notes.lock().unwrap().push(device.into()));
    assert_eq!(phone.link.here(&id).await, Some(End::Closed));
    // Asking disturbs nobody.
    tablet.connect(&pc);
    tablet.picture().await;
    assert_eq!(phone.link.here(&id).await, Some(End::Closed));
    assert_eq!(stranger.link.here(&id).await, Some(End::Removed));
    assert_eq!(*asked.lock().unwrap(), [phone.link.id(), phone.link.id()], "a stranger does not count");
    let disturbed = |s: &Seen| matches!(s, Seen::Event(e) if e["e"] == "link");
    assert!(!tablet.listen(Duration::from_millis(500)).await.iter().any(disturbed));
    assert_eq!(pc.host.status().connected, [tablet.link.id()]);
    pc.host.allow(false);
    assert_eq!(phone.link.here(&id).await, Some(End::Off));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_phone_shows_which_pcs_are_there() {
    let world = World::new().await;
    let _tablet = world.phone("Tablet").await;
    let (on, off, gone) = (world.pc(&new_key()).await, world.pc(&new_key()).await, world.pc(&new_key()).await);
    off.host.allow(false);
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
        off.host.allow(allowed);
        phone.viewer.network_changed(other).await;
        until("another answer", || (here(&phone)[1] == Some(answer)).then_some(())).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pc_that_was_controlled_counts_as_seen_although_nobody_asked_it() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    let laptop = |phone: &Phone| phone.viewer.overview().devices.remove(0);
    phone.account.refresh();
    until("the PC in the list", || phone.viewer.overview().devices.pop()).await;
    assert_eq!((laptop(&phone).last, laptop(&phone).seen), (None, None));
    phone.connect(&pc);
    phone.link("connected").await;
    until("here", || (laptop(&phone).here == Some(Here::Yes)).then_some(())).await;
    phone.viewer.disconnect();
    phone.link("ended").await;
    until("the end", || laptop(&phone).here.is_none().then_some(())).await;
    let Other { last, seen, .. } = laptop(&phone);
    assert_eq!(last.map(|last| (last.here, Some(last.at))), Some((Here::Yes, seen)));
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
    let welcomed = |s: &Seen| message(s, "welcome").is_some_and(|m| m["name"] == "Office");
    let named = |s: &Seen| account(s).is_some_and(|e| e["devices"][0]["name"] == "Office" && e["devices"][0]["here"] == "yes");
    phone.all("the welcome and the PC that it is connected to", &[&welcomed, &named]).await;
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
async fn the_log_says_why_a_connection_ended() {
    let world = World::new().await;
    let (pc, phone) = world.both().await;
    let said = &pc.said;
    let last = |line: &'static str| {
        until(line, move || {
            // Other lines come in between.
            said.lock().unwrap().iter().rfind(|said| said.contains("onnected")).filter(|said| *said == line).map(|_| ())
        })
    };
    let mut one = phone.greet(&pc, false).await;
    assert!(one.welcomed().await);
    last("Connected: a phone").await;
    one.session.end(End::Closed);
    last("Disconnected: the other device ended it").await;
    let mut two = phone.greet(&pc, true).await;
    assert!(two.welcomed().await);
    last("Connected again: a phone").await;
    pc.host.end_session(None).await;
    last("Disconnected: ended here, EndedThere").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_was_sent_away_comes_back_only_when_somebody_asks_for_it() {
    let world = World::new().await;
    let (pc, phone) = world.both().await;
    let mut asked = phone.greet(&pc, false).await;
    assert!(asked.welcomed().await);
    pc.host.end_session(None).await;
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
    pc.out.send(&frame(&ToViewer::Welcome { version: VERSION, name: "PC".into(), displays: vec![], display: 1, files: false, microphone: false, door: false, copied: false, quiet: false, dark: false, check: false, mends: false, wake: vec![], cable: false, speech: vec![], marked: false, fit: false, unseen: false, film: false })).await.unwrap();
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
    drop(bare);
    pc.says("late clicks and keys dropped: 2").await;
}

const AREA: Area = Area { left: 100, top: 200, right: 300, bottom: 240 };

/// A click of the left button.
fn click(phone: &Phone) {
    for down in [true, false] {
        phone.viewer.send(input(Input::Button { button: Button::Left, down }));
    }
}

impl Pc {
    /// This is somewhere in the log.
    async fn says(&self, words: &str) {
        until(words, || self.said.lock().unwrap().iter().any(|line| line.contains(words)).then_some(())).await;
    }

    /// The time of the click with this number, counted from 0, once programs would be asked about it.
    async fn asked(&self, number: usize) -> u32 {
        until("the question about a click", || self.pretend.clicked.lock().unwrap().get(number).copied()).await
    }

    /// The click with this time went into a field.
    fn field(&self, at: u32, area: Option<Area>) {
        self.pretend.news.lock().unwrap().push(ToViewer::Field { at, area });
    }

    async fn told_about_fields(&self, wanted: &[bool]) {
        until("what the phone wants", || (*self.pretend.fields.lock().unwrap() == wanted).then_some(())).await;
    }
}

impl Phone {
    /// Everything that it hears about fields within a moment.
    async fn fields(&mut self) -> Vec<Value> {
        let seen = self.listen(Duration::from_millis(500)).await;
        seen.iter().filter_map(|seen| message(seen, "field").cloned()).collect()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_phone_hears_that_a_click_went_into_a_field() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    // Said before there is a connection.
    phone.viewer.send(ToHost::Fields { on: true });
    phone.picture().await;
    pc.told_about_fields(&[true]).await;
    click(&phone);
    let at = pc.asked(0).await;
    pc.field(at, Some(AREA));
    let area = serde_json::json!({ "left": 100, "top": 200, "right": 300, "bottom": 240 });
    assert_eq!(phone.message("field").await, serde_json::json!({ "t": "field", "at": at, "area": area }));
    // Nobody knows what a PC sends. The place is left out if it is none.
    sleep(Duration::from_millis(5)).await;
    click(&phone);
    let at = pc.asked(1).await;
    pc.field(at, Some(Area { left: 9, right: 8, ..AREA }));
    assert_eq!(phone.message("field").await, serde_json::json!({ "t": "field", "at": at }));

    // The answer to an older click comes when the person has clicked somewhere else already.
    click(&phone);
    let old = pc.asked(2).await;
    sleep(Duration::from_millis(5)).await;
    click(&phone);
    let new = pc.asked(3).await;
    assert!(new > old);
    pc.field(old, Some(AREA));
    pc.field(0, None);
    assert_eq!(phone.fields().await, Vec::<Value>::new());
    pc.field(new, None);
    assert_eq!(phone.message("field").await["at"], new);

    // Another button, a wheel and a key are no reason to ask.
    let right = |down| Input::Button { button: Button::Right, down };
    for event in [right(true), right(false), Input::Wheel { dx: 0, dy: 120 }, Input::Key { vk: 13, down: true }] {
        phone.viewer.send(input(event));
    }
    // Turned off, nothing is asked, and what is still on its way does not count.
    phone.viewer.send(ToHost::Fields { on: false });
    pc.told_about_fields(&[true, false]).await;
    pc.field(new, None);
    click(&phone);
    assert_eq!(phone.fields().await, Vec::<Value>::new());
    assert_eq!(pc.pretend.clicked.lock().unwrap().len(), 4);
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_asked_about_fields_unless_the_viewer_wants_it() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    phone.picture().await;
    click(&phone);
    until("the click", || (pc.pretend.applied.lock().unwrap().len() == 2).then_some(())).await;
    // A PC that says it all the same is not heard.
    pc.field(1, Some(AREA));
    assert_eq!(phone.fields().await, Vec::<Value>::new());
    assert!(pc.pretend.clicked.lock().unwrap().is_empty() && pc.pretend.fields.lock().unwrap().is_empty());
    phone.viewer.disconnect();
    phone.link("ended").await;

    // A click without a time cannot be told from another one.
    let mut bare = phone.greet(&pc, false).await;
    assert!(bare.welcomed().await);
    let left = Input::Button { button: Button::Left, down: true };
    let all = [ToHost::Fields { on: true }, input(left.clone()), ToHost::Input { event: left, at: 77 }];
    for message in all {
        bare.out.send(&frame(&message)).await.unwrap();
    }
    assert_eq!(pc.asked(0).await, 77);
}

#[tokio::test(flavor = "multi_thread")]
async fn after_a_lost_connection_the_pc_hears_again_about_fields() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    pc.pretend.busy.store(true, SeqCst);
    phone.connect(&pc);
    phone.picture().await;
    phone.viewer.send(ToHost::Fields { on: true });
    click(&phone);
    let before = pc.asked(0).await;
    pc.pretend.crash.store(true, SeqCst);
    phone.link("reconnecting").await;
    phone.link("connected").await;
    pc.told_about_fields(&[true, true]).await;
    // The click from before was meant for another moment.
    pc.field(before, Some(AREA));
    assert_eq!(phone.fields().await, Vec::<Value>::new());
    click(&phone);
    let at = pc.asked(1).await;
    pc.field(at, Some(AREA));
    assert_eq!(phone.message("field").await["at"], at);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_next_viewer_begins_without_fields() {
    let world = World::new().await;
    let mut tablet = world.phone("Tablet").await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    phone.viewer.send(ToHost::Fields { on: true });
    phone.picture().await;
    click(&phone);
    let of_phone = pc.asked(0).await;
    phone.viewer.disconnect();
    phone.link("ended").await;
    until("the phone is gone", || (pc.pretend.released.load(SeqCst) == 1).then_some(())).await;
    tablet.connect(&pc);
    tablet.picture().await;
    click(&tablet);
    // The PC answers the phone too late. The tablet neither asked nor hears it.
    pc.field(of_phone, Some(AREA));
    assert_eq!(tablet.fields().await, Vec::<Value>::new());
    assert_eq!((pc.pretend.clicked.lock().unwrap().len(), pc.pretend.fields.lock().unwrap().len()), (1, 1));
    tablet.viewer.send(ToHost::Fields { on: true });
    click(&tablet);
    let at = pc.asked(1).await;
    pc.field(at, None);
    assert_eq!(tablet.message("field").await["at"], at);
    assert_eq!(phone.fields().await, Vec::<Value>::new());
}

/// Turns the helper of this PC on. Its AI does what the person writes, see [`pretend::obey`].
fn with_helper(pc: &Pc) -> pretend::Server {
    let service = pretend::Server::start(0, pretend::obey).unwrap();
    let (key, model, address) = ("key".into(), MODELS[0].id.into(), Some(service.address()));
    pc.host.help(Some(Service { key, model, address }));
    service
}

impl Phone {
    fn order(&self, text: &str) {
        self.viewer.send(ToHost::Helper { order: Task::Say { text: text.into() } });
    }

    async fn helper(&mut self, state: &str) {
        self.wait(state, |seen| (message(seen, "helper")?["state"] == state).then_some(())).await
    }

    async fn helper_says(&mut self, line: &str) {
        self.wait(line, |seen| (message(seen, "helperLine")?["text"] == line).then_some(())).await
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_helper_uses_the_pc_while_somebody_watches() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    // The phone knows from this that there is a helper, and that somebody has to turn it on.
    phone.helper("off").await;
    let _service = with_helper(&pc);
    phone.helper("ready").await;
    phone.order("click 500 250 & type hello; zoom 0 0 500 250");
    phone.helper("working").await;
    phone.helper_says("Clicks").await;
    phone.helper_says("Done.").await;
    phone.helper("ready").await;
    let left = |down| Input::Button { button: Button::Left, down };
    let hello = Input::Text { text: "hello".into() };
    let expected =
        [Input::Release, Input::Move { x: 32_800, y: 32_833 }, left(true), left(false), hello, Input::Release];
    until("all that it did", || (*pc.pretend.applied.lock().unwrap() == expected).then_some(())).await;
    // The PC knows whose it is, because the helper does not reach programs that run as administrator.
    assert_eq!(*pc.pretend.helped.lock().unwrap(), expected);
    let looks: Vec<_> = pc.pretend.stills.lock().unwrap().iter().map(|(id, part)| (*id, part.is_some())).collect();
    assert_eq!(looks, [(1, false), (1, false), (1, true)]);

    // It looks at the screen that the person sees.
    phone.viewer.send(ToHost::Display { id: 2 });
    phone.message("displays").await;
    phone.order("look; wait 50");
    phone.helper_says("Waits 50 seconds").await;
    assert_eq!(pc.pretend.stills.lock().unwrap().last(), Some(&(2, None)));

    // The person takes over with a click, and this click counts.
    pc.pretend.applied.lock().unwrap().clear();
    pc.pretend.helped.lock().unwrap().clear();
    phone.viewer.send(input(Input::Move { x: 1, y: 2 }));
    phone.viewer.send(input(left(true)));
    phone.viewer.send(input(left(false)));
    phone.helper("paused").await;
    let expected = [Input::Release, Input::Move { x: 1, y: 2 }, left(true), left(false)];
    until("the click of the person", || (*pc.pretend.applied.lock().unwrap() == expected).then_some(())).await;
    // It is the person's click. Where they pointed to before comes from the gate of the helper.
    assert_eq!(*pc.pretend.helped.lock().unwrap(), expected[..2]);
    phone.viewer.send(ToHost::Helper { order: Task::Stop });
    phone.helper("ready").await;

    // Behind the lock screen it sees nothing.
    pc.pretend.locked.store(true, SeqCst);
    phone.order("look");
    phone.helper_says("The helper cannot see the screen of the PC right now. Write “go on” to try again.").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_helper_waits_until_somebody_watches_again() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    let service = with_helper(&pc);
    phone.connect(&pc);
    phone.helper("ready").await;
    phone.order("wait 1; type hello; type again");
    phone.helper_says("Now: wait 1").await;
    // In the background the phone shows nothing, so nobody could press Stop.
    phone.viewer.send(ToHost::Pause { on: true });
    let quiet = phone.listen(Duration::from_secs(3)).await;
    assert!(quiet.iter().all(|seen| message(seen, "helperLine").is_none()), "{quiet:?}");
    let typed = |text: &str| pc.pretend.applied.lock().unwrap().contains(&Input::Text { text: text.into() });
    assert!(!typed("hello"));
    phone.viewer.send(ToHost::Pause { on: false });
    // What was said before comes again, and then it goes on.
    phone.helper_says("wait 1; type hello; type again").await;
    phone.helper_says("Types “hello”").await;
    // The same if the connection is lost, and with another phone of the same person.
    phone.viewer.disconnect();
    let mut other = world.phone("Other phone").await;
    other.connect(&pc);
    other.helper_says("Types “hello”").await;
    other.helper_says("Done.").await;
    other.helper("ready").await;
    assert!(typed("again"));
    assert_eq!(service.asked().iter().filter(|ask| ask["thread"]["type"] == "create").count(), 1);
    // Whoever signs in on the PC next may be somebody else.
    pc.account.sign_out();
    other.link("ended").await;
    pc.account.sign_in(async { Ok(()) });
    until("the PC is signed in", || (pc.account.status().state == State::In).then_some(())).await;
    other.connect(&pc);
    other.helper("ready").await;
    let quiet = other.listen(Duration::from_millis(500)).await;
    assert!(quiet.iter().all(|seen| message(seen, "helperLine").is_none()), "{quiet:?}");
}

/// Bytes that show at once if a piece is missing, doubled or in the wrong place.
fn content(seed: u32, size: usize) -> Vec<u8> {
    let mut state = seed.wrapping_mul(2_654_435_761) | 1;
    let mut out = Vec::with_capacity(size + 4);
    while out.len() < size {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        out.extend_from_slice(&state.to_le_bytes());
    }
    out.truncate(size);
    out
}

/// Files that somebody has on their device, in a folder of their own.
fn files(world: &World, place: &str, all: &[(&str, &[u8])]) -> Vec<PathBuf> {
    let folder = world.folder.join(place);
    std::fs::create_dir_all(&folder).unwrap();
    let write = |(name, data): &(&str, &[u8])| {
        std::fs::write(folder.join(name), data).unwrap();
        folder.join(name)
    };
    all.iter().map(write).collect()
}

fn sources(paths: &[PathBuf]) -> Vec<Source> {
    paths.iter().map(|path| Source::at(path).unwrap()).collect()
}

impl Phone {
    /// Waits until files are in this state and returns the event.
    async fn files(&mut self, job: &str, state: &str) -> Value {
        self.wait(&format!("{job} {state}"), |seen| match seen {
            Seen::Event(e) if e["e"] == "files" && e["job"] == job && (state != "moving" || e["bytes"] != 0) => {
                assert!(e["state"] == state || e["state"] == "moving", "{e}");
                (e["state"] == state).then(|| e.clone())
            }
            _ => None,
        })
        .await
    }

    /// Somebody copies these files on the PC. Returns the offer that the phone gets.
    async fn offered(&mut self, pc: &Pc, paths: &[PathBuf]) -> Value {
        *pc.pretend.files.lock().unwrap() = Some(paths.into());
        self.message("files").await
    }

    fn save(&self, offer: &Value) {
        self.viewer.save(offer["offer"].as_u64().unwrap() as u32);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn files_from_the_phone_land_in_downloads_of_the_pc() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    pc.pretend.busy.store(true, SeqCst);
    phone.connect(&pc);
    let welcome = phone.message("welcome").await;
    assert_eq!((&welcome["files"], welcome.get("door")), (&true.into(), None), "there is no second door yet");
    let large = content(1, 2_000_001);
    let paths = files(&world, "phone", &[("photo.jpg", &large), ("empty.txt", b""), ("Işık 漢字.txt", b"text")]);
    phone.viewer.give(sources(&paths));
    let mut all = sources(&paths[2..]);
    // The same name once more, while the others are on their way.
    all[0].name = "photo.jpg".into();
    phone.viewer.give(all);
    let done = phone.files("send", "done").await;
    assert_eq!((&done["nth"], &done["count"]), (&4.into(), &4.into()));
    assert_eq!((&done["bytes"], &done["size"]), (&2_000_009.into(), &2_000_009.into()));
    assert_eq!(pc.pretend.downloads.names(), ["Işık 漢字.txt", "empty.txt", "photo (2).jpg", "photo.jpg"]);
    assert!(pc.pretend.downloads.read("photo.jpg") == large, "another content");
    assert_eq!(pc.pretend.downloads.read("photo (2).jpg"), b"text");
    assert_eq!(pc.pretend.downloads.read("empty.txt"), b"");
    let notices = until("a notice", || Some(pc.pretend.arrived.lock().unwrap().clone()).filter(|n| !n.is_empty())).await;
    assert_eq!(notices, [["photo.jpg", "empty.txt", "Işık 漢字.txt", "photo (2).jpg"].map(String::from)], "one for all");
    assert_eq!(*pc.pretend.senders.lock().unwrap(), [phone.link.id()], "with the name of the sender");
    // The picture goes on all the time.
    phone.picture().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn files_copied_on_the_pc_are_saved_on_the_phone_when_the_person_wants_them() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    phone.picture().await;
    let large = content(2, 3_000_001);
    let mut paths = files(&world, "pc", &[("report.pdf", &large), ("notes.txt", b"notes")]);
    std::fs::create_dir(world.folder.join("pc/folder")).unwrap();
    paths.push(world.folder.join("pc/folder"));
    let offer = phone.offered(&pc, &paths).await;
    let expected = [("report.pdf", large.len()), ("notes.txt", 5)].map(|(name, size)| serde_json::json!({ "name": name, "size": size }));
    assert_eq!(offer["files"], serde_json::json!(expected));
    assert_eq!(offer["folders"], true);
    // Nothing moves by itself.
    let quiet = phone.listen(Duration::from_millis(700)).await;
    assert!(!quiet.iter().any(|seen| matches!(seen, Seen::Event(e) if e["e"] == "files")));
    assert!(phone.downloads.names().is_empty());

    phone.downloads.slow(true);
    phone.save(&offer);
    phone.files("save", "moving").await;
    // What was asked for arrives although something else is copied meanwhile.
    let next = phone.offered(&pc, &[]).await;
    assert_eq!(next["files"], serde_json::json!([]));
    phone.downloads.slow(false);
    let done = phone.files("save", "done").await;
    assert_eq!((&done["name"], &done["count"]), (&"notes.txt".into(), &2.into()));
    assert!(phone.downloads.read("report.pdf") == large, "another content");
    assert_eq!(phone.downloads.names(), ["notes.txt", "report.pdf"]);
    // The offer from before counts for nothing any more.
    phone.save(&offer);
    phone.save(&next);
    let quiet = phone.listen(Duration::from_millis(500)).await;
    assert!(!quiet.iter().any(|seen| matches!(seen, Seen::Event(e) if e["e"] == "files")));

    // The same file once more gets another name.
    let again = phone.offered(&pc, &paths[1..2]).await;
    assert!(again["folders"].is_null());
    phone.save(&again);
    assert_eq!(phone.files("save", "done").await["name"], "notes (2).txt");
}

#[tokio::test(flavor = "multi_thread")]
async fn cancelled_files_leave_nothing_and_the_next_one_works() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    phone.picture().await;
    let large = content(3, 30_000_000);
    let paths = files(&world, "both", &[("large.bin", &large), ("small.txt", b"small")]);
    pc.pretend.downloads.slow(true);
    phone.viewer.give(sources(&paths));
    phone.files("send", "moving").await;
    assert!(pc.pretend.downloads.names()[0].ends_with(".part"));
    phone.viewer.stop(Job::Send);
    let failed = phone.files("send", "failed").await;
    assert_eq!((&failed["why"], &failed["name"]), (&"cancelled".into(), &"large.bin".into()));
    pc.pretend.downloads.becomes(&[]).await;

    let offer = phone.offered(&pc, &paths).await;
    phone.downloads.slow(true);
    phone.save(&offer);
    phone.files("save", "moving").await;
    phone.viewer.stop(Job::Save);
    assert_eq!(phone.files("save", "failed").await["why"], "cancelled");
    phone.downloads.becomes(&[]).await;

    // Both directions at the same time.
    phone.viewer.give(sources(&paths[1..]));
    let offer = phone.offered(&pc, &paths[1..]).await;
    phone.save(&offer);
    pc.pretend.downloads.becomes(&["small.txt"]).await;
    phone.downloads.becomes(&["small.txt"]).await;
    assert_eq!(pc.pretend.arrived.lock().unwrap().len(), 0, "the notice comes a moment later");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lost_connection_leaves_nothing_and_is_told() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    phone.picture().await;
    let large = content(4, 30_000_000);
    let paths = files(&world, "both", &[("small.txt", b"small"), ("large.bin", &large)]);
    let offer = phone.offered(&pc, &paths).await;
    pc.pretend.downloads.slow(true);
    phone.downloads.slow(true);
    phone.save(&offer);
    phone.files("save", "moving").await;
    phone.viewer.give(sources(&paths));
    phone.wait("the second file", |seen| match seen {
        Seen::Event(e) if e["job"] == "send" && e["nth"] == 2 && e["bytes"].as_u64() > Some(100_000) => Some(()),
        _ => None,
    })
    .await;
    // A crash on the PC ends the connection in the middle.
    pc.pretend.crash.store(true, SeqCst);
    pc.pretend.busy.store(true, SeqCst);
    let lost = |job: &'static str| {
        move |seen: &Seen| matches!(seen, Seen::Event(e) if e["job"] == job && e["state"] == "failed" && e["why"] == "lost" && e["name"] == "large.bin")
    };
    let back = |seen: &Seen| matches!(seen, Seen::Event(e) if e["e"] == "link" && e["state"] == "connected");
    phone.all("both files lost and the connection again", &[&lost("send"), &lost("save"), &back]).await;
    // What was complete before stays.
    pc.pretend.downloads.becomes(&["small.txt"]).await;
    phone.downloads.becomes(&["small.txt"]).await;
    until("a notice", || (*pc.pretend.arrived.lock().unwrap() == [["small.txt".to_string()]]).then_some(())).await;
    // The connection that came back can do files too.
    phone.viewer.give(sources(&paths[..1]));
    phone.files("send", "done").await;
    assert_eq!(pc.pretend.downloads.read("small (2).txt"), b"small");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_person_hears_why_a_file_did_not_arrive() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    phone.picture().await;
    let paths = files(&world, "both", &[("a.bin", &content(5, 3_000_000)), ("b.txt", b"b")]);
    pc.pretend.downloads.full(true);
    phone.viewer.give(sources(&paths));
    let failed = phone.files("send", "failed").await;
    assert_eq!((&failed["why"], &failed["name"], &failed["count"]), (&"full".into(), &"a.bin".into(), &2.into()));
    pc.pretend.downloads.becomes(&[]).await;
    let offer = phone.offered(&pc, &paths).await;
    phone.downloads.full(true);
    phone.save(&offer);
    assert_eq!(phone.files("save", "failed").await["why"], "full");
    phone.downloads.becomes(&[]).await;

    // The files change after they were chosen.
    phone.downloads.full(false);
    pc.pretend.downloads.full(false);
    let chosen = sources(&paths);
    std::fs::write(&paths[0], b"shorter").unwrap();
    std::fs::remove_file(&paths[1]).unwrap();
    phone.save(&offer);
    assert_eq!(phone.files("save", "failed").await["why"], "changed");
    let mut chosen = chosen.into_iter();
    phone.viewer.give(chosen.next().into_iter().collect());
    assert_eq!(phone.files("send", "failed").await["why"], "changed");
    phone.viewer.give(chosen.collect());
    assert_eq!(phone.files("send", "failed").await["why"], "gone");
    phone.downloads.becomes(&[]).await;
    pc.pretend.downloads.becomes(&[]).await;
    assert!(pc.pretend.arrived.lock().unwrap().is_empty());
}

impl Bare {
    /// The next message about a file, or an offer.
    async fn files(&mut self) -> ToViewer {
        loop {
            let heard = self.hear().await;
            if matches!(heard, ToViewer::Files { .. } | ToViewer::File { .. }) {
                return heard;
            }
        }
    }

    /// How a file ends for the one who sent it.
    async fn end_of(&mut self, id: u32) -> News {
        loop {
            match self.files().await {
                ToViewer::File { id: about, news } if about == id && !matches!(news, News::Got { .. }) => return news,
                _ => {}
            }
        }
    }
}

/// Sends a file with this head whatever its bytes are.
async fn send(session: &Session, id: u32, name: &str, size: u64, data: &[u8]) {
    let mut stream = session.open(FILES).await.unwrap();
    // The other side may have had enough before the end.
    stream.send(&frame(&FileHead { id, name: name.into(), size })).await.ok();
    stream.send(data).await.ok();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hostile_phone_cannot_leave_downloads_or_fetch_what_was_not_offered() {
    let world = World::new().await;
    let (pc, phone) = world.both().await;
    let mut bare = phone.greet_as(&pc, false, true).await;
    assert!(bare.welcomed().await);
    let (failed, changed, gone) = (
        |why| News::Failed { why },
        News::Failed { why: Trouble::Changed },
        News::Failed { why: Trouble::Gone },
    );
    for (id, name) in (1..).zip(["..\\..\\evil.exe", "/etc/evil.exe", "C:\\Windows\\evil.exe:hidden", "NUL", "\u{202e}\0"]) {
        send(&bare.session, id, name, 4, b"evil").await;
        assert_eq!(bare.end_of(id).await, News::Done, "{name}");
    }
    let names = ["_NUL", "evil (2).exe", "evil.exe", "evil.exe_hidden", "file"];
    assert_eq!(pc.pretend.downloads.names(), names);
    // Too many bytes, too few, and more than any disk has.
    send(&bare.session, 10, "a", 3, b"evil").await;
    assert_eq!(bare.end_of(10).await, changed);
    send(&bare.session, 11, "a", 5, b"evil").await;
    assert_eq!(bare.end_of(11).await, changed);
    send(&bare.session, 12, "a", u64::MAX, b"evil").await;
    assert!(matches!(bare.end_of(12).await, News::Failed { .. }));
    // A stream without a head, and one of a kind that nobody knows, harm nobody.
    bare.session.open(FILES).await.unwrap().send(&frame(&"nonsense")).await.unwrap();
    bare.session.open(77).await.unwrap().send(b"nonsense").await.ok();
    send(&bare.session, 13, "b", 1, b"b").await;
    assert_eq!(bare.end_of(13).await, News::Done);
    assert_eq!(pc.pretend.downloads.names().len(), names.len() + 1);

    // Only the present offer, and only by number.
    let fetch = |offer, file, id| frame(&ToHost::Fetch { offer, file, id });
    bare.out.send(&fetch(0, 0, 20)).await.unwrap();
    assert_eq!(bare.end_of(20).await, gone);
    let paths = files(&world, "pc", &[("secret.txt", b"secret"), ("open.txt", b"open")]);
    for path in &paths {
        *pc.pretend.files.lock().unwrap() = Some(vec![path.clone()]);
        let offer = bare.files().await;
        assert!(matches!(&offer, ToViewer::Files { files, .. } if files.len() == 1), "{offer:?}");
    }
    for (offer, file) in [(1, 0), (2, 1), (2, u32::MAX), (3, 0)] {
        bare.out.send(&fetch(offer, file, 21)).await.unwrap();
        assert_eq!(bare.end_of(21).await, gone, "{offer} {file}");
    }
    // Something wrong about a file that nobody knows.
    for news in [News::Done, News::Got { bytes: u64::MAX, held: u32::MAX }, failed(Trouble::Lost), News::Unknown] {
        bare.out.send(&frame(&ToHost::File { id: 99, news })).await.unwrap();
    }
    bare.out.send(&fetch(2, 0, 22)).await.unwrap();
    let (kind, mut stream) = loop {
        let next = timeout(SOON, bare.session.next_stream()).await.unwrap().unwrap();
        if next.0 == FILES {
            break next;
        }
    };
    assert_eq!(kind, FILES);
    let head: FileHead = parse(&stream.next().await.unwrap()).unwrap();
    assert_eq!(head, FileHead { id: 22, name: "open.txt".into(), size: 4 });
}

/// The programs on the PC hear the microphone of the phone, or not.
async fn hears(pc: &Pc, yes: bool) {
    until(&format!("microphone {yes}"), || {
        let latest = pc.latest.lock().unwrap().as_ref()?.microphone.is_some();
        let shown = pc.host.status().microphone.is_some() == yes && latest == yes;
        (shown && pc.pretend.voices.load(SeqCst) == u32::from(yes)).then_some(())
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_pc_turns_speech_into_text() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    assert_eq!(phone.message("welcome").await["speech"], serde_json::json!(["en", "it", "xx"]));
    phone.picture().await;

    let mut speech = phone.viewer.dictate(1, "en");
    assert_eq!(phone.message("speech").await, serde_json::json!({"t": "speech", "turn": 1}));
    let said: Vec<i16> = (0..3200).map(|n| n - 1600).collect();
    // Also what is said all at once arrives completely.
    said.chunks(320).for_each(|part| assert!(speech.say(part)));
    let mut last = phone.message("speech").await;
    while last["text"] != "3200" {
        last = phone.message("speech").await;
    }
    drop(speech);
    assert_eq!(phone.message("speech").await, serde_json::json!({"t": "speech", "turn": 1, "text": "All 3200.", "sure": true}));
    assert_eq!(phone.message("speech").await, serde_json::json!({"t": "speech", "turn": 1, "end": true}));
    assert_eq!(*pc.pretend.speech.lock().unwrap(), [("en".to_string(), said)]);
    until("nobody writes any more", || (pc.pretend.scribes.load(SeqCst) == 0).then_some(())).await;

    // A program that crashes, one that does not start, and a language that nobody has.
    for (turn, language, says_ready) in [(2, "it", true), (3, "xx", false), (4, "de", false)] {
        let mut speech = phone.viewer.dictate(turn, language);
        if says_ready {
            assert_eq!(phone.message("speech").await, serde_json::json!({"t": "speech", "turn": turn}));
        }
        speech.say(&[1; 320]);
        assert_eq!(phone.message("speech").await, serde_json::json!({"t": "speech", "turn": turn, "end": true}), "{language}");
    }

    // The next one takes the place of the one before, and nobody goes on writing behind the back of the person.
    let first = phone.viewer.dictate(5, "en");
    assert_eq!(phone.message("speech").await["turn"], 5);
    let second = phone.viewer.dictate(6, "en");
    while phone.message("speech").await["turn"] != 6 {}
    until("only one writes", || (pc.pretend.scribes.load(SeqCst) == 1).then_some(())).await;
    drop(first);
    phone.viewer.send(ToHost::Pause { on: true });
    until("nobody writes in the background", || (pc.pretend.scribes.load(SeqCst) == 0).then_some(())).await;
    drop(second);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pc_gets_a_virtual_microphone_when_the_phone_asks() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    pc.pretend.deaf.store(true, SeqCst);
    pc.pretend.refuses.store(true, SeqCst);
    phone.connect(&pc);
    let welcome = phone.message("welcome").await;
    assert_eq!((welcome["cable"].as_bool(), welcome["microphone"].as_bool()), (Some(true), None));
    phone.picture().await;
    let voice = phone.viewer.speak(16_000);
    until("nobody can listen", || (!voice.say(&[1])).then_some(())).await;

    phone.viewer.send(ToHost::Cable);
    assert_eq!(phone.message("cable").await["state"], "working");
    assert_eq!(phone.message("cable").await["state"], "refused");
    pc.pretend.refuses.store(false, SeqCst);
    phone.viewer.send(ToHost::Cable);
    phone.viewer.send(ToHost::Cable);
    assert_eq!(phone.message("cable").await["state"], "working");
    assert_eq!(phone.message("cable").await["state"], "ready");
    // Without connecting again.
    let voice = phone.viewer.speak(16_000);
    assert_eq!(phone.message("microphone").await["on"], true);
    assert!(voice.say(&[1]));
}

#[tokio::test(flavor = "multi_thread")]
async fn programs_on_the_pc_hear_the_microphone_of_the_phone() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    // Without a connection nobody listens.
    let voice = phone.viewer.speak(16_000);
    until("nobody listens", || (!voice.say(&[1])).then_some(())).await;
    phone.connect(&pc);
    assert_eq!(phone.message("welcome").await["microphone"], true);
    phone.picture().await;
    hears(&pc, false).await;

    // A file that takes long does not hold it up.
    pc.pretend.downloads.slow(true);
    phone.viewer.give(vec![Source::at(&files(&world, "phone", &[("long.bin", &[7; 4_000_000])])[0]).unwrap()]);
    phone.wait("a file on its way", |seen| matches!(seen, Seen::Event(e) if e["e"] == "files").then_some(())).await;
    let voice = phone.viewer.speak(16_000);
    assert_eq!(phone.message("microphone").await["on"], true);
    hears(&pc, true).await;
    let said: Vec<i16> = (0..3200).map(|n| n - 1600).collect();
    for part in said.chunks(320) {
        assert!(voice.say(part));
        sleep(Duration::from_millis(20)).await;
    }
    until("all that was said", || (pc.pretend.heard.lock().unwrap()[0] == (16_000, said.clone())).then_some(())).await;
    pc.pretend.downloads.slow(false);

    // The next one takes the place of the first one.
    let next = phone.viewer.speak(48_000);
    until("the first one is over", || (!voice.say(&[1])).then_some(())).await;
    until("the next one", || (pc.pretend.heard.lock().unwrap().len() == 2).then_some(())).await;
    drop(voice);
    assert!(next.say(&[5]));
    until("the next words", || (pc.pretend.heard.lock().unwrap()[1] == (48_000, vec![5])).then_some(())).await;
    hears(&pc, true).await;
    drop(next);
    hears(&pc, false).await;

    // Nobody looks at the phone any more.
    let voice = phone.viewer.speak(16_000);
    hears(&pc, true).await;
    phone.viewer.send(ToHost::Pause { on: true });
    hears(&pc, false).await;
    until("the phone knows", || (!voice.say(&[1])).then_some(())).await;
    let voice = phone.viewer.speak(16_000);
    until("it stays off", || (!voice.say(&[1])).then_some(())).await;
    phone.viewer.send(ToHost::Pause { on: false });

    // The virtual microphone goes away, and then it does not even open.
    let voice = phone.viewer.speak(16_000);
    hears(&pc, true).await;
    phone.listen(Duration::from_millis(200)).await;
    pc.pretend.broken.store(true, SeqCst);
    assert_eq!(phone.message("microphone").await["on"], false);
    hears(&pc, false).await;
    until("the phone knows", || (!voice.say(&[1])).then_some(())).await;
    let voice = phone.viewer.speak(16_000);
    assert_eq!(phone.message("microphone").await["on"], false);
    until("the phone knows", || (!voice.say(&[1])).then_some(())).await;
    pc.pretend.broken.store(false, SeqCst);

    // It ends with the connection, and the next one begins without it.
    let voice = phone.viewer.speak(16_000);
    hears(&pc, true).await;
    pc.host.end_session(None).await;
    hears(&pc, false).await;
    phone.link("ended").await;
    assert!(!voice.say(&[1]));
    pc.pretend.deaf.store(true, SeqCst);
    phone.connect(&pc);
    assert_eq!(phone.message("welcome").await.get("microphone"), None);
    let voice = phone.viewer.speak(16_000);
    until("this PC cannot", || (!voice.say(&[1])).then_some(())).await;
    hears(&pc, false).await;
}

/// The microphone of the PC is open only while somebody looks at the levels.
#[tokio::test(flavor = "multi_thread")]
async fn a_viewer_sees_how_loud_the_pc_is_and_chooses_its_devices() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    let device = |id: &str, used| SoundDevice { id: id.into(), name: format!("The {id}"), used };
    *pc.pretend.devices.lock().unwrap() = (vec![device("box", true), device("headphones", false)], vec![device("webcam", true)]);
    phone.connect(&pc);
    assert_eq!(phone.message("welcome").await["check"], true);
    phone.picture().await;
    let pretend = pc.pretend.clone();
    let checks = |wanted: u32| {
        let pretend = pretend.clone();
        until("the microphone of the PC", move || (pretend.checks.load(SeqCst) == wanted).then_some(()))
    };
    let used = |list: &Value| {
        let one = list.as_array().unwrap().iter().find(|one| one["used"] == true).unwrap();
        one["id"].as_str().unwrap().to_string()
    };

    // Nothing comes before somebody asks.
    let told = format!("{:?}", phone.listen(Duration::from_millis(400)).await);
    assert!(!told.contains(r#"String("levels")"#) && !told.contains(r#"String("devices")"#), "{told}");
    phone.viewer.send(ToHost::Check { on: true });
    let devices = phone.message("devices").await;
    assert_eq!((used(&devices["speakers"]), used(&devices["microphones"])), ("box".into(), "webcam".into()));
    let levels = phone.message("levels").await;
    assert_eq!((&levels["speaker"], &levels["microphone"]), (&40.into(), &60.into()));
    checks(1).await;

    phone.viewer.send(ToHost::Choose { kind: SoundKind::Speaker, id: "headphones".into() });
    assert_eq!(used(&phone.message("devices").await["speakers"]), "headphones");
    // One that is gone. The answer says what counts.
    phone.viewer.send(ToHost::Choose { kind: SoundKind::Microphone, id: "headset".into() });
    let devices = phone.message("devices").await;
    assert_eq!((used(&devices["speakers"]), used(&devices["microphones"])), ("headphones".into(), "webcam".into()));
    // Somebody plugs one in.
    pc.pretend.devices.lock().unwrap().1.push(device("headset", false));
    assert_eq!(phone.message("devices").await["microphones"].as_array().unwrap().len(), 2);

    phone.viewer.send(ToHost::Check { on: false });
    checks(0).await;
    // The tones do not need it.
    phone.viewer.send(ToHost::Chime);
    until("two tones", || (pc.pretend.chimes.load(SeqCst) == 1).then_some(())).await;

    // Nobody looks at the viewer any more, and then it is gone.
    phone.viewer.send(ToHost::Check { on: true });
    checks(1).await;
    phone.viewer.send(ToHost::Pause { on: true });
    checks(0).await;
    phone.viewer.send(ToHost::Pause { on: false });
    phone.viewer.send(ToHost::Check { on: true });
    checks(1).await;
    pc.host.end_session(None).await;
    checks(0).await;
}

/// A phone sends nothing while nobody speaks, where the network costs by the amount.
#[tokio::test(flavor = "multi_thread")]
async fn a_voice_may_be_silent_for_a_long_time() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    phone.message("welcome").await;
    phone.picture().await;
    let voice = phone.viewer.speak(16_000);
    assert_eq!(phone.message("microphone").await["on"], true);
    let mut said = vec![1; 48_000];
    for part in said.chunks(320) {
        assert!(voice.say(part));
        sleep(Duration::from_millis(20)).await;
    }
    // The first words after a silence come with up to a tenth of a second from before.
    for (part, silence) in [(320, 5), (1920, 4), (1920, 0)] {
        let words = vec![part as i16; part];
        assert!(voice.say(&words));
        said.extend(words);
        until("all that was said", || (pc.pretend.heard.lock().unwrap()[0].1 == said).then_some(())).await;
        for _ in 0..silence {
            sleep(Duration::from_secs(1)).await;
            assert!(voice.is_heard());
            assert_eq!(pc.host.status().microphone, Some(phone.link.id()));
        }
    }
    // It was one voice all the time, and nobody was told anything else.
    assert_eq!(pc.pretend.heard.lock().unwrap().len(), 1);
    let told = phone.listen(Duration::from_millis(200)).await;
    assert!(!format!("{told:?}").contains("microphone"), "{told:?}");
    drop(voice);
    hears(&pc, false).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_damaged_voice_harms_nobody() {
    let world = World::new().await;
    let (pc, phone) = world.both().await;
    let mut bare = phone.greet(&pc, false).await;
    assert!(bare.welcomed().await);
    let format = |rate, channels, config: &str| frame(&SoundFormat { rate, channels, config: config.into() });
    let bad = [frame(&"nonsense"), format(0, 1, ""), format(u32::MAX, 1, ""), format(16_000, 2, ""), format(16_000, 1, "EZA=")];
    for head in bad {
        let mut stream = bare.session.open(VOICE).await.unwrap();
        stream.send(&head).await.unwrap();
        stream.send(&SoundPacket::plain(1, &[1; 320]).to_bytes()).await.ok();
    }
    // A good beginning, and then a piece without a time and one that is far too long.
    for piece in [vec![0, 0, 0, 1, 9], SoundPacket::plain(1, &[1; 48_000]).to_bytes()] {
        let mut stream = bare.session.open(VOICE).await.unwrap();
        stream.send(&format(16_000, 1, "")).await.unwrap();
        let count = pc.pretend.heard.lock().unwrap().len();
        until("it is on", || (pc.pretend.heard.lock().unwrap().len() > count).then_some(())).await;
        stream.send(&piece).await.unwrap();
        hears(&pc, false).await;
    }
    assert!(pc.pretend.heard.lock().unwrap().iter().all(|(_, samples)| samples.is_empty()));
    let mut stream = bare.session.open(VOICE).await.unwrap();
    stream.send(&[format(8_000, 1, ""), SoundPacket::plain(1, &[3, -3]).to_bytes()].concat()).await.unwrap();
    until("a good one", || (pc.pretend.heard.lock().unwrap().last() == Some(&(8_000, vec![3, -3]))).then_some(())).await;
}

/// Connects the phone to a PC that only says what the test tells it to. The link has to stay.
async fn bare_pc(world: &World, phone: &mut Phone, files: bool) -> (Link, Bare) {
    let link = world.device().await;
    phone.viewer.connect(&link.id(), WANT);
    let (session, out, inn) = link.accept().await.unwrap().knock().await.unwrap().welcome().await.unwrap();
    let mut pc = Bare { session, out, inn };
    assert!(matches!(pc.hear().await, ToHost::Hello { files: true, .. }));
    let welcome = ToViewer::Welcome { version: VERSION, name: "PC".into(), displays: vec![], display: 1, files, microphone: false, door: false, copied: false, quiet: false, dark: false, check: false, mends: false, wake: vec![], cable: false, speech: vec![], marked: false, fit: false, unseen: false, film: false };
    pc.out.send(&frame(&welcome)).await.unwrap();
    phone.message("welcome").await;
    (link, pc)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hostile_pc_cannot_choose_a_place_or_a_size_on_the_phone() {
    let world = World::new().await;
    let mut phone = world.phone("Phone").await;
    let (_link, mut pc) = bare_pc(&world, &mut phone, true).await;
    let info = |name: &str, size| FileInfo { name: name.into(), size };
    let list = vec![info("../../evil.apk", 4), info("con.txt", 4)];
    let offer = ToViewer::Files { offer: 7, files: list, folders: false, more: false };
    // For the first time everything is as it should be, then too long, too short, and another size than offered.
    for (round, (size, data)) in [(4, &b"evil"[..]), (4, b"evil!"), (4, b"evi"), (5, b"evil!")].into_iter().enumerate() {
        pc.out.send(&frame(&offer)).await.unwrap();
        let seen = phone.message("files").await;
        assert_eq!((&seen["files"][0]["name"], &seen["files"][1]["name"]), (&"evil.apk".into(), &"_con.txt".into()));
        phone.save(&seen);
        let mut asked = vec![];
        while asked.len() < 2 {
            if let ToHost::Fetch { offer: 7, file, id } = pc.hear().await {
                assert_eq!(file as usize, asked.len());
                asked.push(id);
            }
        }
        // One that nobody asked for.
        send(&pc.session, 12345, "unwanted", 1, b"x").await;
        for id in asked {
            send(&pc.session, id, "C:\\another name", size, data).await;
        }
        if round == 0 {
            phone.files("save", "done").await;
        } else {
            assert_eq!(phone.files("save", "failed").await["why"], "changed");
        }
        phone.downloads.becomes(&["_con.txt", "evil.apk"]).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_older_version_on_either_side_hears_nothing_about_files() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    let paths = files(&world, "both", &[("a.txt", b"a")]);
    // An older phone: the text arrives, and before it no offer.
    let mut old = phone.greet(&pc, false).await;
    assert!(old.welcomed().await);
    *pc.pretend.files.lock().unwrap() = Some(paths.clone());
    sleep(Duration::from_millis(300)).await;
    *pc.pretend.copied.lock().unwrap() = Some("text".into());
    loop {
        match old.hear().await {
            ToViewer::Clipboard { .. } => break,
            other => assert!(!matches!(other, ToViewer::Files { .. } | ToViewer::File { .. }), "{other:?}"),
        }
    }
    // An older PC: nothing comes, whatever the app does.
    let (_link, mut old) = bare_pc(&world, &mut phone, false).await;
    phone.viewer.give(sources(&paths));
    phone.viewer.save(1);
    phone.viewer.stop(Job::Send);
    phone.viewer.send(input(Input::Release));
    loop {
        match old.hear().await {
            ToHost::Input { .. } => break,
            other => assert!(!matches!(other, ToHost::Fetch { .. } | ToHost::File { .. }), "{other:?}"),
        }
    }
    assert!(timeout(Duration::from_millis(500), old.session.next_stream()).await.is_err());
}
