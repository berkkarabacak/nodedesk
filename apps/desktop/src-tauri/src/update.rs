//! Newer versions. NodeDesk fetches the setup file of one by itself and runs it as soon as nobody needs NodeDesk.
//!
//! The setup closes NodeDesk, replaces it and opens it again next to the clock, also when something went
//! wrong. NodeDesk never ends by itself for this, so a PC that nobody sits at can always be reached again.
//! If the PC goes off in the middle, Windows runs the setup once more after the next sign-in.

use crate::files::wide;
use crate::home::{replace, Home};
use crate::remote::Remote;
use crate::{autostart, log, post, voice, window, NAME};
use blake2::{Blake2b512, Digest};
use data_encoding::BASE64;
use ring::signature::{UnparsedPublicKey, ED25519};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::ptr::null_mut;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::time::{sleep, timeout, Instant};
use windows_sys::Win32::Foundation::ERROR_SHARING_VIOLATION;
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

/// Only setup files that were signed with the other half of this key are ever run.
const KEY: &str = include_str!("../update.pub");
/// Names the newest version. It is in the format of the updater of Tauri, like the signatures.
const NEWS: &str = "https://github.com/berkkarabacak/nodedesk/releases/download/updates/latest.json";
const PLATFORM: &str = "windows-x86_64";
/// Windows runs what is in here once, after the next sign-in.
const ONCE: &str = r"Software\Microsoft\Windows\CurrentVersion\RunOnce";
/// Here the setup notes the version, after its last file.
const INSTALLED: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\NodeDesk";

/// The start of a PC has more important things to do.
const FIRST: Duration = Duration::from_secs(60);
/// Short, so that all PCs of a person have the same version soon after it came out.
const EVERY: Duration = Duration::from_secs(30 * 60);
/// After it did not work, for example without internet.
const AGAIN: Duration = Duration::from_secs(15 * 60);
const TICK: Duration = Duration::from_secs(20);
const SILENCE: Duration = Duration::from_secs(60);
/// A window that nobody has used for so long may be closed.
const LEFT_ALONE: Duration = Duration::from_secs(10 * 60);
/// So often a setup file may turn out to be wrong or fail. Then the person has to do it.
const TRIES: u32 = 3;
/// More than any setup file. A mistake must not fill the disk.
const LARGEST: u64 = 300 << 20;
/// The setup file, and what the setup needs to unpack itself.
const ROOM: u64 = 500 << 20;

/// After so long an update does not wait for files any more. They go on by themselves afterwards.
const LONG_ENOUGH: Duration = Duration::from_secs(24 * 60 * 60);

const BUSY: &str = "NodeDesk is in use at the moment. Try again when no device is connected.";
const FILES: &str = "Files are on their way at the moment. Try again when they are done.";
const FAILED: &str = "The new version could not be installed. NodeDesk tries again later.";
const FULL: &str = "This PC does not have enough free space for the new version.";
const UNSEEN: &str = "NodeDesk could not get the newest version. Check the internet connection and try again.";
const COPIED: &str = "This copy of NodeDesk cannot update itself. Install NodeDesk with its setup file.";

type Answer<T = ()> = Result<T, String>;

#[derive(Deserialize)]
struct News {
    version: String,
    platforms: HashMap<String, Offer>,
}

#[derive(Clone, Deserialize)]
struct Offer {
    url: String,
    signature: String,
}

