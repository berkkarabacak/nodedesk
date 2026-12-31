//! Files that need no open screen: what the window asks for, and what `crates/files` needs from this PC. See "The second
//! door" in docs/one-app.md.

use crate::files::{ask, open_downloads, wide, Wish};
use crate::remote::{Answer, Remote};
use crate::{folders, log, rightclick, toast, tray, update, window};
use nodedesk_account::{Account, Device};
use nodedesk_files::{Files, Job, Now, Outcome, Over, Past, Place, Reason, Refused, Root, Stage, Thing, Wait};
use nodedesk_host::Host;
use nodedesk_link::Link;
use nodedesk_wire::post::Why;
use std::path::{Path, PathBuf};
use std::ptr::null;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tauri::async_runtime::spawn_blocking;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tokio::sync::Notify;
use tokio::time::{sleep, timeout};
use windows_sys::Win32::Storage::FileSystem::{
    GetFileAttributesW, SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN, INVALID_FILE_ATTRIBUTES,
};
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows_sys::Win32::UI::Shell::Common::ITEMIDLIST;
use windows_sys::Win32::UI::Shell::{ILCreateFromPathW, ILFindLastID, ILFree, SHOpenFolderAndSelectItems};

const STRANGE: &str = "This device is not on your list any more.";
const UNSENT: &str = "Your files were not sent";
pub const MANY: &str = "These are too many files at once. Send the folders one by one, or pack them into a zip file.";

/// The window hears of moving files no more often than this.
const PAUSE: Duration = Duration::from_millis(200);
/// After this time somebody wants to know how files are doing that were sent without the window.
const SOON: Duration = Duration::from_secs(3);
/// While files should move, somebody has to notice that they stand still. Nobody tells.
const LOOK: Duration = Duration::from_secs(1);
/// Explorer marks no more than this. It would take long, and nobody could see them all.
const MARKED: usize = 500;
/// Whoever chooses Quit twice within this time gets no second question. The window may hang.
const TWICE: Duration = Duration::from_secs(60);

/// Opens the door for files. Has to be called in the runtime.
pub fn start(app: &AppHandle, link: Link, account: Account, host: &Host) -> Files {
    let news = Arc::new(Notify::new());
    let shelf = Arc::new(Shelf { app: app.clone(), host: host.clone(), news: news.clone() });
    let mut changes = account.changes();
    let files = Files::start(link, account, &app.state::<Remote>().home.data, shelf, log::say);
    let taker = files.clone();
    host.files_go_to(move |session, out, inn| {
        let device = session.id();
        taker.came(session, out, inn);
        // What waits for it can go now.
        taker.there(Some(&device));
    });
    let shower = files.clone();
    host.folders_go_to(move |session, out, inn| shower.looks(session, out, inn));
    let waker = files.clone();
    // Nobody can ask a phone whether it is there. But when somebody opens its list, it asks this PC.
    host.asked_by(move |device| waker.there(Some(device)));
    let (named, menu) = (news.clone(), app.clone());
    tokio::spawn(async move {
        // A device may have another name now.
        while changes.changed().await.is_ok() {
            named.notify_one();
            rightclick::refresh(&menu);
        }
    });
    let (teller, source) = (app.clone(), files.clone());
    tokio::spawn(async move { pass_on(&news, || source.now(), |now| _ = teller.emit("files-changed", now)).await });
    files
}

/// This PC, as far as files need it.
struct Shelf {
    app: AppHandle,
    host: Host,
    news: Arc<Notify>,
}

impl Place for Shelf {
    fn downloads(&self) -> Option<PathBuf> {
        let folder = self.app.state::<Remote>().home.downloads(&self.app);
        // Somebody may have deleted it. If that cannot be helped, the first file says so.
        std::fs::create_dir_all(&folder).ok();
        Some(folder)
    }

    fn free(&self, folder: &Path) -> Option<u64> {
        update::free(folder)
    }

    fn hide(&self, folder: &Path) {
        hide(folder);
    }

