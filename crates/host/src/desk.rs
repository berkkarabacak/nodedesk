//! What a session needs from the PC. The tests put a pretended PC in its place.

use nodedesk_screen::{Encoded, Part, ScreenError, Still};
use nodedesk_controls::clipboard::Copied;
use nodedesk_helper::{Kind, Thing};
use nodedesk_night::glass::{self, Glass};
use nodedesk_night::state;
use nodedesk_night::talk::Hello;
use nodedesk_wire::files::{Landing, Target};
use nodedesk_wire::{Cable, Display, Entry, Input, SoundDevice, SoundFormat, SoundKind, SoundPacket, ToViewer, MAX_CLIPBOARD};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Brings what is in the file with this number into the place, as soon as somebody pastes it.
pub type Fetch = Box<dyn Fn(u32, Box<dyn Target>) + Send + Sync>;

pub use nodedesk_controls::speech::Heard;

/// Called from several threads. What it hands out stays on the thread that asked for it.
pub trait Desk: Send + Sync + 'static {
    /// The main screen first.
    fn displays(&self) -> Vec<Display>;
    /// Somebody is connecting. Returns when there is something to see, if that is possible at all. Takes a few seconds
    /// at the most.
    fn light(&self) {}
    fn screen(
        &self,
        display: u32,
        limit: (u32, u32),
        fps: u32,
        bitrate: u32,
    ) -> Result<Box<dyn Screen>, ScreenError>;
    /// One sharp picture of a screen or of a part of it.
    fn still(&self, display: u32, part: Option<Part>) -> Result<Still, ScreenError>;
    /// What is at this place of the screen, or what the keyboard belongs to. `None` if nobody knows.
    fn thing(&self, _display: u32, _at: Option<(u16, u16)>) -> Option<Thing> {
        None
    }
    fn hands(&self, display: u32) -> Box<dyn Hands>;
    fn sound(&self) -> Result<Box<dyn Sound>, String>;
    /// While this exists, the PC plays nothing aloud. What it plays can be heard with [`Desk::sound`] all the same.
    fn quiet(&self) -> Box<dyn Quiet> {
        Box::new(())
    }
    /// While this exists, the screens of the PC are black, but not in what [`Desk::screen`] reads. `None` if that is not
    /// possible now.
    fn dark(&self) -> Option<Box<dyn Dark>> {
        None
    }
    /// Gives this screen the shape of the viewer, until [`Fit`] is gone.
    fn fit(&self, _display: u32, _wish: &Wish) -> Result<(Box<dyn Fit>, Shape), Refused> {
        Err(Refused::Not("it cannot be changed here"))
    }
    /// This screen is the virtual one, so nobody at the PC sees what happens to it.
    fn unseen(&self, _display: u32) -> bool {
        false
    }
    /// The virtual screen gets to know the size that suits the viewer best, before [`Self::fit`] or [`Fit::change`].
    fn learn(&self, _display: u32, _wish: &Wish) {}
    /// The network cards that may wake this PC, see [`nodedesk_controls::cards::wakers`].
    fn wakers(&self) -> Vec<String> {
        vec![]
    }
    /// The programs here can hear the person at the viewer.
    fn microphone(&self) -> bool;
    /// While this exists, they hear what is played into it in place of the PC's own microphone.
    fn voice(&self, rate: u32) -> Result<Box<dyn Voice>, String>;
    /// It has no virtual microphone, and [`Self::set_up_cable`] may help.
    fn wants_cable(&self) -> bool {
        false
    }
    /// Gives this PC a virtual microphone. Waits until that is done, and Windows may ask the person at the PC first.
    /// Returns also what to say in the log.
    fn set_up_cable(&self) -> (Cable, &'static str) {
        (Cable::Failed, "this PC cannot do that")
    }
    /// What [`Self::scribe`] knows, with two letters each.
    fn languages(&self) -> Vec<String> {
        vec![]
    }
    /// Turns speech in one of these languages into text. `heard` is called on another thread, and the last thing that it
    /// hears is the end.
    fn scribe(&self, _language: &str, _heard: Box<dyn Fn(Heard) + Send>) -> Result<Box<dyn Scribe>, String> {
        Err("This PC cannot turn speech into text.".into())
    }
    /// Its loudspeakers and microphones, and how loud they are.
    fn check(&self) -> Result<Box<dyn Check>, String> {
        Err("This PC cannot look at its sound.".into())
    }
    /// All programs use this one of [`Check::devices`] from now on.
    fn choose(&self, _kind: SoundKind, _id: &str) -> Result<(), String> {
        Err("This PC cannot choose a device for sound.".into())
    }
    /// Plays two short tones. Returns at once.
    fn chime(&self) {}
    /// The lock or permission screen is showing.
    fn locked(&self) -> bool;
    /// It is, and [`Self::screen`] and [`Self::hands`] cannot reach it.
    fn hidden(&self) -> bool {
        self.locked()
    }
    /// How long a screen stays open while the viewer is in the background. Opening it again takes a while, but as
    /// long as it is open the video hardware has something to do.
    fn patience(&self) -> Duration {
        Duration::from_secs(60)
    }
    /// `wanted`: stay reachable at any time. `session`: someone is connected now.
    fn awake(&self, wanted: bool, session: bool);
    /// Files are on their way in either direction, so the PC must not fall asleep. Its display may.
    fn busy(&self, _on: bool) {}
    /// A place for a file that the viewer sends. Both the name and the size come from there.
    fn save(&self, name: &str, size: u64) -> std::io::Result<Box<dyn Target>>;
    /// While this exists, these files of the viewer can be pasted here. `fetch` brings what is in one of them.
    fn promise(&self, _files: Vec<Entry>, _fetch: Fetch) -> Option<Box<dyn Send>> {
        None
    }
    /// Whether viewers have the same clipboard as this PC. Asked all the time, so it has to be quick.
    fn shares(&self) -> bool {
        true
    }
    /// The viewer sent these files, and they are complete. `device` is the id of the device it runs on.
    fn arrived(&self, device: &str, names: &[String]);
}

