//! Everything that works only on a phone: the methods of
//! `dev.nodedesk.app.Core`, the decoders, the loudspeaker and the microphone.

mod board;
mod codec;
mod mic;
mod picture;
mod shelf;
mod sound;
mod speaker;
mod tokens;

use crate::app::{hold, App, Outside};
use crate::events;
use crate::front::Front;
use crate::log::say;
use crate::video::{self, Tell};
use board::Board;
use codec::Window;
use jni::objects::{Global, JByteArray, JIntArray, JLongArray, JObject, JObjectArray, JString, JValue};
use jni::sys::jint;
use jni::{jni_sig, jni_str, Env, EnvUnowned, JavaVM, Outcome};
use nodedesk_account::Google;
use nodedesk_files::Thing;
use nodedesk_link::Net;
use nodedesk_viewer::{Event, Job, Speech, Stage, Viewer, Want};
use nodedesk_wire::files::{clean, Source, Target};
use nodedesk_wire::{parse, Picture, SoundFormat, SoundPacket, ToHost, ToViewer};
use picture::PictureDecoder;
use shelf::Shelf;
use std::cell::OnceCell;
use std::collections::HashMap;
use std::fs::File;
use std::io::ErrorKind;
use std::os::fd::FromRawFd;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{channel, sync_channel, Receiver, Sender};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokens::Services;

/// More important than drawing the app, and more important than anything but the phone's own sound.
const PICTURE_PRIORITY: i32 = -8;
const SOUND_PRIORITY: i32 = -16;
/// Longer than any decoder needs to stop. Android waits meanwhile.
const LET_GO: Duration = Duration::from_secs(3);
/// No phone has a smaller screen, and some decoders cannot show smaller pictures.
const SMALLEST: i32 = 640;

type Listener = Global<JObject<'static>>;

static APP: OnceLock<&'static App> = OnceLock::new();
static SHELF: OnceLock<Shelf> = OnceLock::new();
static BOARD: OnceLock<Board> = OnceLock::new();
/// Pictures that are copied on the PC may come to the clipboard of the phone.
static SHARES: AtomicBool = AtomicBool::new(false);
static EVENTS: OnceLock<Sender<events::Order<Listener>>> = OnceLock::new();

/// What shows the PCs that were opened since the app began.
static SCREENS: Mutex<Option<HashMap<String, Arc<Screen>>>> = Mutex::new(None);
/// Whoever sends something to [`SOUND`] holds this.
static FRONT: Mutex<Front> = Mutex::new(Front::new());

static SOUND: LazyLock<Sender<sound::Order>> =
    LazyLock::new(|| worker("nodedesk-sound", SOUND_PRIORITY, |orders| sound::run(&orders)));
/// The PC that should hear the person.
static MIC: LazyLock<Sender<Option<String>>> = LazyLock::new(|| {
    let speak = |pc: &str, rate| viewer(pc).map(|viewer| viewer.speak(rate));
    worker("nodedesk-mic", SOUND_PRIORITY, move |orders| mic::run(&orders, speak, deaf))
});

/// What the PC turns into text at the moment, and the number that the app gave it.
static SPEECH: Mutex<Option<(jint, Speech)>> = Mutex::new(None);

/// Starts a thread that works on orders as long as the app runs.
fn worker<T: Send + 'static>(name: &str, priority: i32, work: impl FnOnce(Receiver<T>) + Send + 'static) -> Sender<T> {
    let (sender, orders) = channel();
    let started = std::thread::Builder::new().name(name.into()).spawn(move || {
        // SAFETY: this changes nothing but the thread itself.
        unsafe { libc::setpriority(libc::PRIO_PROCESS, libc::gettid() as libc::id_t, priority) };
        work(orders);
    });
    if started.is_err() {
        say("Android starts no more threads");
    }
    sender
}