impl News {
    /// What is newer than `mine` and made for this PC.
    fn newer(mut self, mine: &Version) -> Option<(Version, Offer)> {
        let version = Version::parse(&self.version).ok().filter(|version| version > mine)?;
        Some((version, self.platforms.remove(PLATFORM)?))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Stage {
    #[default]
    None,
    /// Waits for a moment when nobody needs NodeDesk.
    Ready,
    Installing,
    /// It did not work several times.
    Failed,
}

/// What the window shows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Status {
    state: Stage,
    version: String,
}

/// A setup file that is on the disk and signed.
#[derive(Clone, Debug, PartialEq)]
struct Ready {
    version: Version,
    signature: String,
}

/// How often something went wrong with one setup file. This has to outlive NodeDesk, which the setup closes.
#[derive(Default, Serialize, Deserialize)]
struct Tries {
    signature: String,
    count: u32,
}

pub struct Updater {
    folder: PathBuf,
    /// What Windows keeps for this person. Tests have a place of their own.
    user: Mutex<RegKey>,
    ready: Mutex<Option<Ready>>,
    status: Mutex<Status>,
    /// Two looks at once would write into the same file.
    looking: tokio::sync::Mutex<()>,
    /// Tells the window.
    tell: Box<dyn Fn(&Status) + Send + Sync>,
}

fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Updater {
    fn new(folder: PathBuf, user: RegKey, tell: impl Fn(&Status) + Send + Sync + 'static) -> Self {
        let (ready, status, looking) = Default::default();
        Self { folder, user: Mutex::new(user), ready, status, looking, tell: Box::new(tell) }
    }

    fn show(&self, state: Stage, version: &Version) {
        let next = Status { state, version: version.to_string() };
        *hold(&self.status) = next.clone();
        (self.tell)(&next);
    }

    fn setup(&self, version: &Version) -> PathBuf {
        self.folder.join(format!("NodeDesk-{version}.exe"))
    }

    fn tries(&self, signature: &str) -> u32 {
        let kept = fs::read(self.folder.join("tries.json")).unwrap_or_default();
        serde_json::from_slice(&kept).ok().filter(|t: &Tries| t.signature == signature).map_or(0, |t| t.count)
    }

    fn count(&self, signature: &str) -> Answer {
        let tries = Tries { signature: signature.into(), count: self.tries(signature) + 1 };
        let text = serde_json::to_vec(&tries).map_err(|error| error.to_string())?;
        // Without this, a setup that always fails would close NodeDesk again and again.
        replace(&self.folder.join("tries.json"), &text).map_err(|error| format!("The tries are not counted: {error}"))
    }

    /// Whether Windows runs this setup file after the next sign-in, or none.
    fn finish_later(&self, setup: Option<&Path>) {
        let entry = || -> std::io::Result<()> {
            let (once, _) = hold(&self.user).create_subkey(ONCE)?;
            let Some(setup) = setup else {
                let gone = once.delete_value("NodeDesk");
                return gone.or_else(|error| if error.kind() == ErrorKind::NotFound { Ok(()) } else { Err(error) });
            };
            once.set_value("NodeDesk", &format!("\"{}\" /S /NS /R /ARGS {}", setup.display(), autostart::QUIET))
        };
        if let Err(error) = entry() {
            log::say(&format!("Windows does not take a note about the setup: {error}"));
        }
    }

    /// The version that is installed completely. If the setup did not get to its end, it is lower than `own`,
    /// and the setup has to run again.
    fn installed(&self, own: &Version) -> Version {
        let noted = hold(&self.user).open_subkey(INSTALLED).and_then(|entry| entry.get_value::<String, _>("DisplayVersion"));
        let noted = noted.ok().and_then(|text| Version::parse(&text).ok());
        noted.filter(|noted| noted < own).unwrap_or_else(|| own.clone())
    }

    /// Removes all setup files but this one.
    fn tidy(&self, keep: Option<&Path>) {
        for file in fs::read_dir(&self.folder).into_iter().flatten().flatten().map(|entry| entry.path()) {
            let setup = file.extension().is_some_and(|kind| kind == "exe" || kind == "part");
            if setup && Some(file.as_path()) != keep {
                fs::remove_file(file).ok();
            }
        }
    }

    /// Looks for a newer version and fetches it. The one that was ready stays until then.
    async fn look(&self, web: &reqwest::Client, news: &str, key: &str, mine: &Version) -> Answer {
        let _alone = self.looking.lock().await;
        if hold(&self.status).state == Stage::Installing {
            return Ok(());
        }
        let get = async { web.get(news).send().await?.error_for_status()?.bytes().await };
        let answer = timeout(SILENCE, get).await.map_err(|_| "no answer")?.map_err(|error| error.to_string())?;
        let news: News = serde_json::from_slice(&answer).map_err(|error| error.to_string())?;
        let Some((version, offer)) = news.newer(mine) else {
            // One that was announced may have been taken back.
            if hold(&self.ready).take().is_some() {
                self.show(Stage::None, mine);
            }
            self.tidy(None);
            return Ok(());
        };
        let next = Ready { version, signature: offer.signature };
        if hold(&self.ready).as_ref() == Some(&next) {
            return Ok(());
        }
        fs::create_dir_all(&self.folder).map_err(|error| error.to_string())?;
        if self.tries(&next.signature) >= TRIES {
            // An older one that is ready is still better than nothing.
            if hold(&self.ready).is_none() {
                self.show(Stage::Failed, &next.version);
            }
            return Ok(());
        }
        let setup = self.setup(&next.version);
        if !signed(&setup, &next, key).await {
            if free(&self.folder).is_some_and(|free| free < ROOM) {
                return Err(FULL.into());
            }
            let part = setup.with_extension("part");
            fetch(web, &offer.url, &part).await?;
            if !signed(&part, &next, key).await {
                fs::remove_file(&part).ok();
                self.count(&next.signature)?;
                return Err(format!("the setup file of {} is not the one that was signed", next.version));
            }
            fs::rename(&part, &setup).map_err(|error| error.to_string())?;
        }
        self.tidy(Some(&setup));
        log::say(&format!("NodeDesk {} is ready to be installed", next.version));
        self.show(Stage::Ready, &next.version);
        *hold(&self.ready) = Some(next);
        Ok(())
    }

    /// Runs the setup file. If all goes well, NodeDesk is closed before this returns.
    async fn install(&self, key: &str) -> Answer {
        // Whoever comes second finds nothing to do.
        let Some(next) = hold(&self.ready).take() else { return Ok(()) };
        self.show(Stage::Installing, &next.version);
        let problem = self.run(&next, key).await;
        log::say(&format!("NodeDesk {} was not installed: {problem}", next.version));
        // The next look finds the file again, or fetches it.
        let given_up = self.tries(&next.signature) >= TRIES;
        self.show(if given_up { Stage::Failed } else { Stage::None }, &next.version);
        Err(FAILED.into())
    }

    /// Only returns if NodeDesk was not closed, and says why.
    async fn run(&self, next: &Ready, key: &str) -> String {
        let setup = self.setup(&next.version);
        // It may have been on the disk for days.
        if !signed(&setup, next, key).await {
            fs::remove_file(&setup).ok();
            return "its file has changed".into();
        }
        if let Err(problem) = self.count(&next.signature) {
            return problem;
        }
        log::say(&format!("Installing NodeDesk {}", next.version));
        // Half written, NodeDesk may not even start any more.
        self.finish_later(Some(&setup));
        let mut run = Command::new(&setup);
        // It leaves the icons on the desktop and in the Start menu as the person wants them.
        run.args(["/S", "/NS"]).current_dir(&self.folder);
        run.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let end = tauri::async_runtime::spawn_blocking(move || run.status()).await;
        self.finish_later(None);
        match end {
            Ok(Ok(end)) => format!("the setup ended with {end}"),
            Ok(Err(error)) => error.to_string(),
            Err(error) => error.to_string(),
        }
    }
}

/// A signature of minisign, which is how the updater of Tauri signs. The signed comment names the version,
/// so that nobody can pass off an old setup file as a new one.
fn check(file: &Path, next: &Ready, key: &str) -> Option<()> {
    let text = |packed: &str| String::from_utf8(BASE64.decode(packed.trim().as_bytes()).ok()?).ok();
    let line = |text: &str, number: usize| BASE64.decode(text.lines().nth(number)?.trim().as_bytes()).ok();
    let (key, packed) = (line(&text(key)?, 1)?, text(&next.signature)?);
    let (signature, whole) = (line(&packed, 1)?, line(&packed, 3)?);
    let comment = packed.lines().nth(2)?.strip_prefix("trusted comment: ")?;

    // Two letters for the method, eight bytes that name the key, then the key or the signature itself.
    let (b"Ed", key) = key.split_at_checked(2)? else { return None };
    let (b"ED", signature) = signature.split_at_checked(2)? else { return None };
    let (name, key) = key.split_at_checked(8)?;
    let (of, signature) = signature.split_at_checked(8)?;
    let named = format!("file:NodeDesk-{}.exe", next.version);
    if of != name || !comment.split('\t').any(|part| part == named) {
        return None;
    }
    let key = UnparsedPublicKey::new(&ED25519, key);
    key.verify(&[signature, comment.as_bytes()].concat(), &whole).ok()?;

    let (mut file, mut hash, mut some) = (File::open(file).ok()?, Blake2b512::new(), vec![0; 1 << 20]);
    loop {
        match file.read(&mut some).ok()? {
            0 => break,
            size => hash.update(&some[..size]),
        }
    }
    key.verify(&hash.finalize(), signature).ok()
}

async fn signed(file: &Path, next: &Ready, key: &str) -> bool {
    let (file, next, key) = (file.to_owned(), next.clone(), key.to_owned());
    let checked = tauri::async_runtime::spawn_blocking(move || check(&file, &next, &key).is_some());
    checked.await.unwrap_or(false)
}

/// Goes on where an earlier download stopped.
async fn fetch(web: &reqwest::Client, url: &str, file: &Path) -> Answer {
    let have = fs::metadata(file).map_or(0, |data| data.len());
    let mut request = web.get(url);
    if have > 0 {
        request = request.header("Range", format!("bytes={have}-"));
    }
    let words = |error: reqwest::Error| error.to_string();
    let mut answer = timeout(SILENCE, request.send()).await.map_err(|_| "no answer")?.map_err(words)?;
    // It is complete already. Whether it is the right one, its signature says.
    if answer.status() == 416 {
        return Ok(());
    }
    let on = answer.status() == 206;
    if !on && answer.status() != 200 {
        return Err(format!("the answer was {}", answer.status()));
    }
    let disk = |error: std::io::Error| error.to_string();
    let mut size = if on { have } else { 0 };
    let mut out = OpenOptions::new().create(true).write(true).append(on).truncate(!on).open(file).map_err(disk)?;
    while let Some(some) = timeout(SILENCE, answer.chunk()).await.map_err(|_| "the download stopped")?.map_err(words)? {
        size += some.len() as u64;
        let large = Err("the setup file is too large".into());
        let written = if size > LARGEST { large } else { out.write_all(&some).map_err(disk) };
        if written.is_err() {
            // It must not take the last space of a disk.
            drop(out);
            fs::remove_file(file).ok();
            return written;
        }
    }
    out.sync_all().map_err(disk)
}

/// How much space the disk with this folder has left.
pub fn free(folder: &Path) -> Option<u64> {
    let folder = wide(folder);
    let mut free = 0;
    // SAFETY: the name ends with a zero, and Windows writes only into `free`.
    let known = unsafe { GetDiskFreeSpaceExW(folder.as_ptr(), &mut free, null_mut(), null_mut()) };
    (known != 0).then_some(free)
}

/// Where the news come from, and the key. Only builds for trying NodeDesk out let somebody choose.
fn source() -> (String, String) {
    let chosen = |name| cfg!(feature = "pretend").then(|| std::env::var(name).ok()).flatten();
    let word = |name, usual: &str| chosen(name).unwrap_or_else(|| usual.into());
    (word("NODEDESK_NEWS", NEWS), word("NODEDESK_NEWS_KEY", KEY))
}

/// Only what a setup file has installed can be replaced by one.
fn installed() -> bool {
    std::env::current_exe().is_ok_and(|exe| exe.with_file_name("uninstall.exe").is_file())
}

/// Starts to look for newer versions, for as long as NodeDesk runs.
pub fn start(app: &AppHandle) {
    let (home, teller) = (&app.state::<Remote>().home, app.clone());
    let test = home.test;
    let (folder, user) = (home.data.join("updates"), RegKey::predef(HKEY_CURRENT_USER));
    app.manage(Updater::new(folder, user, move |status| _ = teller.emit("update-changed", status)));
    if test || !installed() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let updater = app.state::<Updater>();
        let (news, key) = source();
        let mine = &updater.installed(&app.package_info().version);
        let Some(web) = nodedesk_account::web().and_then(|web| web.build().ok()) else {
            return log::say("It is not possible to look for newer versions");
        };
        let (mut before, mut patience) = (String::new(), Patience::default());
        sleep(FIRST).await;
        // NodeDesk runs, so the setup came to its end. By now everything it wrote is really on the disk.
        updater.finish_later(None);
        loop {
            let result = updater.look(&web, &news, &key, mine).await;
            let next = Instant::now() + if result.is_ok() { EVERY } else { AGAIN };
            let problem = result.err().unwrap_or_default();
            // A PC without internet would fill the log.
            if !problem.is_empty() && problem != before {
                log::say(&format!("No newer version could be fetched: {problem}"));
            }
            before = problem;
            while Instant::now() < next {
                sleep(TICK).await;
                let ready = hold(&updater.ready).is_some();
                let files = patience.waits(ready && app.state::<Remote>().moves_files(), Instant::now());
                if ready && !files && nobody_needs_it(&app) {
                    if let Some(window) = window::get(&app) {
                        // It would only come back for somebody who is there.
                        window.destroy().ok();
                    }
                    updater.install(&key).await.ok();
                    // NodeDesk is still here, so something is wrong.
                    sleep(AGAIN).await;
                    break;
                }
            }
        }
    });
}