    fn busy(&self, on: bool) {
        self.host.busy(on);
    }

    fn alone(&self) -> bool {
        !self.app.state::<Remote>().in_use()
    }

    fn changed(&self) {
        self.news.notify_one();
    }

    fn over(&self, past: &Past) {
        let home = &self.app.state::<Remote>().home;
        if !past.out && home.settings().quiet {
            return;
        }
        let closed = window::get(&self.app).is_none();
        let Some((title, text)) = message(past, closed, &home.downloads_name()) else { return };
        if past.out {
            return toast::show(&self.app, &title, &text);
        }
        let id = past.id.clone();
        toast::show_with(&self.app, &title, &text, move |app| {
            let (app, id) = (app.clone(), id.clone());
            spawn_blocking(move || open_arrived(&app, &id).ok());
        });
    }

    fn roots(&self) -> Vec<Root> {
        folders::roots(&self.app)
    }

    fn marked(&self) -> Vec<PathBuf> {
        nodedesk_controls::marked::marked()
    }

    fn locked(&self) -> bool {
        self.host.locked()
    }

    fn own(&self) -> Option<PathBuf> {
        Some(self.app.state::<Remote>().home.data.clone())
    }
}

fn hide(folder: &Path) {
    let name = wide(folder);
    // SAFETY: the name ends with a zero.
    unsafe {
        let now = GetFileAttributesW(name.as_ptr());
        if now != INVALID_FILE_ATTRIBUTES {
            SetFileAttributesW(name.as_ptr(), now | FILE_ATTRIBUTE_HIDDEN);
        }
    }
}

/// Tells about every change: at once when something begins or ends, otherwise at most five times a second.
async fn pass_on(news: &Notify, now: impl Fn() -> Now, mut tell: impl FnMut(&Now)) {
    let (mut last, mut told) = (Now::default(), None::<Instant>);
    loop {
        if last.jobs.iter().any(|job| matches!(job.state, Stage::Moving | Stage::Reading)) {
            timeout(LOOK, news.notified()).await.ok();
        } else {
            news.notified().await;
        }
        let mut next = now();
        while let Some(rest) = told.and_then(|told| PAUSE.checked_sub(told.elapsed())).filter(|_| only_moved(&last, &next)) {
            timeout(rest, news.notified()).await.ok();
            next = now();
        }
        if next != last {
            tell(&next);
            (last, told) = (next, Some(Instant::now()));
        }
    }
}

/// Nothing began or ended, and nothing waits for another reason than before.
fn only_moved(before: &Now, after: &Now) -> bool {
    let jobs = |now: &Now| now.jobs.iter().map(|job| (job.id.clone(), job.out, job.state, job.why)).collect::<Vec<_>>();
    let past = |now: &Now| now.past.iter().map(|past| (past.id.clone(), past.out, past.at)).collect::<Vec<_>>();
    jobs(before) == jobs(after) && past(before) == past(after)
}

/// Something is on its way or about to be. What only waits for the other PC does not count.
pub fn going(now: &Now) -> bool {
    now.jobs.iter().any(|job| job.state != Stage::Waiting)
}