/// See [`nodedesk_screen::Screen`].
pub trait Screen {
    fn size(&self) -> (u32, u32);
    fn size_within(&self, limit: (u32, u32)) -> (u32, u32);
    fn next(&mut self, wait: Duration) -> Result<Option<Encoded>, ScreenError>;
    fn refresh(&mut self, key: bool);
    fn push(&mut self);
    fn set_bitrate(&mut self, bits_per_second: u32);
    fn set_fps(&mut self, fps: u32);
    fn steps(&self) -> String;
    fn describe(&self) -> String;
}

/// Pointer, keyboard and clipboard.
pub trait Hands {
    fn show(&mut self, display: u32);
    /// Whether what comes now is from the person. The helper may do less.
    fn person_acts(&mut self, person: bool);
    fn apply(&mut self, input: &Input);
    /// Types a text. A long one ends early when `go_on` says no.
    fn write(&mut self, text: &str, go_on: &dyn Fn() -> bool);
    /// Whether the viewer wants to hear when a click went into a field for text.
    fn fields(&mut self, _on: bool) {}
    /// The last [`Self::apply`] was a click of the person, at this time of their viewer. If it went into a field for
    /// text, [`Self::look`] says so in a moment with [`ToViewer::Field`].
    fn clicked(&mut self, _at: u32) {}
    fn paste(&mut self, text: &str);
    /// What changed about the pointer and the clipboard since the last call.
    fn look(&mut self) -> Vec<ToViewer>;
    /// The files and folders that were copied since the last call. Empty if something else was copied.
    fn copied(&mut self) -> Option<Vec<PathBuf>>;
    /// The picture that [`Self::copied`] was about just now, as PNG.
    fn picture(&mut self) -> Option<Vec<u8>> {
        None
    }
    /// Puts a picture on the clipboard. Returns at once, and `done` hears whether it can be pasted now.
    fn paste_picture(&mut self, _png: Vec<u8>, done: Box<dyn FnOnce(bool) + Send>) {
        done(false);
    }
    /// New lines for the log file.
    fn lines(&mut self) -> Vec<&'static str>;
    fn release(&mut self);
}