/// The microphone does not work. The app hears that in the same way as from the PC.
fn deaf(pc: &str) {
    say("The microphone was turned off");
    let message = ToViewer::Microphone { on: false };
    if let (Some(events), Ok(json)) = (EVENTS.get(), serde_json::to_string(&Event::Message { message })) {
        events.send(events::Order::Event(events::of(pc, &json))).ok();
    }
}

/// The connection to this PC, if it was ever opened.
fn viewer(pc: &str) -> Option<Viewer> {
    APP.get().and_then(|app| app.viewer(pc))
}

/// Whether the person looks at this PC.
fn in_front(pc: &str) -> bool {
    hold(&FRONT).is(pc)
}

/// When the person went to the PC in front, and whether there is a surface for it, until its first picture is shown.
static WENT: Mutex<Option<(String, Instant, bool)>> = Mutex::new(None);

/// Says how long the person had to wait for this PC.
fn arrived(pc: &str) {
    let took = hold(&WENT).take_if(|(to, _, there)| to == pc && *there);
    if let Some((_, since, _)) = took {
        say(&format!("The first picture after {} ms", since.elapsed().as_millis()));
    }
}

/// Tells the PC what became of its pictures.
fn teller(pc: String) -> impl Fn(Tell) {
    // Only the thread of the decoder uses it.
    let known = OnceCell::new();
    move |news| {
        if known.get().is_none() {
            viewer(&pc).map(|viewer| known.set(viewer));
        }
        match (known.get(), news) {
            (Some(viewer), Tell::Shown(id)) => {
                viewer.shown(id);
                arrived(&pc);
            }
            (Some(viewer), Tell::NeedKey) => viewer.send(ToHost::NeedKey),
            (None, _) => {}
        }
    }
}

/// Hears about everything that is not about one PC.
struct Phone;

impl Stage for Phone {
    fn event(&self, json: String) {
        if let Some(events) = EVENTS.get() {
            events.send(events::Order::Event(json)).ok();
        }
    }
    fn restart(&self) {}
    fn picture(&self, _: Picture) {}
    fn sound_format(&self, _: SoundFormat) {}
    fn sound(&self, _: SoundPacket) {}
    fn save(&self, _: &str, _: u64) -> std::io::Result<Box<dyn Target>> {
        Err(ErrorKind::Unsupported.into())
    }
}

/// Shows one PC. Its pictures have a decoder of their own, which only runs while there is a surface for it.
struct Screen {
    pc: String,
    video: Sender<video::Order<Window>>,
    /// The PC says it only once, and the person may look at another one meanwhile.
    format: Mutex<Option<SoundFormat>>,
}

/// The one for this PC, which stays as long as the app runs.
fn screen(pc: &str) -> Arc<Screen> {
    let new = || {
        let tell = pc.to_string();
        let video = worker("nodedesk-video", PICTURE_PRIORITY, |orders| video::run::<PictureDecoder>(&orders, teller(tell)));
        Arc::new(Screen { pc: pc.into(), video, format: Mutex::default() })
    };
    hold(&SCREENS).get_or_insert_with(HashMap::new).entry(pc.into()).or_insert_with(new).clone()
}

impl Stage for Screen {
    fn event(&self, json: String) {
        if events::is_link(&json) {
            say(&json);
        }
        if events::is_end(&json) {
            self.video.send(video::Order::Stop).ok();
            let front = hold(&FRONT);
            *hold(&self.format) = None;
            if front.is(&self.pc) {
                SOUND.send(sound::Order::Stop).ok();
                MIC.send(None).ok();
            }
        }
        if events::is_clipboard(&json) && !hold(&FRONT).takes(&self.pc, Instant::now()) {
            return;
        }
        if let Some(events) = EVENTS.get() {
            events.send(events::Order::Event(json)).ok();
        }
    }

    fn restart(&self) {
        self.video.send(video::Order::Restart).ok();
    }

    fn picture(&self, picture: Picture) {
        self.video.send(video::Order::Picture(picture, Instant::now())).ok();
    }