/// The message of Windows about a batch that is over, if there is one. `closed`: nobody has the window open. `folder`:
/// the name of the one for received files.
fn message(past: &Past, closed: bool, folder: &str) -> Option<(String, String)> {
    let Past { out, with, name, files, failed, .. } = past;
    let what = |count: u32| match (name, count) {
        (Some(name), _) => name.clone(),
        (None, 0) => "Files".into(),
        (None, 1) => "1 file".into(),
        (None, count) => format!("{count} files"),
    };
    let are = |count: u32| if name.is_some() || count == 1 { "It is" } else { "They are" };
    let device = &with.name;
    match (out, past.state) {
        (false, Outcome::Done) => {
            let count = files.saturating_sub(*failed);
            let mut text = format!("{} in your {folder} folder.", are(count));
            if *failed > 0 {
                text += &format!(" {failed} did not arrive.");
            }
            Some((format!("{} from {device}", what(count)), text))
        }
        (true, Outcome::Done) if closed => {
            let mut text = match (&past.first, *failed) {
                (_, 0) => format!("{} in the Downloads folder there.", are(*files)),
                (Some(first), _) => {
                    format!("{failed} of {files} files were not sent. {}", reason(first.why, device, &first.name))
                }
                (None, _) => format!("{failed} of {files} files were not sent."),
            };
            match past.left {
                0 => {}
                1 => text += " A link to another folder was left out.",
                left => text += &format!(" {left} links to other folders were left out."),
            }
            Some((format!("{} to {device}", what(*files)), text))
        }
        (true, Outcome::Failed) if closed => {
            let name = past.first.as_ref().map_or_else(|| what(*files), |first| first.name.clone());
            let text = match past.why {
                Some(Reason::Batch(Over::Removed)) => {
                    format!("{device} does not know this PC. Check that both are signed in with the same Google account.")
                }
                Some(Reason::Batch(Over::Late)) => format!("{device} was not there for 7 days."),
                Some(Reason::Batch(Over::Closed)) => reason(Why::Failed, device, &name),
                Some(Reason::Item(why)) => reason(why, device, &name),
                None => reason(past.first.as_ref().map_or(Why::Failed, |first| first.why), device, &name),
            };
            Some((format!("{} did not get to {device}", what(*files)), text))
        }
        // Whoever cancels something knows it, and the giver tells the person there what failed.
        _ => None,
    }
}

/// Why `name` did not get to the other PC.
fn reason(why: Why, pc: &str, name: &str) -> String {
    match why {
        Why::Full => format!("{pc} does not have enough free space."),
        Why::Gone => format!("{name} is not there any more."),
        Why::Changed => format!("{name} was changed while it was on its way. Try it again."),
        Why::InUse => format!("{name} is open in another program. Close it there and try again."),
        Why::Denied => format!("NodeDesk has no access to {name}."),
        Why::Long => format!("The name {name} is too long, or it lies in too many folders."),
        Why::Many => MANY.into(),
        Why::Folders => format!("Folders cannot go to {pc} yet."),
        _ => format!("{name} could not be sent."),
    }
}

pub fn refusal(refused: Refused, pc: &str) -> String {
    match refused {
        Refused::Unknown => STRANGE.into(),
        Refused::Many => MANY.into(),
        Refused::Busy => format!("Too many files are waiting for {pc} already. Try again when some of them are there."),
    }
}

/// The device that somebody wants to send something to.
pub fn target(devices: Vec<Device>, id: &str) -> Answer<Device> {
    Ok(devices.into_iter().find(|device| device.id == id).ok_or(STRANGE)?)
}

fn send(remote: &Remote, to: &Device, paths: Vec<PathBuf>) -> Answer {
    // The person closed the window for choosing.
    if paths.is_empty() { Ok(()) } else { begin(remote, to, paths).map(drop) }
}

/// The answer is the id of the batch.
pub fn begin(remote: &Remote, to: &Device, paths: Vec<PathBuf>) -> Answer<String> {
    let sent = remote.files()?.send(&to.id, paths.into_iter().map(Thing::At).collect());
    sent.map_err(|refused| refusal(refused, &to.name))
}

/// Sends what somebody chose in the menu of Windows. The window may be closed, so Windows says how it goes on.
pub fn hand(app: &AppHandle, to: &str, paths: Vec<PathBuf>) {
    let remote = app.state::<Remote>();
    let sent = target(remote.devices(), to).and_then(|to| begin(&remote, &to, paths));
    let app = app.clone();
    match sent {
        Err(why) => toast::show(&app, UNSENT, &why),
        Ok(id) => drop(tauri::async_runtime::spawn(async move {
            // Most are there by then, and that has its own message.
            sleep(SOON).await;
            let now = app.state::<Remote>().files().map(Files::now).unwrap_or_default();
            let job = now.jobs.iter().find(|job| job.id == id).filter(|_| window::get(&app).is_none());
            if let Some((title, text)) = job.map(under_way) {
                toast::show(&app, &title, &text);
            }
        })),
    }
}