/// See [`nodedesk_controls::sound::Sound`].
pub trait Sound {
    fn format(&self) -> SoundFormat;
    fn next(&mut self, wait: Duration) -> Result<Option<SoundPacket>, String>;
}

/// See [`nodedesk_controls::quiet::Quiet`].
pub trait Quiet {
    /// Is called at first, and whenever the PC may play on another device.
    fn look(&self) -> Result<(), String>;
}

/// For a PC that has no loudspeakers.
impl Quiet for () {
    fn look(&self) -> Result<(), String> {
        Ok(())
    }
}

/// See [`nodedesk_controls::dark::Dark`].
pub trait Dark {
    /// False once the screens are as always again, although nobody here has dropped this.
    fn holds(&self) -> bool;
}

pub use nodedesk_controls::fit::{Refused, Shape, Wish};

/// See [`nodedesk_controls::fit::Fit`].
pub trait Fit {
    fn change(&self, wish: &Wish) -> Result<Shape, Refused>;
    /// The screen gets its own shape back at once, and not only a while after this is dropped.
    fn end(self: Box<Self>);
}

/// See [`nodedesk_controls::voice::Voice`].
pub trait Voice {
    /// Is called every few milliseconds, also without samples.
    fn play(&mut self, samples: &[i16]) -> Result<(), String>;
    /// Since the last call a program that listened to another microphone has lost that one.
    fn moved(&mut self) -> bool {
        false
    }
}

/// See [`nodedesk_controls::speech::Speech`]. It stops at once when it is dropped.
pub trait Scribe: Send {
    fn hear(&mut self, samples: &[i16]);
    /// The person has stopped speaking.
    fn finish(&mut self);
}

/// See [`nodedesk_controls::check::Check`].
pub trait Check {
    /// The loudspeakers and the microphones.
    fn devices(&mut self) -> (Vec<SoundDevice>, Vec<SoundDevice>);
    /// Of the used ones, from 0 to 100.
    fn levels(&mut self) -> (u8, u8);
}

/// Tells the person at this PC about files that arrived: from which device, and their names.
type Notice = Box<dyn Fn(&str, &[String]) + Send + Sync>;

/// Windows needs a moment until it offers a size that the virtual screen has just learned.
const LEARNING: Duration = Duration::from_secs(2);
/// A guard from before 2.26.0 cannot teach it any. Turning a phone must not take so long every time.
const DULL: Duration = Duration::from_secs(600);

/// The PC NodeDesk runs on.
pub struct ThisPc {
    awake: nodedesk_controls::awake::Awake,
    /// Nobody in tests, because it changes the screens of the PC.
    lit: Option<nodedesk_night::lit::Lit>,
    /// The screens from before, while the virtual one is plugged in again. Otherwise everybody would look for another.
    before: Mutex<Option<Vec<Display>>>,
    /// When the virtual screen did not learn a size.
    dull: Mutex<Option<Instant>>,
    downloads: Box<dyn Fn() -> PathBuf + Send + Sync>,
    /// Remembers this PC's own microphone while the one of a viewer is on.
    own_microphone: PathBuf,
    /// Remembers which loudspeakers have to play aloud again.
    silent: PathBuf,
    /// Remembers the size of the screen while it has another one.
    shape: PathBuf,
    arrived: Notice,
    shares: Box<dyn Fn() -> bool + Send + Sync>,
    /// What [`Desk::wakers`] says. Asking Windows takes seconds.
    cards: Arc<Mutex<Vec<String>>>,
    /// The folder with the other programs of NodeDesk.
    tools: Option<PathBuf>,
    night: Arc<Night>,
}

