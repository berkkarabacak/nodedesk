//! Automatic updates for the installed Windows app.
//!
//! Releases are announced in one small manifest. A newer setup file is fetched
//! in the background, resumed after interruptions and run only if it carries a
//! signature from the key in `update.pub`. Without that key updates are off,
//! so development builds and forks never install someone else's release.
//!
//! Installing closes NodeDesk. It happens when the app is closed, when the PC
//! has been left alone for a while, or when the user asks. Never in a session.

use crate::state::AppState;
use crate::{moonlight, voice};
use base64::Engine;
use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, State};

const KEY: &str = include_str!("../update.pub");
const MANIFEST: &str = "https://github.com/berkkarabacak/nodedesk/releases/download/updates/latest.json";
const PLATFORM: &str = "windows-x86_64";
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
const RETRY_AFTER: Duration = Duration::from_secs(15 * 60);
const TICK: Duration = Duration::from_secs(60);
/// How long the PC and NodeDesk must have been left alone.
const QUIET: Duration = Duration::from_secs(10 * 60);
const STALLED: Duration = Duration::from_secs(60);
/// A setup file that keeps failing must not restart the app forever.
const MAX_ATTEMPTS: u32 = 3;
const BUSY: &str = "Finish your current session first, then restart to update.";

/// The format of Tauri's own updater, so a later version can switch to it.
#[derive(Deserialize)]
struct Manifest {
    version: String,
    platforms: HashMap<String, Asset>,
}

#[derive(Deserialize, Clone)]
struct Asset {
    url: String,
    signature: String,
}

#[derive(Clone, Default, Serialize)]
pub struct Status {
    phase: &'static str, // "" | "downloading" | "ready" | "failed"
    version: String,
    percent: u8,
}

#[derive(Clone)]
struct Ready {
    version: Version,
    signature: String,
    path: PathBuf,
}

#[derive(Default)]
pub struct Updater {
    status: Mutex<Status>,
    ready: Mutex<Option<Ready>>,
}

impl Updater {
    fn show(&self, phase: &'static str, version: &Version, percent: u8) {
        if let Ok(mut status) = self.status.lock() {
            *status = Status { phase, version: version.to_string(), percent };
        }
    }

    fn ready(&self) -> Option<Ready> {
        self.ready.lock().ok()?.clone()
    }
}

// ---------------------------------------------------------------------------
// Work that must not be interrupted
// ---------------------------------------------------------------------------

static HOLDS: AtomicUsize = AtomicUsize::new(0);
static LAST_HOLD: Mutex<Option<Instant>> = Mutex::new(None);
static SUPPORT: AtomicBool = AtomicBool::new(false);

/// Keeps updates away while it lives, and for `QUIET` after that. File
/// transfers consist of many short requests, with gaps in between.
pub struct Hold(());

pub fn hold() -> Hold {
    HOLDS.fetch_add(1, Ordering::SeqCst);
    Hold(())
}

impl Drop for Hold {
    fn drop(&mut self) {
        *LAST_HOLD.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
        HOLDS.fetch_sub(1, Ordering::SeqCst);
    }
}

fn held(quiet: Duration) -> bool {
    HOLDS.load(Ordering::SeqCst) > 0
        || LAST_HOLD.lock().map_or(true, |last| last.is_some_and(|t| t.elapsed() < quiet))
}

fn in_session(state: &AppState) -> bool {
    HOLDS.load(Ordering::SeqCst) > 0
        || SUPPORT.load(Ordering::SeqCst)
        || voice::active()
        || state.sharing.busy()
        || !matches!(moonlight::active_host(state), Ok(None))
        || win::others_running()
}

// ---------------------------------------------------------------------------
// Finding, fetching and checking a release
// ---------------------------------------------------------------------------

fn decode(text: &str) -> Result<String, String> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(text.trim())
        .map_err(|_| "Unreadable update signature.")?;
    String::from_utf8(bytes).map_err(|_| "Unreadable update signature.".into())
}

fn newer(manifest: Manifest, current: &Version) -> Option<(Version, Asset)> {
    let version = Version::parse(&manifest.version).ok()?;
    let asset = manifest.platforms.get(PLATFORM)?.clone();
    (version > *current).then_some((version, asset))
}