/// The message about files that somebody sent from the menu of Windows and that are not there yet.
fn under_way(job: &Job) -> (String, String) {
    let pc = &job.with.name;
    let what = match (&job.name, job.files) {
        (Some(name), _) => name.clone(),
        (None, 0 | 1) => "Your files".into(),
        (None, count) => format!("{count} files"),
    };
    let text = match job.why.filter(|_| job.state == Stage::Waiting) {
        None => "NodeDesk tells you when everything is there.".into(),
        Some(Wait::NoInternet) => "This PC has no internet connection. It goes on by itself.".into(),
        Some(Wait::Off) if job.with.phone => format!("{pc} cannot take files. It needs Android 11 or newer."),
        Some(Wait::Off) => format!("Connections are turned off on {pc}. It goes on when they are on again."),
        Some(Wait::Older) if job.with.phone => format!("NodeDesk on {pc} is older. Update it there, and then it goes on."),
        Some(Wait::Older) => format!("NodeDesk on {pc} is older. It updates itself, and then it goes on."),
        Some(Wait::Far) => format!("Waiting for a direct way to {pc}. Every other way is slow."),
        Some(Wait::Away) if job.with.phone => format!("Open NodeDesk on {pc}, and then it goes on."),
        Some(Wait::Away | Wait::Paused) => format!("Waiting for {pc}. It goes on by itself."),
    };
    (format!("{what} to {pc}"), text)
}

#[tauri::command]
pub async fn files_status(remote: State<'_, Remote>) -> Answer<Now> {
    // Until NodeDesk has started completely, there is nothing. The rest comes as an event.
    Ok(remote.files().map(Files::now).unwrap_or_default())
}

#[tauri::command]
pub async fn files_pick(remote: State<'_, Remote>, window: WebviewWindow, to: String, folder: bool) -> Answer {
    remote.files()?;
    let to = target(remote.devices(), &to)?;
    let (what, wish) = if folder { ("folders", Wish::Folders) } else { ("files", Wish::Files) };
    let picked = ask(&window, &format!("Send {what} to {}", to.name), wish).await?;
    send(&remote, &to, picked)
}

#[tauri::command]
pub async fn files_send(remote: State<'_, Remote>, to: String, paths: Vec<PathBuf>) -> Answer {
    remote.files()?;
    let to = target(remote.devices(), &to)?;
    send(&remote, &to, paths)
}

#[tauri::command]
pub async fn files_cancel(remote: State<'_, Remote>, id: String) -> Answer {
    remote.files()?.cancel(&id);
    Ok(())
}

#[tauri::command]
pub async fn files_again(remote: State<'_, Remote>, id: String) -> Answer {
    remote.files()?.again(&id);
    Ok(())
}

/// `on`: it waits until the person wants it to go on.
#[tauri::command]
pub async fn files_pause(remote: State<'_, Remote>, id: String, on: bool) -> Answer {
    remote.files()?.pause(&id, on);
    Ok(())
}

/// Also without a direct way.
#[tauri::command]
pub async fn files_anyway(remote: State<'_, Remote>, id: String) -> Answer {
    remote.files()?.anyway(&id);
    Ok(())
}

#[tauri::command]
pub async fn files_clear(remote: State<'_, Remote>) -> Answer {
    remote.files()?.clear();
    Ok(())
}

#[tauri::command]
pub async fn files_open(app: AppHandle, id: Option<String>) -> Answer {
    let open = move || match id {
        Some(id) => open_arrived(&app, &id),
        None => open_downloads(&app),
    };
    spawn_blocking(open).await.map_err(|error| error.to_string())?
}

fn nothing(folder: &str) -> String {
    format!("It is not in {folder} any more.")
}