/// Since when files have been in the way of an update without a break.
#[derive(Default)]
struct Patience(Option<Instant>);

impl Patience {
    /// Whether the update still waits for files.
    fn waits(&mut self, moving: bool, now: Instant) -> bool {
        self.0 = moving.then(|| self.0.unwrap_or(now));
        self.0.is_some_and(|since| now.duration_since(since) < LONG_ENOUGH)
    }
}

fn in_use(app: &AppHandle) -> bool {
    app.state::<Remote>().in_use() || voice::active()
}

fn nobody_needs_it(app: &AppHandle) -> bool {
    !in_use(app) && (!seen(app) || idle() >= LEFT_ALONE)
}

/// The window is open and not only in the taskbar.
fn seen(app: &AppHandle) -> bool {
    window::get(app).is_some_and(|w| w.is_visible().unwrap_or(true) && !w.is_minimized().unwrap_or(false))
}

/// The time since anybody used the keyboard or the pointer of this PC.
fn idle() -> Duration {
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: Windows writes into `last`, whose size it knows.
    let (known, now) = unsafe { (GetLastInputInfo(&mut last), GetTickCount()) };
    if known == 0 { Duration::ZERO } else { Duration::from_millis(now.wrapping_sub(last.dwTime).into()) }
}

/// Somebody may have the window open while the setup closes NodeDesk. Then it has to come back.
pub fn on_exit(app: &AppHandle) {
    let updater = app.state::<Updater>();
    if hold(&updater.status).state == Stage::Installing && window::get(app).is_some() {
        ask_for_window(&updater.folder);
    }
}