impl ThisPc {
    /// `data` is a folder of NodeDesk. `downloads` says where the next file goes, `shares` whether viewers have the
    /// same clipboard as this PC, and `arrived` tells the person at this PC about files. The program must call
    /// [`only_waits`] first of all.
    pub fn new(
        data: &Path,
        downloads: impl Fn() -> PathBuf + Send + Sync + 'static,
        shares: impl Fn() -> bool + Send + Sync + 'static,
        arrived: impl Fn(&str, &[String]) + Send + Sync + 'static,
    ) -> Self {
        let awake = nodedesk_controls::awake::Awake::new();
        let (own_microphone, silent, shape) = (data.join("microphone"), data.join("loudspeakers"), data.join("screen"));
        let (downloads, shares, arrived) = (Box::new(downloads), Box::new(shares), Box::new(arrived));
        let this = Self { awake, lit: None, before: Mutex::default(), dull: Mutex::default(), downloads, own_microphone, silent, shape, arrived, shares, cards: Arc::default(), tools: None, night: Arc::default() };
        this.mend();
        this.look_for_cards();
        this
    }

    /// `folder` has the other programs of NodeDesk: `nodedesk-admin.exe` and what lies in `Cable` and `Speech`.
    #[must_use]
    pub fn with_tools(mut self, folder: PathBuf) -> Self {
        self.tools = Some(folder);
        self
    }

    /// There is a virtual screen while no real one is lit, if the part for the lock screen is on. `say` gets lines for
    /// the log.
    #[must_use]
    pub fn with_light(mut self, say: impl Fn(&str) + Send + 'static) -> Self {
        self.lit = Some(nodedesk_night::lit::Lit::new(say));
        self
    }

    fn look_for_cards(&self) {
        let cards = self.cards.clone();
        std::thread::spawn(move || {
            let now = nodedesk_controls::cards::wakers();
            *cards.lock().unwrap_or_else(PoisonError::into_inner) = now;
        });
    }

    /// Usually there is nothing to do. After a crash or without a headset that was in use before there may be.
    fn mend(&self) {
        let (microphone, loudspeakers, shape) = (self.own_microphone.clone(), self.silent.clone(), self.shape.clone());
        std::thread::spawn(move || {
            nodedesk_controls::voice::mend(&microphone);
            nodedesk_controls::quiet::mend(&loudspeakers);
            nodedesk_controls::fit::mend(&shape);
        });
    }
}

/// True if this process was only there to wait for the end of another one. That is over, and it has to end too.
pub fn only_waits() -> bool {
    nodedesk_controls::keeper::keeper()
}

impl Desk for ThisPc {
    fn displays(&self) -> Vec<Display> {
        let before = self.before.lock().unwrap_or_else(PoisonError::into_inner).clone();
        before.unwrap_or_else(nodedesk_screen::displays)
    }

    fn light(&self) {
        if let Some(lit) = &self.lit {
            lit.wait();
        }
    }

    fn screen(
        &self,
        display: u32,
        limit: (u32, u32),
        fps: u32,
        bitrate: u32,
    ) -> Result<Box<dyn Screen>, ScreenError> {
        if self.locked() {
            if self.night.there() {
                past_the_clock();
            }
            let way = self.night.reach().ok_or(ScreenError::Locked)?;
            return Ok(Box::new(Glass::open(way, display, limit, fps, bitrate)?));
        }
        Ok(Box::new(nodedesk_screen::Screen::open(display, limit, fps, bitrate)?))
    }

    fn still(&self, display: u32, part: Option<Part>) -> Result<Still, ScreenError> {
        nodedesk_screen::still(display, part)
    }

    fn thing(&self, display: u32, at: Option<(u16, u16)>) -> Option<Thing> {
        use nodedesk_controls::Kind as Found;
        let nodedesk_controls::Thing { kind, name, address, secret } = nodedesk_controls::thing::thing(display, at)?;
        let kind = match kind {
            Found::Button => Kind::Button,
            Found::Opens => Kind::Opens,
            Found::Link => Kind::Link,
            Found::Field => Kind::Field,
            Found::Item => Kind::Item,
            Found::Bar => Kind::Bar,
            Found::Commands => Kind::Commands,
            Found::Other => Kind::Other,
        };
        Some(Thing { kind, name, address, secret })
    }