/// Shows in Explorer what arrived with this batch. Without it, the folder has to do.
fn open_arrived(app: &AppHandle, id: &str) -> Answer {
    let there = app.state::<Remote>().files()?.arrived(id);
    if there.is_empty() {
        open_downloads(app)?;
        return Err(nothing(&app.state::<Remote>().home.downloads_name()));
    }
    if mark(&there) { Ok(()) } else { open_downloads(app) }
}

/// How the shell of Windows names a file or a folder.
struct Shell(*mut ITEMIDLIST);

impl Shell {
    fn of(path: &Path) -> Option<Self> {
        // SAFETY: the name ends with a zero.
        let list = unsafe { ILCreateFromPathW(wide(path).as_ptr()) };
        (!list.is_null()).then_some(Self(list))
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        // SAFETY: Windows made it for this one, and nobody uses it any more.
        unsafe { ILFree(self.0) };
    }
}

/// The folder of these, and those of them that lie in it.
fn in_one_folder(paths: &[PathBuf]) -> Option<(&Path, Vec<&PathBuf>)> {
    let folder = paths.first()?.parent()?;
    Some((folder, paths.iter().filter(|path| path.parent() == Some(folder)).take(MARKED).collect()))
}

/// Opens the folder with these files and marks them. It never opens a file. May take a moment.
pub fn mark(paths: &[PathBuf]) -> bool {
    let Some((folder, paths)) = in_one_folder(paths) else { return false };
    // SAFETY: what this thread begins it also ends, after everything that needs it is gone.
    let begun = unsafe { CoInitializeEx(null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32) } >= 0;
    let marked = Shell::of(folder).is_some_and(|folder| {
        let items: Vec<_> = paths.into_iter().filter_map(|path| Shell::of(path)).collect();
        // SAFETY: the last part of each list lies in the list, and all lists live until the call is over.
        unsafe {
            let names: Vec<_> = items.iter().map(|item| ILFindLastID(item.0).cast_const()).collect();
            // Without names, Windows would open the folder above and mark this one.
            !names.is_empty() && SHOpenFolderAndSelectItems(folder.0, names.len() as u32, names.as_ptr(), 0) >= 0
        }
    });
    if begun {
        // SAFETY: see above.
        unsafe { CoUninitialize() };
    }
    marked
}

/// The question before NodeDesk ends while files are on their way.
#[derive(Default)]
pub struct Question(Mutex<Asked>);

#[derive(Default)]
struct Asked {
    at: Option<Instant>,
    /// The window was only being made, so its page could not hear the question yet.
    unheard: bool,
}

impl Question {
    fn hold(&self) -> std::sync::MutexGuard<'_, Asked> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether to ask now. `page`: there is one that hears it.
    fn ask(&self, page: bool, now: Instant) -> bool {
        let mut asked = self.hold();
        if asked.at.is_some_and(|at| now.saturating_duration_since(at) < TWICE) {
            return false;
        }
        *asked = Asked { at: Some(now), unheard: !page };
        true
    }

    /// A new page listens. Whether it still has to hear the question.
    fn heard(&self, now: Instant) -> bool {
        let mut asked = self.hold();
        let soon = asked.at.is_some_and(|at| now.saturating_duration_since(at) < TWICE);
        std::mem::take(&mut asked.unheard) && soon
    }
}

/// Somebody chose Quit next to the clock.
pub fn quit(app: &AppHandle) {
    let remote = app.state::<Remote>();
    let going = remote.files().is_ok_and(|files| going(&files.now()));
    let page = window::get(app).is_some();
    if !going || !remote.question.ask(page, Instant::now()) {
        return tray::leave(app);
    }
    window::open_and(app, move |app, open| {
        if !open {
            // Nobody could answer.
            tray::leave(app);
        } else if page {
            app.emit("files-quit", ()).ok();
        }
    });
}

/// The page of a new window asks for its status only after it listens to everything.
pub fn page_listens(app: &AppHandle) {
    if app.state::<Remote>().question.heard(Instant::now()) {
        app.emit("files-quit", ()).ok();
    }
}