    fn sound_format(&self, format: SoundFormat) {
        let front = hold(&FRONT);
        *hold(&self.format) = Some(format.clone());
        if front.is(&self.pc) {
            SOUND.send(sound::Order::Format(format)).ok();
        }
    }

    fn sound(&self, packet: SoundPacket) {
        let front = hold(&FRONT);
        if front.is(&self.pc) {
            SOUND.send(sound::Order::Packet(packet, Instant::now())).ok();
        }
    }

    fn save(&self, name: &str, size: u64) -> std::io::Result<Box<dyn Target>> {
        SHELF.get().ok_or(ErrorKind::Unsupported)?.save(&clean(name), size)
    }

    fn takes_copied(&self) -> bool {
        SHARES.load(Relaxed) && hold(&FRONT).takes(&self.pc, Instant::now())
    }

    fn copied(&self, png: Vec<u8>) -> bool {
        BOARD.get().is_some_and(|board| board.put(&png))
    }
}

/// Does what the app asks for. Whatever goes wrong, the app never gets an exception.
fn call<'l, T: Default>(mut env: EnvUnowned<'l>, work: impl FnOnce(&mut Env<'l>) -> jni::errors::Result<T>) -> T {
    let result = env.with_env(|env| {
        let result = work(env);
        if result.is_err() {
            env.exception_clear();
        }
        result
    });
    match result.into_outcome() {
        Outcome::Ok(value) => value,
        Outcome::Err(_) | Outcome::Panic(_) => {
            say("A call of the app was not understood");
            T::default()
        }
    }
}

/// Does something with the running app. Before `start` nothing happens.
fn with_app<'l, T: Default>(env: EnvUnowned<'l>, work: impl FnOnce(&'static App, &mut Env<'l>) -> jni::errors::Result<T>) -> T {
    match APP.get() {
        Some(app) => call(env, |env| work(app, env)),
        None => T::default(),
    }
}

fn events(env: &Env) -> jni::errors::Result<&'static Sender<events::Order<Listener>>> {
    let vm = env.get_java_vm()?;
    Ok(EVENTS.get_or_init(|| {
        worker("nodedesk-events", 0, |orders| events::run(&orders, move |listener, json| pass_on(&vm, listener, json)))
    }))
}

fn pass_on(vm: &JavaVM, listener: &Listener, json: &str) {
    let done = vm.attach_current_thread(|env| {
        let json = env.new_string(json)?;
        env.call_method(listener, jni_str!("onEvent"), jni_sig!("(Ljava/lang/String;)V"), &[JValue::Object(&json)])
            .map(drop)
    });
    if done.is_err() {
        say("The app failed to take an event");
    }
}

/// Gives the network code the app's context, which it needs to find the phone's name servers.
fn introduce(env: &mut Env, context: &JObject) -> jni::errors::Result<()> {
    let of_app = env
        .call_method(context, jni_str!("getApplicationContext"), jni_sig!("()Landroid/content/Context;"), &[])?
        .l()?;
    let context = env.new_global_ref(if of_app.is_null() { context } else { &of_app })?;
    let vm = env.get_java_vm()?.get_raw();
    // SAFETY: both stay valid as long as the app runs, because the reference is never given back.
    unsafe { iroh::dns::install_android_jni_context(vm.cast(), context.into_raw().cast()) };
    Ok(())
}