/// The signed comment names the version. An old, genuinely signed setup file
/// cannot be passed off as a new one by editing the manifest.
fn verify(path: &Path, version: &Version, signature: &str, key: &str) -> Result<(), String> {
    const BAD: &str = "The update is not signed by NodeDesk.";
    let key = PublicKey::decode(&decode(key)?).map_err(|_| BAD)?;
    let signature = Signature::decode(&decode(signature)?).map_err(|_| BAD)?;
    let name = format!("file:NodeDesk-{version}.exe");
    if !signature.trusted_comment().split('\t').any(|part| part == name) {
        return Err(BAD.into());
    }
    let mut check = key.verify_stream(&signature).map_err(|_| BAD)?;
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let mut buffer = vec![0; 1 << 20];
    loop {
        let n = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 { break; }
        check.update(&buffer[..n]);
    }
    check.finalize().map_err(|_| BAD.into())
}

async fn verified(path: &Path, version: &Version, signature: &str, key: &'static str) -> Result<(), String> {
    let (path, version, signature) = (path.to_owned(), version.clone(), signature.to_owned());
    tokio::task::spawn_blocking(move || verify(&path, &version, &signature, key))
        .await.map_err(|e| e.to_string())?
}

/// Downloads to `path`, continuing where an earlier attempt stopped.
async fn fetch(http: &reqwest::Client, url: &str, path: &Path, progress: impl Fn(u8)) -> Result<(), String> {
    let have = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let mut request = http.get(url);
    if have > 0 {
        request = request.header(reqwest::header::RANGE, format!("bytes={have}-"));
    }
    let mut response = tokio::time::timeout(STALLED, request.send()).await
        .map_err(|_| "The update server did not respond.")?.map_err(|e| e.to_string())?;
    if response.status() == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
        // Everything is here already. The signature check decides if it is right.
        return Ok(());
    }
    let resumed = response.status() == reqwest::StatusCode::PARTIAL_CONTENT;
    if !response.status().is_success() {
        return Err(format!("The update server answered {}.", response.status()));
    }
    let mut done = if resumed { have } else { 0 };
    let total = done + response.content_length().unwrap_or(0);
    let mut file = OpenOptions::new().create(true).write(true).append(resumed).truncate(!resumed)
        .open(path).map_err(|e| e.to_string())?;
    while let Some(chunk) = tokio::time::timeout(STALLED, response.chunk()).await
        .map_err(|_| "The update download stalled.")?.map_err(|e| e.to_string())?
    {
        file.write_all(&chunk).map_err(|e| e.to_string())?;
        done += chunk.len() as u64;
        progress((done * 100 / total.max(done).max(1)) as u8);
    }
    file.sync_all().map_err(|e| e.to_string())
}

fn attempts(dir: &Path, version: &Version) -> u32 {
    fs::read_to_string(dir.join(format!("{version}.tries"))).ok()
        .and_then(|n| n.trim().parse().ok()).unwrap_or(0)
}