    fn hands(&self, display: u32) -> Box<dyn Hands> {
        let mut controls = nodedesk_controls::controls::Controls::new(display);
        controls.reach_all();
        Box::new(PcHands {
            controls,
            cursor: nodedesk_controls::cursor::Watch::new(display),
            clipboard: nodedesk_controls::clipboard::Watch::new(),
            display,
            person: true,
            fields: None,
            waiting: None,
            copied: None,
            picture: None,
            night: self.night.clone(),
            dark: None,
            looked: None,
        })
    }

    fn sound(&self) -> Result<Box<dyn Sound>, String> {
        Ok(Box::new(nodedesk_controls::sound::Sound::open()?))
    }

    fn quiet(&self) -> Box<dyn Quiet> {
        Box::new(nodedesk_controls::quiet::Quiet::begin(&self.silent))
    }

    fn dark(&self) -> Option<Box<dyn Dark>> {
        Some(Box::new(nodedesk_controls::dark::Dark::begin()?))
    }

    fn fit(&self, display: u32, wish: &Wish) -> Result<(Box<dyn Fit>, Shape), Refused> {
        let (fit, shape) = nodedesk_controls::fit::Fit::begin(&self.shape, display, wish)?;
        Ok((Box::new(fit), shape))
    }

    fn unseen(&self, _display: u32) -> bool {
        // It is the only one then.
        matches!(nodedesk_screen::own(), Ok(nodedesk_screen::Own::Alone))
    }

    fn learn(&self, display: u32, wish: &Wish) {
        let Some(lit) = self.lit.as_ref().filter(|_| self.unseen(display)) else { return };
        let (w, h) = nodedesk_controls::fit::exact(wish.room, wish.dots).0;
        let mut dull = self.dull.lock().unwrap_or_else(PoisonError::into_inner);
        if nodedesk_controls::fit::knows(display, (w, h)) || dull.is_some_and(|at| at.elapsed() < DULL) {
            return;
        }
        let keep = |list| *self.before.lock().unwrap_or_else(PoisonError::into_inner) = list;
        keep(Some(nodedesk_screen::displays()));
        // Windows turns it if the device stands upright.
        lit.shape((w.max(h), w.min(h)));
        let begun = Instant::now();
        *dull = loop {
            if nodedesk_controls::fit::knows(display, (w, h)) {
                break None;
            }
            if begun.elapsed() > LEARNING {
                break Some(Instant::now());
            }
            std::thread::sleep(Duration::from_millis(30));
        };
        keep(None);
    }