#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_start<'l>(
    env: EnvUnowned<'l>,
    _: JObject<'l>,
    context: JObject<'l>,
    folder: JString<'l>,
    device_name: JString<'l>,
    machine: JString<'l>,
    downloads: JString<'l>,
    tokens: JObject<'l>,
    shelf: JObject<'l>,
    board: JObject<'l>,
    google: JString<'l>,
) {
    static INTRODUCED: Mutex<bool> = Mutex::new(false);
    call(env, |env| {
        let mut introduced = hold(&INTRODUCED);
        if APP.get().is_some() {
            return Ok(());
        }
        let outside = Outside {
            folder: PathBuf::from(folder.try_to_string(env)?),
            name: device_name.try_to_string(env)?,
            machine: machine.try_to_string(env)?,
            downloads: if downloads.is_null() { None } else { Some(PathBuf::from(downloads.try_to_string(env)?)) },
            google: if google.is_null() { Google::real() } else { Google::at(&google.try_to_string(env)?) },
            tokens: Arc::new(Services::new(env, &tokens)?),
            net: Net::Public,
            stage: Arc::new(Phone),
            screen: Box::new(|pc| screen(pc)),
        };
        SHELF.set(Shelf::new(env, &shelf)?).ok();
        BOARD.set(Board::new(env, &board)?).ok();
        events(env)?;
        if !*introduced {
            introduce(env, &context)?;
            *introduced = true;
        }
        match App::start(outside) {
            Ok(app) => drop(APP.set(app)),
            Err(_) => say("Android starts no more threads"),
        }
        Ok(())
    });
}

#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_listen<'l>(env: EnvUnowned<'l>, _: JObject<'l>, listener: JObject<'l>) {
    call(env, |env| {
        let listener = if listener.is_null() { None } else { Some(env.new_global_ref(&listener)?) };
        events(env)?.send(events::Order::Listen(listener)).ok();
        Ok(())
    });
}

#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_account<'l>(env: EnvUnowned<'l>, _: JObject<'l>) -> JString<'l> {
    call(env, |env| env.new_string(APP.get().map_or("{}".into(), |app| app.account())))
}

#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_settings<'l>(env: EnvUnowned<'l>, _: JObject<'l>) -> JString<'l> {
    call(env, |env| env.new_string(APP.get().map_or("{}".into(), |app| app.settings())))
}

#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_keepSettings<'l>(env: EnvUnowned<'l>, _: JObject<'l>, changes: JString<'l>) {
    with_app(env, |app, env| {
        app.keep_settings(serde_json::from_str(&changes.try_to_string(env)?).unwrap_or_default());
        Ok(())
    });
}

/// `on` is a truth value, see `look`.
#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_shareSettings<'l>(env: EnvUnowned<'l>, _: JObject<'l>, on: u8) {
    with_app(env, |app, _| {
        app.share_settings(on != 0);
        Ok(())
    });
}

#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_signIn<'l>(env: EnvUnowned<'l>, _: JObject<'l>) {
    with_app(env, |app, _| {
        app.sign_in();
        Ok(())
    });
}

#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_signOut<'l>(env: EnvUnowned<'l>, _: JObject<'l>) {
    with_app(env, |app, _| {
        app.sign_out();
        Ok(())
    });
}

/// Android fills only 8 bits of the register with a truth value, and Rust would look at more for a `bool`.
#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_look<'l>(env: EnvUnowned<'l>, _: JObject<'l>, yes: u8) {
    with_app(env, |app, _| {
        app.look(yes != 0);
        Ok(())
    });
}

#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_refresh<'l>(env: EnvUnowned<'l>, _: JObject<'l>) {
    with_app(env, |app, _| {
        app.refresh();
        Ok(())
    });
}

#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_rename<'l>(
    env: EnvUnowned<'l>,
    _: JObject<'l>,
    id: JString<'l>,
    name: JString<'l>,
) {
    with_app(env, |app, env| {
        app.rename(id.try_to_string(env)?, name.try_to_string(env)?);
        Ok(())
    });
}

#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_remove<'l>(env: EnvUnowned<'l>, _: JObject<'l>, id: JString<'l>) {
    with_app(env, |app, env| {
        app.remove(id.try_to_string(env)?);
        Ok(())
    });
}

#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_cancelChange<'l>(env: EnvUnowned<'l>, _: JObject<'l>) {
    with_app(env, |app, _| {
        app.stop_changes();
        Ok(())
    });
}