/// Removes setup files of every version except the one being prepared.
fn tidy(dir: &Path, keep: Option<&Version>) {
    let keep = keep.map(|v| [format!("{v}.exe"), format!("{v}.part"), format!("{v}.tries")]);
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        if !keep.iter().flatten().any(|k| name == k.as_str()) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Everything up to, but not including, running the setup file.
async fn prepare(
    http: &reqwest::Client, updater: &Updater, dir: &Path,
    manifest: &str, current: &Version, key: &'static str,
) -> Result<(), String> {
    let manifest: Manifest = http.get(manifest).timeout(STALLED).send().await
        .and_then(|r| r.error_for_status()).map_err(|e| e.to_string())?
        .json().await.map_err(|e| e.to_string())?;
    let Some((version, asset)) = newer(manifest, current) else {
        tidy(dir, None);
        return Ok(());
    };
    if updater.ready().is_some_and(|r| r.version == version) { return Ok(()); }
    tidy(dir, Some(&version));
    if attempts(dir, &version) >= MAX_ATTEMPTS {
        updater.show("failed", &version, 0);
        return Ok(());
    }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{version}.exe"));
    if verified(&path, &version, &asset.signature, key).await.is_err() {
        let part = dir.join(format!("{version}.part"));
        updater.show("downloading", &version, 0);
        let result = async {
            fetch(http, &asset.url, &part, |percent| updater.show("downloading", &version, percent)).await?;
            let checked = verified(&part, &version, &asset.signature, key).await;
            if checked.is_err() { let _ = fs::remove_file(&part); }
            checked?;
            fs::rename(&part, &path).map_err(|e| e.to_string())
        }.await;
        if result.is_err() {
            // Offer the version that is already here, if there is one.
            match updater.ready() {
                Some(old) if old.path.is_file() => updater.show("ready", &old.version, 100),
                _ => *updater.status.lock().map_err(|e| e.to_string())? = Status::default(),
            }
            return result;
        }
    }
    updater.show("ready", &version, 100);
    *updater.ready.lock().map_err(|e| e.to_string())? =
        Some(Ready { version, signature: asset.signature, path });
    Ok(())
}

// ---------------------------------------------------------------------------
// Installing
// ---------------------------------------------------------------------------

/// Starts the setup file. The caller closes NodeDesk right after.
fn launch(updater: &Updater, reopen: bool) -> Result<(), String> {
    let ready = updater.ready.lock().map_err(|e| e.to_string())?.take()
        .ok_or("There is no update to install.")?;
    let run = || {
        // Check again. The file may have been waiting on disk for days.
        verify(&ready.path, &ready.version, &ready.signature, KEY)?;
        let dir = ready.path.parent().ok_or("Missing update folder.")?;
        let tries = attempts(dir, &ready.version) + 1;
        fs::write(dir.join(format!("{}.tries", ready.version)), tries.to_string()).map_err(|e| e.to_string())?;
        let mut setup = Command::new(&ready.path);
        setup.args(["/UPDATE", "/S"]);
        if reopen { setup.arg("/R"); }
        setup.spawn().map(|_| ()).map_err(|e| format!("Could not start the update: {e}"))
    };
    let result = run();
    if result.is_err() {
        if let Ok(mut status) = updater.status.lock() { *status = Status::default(); }
    }
    result
}

fn enabled() -> bool {
    !KEY.trim().is_empty() && win::installed()
}

pub fn start(app: AppHandle) {
    if !enabled() { return; }
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let dir = state.config_dir.join("updates");
        let Ok(current) = Version::parse(env!("CARGO_PKG_VERSION")) else { return };
        loop {
            let wait = match prepare(&state.http, &state.updater, &dir, MANIFEST, &current, KEY).await {
                Ok(()) => CHECK_EVERY,
                Err(_) => RETRY_AFTER,
            };
            let next = Instant::now() + wait;
            while Instant::now() < next {
                tokio::time::sleep(TICK).await;
                if state.updater.ready().is_some() && win::idle() >= QUIET && !held(QUIET)
                    && !in_session(&state) && launch(&state.updater, true).is_ok()
                {
                    app.exit(0);
                    return;
                }
            }
        }
    });
}

/// NodeDesk was closed. The best moment to replace it, unless Windows is
/// shutting down and would cut the installation short.
pub fn on_exit(app: &AppHandle) {
    let updater = &app.state::<AppState>().updater;
    if updater.ready().is_some() && !win::shutting_down() && !win::others_running() {
        let _ = launch(updater, false);
    }
}

#[tauri::command]
pub fn update_status(state: State<'_, AppState>) -> Status {
    state.updater.status.lock().map(|s| s.clone()).unwrap_or_default()
}

#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    if in_session(&state) { return Err(BUSY.into()); }
    launch(&state.updater, true)?;
    app.exit(0);
    Ok(())
}

/// Internet support runs in the window, so the window reports it.
#[tauri::command]
pub fn support_active(active: bool) {
    SUPPORT.store(active, Ordering::SeqCst);
}