    fn wakers(&self) -> Vec<String> {
        // It may be in another network by the next time.
        self.look_for_cards();
        self.cards.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn microphone(&self) -> bool {
        nodedesk_controls::voice::available()
    }

    fn voice(&self, rate: u32) -> Result<Box<dyn Voice>, String> {
        Ok(Box::new(nodedesk_controls::voice::Voice::open(rate, &self.own_microphone)?))
    }

    fn wants_cable(&self) -> bool {
        self.tools.as_ref().is_some_and(|tools| nodedesk_controls::cable::possible(&tools.join("nodedesk-admin.exe")))
    }

    fn set_up_cable(&self) -> (Cable, &'static str) {
        let Some(tools) = &self.tools else { return (Cable::Failed, "its files are not there") };
        nodedesk_controls::cable::set_up(&tools.join("nodedesk-admin.exe"))
    }

    fn languages(&self) -> Vec<String> {
        self.tools.as_ref().map(|tools| nodedesk_controls::speech::languages(&tools.join("Speech"))).unwrap_or_default()
    }

    fn scribe(&self, language: &str, heard: Box<dyn Fn(Heard) + Send>) -> Result<Box<dyn Scribe>, String> {
        let folder = self.tools.as_ref().ok_or("its files are not there")?.join("Speech");
        Ok(Box::new(nodedesk_controls::speech::Speech::begin(&folder, language, heard)?))
    }

    fn check(&self) -> Result<Box<dyn Check>, String> {
        Ok(Box::new(nodedesk_controls::check::Check::begin()?))
    }

    fn choose(&self, kind: SoundKind, id: &str) -> Result<(), String> {
        nodedesk_controls::check::choose(kind, id)
    }

    fn chime(&self) {
        nodedesk_controls::check::chime();
    }

    fn locked(&self) -> bool {
        nodedesk_controls::desk::locked() || state::locked()
    }

    fn hidden(&self) -> bool {
        self.locked() && !self.night.there()
    }

    fn awake(&self, wanted: bool, session: bool) {
        self.awake.set(wanted, session);
        if let Some(lit) = &self.lit {
            lit.set(wanted, session);
        }
        self.mend();
    }

    fn busy(&self, on: bool) {
        self.awake.busy(on);
    }

    fn save(&self, name: &str, size: u64) -> std::io::Result<Box<dyn Target>> {
        Ok(Box::new(Landing::begin(&(self.downloads)(), name, size)?))
    }

    fn promise(&self, files: Vec<Entry>, fetch: Fetch) -> Option<Box<dyn Send>> {
        Some(Box::new(nodedesk_controls::pasted::Promise::make(files, fetch)?))
    }

    fn shares(&self) -> bool {
        (self.shares)()
    }

    fn arrived(&self, device: &str, names: &[String]) {
        (self.arrived)(device, names);
    }
}

impl Screen for nodedesk_screen::Screen {
    fn size(&self) -> (u32, u32) {
        self.size()
    }

    fn size_within(&self, limit: (u32, u32)) -> (u32, u32) {
        self.size_within(limit)
    }

    fn next(&mut self, wait: Duration) -> Result<Option<Encoded>, ScreenError> {
        self.next(wait)
    }

    fn refresh(&mut self, key: bool) {
        self.refresh(key);
    }

    fn push(&mut self) {
        self.push();
    }

    fn set_bitrate(&mut self, bits_per_second: u32) {
        self.set_bitrate(bits_per_second);
    }

    fn set_fps(&mut self, fps: u32) {
        self.set_fps(fps);
    }

    fn steps(&self) -> String {
        self.steps()
    }

    fn describe(&self) -> String {
        self.describe()
    }
}

impl Screen for Glass {
    fn size(&self) -> (u32, u32) {
        self.size()
    }

    fn size_within(&self, limit: (u32, u32)) -> (u32, u32) {
        self.size_within(limit)
    }

    fn next(&mut self, wait: Duration) -> Result<Option<Encoded>, ScreenError> {
        self.next(wait)
    }

    fn refresh(&mut self, key: bool) {
        self.refresh(key);
    }

    fn push(&mut self) {
        self.push();
    }

    fn set_bitrate(&mut self, bits_per_second: u32) {
        self.set_bitrate(bits_per_second);
    }

    fn set_fps(&mut self, fps: u32) {
        self.set_fps(fps);
    }

    fn steps(&self) -> String {
        self.steps()
    }

    fn describe(&self) -> String {
        self.describe()
    }
}

/// The way to the lock screen, if the guard of `crates/night` is there.
#[derive(Default)]
struct Night {
    /// When it did not answer. It may have been turned off, or belong to somebody else at this PC.
    silent: Mutex<Option<Instant>>,
}

/// Nobody is asked again before that. Until then the viewer hears that the PC is locked.
const SILENT: Duration = Duration::from_secs(5);

impl Night {
    fn there(&self) -> bool {
        let silent = self.silent.lock().unwrap_or_else(PoisonError::into_inner);
        silent.is_none_or(|since| since.elapsed() > SILENT) && glass::is_on()
    }

