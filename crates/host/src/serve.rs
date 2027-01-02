//! One connected device from its greeting to the end.

use crate::delay::{counts, Delay};
use crate::desk::{Desk, Wish};
use crate::files;
use crate::film::{self, Film};
use crate::check;
use crate::hands::{hands, sound, Hearing, Noise, Touch};
use crate::late::Late;
use crate::place::Place;
use crate::show::{Order, Pulse, Show};
use crate::speech;
use crate::voice::{self, Mouth};
use crate::Log;
use nodedesk_helper::Helper;
use nodedesk_link::{copied, pasted, Link, Reader, Session, Writer};
use nodedesk_wire::ground::Watch;
use nodedesk_wire::{
    frame, parse, Button, Cable, Display, End, Input, Pace, Quality, ToHost, ToViewer, COPIED, FILES, FIRST_COPIED,
    Way, MAX_CLIPBOARD, PASTED, PICTURES, SOUND, SPEECH, VERSION, VOICE, Room,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{mpsc as threads, Arc, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::sync::oneshot;
use tokio::time::{interval, timeout};

const GREETING: Duration = Duration::from_secs(10);
/// When the pictures give no sign of life for this long, they hang. Opening a
/// screen can take some seconds on a PC whose video hardware does not work.
const HANGING: Duration = Duration::from_secs(20);
/// So often, in seconds, this PC looks whether something about its network is different.
const GROUND: u64 = 10;
/// And so often it asks again how the internet sees it, while there is no direct way.
const WAY: u64 = 20;
/// The most pictures per second for a phone.
const PHONE: u32 = 60;

/// What a viewer says first.
pub struct Greeting {
    size: (u32, u32),
    fps: u32,
    sound: bool,
    /// It comes back by itself.
    pub again: bool,
    /// For the log: a phone or a PC.
    pub phone: bool,
    /// It can do files.
    files: bool,
    quality: Quality,
    display: Option<u32>,
    paused: bool,
    /// It takes pictures that were copied here.
    copied: bool,
    /// Files that were copied here can be pasted there.
    pastes: bool,
    /// It knows patches for lost packets.
    mends: bool,
    /// The shape that it wants for the screen from the beginning.
    fit: Option<Room>,
    /// Somebody who signed in with a browser, and no device of the account.
    pub browser: bool,
}

/// The second part: only while nobody sees the screen.
fn wish(session: &Session, room: Room) -> (Wish, bool) {
    let Room { width, height, dots, size, scale, unseen } = room;
    (Wish { who: session.id().to_string(), room: (width, height), dots, size, scale }, unseen)
}

/// `browser`: what it says about itself does not count for that.
pub async fn greeting(inn: &mut Reader, browser: bool) -> Result<Greeting, End> {
    let record = timeout(GREETING, inn.next()).await.ok().and_then(Result::ok);
    match record.and_then(|record| parse(&record)) {
        Some(ToHost::Hello {
            version: VERSION, width, height, fps, sound, again, files, quality, display, paused, copied, pastes, mends, fit, platform, ..
        }) => Ok(Greeting {
            size: (width, height), fps, sound, again, phone: platform == "android", quality, display, paused, mends, fit, browser,
            // No files and no pictures for a browser, whatever it says.
            files: files && !browser, copied: copied && !browser, pastes: pastes && !browser,
        }),
        Some(ToHost::Hello { .. }) => Err(End::OldVersion),
        _ => Err(End::Closed),
    }
}

/// Returns when the connection is over and every key is released. `mouth` is its place among all whose microphone the
/// programs here could hear. `door`: somebody takes files that come without a screen.
#[allow(clippy::too_many_arguments)]
pub async fn serve(
    desk: &Arc<dyn Desk>,
    log: &Log,
    helper: &Helper,
    name: &str,
    door: bool,
    session: &Session,
    link: &Link,
    hello: Greeting,
    (mut out, mut inn): (Writer, Reader),
    mouth: Mouth,
) {
    let Greeting { size, fps, sound: loud, files: with_files, quality, display: wanted, mut paused, copied: with_copied, pastes, fit, browser, .. } = hello;
    if hello.mends {
        session.mend();
    }
    // With the lid closed there may be no screen yet.
    tokio::task::spawn_blocking({ let desk = desk.clone(); move || desk.light() }).await.ok();
    let mut displays = desk.displays();
    // The one that the viewer had before can be gone.
    let wanted = wanted.filter(|id| displays.iter().any(|d| d.id == *id));
    let mut display = wanted.unwrap_or_else(|| main_display(&displays));
    let microphone = tokio::task::spawn_blocking({ let desk = desk.clone(); move || {
        let microphone = desk.microphone();
        (microphone, desk.wakers(), !microphone && !browser && desk.wants_cable(), desk.languages())
    } });
    let (microphone, wake, cable, languages) = microphone.await.unwrap_or_default();
    let welcome = ToViewer::Welcome {
        version: VERSION,
        name: name.into(),
        displays: displays.clone(),
        display,
        files: true,
        microphone,
        door,
        copied: true,
        quiet: true,
        dark: true,
        check: true,
        mends: true,
        wake,
        cable,
        speech: languages,
        marked: cfg!(windows),
        fit: cfg!(windows),
        unseen: cfg!(windows),
        film: browser && cfg!(windows),
    };
    if out.send(&frame(&welcome)).await.is_err() {
        return;
    }

    let (say, news) = mpsc::unbounded_channel();
    let (pictures, picture_records) = mpsc::channel(2);
    let (noise, noises) = mpsc::channel(16);
    let (orders, order_box) = threads::channel();
    let (touches, touch_box) = threads::channel();
    let (switch, switch_box) = threads::channel();
    let (checks, check_box) = threads::channel();
    let (counter, counter_box) = mpsc::unbounded_channel();
    let (file, file_box) = mpsc::unbounded_channel();
    let (voices, voice_box) = mpsc::unbounded_channel();
    let (speeches, speech_box) = mpsc::unbounded_channel();
    // Pictures that were copied: here, what the viewer says about them, and those from there.
    let (copies, copy_box) = mpsc::unbounded_channel();
    let (heard_of, heard_box) = mpsc::unbounded_channel();
    let (copied_there, copied_box) = mpsc::unbounded_channel();
    let (words, word_box) = threads::channel();
    let (pasting, paste_box) = mpsc::unbounded_channel();
    switch.send(Hearing { on: loud && !paused, quiet: false }).ok();

    // The first picture waits for the right shape. Otherwise the person would see two of them, one after the other.
    let shaped = fit.filter(|room| !browser && room.width > 0 && room.height > 0).map(|room| {
        let (done, shaped) = oneshot::channel();
        touches.send(Touch::Fit(Some(wish(session, room)))).ok();
        touches.send(Touch::Done(done)).ok();
        shaped
    });
    let (pulse, delay) = (Pulse::default(), Delay::default());
    // The short way to a browser, and whether it is in use.
    let short = Arc::new(Short::default());
    let show = Show {
        desk: desk.clone(),
        log: log.clone(),
        orders: order_box,
        say: say.clone(),
        pictures,
        display,
        size,
        // Phones say how quick their screen is, but nobody has tried yet whether their decoders keep up with that.
        fps: if pastes { fps } else { fps.min(PHONE) },
        quality,
        browser,
        paused,
        way: Box::new({ let (session, short) = (session.clone(), short.clone()); move || short.way().unwrap_or_else(|| session.way()) }),
        pulse: pulse.clone(),
        delay: delay.clone(),
    };
    let vital = |part| Vital { part, session: session.clone(), log: log.clone() };
    let started = [
        thread("pictures", { let vital = vital("Pictures"); move || {
            let _vital = vital;
            shaped.map(oneshot::Receiver::blocking_recv);
            show.run()
        } }),
        thread("hands", {
            let (desk, say, vital, counter) = (desk.clone(), say.clone(), vital("Input"), counter.clone());
            let (delay, pasting) = (delay.clone(), pasting.clone());
            let copied = move |paths: Option<Vec<PathBuf>>, picture: Option<Vec<u8>>| {
                if pastes {
                    pasting.send(paths.clone().map_or(pasted::Order::Forget, pasted::Order::Copied)).ok();
                }
                if with_files {
                    counter.send(files::Order::Copied(paths.unwrap_or_default())).ok();
                }
                if with_copied {
                    copies.send(picture.map(Arc::from)).ok();
                }
            };
            move || hands(desk, display, browser, touch_box, say, &vital.log, &delay, copied, || vital.session.over())
        }),
        thread("sound", { let (desk, log) = (desk.clone(), log.clone()); move || sound(desk, log, switch_box, noise) }),
        thread("voice", {
            let (desk, log, say) = (desk.clone(), log.clone(), say.clone());
            move || voice::speak(desk, log, word_box, say, mouth)
        }),
        thread("check", {
            let (desk, log, say) = (desk.clone(), log.clone(), say.clone());
            move || check::check(desk, log, check_box, say)
        }),
    ];
    let writers = [
        tokio::spawn(tell(out, news, short.clone())),
        tokio::spawn(send_pictures(session.clone(), picture_records, short.clone())),
        tokio::spawn(send_sound(session.clone(), noises)),
        tokio::spawn(files::offer(session.clone(), log.clone(), say.clone(), counter.clone(), counter_box)),
        tokio::spawn({
            let sorted = sort(session.clone(), file, voices, speeches, copied_there, pasting.clone());
            // A browser brings nothing but messages: no files, no pictures and no voice.
            async move { if !browser { sorted.await } }
        }),
        tokio::spawn(pasted::share(
            session.clone(),
            paste_box,
            { let say = say.clone(); move |what| drop(say.send(ToViewer::Paste { what })) },
            {
                let (touches, pasting) = (touches.clone(), pasting.clone());
                move |offer, files| drop(touches.send(Touch::Files(files.clone(), pasted::fetch(pasting.clone(), offer, files))))
            },
        )),
        tokio::spawn(copied::send(session.clone(), copy_box, heard_box, |_| {})),
        tokio::spawn(copied::receive(
            copied_box,
            { let desk = desk.clone(); move || desk.shares() },
            { let say = say.clone(); move |id, news| drop(say.send(ToViewer::File { id, news })) },
            {
                let touches = touches.clone();
                move |png| {
                    let (done, there) = oneshot::channel();
                    touches.send(Touch::Picture(png, done)).ok();
                    async { there.await.unwrap_or(false) }
                }
            },
        )),
        tokio::spawn(voice::listen(voice_box, words)),
        tokio::spawn(speech::listen(desk.clone(), log.clone(), speech_box, say.clone())),
    ];
    let receiving = tokio::spawn(files::receive(session.id(), file_box, desk.clone(), log.clone(), say.clone()));
    let place = Arc::new(Place {
        desk: desk.clone(),
        log: log.clone(),
        shown: AtomicU32::new(display),
        touches: touches.clone(),
        say: say.clone(),
    });
    // The helper works only while somebody watches.
    let sit = |on: bool| (on && !browser).then(|| helper.sit(place.clone()));
    let mut watching = sit(!paused);

    let (mut wants_sound, mut quiet, mut fields) = (loud, false, false);
    let setting_up = Arc::new(AtomicBool::new(false));
    let mut look = interval(Duration::from_secs(2));
    let mut second = interval(Duration::from_secs(1));
    let mut heard = session.heard();
    let mut late = Late::new(Instant::now());
    // What both sides know about their networks, and whether they found a direct way.
    let (begun, mut watch) = (Instant::now(), Watch::default());
    let (mut here, mut there) = (None, None);
    // What the log said last about the two networks.
    let mut networks = String::new();
    let (open, mut opened) = mpsc::channel(1);
    let (mut offered, mut film): (bool, Option<Film>) = (false, None);
    loop {
        let record = tokio::select! {
            record = inn.next() => match record {
                Ok(record) => record,
                Err(_) => break,
            },
            record = heard_directly(&mut film), if short.used() => match record {
                Some(record) => record,
                None => {
                    log.say("The direct way to the browser is gone");
                    break;
                }
            },
            Some(made) = opened.recv() => {
                match made {
                    Ok(made) => {
                        let made: Film = made;
                        say.send(ToViewer::Film { answer: made.answer.clone() }).ok();
                        short.out.set(made.out.clone()).ok();
                        film = Some(made);
                    }
                    Err(why) => log.say(&format!("No direct way to the browser: {why}")),
                }
                continue;
            }
            _ = second.tick() => {
                let before = std::mem::replace(&mut heard, session.heard());
                if heard != before {
                    say.send(ToViewer::Alive).ok();
                }
                let now = begun.elapsed();
                let direct = short.used() || session.way().direct;
                let says = watch.look(direct, now);
                if !direct && !browser && now.as_secs() % WAY == 1 {
                    link.wants_direct_way();
                }
                if says || here.is_none() || now.as_secs() % GROUND == 0 {
                    let ground = link.ground();
                    if here.as_ref() != Some(&ground) {
                        here = Some(ground.clone());
                        say.send(ToViewer::Ground { ground }).ok();
                    }
                }
                // Also when it is direct, because a long way there and back mostly means two networks.
                if let (Some(here), Some(there)) = (&here, &there) {
                    let words = here.compare(Some(there));
                    if words != networks {
                        log.say(&words);
                        networks = words;
                    }
                }
                if says {
                    let after = now.as_secs();
                    log.say(&if watch.far() {
                        format!("No direct way after {after} s. {}", here.clone().unwrap_or_default().compare(there.as_ref()))
                    } else {
                        format!("{} after {after} s", if direct { "Direct" } else { "Not direct any more" })
                    });
                }
                if pulse.silent_for() > HANGING {
                    log.say("The pictures hang");
                    break;
                }
                continue;
            }
            _ = look.tick() => {
                let now = desk.displays();
                if now != displays {
                    if !now.iter().any(|d| d.id == display) {
                        display = main_display(&now);
                        place.shown.store(display, Relaxed);
                        orders.send(Order::Display(display)).ok();
                        touches.send(Touch::Display(display)).ok();
                    }
                    say.send(ToViewer::Displays { displays: now.clone(), display }).ok();
                    displays = now;
                }
                continue;
            }
        };
        // One that cannot be read is no reason to end everything.
        let Some(message) = parse::<ToHost>(&record) else { continue };
        if browser && !for_browsers(&message) {
            continue;
        }
        let (mut came, mut touch, mut clicked) = (None, None, None);
        match message {
            ToHost::Ack { id, bytes, micros } => {
                let pace = Pace { bytes, time: Duration::from_micros(micros.into()) };
                orders.send(Order::Ack(id, pace)).ok();
            }
            ToHost::NeedKey => drop(orders.send(Order::NeedKey)),
            ToHost::Size { width, height } => drop(orders.send(Order::Size(width, height))),
            ToHost::Quality { level } => drop(orders.send(Order::Quality(level))),
            ToHost::Input { event, at } => {
                // While the helper works, the person takes over with a click or a key.
                let soon = late.allows(&event, at, Instant::now());
                if !soon {
                    delay.dropped();
                }
                let wanted = soon && helper.allows(&event);
                came = (wanted && counts(&event)).then(|| Touch::Came(Instant::now()));
                let click = matches!(event, Input::Button { button: Button::Left, down: true });
                // Without a time the viewer could not tell which click it was.
                clicked = (wanted && click && fields && at != 0).then_some(Touch::Clicked(at));
                touch = wanted.then_some(Touch::Input(event));
            }
            ToHost::Paste { what } => drop(pasting.send(pasted::Order::Heard(what))),
            ToHost::Helper { order } => {
                // The helper talks to one device, and that is the one that spoke to it last.
                if watching.as_ref().is_some_and(|seat| !seat.counts()) {
                    watching = sit(true);
                }
                helper.order(order);
            }
            ToHost::Clipboard { text } if text.len() <= MAX_CLIPBOARD => touch = Some(Touch::Paste(text)),
            ToHost::Display { id } if displays.iter().any(|d| d.id == id) => {
                display = id;
                place.shown.store(display, Relaxed);
                touch = Some(Touch::Display(id));
                orders.send(Order::Display(id)).ok();
                say.send(ToViewer::Displays { displays: displays.clone(), display }).ok();
            }
            ToHost::Pause { on } => {
                paused = on;
                if !on {
                    // The clock of a phone stands still while it sleeps.
                    late = Late::new(Instant::now());
                }
                watching = sit(!on);
                // Nobody is there any more to let go of a key.
                touch = on.then_some(Touch::Input(Input::Release));
                orders.send(Order::Pause(on)).ok();
                if on {
                    // Nobody sees the levels, so the microphone here is closed too. The viewer asks again.
                    checks.send(check::Order::On(false)).ok();
                }
                switch.send(Hearing { on: wants_sound && !paused, quiet }).ok();
            }
            ToHost::Sound { on } => {
                wants_sound = on;
                switch.send(Hearing { on: wants_sound && !paused, quiet }).ok();
            }
            ToHost::Quiet { on } => {
                quiet = on;
                switch.send(Hearing { on: wants_sound && !paused, quiet }).ok();
            }
            ToHost::Check { on } => drop(checks.send(check::Order::On(on))),
            ToHost::Choose { kind, id } => drop(checks.send(check::Order::Choose(kind, id))),
            ToHost::Chime => drop(checks.send(check::Order::Chime)),
            ToHost::Cable if !setting_up.swap(true, Relaxed) => set_up_cable(desk.clone(), log.clone(), say.clone(), setting_up.clone()),
            ToHost::Dark { on } => touch = Some(Touch::Dark(on)),
            ToHost::Fit { on: false, .. } => touch = Some(Touch::Fit(None)),
            // Without a size there is nothing to fit.
            ToHost::Fit { width, height, dots, size, scale, unseen, .. } if width > 0 && height > 0 => {
                touch = Some(Touch::Fit(Some(wish(session, Room { width, height, dots, size, scale, unseen }))));
            }
            ToHost::Fields { on } => {
                fields = on;
                touch = Some(Touch::Fields(on));
            }
            ToHost::Fetch { offer, file, id } => drop(counter.send(files::Order::Fetch { offer, file, id })),
            ToHost::File { id, news } if id >= FIRST_COPIED => drop(heard_of.send((id, news))),
            ToHost::File { id, news } => drop(counter.send(files::Order::News(id, news))),
            ToHost::Ground { ground } => there = Some(ground),
            ToHost::Film { offer } if browser && !offered => {
                offered = true;
                let (open, addresses) = (open.clone(), link.addresses());
                tokio::spawn(async move {
                    let made = film::open(&offer, addresses).await.map_err(|error| error.to_string());
                    open.send(made).await.ok();
                });
            }
            ToHost::Direct if film.is_some() && !short.used() => {
                say.send(ToViewer::Direct).ok();
                short.used.store(true, Relaxed);
                orders.send(Order::NeedKey).ok();
            }
            ToHost::Hello { .. } | ToHost::Fit { .. } | ToHost::Display { .. } | ToHost::Clipboard { .. } | ToHost::Cable | ToHost::Film { .. } | ToHost::Direct | ToHost::Unknown => {}
        }
        for touch in [came, touch, clicked].into_iter().flatten() {
            touches.send(touch).ok();
        }
    }

    log.say(&watch.sum());
    // Without the connection nothing blocks the threads, and without their senders they stop.
    session.end(End::Closed);
    drop((orders, touches, switch, checks, watching, place, pasting));
    for writer in writers {
        writer.abort();
    }
    let gone = tokio::task::spawn_blocking(move || {
        for handle in started.into_iter().flatten() {
            handle.join().ok();
        }
    });
    // Without the connection this ends by itself, after the last notice.
    let gone = async { tokio::join!(gone, receiving) };
    if timeout(Duration::from_secs(4), gone).await.is_err() {
        log.say("A part of the last connection is still busy");
    }
}

/// Nobody waits for it, because the person at this PC may have to say yes first.
fn set_up_cable(desk: Arc<dyn Desk>, log: Log, say: UnboundedSender<ToViewer>, busy: Arc<AtomicBool>) {
    say.send(ToViewer::Cable { state: Cable::Working }).ok();
    let failed = say.clone();
    let started = thread("cable", move || {
        let (state, why) = desk.set_up_cable();
        log.say(&format!("The virtual microphone: {why}"));
        busy.store(false, Relaxed);
        say.send(ToViewer::Cable { state }).ok();
    });
    if started.is_none() {
        failed.send(ToViewer::Cable { state: Cable::Failed }).ok();
    }
}

/// Belongs to a thread without which a session is useless. When the thread is
/// over, even because of a crash, so is the session, and the viewer connects again.
struct Vital {
    part: &'static str,
    session: Session,
    log: Log,
}

impl Drop for Vital {
    fn drop(&mut self) {
        if !self.session.over() {
            self.log.say(&format!("{} stopped", self.part));
            self.session.end(End::Closed);
        }
    }
}

fn main_display(displays: &[Display]) -> u32 {
    displays.iter().find(|d| d.primary).or(displays.first()).map_or(1, |d| d.id)
}

fn thread(name: &str, run: impl FnOnce() + Send + 'static) -> Option<std::thread::JoinHandle<()>> {
    std::thread::Builder::new().name(format!("nodedesk-{name}")).spawn(run).ok()
}

/// All that a browser may ask for. It gets no files and no microphone, gives no orders to the AI, and can change nothing
/// about the PC that stays after it.
fn for_browsers(message: &ToHost) -> bool {
    use ToHost::*;
    matches!(
        message,
        Ack { .. } | NeedKey | Size { .. } | Quality { .. } | Display { .. } | Pause { .. } | Sound { .. } | Quiet { .. } | Dark { .. }
            | Fit { .. } | Fields { .. } | Input { .. } | Clipboard { .. } | Ground { .. } | Film { .. } | Direct
    )
}

/// What the short way to a browser has room for in one message. Longer ones take the long way.
const SHORT: usize = 16 * 1024;

#[derive(Default)]
struct Short {
    out: OnceLock<film::Out>,
    used: AtomicBool,
}

impl Short {
    fn used(&self) -> bool {
        self.used.load(Relaxed)
    }

    fn way(&self) -> Option<Way> {
        let out = self.out.get().filter(|_| self.used())?;
        Some(Way { direct: true, trip: out.trip() })
    }
}

async fn heard_directly(film: &mut Option<Film>) -> Option<Vec<u8>> {
    film.as_mut()?.heard.recv().await
}

async fn tell(mut out: Writer, mut news: UnboundedReceiver<ToViewer>, short: Arc<Short>) {
    let mut batch = vec![];
    let mut direct = None;
    while news.recv_many(&mut batch, 64).await > 0 {
        // Only the newest pointer position counts.
        let last = batch.iter().rposition(|m| matches!(m, ToViewer::Cursor { .. }));
        for (n, message) in batch.drain(..).enumerate() {
            let old = matches!(message, ToViewer::Cursor { .. }) && Some(n) != last;
            if old {
                continue;
            }
            if let Some(direct) = &direct {
                let direct: &film::Out = direct;
                let text = serde_json::to_vec(&message).unwrap_or_default();
                if text.len() <= SHORT {
                    direct.messages.send(text).ok();
                    continue;
                }
            }
            if out.send(&frame(&message)).await.is_err() {
                return;
            }
            if message == ToViewer::Direct {
                direct = short.out.get().cloned();
            }
        }
    }
}

/// Hands every stream of the viewer to whoever knows what to do with it. A voice must not wait for a file.
async fn sort(
    session: Session, files: UnboundedSender<Reader>, voices: UnboundedSender<Reader>, speeches: UnboundedSender<Reader>,
    copied: UnboundedSender<Reader>, pasting: UnboundedSender<pasted::Order>,
) {
    while let Ok((kind, stream)) = session.next_stream().await {
        match kind {
            FILES => drop(files.send(stream)),
            VOICE => drop(voices.send(stream)),
            SPEECH => drop(speeches.send(stream)),
            COPIED => drop(copied.send(stream)),
            PASTED => drop(pasting.send(pasted::Order::Comes(stream))),
            _ => {}
        }
    }
}

async fn send_pictures(session: Session, mut records: mpsc::Receiver<Vec<u8>>, short: Arc<Short>) {
    let Ok(mut out) = session.open(PICTURES).await else { return };
    while let Some(record) = records.recv().await {
        if let Some(film) = short.out.get().filter(|_| short.used()) {
            if film.pictures.send(record).await.is_err() {
                return;
            }
            continue;
        }
        if out.send(&record).await.is_err() {
            return;
        }
    }
}

async fn send_sound(session: Session, mut noises: mpsc::Receiver<Noise>) {
    let mut out: Option<Writer> = None;
    while let Some(noise) = noises.recv().await {
        let sent = match (noise, &mut out) {
            (Noise::Format(format), out) => match session.open(SOUND).await {
                Ok(mut new) => {
                    let sent = new.send(&frame(&format)).await;
                    *out = Some(new);
                    sent
                }
                Err(gone) => Err(gone),
            },
            (Noise::Packet(packet), Some(out)) => out.send(&packet.to_bytes()).await,
            (Noise::Packet(_), None) => Ok(()),
        };
        if sent.is_err() {
            return;
        }
    }
}