#[cfg(windows)]
mod win {
    use std::time::Duration;
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN};

    /// Only a copy placed by the setup file can be replaced by one.
    pub fn installed() -> bool {
        std::env::current_exe().is_ok_and(|exe| exe.with_file_name("uninstall.exe").is_file())
    }

    /// Time since the last key press or mouse movement, remote input included.
    pub fn idle() -> Duration {
        let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        // SAFETY: last is writable and cbSize matches it. GetTickCount has no arguments.
        let (ok, now) = unsafe { (GetLastInputInfo(&mut last), GetTickCount()) };
        if ok == 0 { return Duration::ZERO; }
        Duration::from_millis(now.wrapping_sub(last.dwTime).into())
    }

    pub fn shutting_down() -> bool {
        // SAFETY: GetSystemMetrics accepts a scalar metric index.
        unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
    }

    /// The viewer, the voice helper or a second NodeDesk would lock files that
    /// the setup file has to replace.
    pub fn others_running() -> bool {
        let Some(folder) = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.to_owned())) else {
            return true;
        };
        let mut system = System::new();
        system.refresh_processes_specifics(ProcessesToUpdate::All, true,
            ProcessRefreshKind::new().with_exe(UpdateKind::Always));
        system.processes().iter().any(|(pid, process)| {
            pid.as_u32() != std::process::id() && process.exe().is_some_and(|exe| exe.starts_with(&folder))
        })
    }
}

#[cfg(not(windows))]
mod win {
    use std::time::Duration;
    pub fn installed() -> bool { false }
    pub fn idle() -> Duration { Duration::ZERO }
    pub fn shutting_down() -> bool { false }
    pub fn others_running() -> bool { false }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::State as Shared;
    use axum::http::{header, HeaderMap, StatusCode};
    use axum::response::IntoResponse;
    use axum::routing::get;
    use std::sync::Arc;

    // Made with `tauri signer` from a throwaway key, for a file called
    // NodeDesk-9.9.9.exe with the content below.
    const SETUP: &[u8] = b"test installer";
    const TEST_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDI1OEUzMkI4NzBEMDFCOTYKUldTV0c5Qnd1REtPSlVLb0Q4UVErbmpoSjBXNGlJWjkrN25wNTY3MmREN28rQjZBelZJVTdLWEcK";
    const SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTV0c5Qnd1REtPSmF0a2U5T0lha2tzbnphY2h2ZGRZMEZpRUt2UWlJMEluTVU1cmUrK1JTN1RvR2s5MzRMM0dVdGQ5UmFtYlFyY0dTeTRwVFBsOE14VXp0UG9iTG1jWXdNPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MDQ5NzY1CWZpbGU6Tm9kZURlc2stOS45LjkuZXhlCkVZdmhYVU1IUTJEbHhFcTZOMUF4MHRHRUxpK1pUejZNQXVZbldOZGl3SzdqNXFEangzUUYxa3lQVlhpVXExUDlRSERnbm5vRzl4OHJWTzdUU21WRkR3PT0K";

    fn version(text: &str) -> Version { Version::parse(text).unwrap() }