/// `sound` is a truth value, see `look`.
#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_connect<'l>(
    env: EnvUnowned<'l>,
    _: JObject<'l>,
    id: JString<'l>,
    width: jint,
    height: jint,
    fps: jint,
    sound: u8,
) {
    with_app(env, |app, env| {
        let [width, height] = [width, height].map(|edge| edge.max(SMALLEST) as u32);
        let want = Want { width, height, fps: fps.max(1) as u32, sound: sound != 0 };
        speaker::MUTE.store(!want.sound, Relaxed);
        MIC.send(None).ok();
        app.connect(id.try_to_string(env)?, want);
        Ok(())
    });
}

/// `pc` is null if no PC is on the screen any more.
#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_front<'l>(env: EnvUnowned<'l>, _: JObject<'l>, pc: JString<'l>) {
    with_app(env, |app, env| {
        let pc = if pc.is_null() { None } else { Some(pc.try_to_string(env)?) };
        let screen = pc.as_deref().map(screen);
        let mut front = hold(&FRONT);
        if front.turn(pc.clone(), Instant::now()) {
            *hold(&WENT) = pc.clone().map(|pc| (pc, Instant::now(), false));
            MIC.send(None).ok();
            SOUND.send(sound::Order::Stop).ok();
            if let Some(format) = screen.and_then(|screen| hold(&screen.format).clone()) {
                SOUND.send(sound::Order::Format(format)).ok();
            }
        }
        drop(front);
        app.front(pc);
        Ok(())
    });
}

/// Without a surface this returns only when the one before is no longer used.
#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_surface<'l>(env: EnvUnowned<'l>, _: JObject<'l>, pc: JString<'l>, surface: JObject<'l>) {
    let (pc, window) = call(env, |env| {
        let pc = pc.try_to_string(env)?;
        // SAFETY: Android passes a surface or null, together with the values of this thread.
        Ok((pc, unsafe { Window::new(env.get_raw().cast(), surface.as_raw().cast()) }))
    });
    let (done, gone) = sync_channel(1);
    let none = window.is_none();
    screen(&pc).video.send(video::Order::Surface(window, done)).ok();
    if let Some((to, _, there)) = &mut *hold(&WENT) {
        *there |= !none && *to == pc;
    }
    if none && gone.recv_timeout(LET_GO).is_err() {
        say("The video decoder does not let go of the surface");
    }
}

#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_send<'l>(env: EnvUnowned<'l>, _: JObject<'l>, pc: JString<'l>, message: JString<'l>) {
    with_app(env, |app, env| {
        let pc = pc.try_to_string(env)?;
        match parse::<ToHost>(message.try_to_string(env)?.as_bytes()) {
            Some(message) => {
                // The PC hears of it later, and what is on the way must not be heard any more.
                if let (ToHost::Sound { on }, true) = (&message, in_front(&pc)) {
                    speaker::MUTE.store(!on, Relaxed);
                }
                app.send(pc, message);
            }
            None => say("A message of the app was not understood"),
        }
        Ok(())
    });
}

/// The names, sizes and open files of a call. Everything in `files` belongs to this side now, whatever else goes wrong.
fn opened(
    env: &mut Env, names: &JObjectArray<JString>, sizes: &JLongArray, files: &JIntArray,
) -> jni::errors::Result<Vec<(String, u64, File)>> {
    let mut numbers = vec![0; files.len(env)?];
    files.get_region(env, 0, &mut numbers)?;
    // SAFETY: the app has let go of these open files, so nobody else closes them.
    let files: Vec<_> = numbers.into_iter().map(|file| unsafe { File::from_raw_fd(file) }).collect();
    let mut bytes = vec![0; files.len()];
    sizes.get_region(env, 0, &mut bytes)?;
    let mut opened = vec![];
    for (n, (file, size)) in files.into_iter().zip(bytes).enumerate() {
        opened.push((clean(&names.get_element(env, n)?.try_to_string(env)?), size.max(0) as u64, file));
    }
    Ok(opened)
}