    fn reach(&self) -> Option<glass::Way> {
        let way = self.there().then(|| glass::reach(&Hello::Eye)).flatten();
        if way.is_none() {
            *self.silent.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
        }
        way
    }
}

/// How often and how long it looks whether the clock has gone.
const LOOKS: u32 = 20;
const LOOK: Duration = Duration::from_millis(50);

/// A locked PC first shows a picture with a clock, and again when nobody has touched it for half a minute. That is an
/// ordinary window, and the field for the password comes only after a key press. Behind a closed lid the screen is off
/// meanwhile. Whoever asks for the picture wants to sign in, so this presses a key for them that does nothing else.
fn past_the_clock() {
    let clock = || state::locked() && !nodedesk_controls::desk::locked();
    if !clock() {
        return;
    }
    nodedesk_controls::controls::stir();
    for _ in 0..LOOKS {
        std::thread::sleep(LOOK);
        if !clock() {
            return;
        }
    }
}

/// How often the hands look whether they have to go to the lock screen or come back.
const TURN: Duration = Duration::from_millis(100);

struct PcHands {
    controls: nodedesk_controls::controls::Controls,
    cursor: nodedesk_controls::cursor::Watch,
    clipboard: nodedesk_controls::clipboard::Watch,
    display: u32,
    /// What comes now is from the person and not from the helper.
    person: bool,
    /// Only while the viewer wants it. Without it no program is asked anything.
    fields: Option<nodedesk_controls::field::Watch>,
    /// Text that did not get onto the clipboard, because another program was using it, and since when it waits.
    waiting: Option<(String, Instant)>,
    copied: Option<Vec<PathBuf>>,
    picture: Option<Vec<u8>>,
    night: Arc<Night>,
    /// While the lock screen is there and can be reached. Everything of the person goes there, and nothing of the helper.
    dark: Option<glass::Hands>,
    looked: Option<Instant>,
}

impl PcHands {
    /// Goes to the lock screen or comes back from it.
    fn turn(&mut self) {
        if self.looked.is_some_and(|at| at.elapsed() < TURN) {
            return;
        }
        self.looked = Some(Instant::now());
        let locked = nodedesk_controls::desk::locked();
        if !locked {
            if let Some(mut dark) = self.dark.take() {
                dark.release();
            }
        } else if self.dark.is_none() && self.night.there() {
            self.controls.release();
            let display = self.display;
            self.dark = self.night.reach().and_then(|way| glass::Hands::open(way, display));
        }
    }

    /// Whether that is done. Otherwise the usual hands have to do it, and Windows decides whether it counts.
    fn at_night(&mut self, act: impl FnOnce(&mut glass::Hands) -> bool) -> bool {
        self.turn();
        let Some(dark) = &mut self.dark else { return false };
        // The helper has no business at the lock screen.
        if self.person && !act(dark) {
            (self.dark, self.looked) = (None, None);
        }
        true
    }
}

impl Hands for PcHands {
    fn show(&mut self, display: u32) {
        if let Some(dark) = &mut self.dark {
            dark.show(display);
        }
        self.controls.show(display);
        self.cursor.show(display);
        self.display = display;
        if let Some(fields) = &mut self.fields {
            fields.show(display);
        }
    }

    fn person_acts(&mut self, person: bool) {
        self.controls.person_acts(person);
        self.person = person;
    }

    fn apply(&mut self, input: &Input) {
        if self.at_night(|dark| dark.apply(input)) {
            return;
        }
        if matches!(input, Input::Key { vk: 0x56 | 0x2d, down: true }) {
            if let Some((text, _)) = self.waiting.take() {
                self.paste(&text);
            }
            // Ctrl+V or Shift+Insert would insert what was there before. The person sees that nothing came, and
            // can simply try again.
            if self.waiting.is_some() {
                return;
            }
        }
        self.controls.apply(input);
        if let Some(fields) = &mut self.fields {
            fields.after(input, self.person);
        }
    }