#[tauri::command]
pub async fn files_quit(app: AppHandle) {
    tray::leave(&app);
}

#[cfg(test)]
mod tests {
    use super::*;
    use nodedesk_files::{First, With};
    use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY};
    use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
    use tokio::sync::mpsc::unbounded_channel;

    fn past(out: bool, files: u32) -> Past {
        Past {
            id: "a".into(), out, with: With { id: "b".into(), name: if out { "{pc}" } else { "{device}" }.into(), phone: false }, at: 5,
            state: Outcome::Done, why: None, name: None, files, size: 7, failed: 0, first: None, same: 0, left: 0, again: false,
            open: !out,
        }
    }

    fn job(state: Stage, bytes: u64) -> Now {
        let job = Job {
            id: "a".into(), out: true, with: past(true, 1).with, state, why: None, name: None, files: 2, nth: 1, bytes,
            size: 1 << 40, left: None, direct: Some(true),
        };
        Now { jobs: vec![job], ..Now::default() }
    }

    const CONTRACT: &str = include_str!("../../../../docs/one-app.md");

    #[test]
    fn a_message_says_what_arrived() {
        let said = |past: &Past| message(past, false, "Downloads").map(|(title, text)| format!("{title}. {text}"));
        let mut one = past(false, 1);
        one.name = Some("{name}".into());
        assert_eq!(said(&one).unwrap(), "{name} from {device}. It is in your Downloads folder.");
        assert!(CONTRACT.contains(&said(&one).unwrap()));
        let several = said(&past(false, 3)).unwrap();
        assert!(CONTRACT.contains(&several.replace('3', "{count}")), "{several}");
        let mut some = past(false, 12);
        some.failed = 2;
        let some = said(&some).unwrap();
        assert_eq!(some, "10 files from {device}. They are in your Downloads folder. 2 did not arrive.");
        assert!(CONTRACT.contains(&some.replace("10", "{count}").replace('2', "{failed}")));
        assert_eq!(said(&past(false, 0)).unwrap(), "Files from {device}. They are in your Downloads folder.");
        for state in [Outcome::Failed, Outcome::Cancelled] {
            assert_eq!(message(&Past { state, ..past(false, 1) }, true, "Downloads"), None);
        }
    }

    #[test]
    fn whoever_sends_from_the_menu_of_windows_reads_what_it_waits_for() {
        let mut one = job(Stage::Moving, 1).jobs.remove(0);
        one.name = Some("{what}".into());
        assert!(CONTRACT.contains(UNSENT));
        let mut said = vec![under_way(&one)];
        for why in [Wait::Away, Wait::NoInternet, Wait::Off, Wait::Older, Wait::Far] {
            for phone in [false, true] {
                let with = With { phone, ..one.with.clone() };
                said.push(under_way(&Job { state: Stage::Waiting, why: Some(why), with, ..one.clone() }));
            }
        }
        for (title, text) in said {
            assert_eq!(title, "{what} to {pc}");
            assert!(CONTRACT.contains(&text), "{text}");
        }
        assert_eq!(under_way(&Job { name: None, files: 12, ..one }).0, "12 files to {pc}");
    }

    #[test]
    fn a_message_about_sent_files_comes_only_while_the_window_is_closed() {
        let mut sent = past(true, 1);
        sent.name = Some("{what}".into());
        assert_eq!(message(&sent, false, "Downloads"), None);
        let (title, text) = message(&sent, true, "Downloads").unwrap();
        assert_eq!(text, "It is in the Downloads folder there.");
        assert!(CONTRACT.contains(&format!("{title}. {text}")));
        assert_eq!(message(&past(true, 4), true, "Downloads").unwrap().1, "They are in the Downloads folder there.");
        assert_eq!(message(&Past { state: Outcome::Cancelled, ..past(true, 1) }, true, "Downloads"), None);

        let first = Some(First { name: "{name}".into(), why: Why::InUse });
        let some = Past { failed: 2, first, left: 3, ..past(true, 12) };
        assert_eq!(message(&some, true, "Downloads").unwrap(), ("12 files to {pc}".into(), "2 of 12 files were not sent. {name} is open in \
            another program. Close it there and try again. 3 links to other folders were left out.".into()));
    }

    #[test]
    fn a_message_about_files_that_did_not_get_there_has_the_sentence_of_the_contract() {
        let failed = |why| message(&Past { state: Outcome::Failed, why, name: Some("{what}".into()), ..past(true, 1) }, true, "Downloads");
        let whys = [Why::Full, Why::Gone, Why::Changed, Why::InUse, Why::Denied, Why::Long, Why::Many, Why::Folders, Why::Failed];
        let batch = [Over::Removed, Over::Late].map(Reason::Batch);
        for why in whys.map(Reason::Item).into_iter().chain(batch) {
            let (title, text) = failed(Some(why)).unwrap();
            assert_eq!(title, "{what} did not get to {pc}");
            assert!(CONTRACT.contains(&title) && CONTRACT.contains(&text.replace("{what}", "{name}")), "{text}");
        }
        // The reason of the first file counts if the batch has none.
        let first = Some(First { name: "b.txt".into(), why: Why::Gone });
        let (_, text) = message(&Past { state: Outcome::Failed, first, ..past(true, 1) }, true, "Downloads").unwrap();
        assert_eq!(text, "b.txt is not there any more.");
    }

    #[test]
    fn whoever_cannot_get_files_is_refused_with_a_sentence() {
        let device = |id: &str, platform: &str| Device {
            id: id.into(), name: "Desk".into(), platform: platform.into(), used: None,
        };
        let devices = || vec![device("a", "windows"), device("b", "android")];
        assert_eq!(target(devices(), "a").unwrap().name, "Desk");
        assert_eq!(target(devices(), "b").unwrap().platform, "android");
        assert_eq!(target(devices(), "c").unwrap_err(), STRANGE);
        for refused in [Refused::Many, Refused::Busy] {
            let text = refusal(refused, "{pc}");
            assert!(CONTRACT.contains(&text), "{text}");
        }
        assert!(CONTRACT.contains(&nothing("Downloads")));
        for title in ["Send files to {pc}", "Send folders to {pc}"] {
            assert!(CONTRACT.contains(title));
        }
    }

    #[test]
    fn a_hidden_folder_keeps_everything_else() {
        let folder = std::env::temp_dir().join(format!("nodedesk-hidden-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        // SAFETY: the name ends with a zero.
        let about = || unsafe { GetFileAttributesW(wide(&folder).as_ptr()) };
        let before = about();
        assert_eq!(before & FILE_ATTRIBUTE_HIDDEN, 0);
        // SAFETY: the name ends with a zero.
        unsafe { SetFileAttributesW(wide(&folder).as_ptr(), before | FILE_ATTRIBUTE_READONLY) };
        hide(&folder);
        // Windows has more of them, and changes some by itself.
        let both = FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_READONLY;
        assert_eq!(about() & both, both);
        // SAFETY: the name ends with a zero.
        unsafe { SetFileAttributesW(wide(&folder).as_ptr(), FILE_ATTRIBUTE_NORMAL) };
        std::fs::remove_dir_all(&folder).unwrap();
        hide(&folder);
        assert!(!folder.exists());
    }

    /// Opening Explorer itself is nothing for a test.
    #[test]
    fn only_what_lies_in_the_same_folder_is_marked() {
        let folder = std::env::temp_dir().join(format!("nodedesk-mark-{}", std::process::id()));
        let paths = [folder.join("Işık.txt"), folder.join("Photos").join("a.jpg"), folder.join("b, c.txt")];
        std::fs::create_dir_all(folder.join("Photos")).unwrap();
        for path in &paths {
            std::fs::write(path, "").unwrap();
        }
        let (found, items) = in_one_folder(&paths).unwrap();
        assert_eq!((found, items), (folder.as_path(), vec![&paths[0], &paths[2]]));
        assert!(paths.iter().all(|path| Shell::of(path).is_some()));
        assert!(Shell::of(&folder.join("missing.txt")).is_none());
        let many: Vec<_> = (0..MARKED + 9).map(|n| folder.join(n.to_string())).collect();
        assert_eq!(in_one_folder(&many).unwrap().1.len(), MARKED);
        assert!(in_one_folder(&[]).is_none() && !mark(&[]));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn waiting_files_do_not_hold_anything_up() {
        assert!(!going(&Now::default()) && !going(&job(Stage::Waiting, 0)));
        for state in [Stage::Looking, Stage::Checking, Stage::Moving] {
            assert!(going(&job(state, 0)), "{state:?}");
        }
    }

    #[test]
    fn the_question_before_quitting_comes_once_and_reaches_a_new_window() {
        let (question, start) = (Question::default(), Instant::now());
        let at = |seconds| start + Duration::from_secs(seconds);
        assert!(!question.heard(at(0)), "nobody asked");
        assert!(question.ask(true, at(0)));
        assert!(!question.heard(at(1)), "the page has heard it");
        assert!(!question.ask(true, at(2)), "a second Quit means it");
        assert!(question.ask(false, at(100)), "much later");
        assert!(question.heard(at(105)));
        assert!(!question.heard(at(106)), "only once");
        assert!(question.ask(false, at(200)));
        assert!(!question.heard(at(300)), "nobody remembers it");
    }

    #[tokio::test]
    async fn the_window_hears_of_moving_files_a_few_times_a_second() {
        let (news, bytes) = (Notify::new(), AtomicU64::new(1));
        let (tell, mut told) = unbounded_channel();
        let passing = pass_on(&news, || job(Stage::Moving, bytes.load(SeqCst)), |now| tell.send((Instant::now(), now.clone())).unwrap());
        let moving = async {
            for _ in 0..100 {
                bytes.fetch_add(1, SeqCst);
                news.notify_one();
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            let mut times = vec![];
            // The last change must not get lost.
            loop {
                let (at, now) = told.recv().await.unwrap();
                times.push(at);
                if now == job(Stage::Moving, 101) {
                    break times;
                }
            }
        };
        let times = tokio::select! { () = passing => vec![], times = moving => times };
        assert!(times.len() > 2 && times.windows(2).all(|two| two[1] - two[0] >= PAUSE), "{times:?}");
    }

    #[tokio::test]
    async fn a_beginning_and_an_end_are_told_at_once_and_nothing_twice() {
        let (news, state) = (Notify::new(), Mutex::new(Now::default()));
        let (tell, mut told) = unbounded_channel();
        let passing = pass_on(&news, || state.lock().unwrap().clone(), |now| tell.send((Instant::now(), now.clone())).unwrap());
        let changes = async {
            let set = |now: Now| {
                *state.lock().unwrap() = now;
                news.notify_one();
            };
            // Nothing is different.
            set(Now::default());
            tokio::time::sleep(Duration::from_millis(20)).await;
            assert!(told.try_recv().is_err());
            let mut all = vec![];
            for next in [job(Stage::Looking, 0), job(Stage::Moving, 0), job(Stage::Moving, 9), Now::default()] {
                set(next.clone());
                let (at, heard) = told.recv().await.unwrap();
                assert_eq!(heard, next);
                all.push(at);
            }
            // Only the third one is about bytes.
            assert!(all[2] - all[1] >= PAUSE, "{:?}", all[2] - all[1]);
            // While files should move, the time left goes away by itself.
            set(job(Stage::Moving, 1));
            told.recv().await.unwrap();
            *state.lock().unwrap() = job(Stage::Moving, 2);
            told.recv().await.unwrap();
        };
        tokio::select! { () = passing => {}, () = changes => {} }
    }
}