fn ask_for_window(folder: &Path) {
    fs::write(folder.join("window"), b"").ok();
}

/// Whether NodeDesk was asked for a window that it has not shown yet.
pub fn wants_window(home: &Home) -> bool {
    fs::remove_file(home.data.join("updates").join("window")).is_ok()
}

/// Whether the setup is replacing NodeDesk right now. A person who opens NodeDesk then would be in its way.
/// The setup opens it in a moment, and then with its window.
pub fn under_way() -> bool {
    let Some(folder) = std::env::var_os("LOCALAPPDATA") else { return false };
    let folder = PathBuf::from(folder).join(NAME).join("updates");
    let under_way = runs_in(&folder);
    if under_way {
        ask_for_window(&folder);
    }
    under_way
}

/// Windows lets nobody write into a program while it runs.
fn runs_in(folder: &Path) -> bool {
    fs::read_dir(folder).into_iter().flatten().flatten().any(|entry| {
        let file = entry.path();
        let locked = |error: std::io::Error| error.raw_os_error() == Some(ERROR_SHARING_VIOLATION as i32);
        file.extension().is_some_and(|kind| kind == "exe")
            && OpenOptions::new().write(true).open(file).is_err_and(locked)
    })
}

#[tauri::command]
pub fn update_status(updater: State<'_, Updater>) -> Status {
    hold(&updater.status).clone()
}

/// Somebody does not want to wait for the next look. Also fetches what is newer, and then says what holds.
#[tauri::command]
pub async fn update_look(app: AppHandle, updater: State<'_, Updater>) -> Answer<Status> {
    // A copy for trying NodeDesk out may look, because it has news of its own.
    if !installed() && !cfg!(feature = "pretend") {
        return Err(COPIED.into());
    }
    let web = nodedesk_account::web().and_then(|web| web.build().ok()).ok_or(UNSEEN)?;
    let (news, key) = source();
    let mine = updater.installed(&app.package_info().version);
    updater.look(&web, &news, &key, &mine).await.map_err(|problem| {
        log::say(&format!("No newer version could be fetched: {problem}"));
        if problem == FULL { problem } else { UNSEEN.into() }
    })?;
    Ok(hold(&updater.status).clone())
}

#[tauri::command]
pub async fn update_install(app: AppHandle) -> Answer {
    if in_use(&app) {
        return Err(BUSY.into());
    }
    if app.state::<Remote>().files().is_ok_and(|files| post::going(&files.now())) {
        return Err(FILES.into());
    }
    app.state::<Updater>().install(&source().1).await
}

#[cfg(test)]
mod tests;