#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_sendFiles<'l>(
    env: EnvUnowned<'l>,
    _: JObject<'l>,
    pc: JString<'l>,
    names: JObjectArray<'l, JString<'l>>,
    sizes: JLongArray<'l>,
    files: JIntArray<'l>,
) {
    call(env, |env| {
        let sources = opened(env, &names, &sizes, &files)?.into_iter().map(|(name, size, file)| {
            let open = move || {
                // It has to be what was announced.
                if file.metadata()?.len() == size { Ok(Box::new(file) as _) } else { Err(ErrorKind::InvalidData.into()) }
            };
            Source { name, size, open: Box::new(open) }
        });
        let sources = sources.collect();
        let pc = pc.try_to_string(env)?;
        if let Some(app) = APP.get() {
            app.give(pc, sources);
        }
        Ok(())
    });
}

/// The PC does not have to be shown. Its NodeDesk gives every file its final name.
#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_giveFiles<'l>(
    env: EnvUnowned<'l>,
    _: JObject<'l>,
    to: JString<'l>,
    names: JObjectArray<'l, JString<'l>>,
    sizes: JLongArray<'l>,
    files: JIntArray<'l>,
) {
    call(env, |env| {
        // First the files, because they are closed only then.
        let opened = opened(env, &names, &sizes, &files)?;
        let to = to.try_to_string(env)?;
        if let Some(app) = APP.get() {
            app.give_files(to, opened.into_iter().map(|(name, size, file)| Thing::Open { name, size, file }).collect());
        }
        Ok(())
    });
}

#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_cancelGiving<'l>(env: EnvUnowned<'l>, _: JObject<'l>, id: JString<'l>) {
    with_app(env, |app, env| {
        app.cancel_giving(id.try_to_string(env)?);
        Ok(())
    });
}

#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_giveAgain<'l>(env: EnvUnowned<'l>, _: JObject<'l>, id: JString<'l>) {
    with_app(env, |app, env| {
        app.give_again(id.try_to_string(env)?);
        Ok(())
    });
}

/// `on` is a truth value, see `look`.
#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_pauseGiving<'l>(env: EnvUnowned<'l>, _: JObject<'l>, id: JString<'l>, on: u8) {
    with_app(env, |app, env| {
        app.pause_giving(id.try_to_string(env)?, on != 0);
        Ok(())
    });
}

#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_giveAnyway<'l>(env: EnvUnowned<'l>, _: JObject<'l>, id: JString<'l>) {
    with_app(env, |app, env| {
        app.give_anyway(id.try_to_string(env)?);
        Ok(())
    });
}

#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_clearFiles<'l>(env: EnvUnowned<'l>, _: JObject<'l>) {
    with_app(env, |app, _| {
        app.clear_files();
        Ok(())
    });
}

/// The number of an offer has 32 bits without a sign, which Kotlin does not have here.
#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_saveFiles<'l>(env: EnvUnowned<'l>, _: JObject<'l>, pc: JString<'l>, offer: jint) {
    with_app(env, |app, env| {
        app.save(pc.try_to_string(env)?, offer as u32);
        Ok(())
    });
}

#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_cancelFiles<'l>(env: EnvUnowned<'l>, _: JObject<'l>, pc: JString<'l>, job: JString<'l>) {
    with_app(env, |app, env| {
        let pc = pc.try_to_string(env)?;
        match job.try_to_string(env)?.as_str() {
            "send" => app.stop(pc, Job::Send),
            "save" => app.stop(pc, Job::Save),
            _ => say("A call of the app was not understood"),
        }
        Ok(())
    });
}

/// `on` is a truth value, see `look`.
#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_microphone<'l>(env: EnvUnowned<'l>, _: JObject<'l>, pc: JString<'l>, on: u8) {
    with_app(env, |_, env| {
        let pc = pc.try_to_string(env)?;
        MIC.send((on != 0).then_some(pc)).ok();
        Ok(())
    });
}

#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_dictate<'l>(
    env: EnvUnowned<'l>, _: JObject<'l>, pc: JString<'l>, turn: jint, language: JString<'l>,
) {
    with_app(env, |app, env| {
        let viewer = app.viewer(&pc.try_to_string(env)?);
        let language = language.try_to_string(env)?;
        *hold(&SPEECH) = viewer.map(|viewer| (turn, viewer.dictate(turn.unsigned_abs(), &language)));
        Ok(())
    });
}