    fn folder() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nodedesk-update-{}", crate::state::random_code(12)));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn manifest(offered: &str, url: &str) -> serde_json::Value {
        serde_json::json!({ "version": offered, "platforms": { PLATFORM: { "url": url, "signature": SIGNATURE } } })
    }

    struct Server { offered: String, body: Vec<u8>, ranges: Mutex<Vec<String>> }

    /// Serves a manifest and a setup file, like GitHub does.
    async fn serve(offered: &str, body: &[u8]) -> (String, Arc<Server>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let shared = Arc::new(Server { offered: offered.into(), body: body.into(), ranges: Mutex::default() });
        let url = format!("{base}/setup");
        let router = axum::Router::new()
            .route("/latest.json", get(move |Shared(s): Shared<Arc<Server>>| async move {
                axum::Json(manifest(&s.offered, &url))
            }))
            .route("/setup", get(|Shared(s): Shared<Arc<Server>>, headers: HeaderMap| async move {
                let range = headers.get(header::RANGE).map(|r| r.to_str().unwrap().to_owned()).unwrap_or_default();
                s.ranges.lock().unwrap().push(range.clone());
                match range.strip_prefix("bytes=").map(|r| r.trim_end_matches('-').parse::<usize>().unwrap()) {
                    None => s.body.clone().into_response(),
                    Some(from) if from < s.body.len() =>
                        (StatusCode::PARTIAL_CONTENT, s.body[from..].to_vec()).into_response(),
                    Some(_) => StatusCode::RANGE_NOT_SATISFIABLE.into_response(),
                }
            }))
            .with_state(shared.clone());
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        (format!("{base}/latest.json"), shared)
    }

    async fn run(dir: &Path, manifest: &str, updater: &Updater) -> Result<(), String> {
        prepare(&reqwest::Client::new(), updater, dir, manifest, &version("1.9.0-preview.1"), TEST_KEY).await
    }

    #[test]
    fn only_newer_versions_for_this_platform_count() {
        let offer = |offered: &str, current: &str| {
            newer(serde_json::from_value(manifest(offered, "")).unwrap(), &version(current)).is_some()
        };
        assert!(offer("1.9.0-preview.2", "1.9.0-preview.1"));
        assert!(offer("1.9.0-preview.10", "1.9.0-preview.9"));
        assert!(offer("1.9.0", "1.9.0-preview.9"));
        assert!(offer("2.0.0-preview.1", "1.9.0"));
        assert!(!offer("1.9.0-preview.1", "1.9.0-preview.1"));
        assert!(!offer("1.3.0", "1.9.0-preview.1"));
        assert!(!offer("../../evil", "1.9.0-preview.1"));
        let other = serde_json::json!({ "version": "9.0.0", "platforms": {} });
        assert!(newer(serde_json::from_value(other).unwrap(), &version("1.0.0")).is_none());
    }

    #[test]
    fn accepts_only_the_signed_file_under_its_own_version() {
        let dir = folder();
        let path = dir.join("setup");
        fs::write(&path, SETUP).unwrap();
        verify(&path, &version("9.9.9"), SIGNATURE, TEST_KEY).unwrap();
        // A real but old release, announced as something newer.
        assert!(verify(&path, &version("10.0.0"), SIGNATURE, TEST_KEY).is_err());
        assert!(verify(&path, &version("9.9.9"), "", TEST_KEY).is_err());
        assert!(verify(&path, &version("9.9.9"), SIGNATURE, "").is_err());
        fs::write(&path, b"test installeR").unwrap();
        assert!(verify(&path, &version("9.9.9"), SIGNATURE, TEST_KEY).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn downloads_a_release_once_and_removes_older_ones() {
        let (dir, updater) = (folder(), Updater::default());
        fs::write(dir.join("1.9.0-preview.1.exe"), "old").unwrap();
        let (url, server) = serve("9.9.9", SETUP).await;
        run(&dir, &url, &updater).await.unwrap();
        run(&dir, &url, &updater).await.unwrap();
        // After a restart of NodeDesk the file on disk is enough.
        let restarted = Updater::default();
        run(&dir, &url, &restarted).await.unwrap();
        assert_eq!(server.ranges.lock().unwrap().len(), 1);
        let ready = restarted.ready().unwrap();
        assert_eq!(fs::read(&ready.path).unwrap(), SETUP);
        assert_eq!(restarted.status.lock().unwrap().phase, "ready");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn continues_an_interrupted_download() {
        let (dir, updater) = (folder(), Updater::default());
        fs::write(dir.join("9.9.9.part"), &SETUP[..5]).unwrap();
        let (url, server) = serve("9.9.9", SETUP).await;
        run(&dir, &url, &updater).await.unwrap();
        assert_eq!(*server.ranges.lock().unwrap(), ["bytes=5-"]);
        assert_eq!(fs::read(updater.ready().unwrap().path).unwrap(), SETUP);
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn never_offers_a_tampered_file_and_starts_over() {
        let (dir, updater) = (folder(), Updater::default());
        let (url, _) = serve("9.9.9", b"evil installer").await;
        assert!(run(&dir, &url, &updater).await.is_err());
        assert!(updater.ready().is_none());
        assert_eq!(updater.status.lock().unwrap().phase, "");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn stops_after_repeated_failed_installations() {
        let (dir, updater) = (folder(), Updater::default());
        fs::write(dir.join("9.9.9.tries"), MAX_ATTEMPTS.to_string()).unwrap();
        let (url, server) = serve("9.9.9", SETUP).await;
        run(&dir, &url, &updater).await.unwrap();
        assert!(updater.ready().is_none());
        assert_eq!(updater.status.lock().unwrap().phase, "failed");
        assert!(server.ranges.lock().unwrap().is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn transfers_keep_updates_away_for_a_while() {
        let hold = hold();
        assert!(held(Duration::ZERO));
        drop(hold);
        assert!(held(Duration::from_secs(60)));
    }

    #[test]
    fn the_committed_key_is_empty_or_valid() {
        if !KEY.trim().is_empty() {
            PublicKey::decode(&decode(KEY).unwrap()).unwrap();
        }
    }
}