    fn write(&mut self, text: &str, go_on: &dyn Fn() -> bool) {
        if self.at_night(|dark| dark.write(text)) {
            return;
        }
        if let Some(fields) = &mut self.fields {
            fields.forget();
        }
        self.controls.write(text, go_on);
    }

    fn fields(&mut self, on: bool) {
        if !on {
            self.fields = None;
        } else if self.fields.is_none() {
            self.fields = Some(nodedesk_controls::field::Watch::new(self.display));
        }
    }

    fn clicked(&mut self, at: u32) {
        if let (Some(fields), Some(place)) = (&mut self.fields, self.controls.hit()) {
            fields.clicked(place, at);
        }
    }

    fn paste(&mut self, text: &str) {
        self.waiting = self.clipboard.set(text).is_err().then(|| (text.into(), Instant::now()));
    }

    fn look(&mut self) -> Vec<ToViewer> {
        self.turn();
        let mut news = match &mut self.dark {
            Some(dark) => dark.look().unwrap_or_default(),
            None => self.cursor.look(),
        };
        news.extend(self.controls.news());
        news.extend(self.fields.as_mut().and_then(|fields| fields.news()));
        if let Some(copied) = self.clipboard.changed() {
            // What is newer counts, but not what was just being copied and so was in the way.
            self.waiting.take_if(|(_, since)| since.elapsed() > Duration::from_secs(1));
            (self.copied, self.picture) = (Some(vec![]), None);
            match copied {
                // Half of a long text would look like all of it.
                Copied::Text(text) if text.len() <= MAX_CLIPBOARD => news.push(ToViewer::Clipboard { text }),
                Copied::Files(paths) => self.copied = Some(paths),
                Copied::Picture(png) => self.picture = Some(png),
                Copied::Text(_) | Copied::Other => {}
            }
        }
        news
    }

    fn copied(&mut self) -> Option<Vec<PathBuf>> {
        self.copied.take()
    }

    fn picture(&mut self) -> Option<Vec<u8>> {
        self.picture.take()
    }

    fn paste_picture(&mut self, png: Vec<u8>, done: Box<dyn FnOnce(bool) + Send>) {
        self.waiting = None;
        self.clipboard.set_picture(png, done);
    }

    fn lines(&mut self) -> Vec<&'static str> {
        self.controls.lines()
    }

    fn release(&mut self) {
        if let Some(fields) = &mut self.fields {
            fields.forget();
        }
        if let Some(dark) = &mut self.dark {
            dark.release();
        }
        self.controls.release();
    }
}

impl Voice for nodedesk_controls::voice::Voice {
    fn play(&mut self, samples: &[i16]) -> Result<(), String> {
        self.play(samples)
    }

    fn moved(&mut self) -> bool {
        self.moved()
    }
}

impl Scribe for nodedesk_controls::speech::Speech {
    fn hear(&mut self, samples: &[i16]) {
        self.hear(samples);
    }

    fn finish(&mut self) {
        self.finish();
    }
}

impl Check for nodedesk_controls::check::Check {
    fn devices(&mut self) -> (Vec<SoundDevice>, Vec<SoundDevice>) {
        self.devices()
    }

    fn levels(&mut self) -> (u8, u8) {
        self.levels()
    }
}

impl Quiet for nodedesk_controls::quiet::Quiet {
    fn look(&self) -> Result<(), String> {
        self.look()
    }
}

impl Fit for nodedesk_controls::fit::Fit {
    fn change(&self, wish: &Wish) -> Result<Shape, Refused> {
        self.change(wish)
    }

    fn end(self: Box<Self>) {
        (*self).end();
    }
}

impl Dark for nodedesk_controls::dark::Dark {
    fn holds(&self) -> bool {
        self.holds()
    }
}

impl Sound for nodedesk_controls::sound::Sound {
    fn format(&self) -> SoundFormat {
        self.format()
    }

    fn next(&mut self, wait: Duration) -> Result<Option<SoundPacket>, String> {
        self.next(wait)
    }
}