/// `piece` are samples with 16 bits, the low byte first. Returns a truth value: somebody gets them.
#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_say<'l>(env: EnvUnowned<'l>, _: JObject<'l>, turn: jint, piece: JByteArray<'l>) -> u8 {
    call(env, |env| {
        let bytes = env.convert_byte_array(&piece)?;
        let samples: Vec<i16> = bytes.as_chunks().0.iter().map(|sample| i16::from_le_bytes(*sample)).collect();
        let mut speech = hold(&SPEECH);
        let taken = speech.as_mut().is_some_and(|(now, speech)| *now == turn && speech.say(&samples));
        Ok(u8::from(taken))
    })
}

#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_said<'l>(_: EnvUnowned<'l>, _: JObject<'l>, turn: jint) {
    hold(&SPEECH).take_if(|(now, _)| *now == turn);
}

/// `microphone` is a truth value, see `look`. Otherwise it is about what the phone plays.
#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_level<'l>(_: EnvUnowned<'l>, _: JObject<'l>, microphone: u8) -> jint {
    let loud = if microphone != 0 { &mic::LOUD } else { &speaker::LOUD };
    loud.take().into()
}

/// `on` is a truth value, see `look`. It counts for every connection until it is said again.
#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_metered<'l>(_: EnvUnowned<'l>, _: JObject<'l>, on: u8) {
    mic::METERED.store(on != 0, Relaxed);
}

/// `on` is a truth value, see `look`. It counts for every connection until it is said again.
#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_share<'l>(_: EnvUnowned<'l>, _: JObject<'l>, on: u8) {
    SHARES.store(on != 0, Relaxed);
}

/// `png` is null if something else was copied. A picture that is still on its way does not arrive then.
#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_copied<'l>(env: EnvUnowned<'l>, _: JObject<'l>, pc: JString<'l>, png: JByteArray<'l>) {
    with_app(env, |app, env| {
        let pc = pc.try_to_string(env)?;
        app.copied(pc, if png.is_null() { None } else { Some(env.convert_byte_array(&png)?.into()) });
        Ok(())
    });
}

/// `address` and `key` are null in every published copy.
#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_news<'l>(
    env: EnvUnowned<'l>,
    _: JObject<'l>,
    mine: JString<'l>,
    sdk: jint,
    address: JString<'l>,
    key: JString<'l>,
) {
    with_app(env, |app, env| {
        let text = |it: &JString<'l>| if it.is_null() { Ok(None) } else { it.try_to_string(env).map(Some) };
        let (address, key) = (text(&address)?, text(&key)?);
        app.news(&mine.try_to_string(env)?, sdk.max(0) as u32, address, key);
        Ok(())
    });
}

#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_fetchNews<'l>(env: EnvUnowned<'l>, _: JObject<'l>, folder: JString<'l>) {
    with_app(env, |app, env| {
        app.fetch_news(PathBuf::from(folder.try_to_string(env)?));
        Ok(())
    });
}

/// `forget` is a truth value, see `look`.
#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_stopNews<'l>(env: EnvUnowned<'l>, _: JObject<'l>, forget: u8) {
    with_app(env, |app, _| {
        app.stop_news(forget != 0);
        Ok(())
    });
}

#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_disconnect<'l>(env: EnvUnowned<'l>, _: JObject<'l>, pc: JString<'l>) {
    with_app(env, |app, env| {
        app.disconnect(pc.try_to_string(env)?);
        Ok(())
    });
}

#[no_mangle]
extern "system" fn Java_dev_nodedesk_app_Core_networkChanged<'l>(env: EnvUnowned<'l>, _: JObject<'l>, other: u8) {
    with_app(env, |app, _| {
        app.network_changed(other != 0);
        Ok(())
    });
}
