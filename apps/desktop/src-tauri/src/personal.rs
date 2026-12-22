//! Personal, owner-approved Windows desktops. Identity and private routing are
//! provided by Tailscale. The actual trust decision is Moonlight/Sunshine pairing.
//! No NodeDesk file, command, discovery or power listener is started here.
use crate::{moonlight, state::AppState, sunshine};
use serde::Serialize;
use serde_json::Value;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

#[derive(Serialize, Default, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    id: String,
    name: String,
    address: String,
    online: bool,
    paired: bool,
}

#[derive(Serialize, Default, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    state: String,
    email: String,
    local_id: String,
    devices: Vec<Device>,
    managed_host: bool,
    hosting: bool,
    running: bool,
    keep_awake: bool,
    active: Option<String>,
}

fn field<'a>(obj: &'a Value, key: &str) -> &'a str {
    obj[key].as_str().unwrap_or_default()
}

fn owned(node: &Value, owner: u64) -> bool {
    owner > 0 && node["UserID"].as_u64() == Some(owner)
        && !field(node, "ID").is_empty()
        && node["ShareeNode"] != true && node["Expired"] != true
        && node["AltSharerUserID"].as_u64().unwrap_or_default() == 0
        && (node["Tags"].is_null() || node["Tags"].as_array().is_some_and(Vec::is_empty))
}

fn private_ip(peer: &Value) -> Option<Ipv4Addr> {
    peer["TailscaleIPs"].as_array()?.iter().filter_map(|v| v.as_str()?.parse::<Ipv4Addr>().ok())
        .find(|ip| { let [a,b,_,_] = ip.octets(); a == 100 && (64..128).contains(&b) })
}

fn parse(status: &Value) -> Account {
    let mut out = Account { state: field(status,"BackendState").to_string(), ..Default::default() };
    if out.state != "Running" { return out; }
    let me = &status["Self"];
    let owner = me["UserID"].as_u64().unwrap_or_default();
    if !owned(me, owner) || private_ip(me).is_none() {
        out.state = "NotPersonal".into();
        return out;
    }
    out.local_id = field(me,"ID").to_string();
    out.email = field(&status["User"][owner.to_string()], "LoginName").to_string();
    if out.email.is_empty() {
        out.state = "NotPersonal".into();
        return out;
    }
    if let Some(peers) = status["Peer"].as_object() {
        for p in peers.values() {
            let id = field(p,"ID");
            if !owned(p,owner) || id == out.local_id || !field(p,"OS").eq_ignore_ascii_case("windows") {
                continue;
            }
            let Some(ip) = private_ip(p) else { continue };
            let name = field(p,"HostName").trim();
            out.devices.push(Device {
                id: id.into(), name: if name.is_empty() { ip.to_string() } else { name.into() },
                address: ip.to_string(), online: p["Online"] == true, paired:false,
            });
        }
    }
    out.devices.sort_by_key(|p| (!p.online, p.name.to_lowercase()));
    out
}

fn exe() -> Option<PathBuf> {
    if !cfg!(windows) { return None; }
    let p = PathBuf::from(std::env::var_os("ProgramFiles")?).join("Tailscale").join("tailscale.exe");
    p.is_file().then_some(p)
}
fn cli() -> Result<Command,String> {
    let mut cmd = Command::new(exe().ok_or("The private connection component is missing.")?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.stdin(Stdio::null()).stderr(Stdio::null());
    Ok(cmd)
}

// Bound every background poll and drain stdout concurrently for large device lists.
fn query(args: &[&str]) -> Result<Vec<u8>,String> {
    use std::io::Read;
    let mut child = cli()?.args(args).stdout(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    let stdout = child.stdout.take().ok_or("Cannot read Tailscale status.")?;
    let reader = std::thread::spawn(move || {
        let mut buf = vec![];
        stdout.take(8 * 1024 * 1024).read_to_end(&mut buf).map(|_|buf)
    });
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            if !status.success() && args.first() != Some(&"status") {
                return Err("Tailscale declined this change. Check the Tailscale tray menu and your account permissions.".into());
            }
            return reader.join().map_err(|_| "Cannot read Tailscale.")?.map_err(|e| e.to_string());
        }
        if start.elapsed() > Duration::from_secs(8) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Tailscale did not respond. Check its Windows service.".into());
        }
        std::thread::sleep(Duration::from_millis(60));
    }
}

fn read_account() -> Result<Account,String> {
    if exe().is_none() {
        return Ok(Account {state:"Missing".into(), ..Default::default()});
    }
    let bytes = query(&["status","--json"])?;
    let status = serde_json::from_slice(&bytes)
        .map_err(|_| "Waiting for the Tailscale service. Check its tray icon if this continues.")?;
    Ok(parse(&status))
}

async fn fresh() -> Result<Account,String> {
    tauri::async_runtime::spawn_blocking(read_account).await.map_err(|e| e.to_string())?
}

fn login_url(url: &str) -> bool {
    url.strip_prefix("https://login.tailscale.com/a/").is_some_and(|id| {
        (8..=256).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    })
}

fn open_browser(url: &str) -> Result<(),String> {
    if !login_url(url) && url != "https://login.tailscale.com/admin/machines" && url != "https://tailscale.com/terms" {
        return Err("Unexpected sign-in location. Use the Tailscale tray icon to sign in.".into());
    }
    let root = PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows required.")?);
    Command::new(root.join("explorer.exe")).arg(url).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn account_page(terms:bool) -> Result<(),String> {
    open_browser(if terms { "https://tailscale.com/terms" } else { "https://login.tailscale.com/admin/machines" })
}

fn sign_in() -> Result<(),String> {
    if read_account()?.state == "Running" { return Ok(()); }
    let mut child = cli()?.args(["up","--json","--timeout=150s"])
        .stdout(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    let output = child.stdout.take().ok_or("No sign-in response.")?;
    let mut opened = false;
    for item in serde_json::Deserializer::from_reader(std::io::BufReader::new(output)).into_iter::<Value>() {
        let Ok(json) = item else { break };
        if let Some(url) = json["AuthURL"].as_str().filter(|s| !s.is_empty()) {
            if !opened {
                if let Err(e) = open_browser(url) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(e);
                }
                opened = true;
            }
        }
    }
    let _ = child.wait();
    if read_account()?.state != "Running" {
        return Err("Sign-in was not completed. Open Tailscale from the Windows tray, finish sign-in and retry.".into());
    }
    Ok(())
}

#[cfg(windows)]
async fn install() -> Result<(), String> {
    use std::io::Write;
    use sha2::{Sha256,Digest};
    // Download directly from the vendor on consent. No third-party MSI mirror.
    const DIGEST:&str = "9b7bef47bc3b6eb717118fc591413321eb0737c59b801c5347ec71dd25cab38b";
    let client = reqwest::Client::builder().https_only(true).timeout(Duration::from_secs(180))
        .build().map_err(|e| e.to_string())?;
    let mut response = client.get("https://pkgs.tailscale.com/stable/tailscale-setup-1.106.6-amd64.msi")
        .send().await.and_then(reqwest::Response::error_for_status)
        .map_err(|_| "Cannot download Tailscale. Check your connection and try again.")?;
    let dir = std::env::temp_dir().join(format!("NodeDesk-{}", crate::state::random_code(24)));
    std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("Tailscale.msi");
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(self.0.join("Tailscale.msi"));
            let _ = std::fs::remove_dir(&self.0);
        }
    }
    let _cleanup = Cleanup(dir);
    let mut file = std::fs::OpenOptions::new().create_new(true).write(true).open(&path).map_err(|e| e.to_string())?;
    let mut size = 0;
    let mut hash = Sha256::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| "Tailscale download interrupted.")? {
        size += chunk.len();
        if size > 200_000_000 { return Err("Unexpected download size.".into()); }
        hash.update(&chunk);
        file.write_all(&chunk).map_err(|e| e.to_string())?;
    }
    drop(file);
    if crate::auth::hex(&hash.finalize()) != DIGEST { return Err("Tailscale download failed integrity verification.".into()); }
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = _cleanup;
        sunshine::install_verified(&path,DIGEST,true)
    }).await.map_err(|e| e.to_string())??;
    for _ in 0..25 {
        if exe().is_some() && read_account().is_ok() {return Ok(());}
        tokio::time::sleep(Duration::from_millis(600)).await;
    }
    Err("Open Tailscale from Start, then retry sign-in.".into())
}

#[tauri::command]
pub async fn personal_login(state:tauri::State<'_,AppState>, allow_install:bool) -> Result<(),String> {
    let _lock = state.moonlight_setup.try_lock().map_err(|_| "Another setup is in progress.")?;
    if exe().is_none() {
        if !allow_install {return Err("Please confirm Tailscale installation first.".into());}
        #[cfg(windows)]
        install().await?;
        #[cfg(not(windows))]
        return Err("Personal mode requires Windows.".into());
    }
    tauri::async_runtime::spawn_blocking(sign_in).await.map_err(|e| e.to_string())?
}

fn key(local: &str, peer: &Device) -> String {
    format!("{}:{}:{}", local, peer.id, peer.address)
}

impl Account {
    fn require_login(&self) -> Result<(), String> {
        if self.state != "Running" || self.local_id.is_empty() {
            return Err("Sign in to your personal Tailscale account first.".into());
        }
        Ok(())
    }

    fn target(&self, id: &str) -> Result<&Device, String> {
        self.require_login()?;
        self.devices.iter().find(|p| p.id == id && p.online)
            .ok_or_else(|| "That PC is offline or no longer on your account. Refresh and try again.".into())
    }
}

fn verify_host(account: &Account, state: &AppState) -> Result<(), String> {
    account.require_login()?;
    if state.settings.read().map_err(|e| e.to_string())?.personal_host != account.local_id {
        return Err("First allow access on this PC with your current account.".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn personal_status(state: tauri::State<'_, AppState>) -> Result<Account, String> {
    let mut a = fresh().await?;
    let settings = state.settings.read().map_err(|e| e.to_string())?.clone();
    a.hosting = !a.local_id.is_empty() && settings.personal_host == a.local_id && a.state == "Running";
    a.keep_awake = settings.auto_headless;
    for device in &mut a.devices {
        device.paired = settings.personal_devices.contains(&key(&a.local_id, device));
    }
    a.active = moonlight::active_host(&state)?;
    // Preserve the ability to revoke previously granted access even when logged out.
    a.managed_host = !settings.personal_host.is_empty() && sunshine::has_credentials();
    if a.hosting {
        a.running = tauri::async_runtime::spawn_blocking(sunshine::service_running)
            .await.map_err(|e| e.to_string())?;
    }
    Ok(a)
}

#[tauri::command]
pub async fn personal_enable(app: AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _lock = state.moonlight_setup.try_lock().map_err(|_| "Setup is busy.")?;
    let account = fresh().await?;
    account.require_login()?;
    crate::bootstrap_host(app.clone()).await?;
    let after = fresh().await?;
    after.require_login()?;
    if account.local_id != after.local_id { return Err("Your account changed during setup.".into()); }
    state.settings.write().map_err(|e| e.to_string())?.personal_host = account.local_id;
    state.save_settings();
    Ok(())
}

#[tauri::command]
pub async fn personal_power(state: tauri::State<'_, AppState>, enabled: bool) -> Result<(), String> {
    verify_host(&fresh().await?, &state)?;
    state.settings.write().map_err(|e| e.to_string())?.auto_headless = enabled;
    state.save_settings();
    Ok(())
}

#[tauri::command]
pub async fn personal_unattended(state: tauri::State<'_, AppState>, enabled: bool) -> Result<(), String> {
    if enabled { verify_host(&fresh().await?, &state)?; }
    let flag = if enabled { "--unattended=true" } else { "--unattended=false" };
    tauri::async_runtime::spawn_blocking(move || query(&["set", flag]))
        .await.map_err(|e| e.to_string())??;
    Ok(())
}

#[tauri::command]
pub async fn personal_approve(state: tauri::State<'_, AppState>, pin: String) -> Result<(), String> {
    if pin.len() != 4 || !pin.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Enter the four digits shown on your other PC.".into());
    }
    let _lock = state.moonlight_setup.try_lock().map_err(|_| "Another request is being processed.")?;
    let account = fresh().await?;
    verify_host(&account, &state)?;
    let peers: Vec<_> = account.devices.iter().filter(|d| d.online).map(|d| d.address.as_str()).collect();
    sunshine::approve_checked(&state.http_local, &pin, Some(&peers)).await
}

#[tauri::command]
pub async fn personal_revoke(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let _lock = state.moonlight_setup.try_lock().map_err(|_| "Wait for the current request to finish.")?;
    if state.settings.read().map_err(|e| e.to_string())?.personal_host.is_empty() {
        return Err("No personal host is configured.".into());
    }
    sunshine::revoke_all(&state.http_local).await?;
    state.settings.write().map_err(|e| e.to_string())?.personal_host.clear();
    state.save_settings();
    Ok(())
}

#[tauri::command]
pub async fn personal_pair(app: AppHandle, id: String) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _lock = state.moonlight_setup.try_lock().map_err(|_| "Another setup is in progress.")?;
    let exe = moonlight::ensure_available(&state.http, &state.config_dir).await?;
    let before = fresh().await?;
    let target = before.target(&id)?;
    let bookmark = key(&before.local_id, target);
    moonlight::pair(app.clone(), exe, target.address.clone()).await?;
    let after = fresh().await?;
    if bookmark != key(&after.local_id, after.target(&id)?) {
        return Err("The PC changed during pairing. Check your account and try again.".into());
    }
    {
        let mut settings = state.settings.write().map_err(|e| e.to_string())?;
        if !settings.personal_devices.contains(&bookmark) { settings.personal_devices.push(bookmark); }
    }
    state.save_settings();
    Ok(())
}

#[tauri::command]
pub async fn personal_connect(app: AppHandle, id: String) -> Result<(), String> {
    let state = app.state::<AppState>();
    let account = fresh().await?;
    let target = account.target(&id)?;
    let bookmark = key(&account.local_id, target);
    if !state.settings.read().map_err(|e| e.to_string())?.personal_devices.contains(&bookmark) {
        return Err("Pair this computer before connecting.".into());
    }
    crate::connect_computer(app.clone(), target.address.clone()).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn status() -> Value {
        json!({"BackendState":"Running",
            "Self":{"ID":"mine","UserID":42,"TailscaleIPs":["100.82.1.1"]},
            "User":{"42":{"LoginName":"me@example.com"}},
            "Peer":{"a":{"ID":"laptop","UserID":42,"OS":"windows","HostName":"Bedroom",
                "Online":true,"TailscaleIPs":["fd7a:115c:a1e0::2","100.82.1.2"]}}})
    }

    #[test]
    fn personal_devices_are_bound_to_local_id_remote_id_and_ip() {
        let a = parse(&status());
        assert_eq!(a.email, "me@example.com");
        let pc = a.target("laptop").unwrap();
        assert_eq!(pc.address, "100.82.1.2");
        assert!(!pc.paired);
        assert_ne!(key(&a.local_id,pc), key("other",pc));
        assert!(a.target("100.82.1.2").is_err());
        let mut changed = status();
        changed["Peer"]["a"]["TailscaleIPs"] = json!(["100.82.1.3"]);
        let b = parse(&changed);
        assert_ne!(key(&a.local_id,pc), key(&b.local_id,b.target("laptop").unwrap()));
    }

    #[test]
    fn rejects_foreign_shared_expired_tagged_and_non_windows_nodes() {
        for (k,v) in [("ID",json!("mine")),("OS",json!("linux")),("UserID",json!(43)),
            ("Tags",json!(["tag:server"])),("ShareeNode",json!(true)),("AltSharerUserID",json!(7)),
            ("Expired",json!(true)),("TailscaleIPs",json!(["192.168.1.1","100.128.0.1","100.63.1.2"]))] {
            let mut s = status();
            s["Peer"]["a"][k] = v;
            assert!(parse(&s).devices.is_empty(), "unexpected access via {k}");
        }
    }

    #[test]
    fn offline_and_logged_out_cannot_connect() {
        let mut s = status();
        s["Peer"]["a"]["Online"] = json!(false);
        assert_eq!(parse(&s).devices.len(),1);
        assert!(parse(&s).target("laptop").is_err());
        s["BackendState"] = json!("Stopped");
        assert!(parse(&s).devices.is_empty());
        assert!(parse(&s).require_login().is_err());
    }

    #[test]
    fn browser_only_accepts_expected_login_path() {
        assert!(login_url("https://login.tailscale.com/a/0123456789"));
        for url in ["file:///test", "https://login.tailscale.com.example.org/a/12345678",
            "https://login.tailscale.com/a/12345678?q=foo", "https://login.tailscale.com/a/../admin"] {
            assert!(!login_url(url));
        }
    }
}

#[cfg(all(windows,test))]
mod disposable_windows {
    use super::*;
    fn check_environment() {
        assert_eq!(std::env::var("GITHUB_ACTIONS").as_deref(),Ok("true"));
        assert_eq!(std::env::var("RUNNER_ENVIRONMENT").as_deref(),Ok("github-hosted"));
    }

    #[tokio::test]
    #[ignore = "only run on a fresh, disposable GitHub-hosted Windows runner"]
    async fn install_private_network_and_validate_sign_in_prompt() {
        check_environment();
        assert!(exe().is_none());
        install().await.unwrap();
        assert_eq!(read_account().unwrap().state,"NeedsLogin");
        // Do not follow, log or share the transient sign-in link.
        let out = cli().unwrap().args(["up","--json","--timeout=10s"]).output().unwrap();
        let mut status = serde_json::Deserializer::from_slice(&out.stdout).into_iter::<Value>();
        let event = status.next().expect("missing login event").expect("invalid login event");
        assert!(login_url(field(&event, "AuthURL")), "unexpected sign-in response");
        assert!(read_account().unwrap().devices.is_empty());
    }

    #[tokio::test]
    #[ignore = "only run on a fresh, disposable GitHub-hosted Windows runner"]
    async fn initialize_host_and_check_local_management() {
        check_environment();
        assert!(!sunshine::is_installed());
        let source = PathBuf::from(std::env::var_os("RUNNER_TEMP").unwrap()).join("nd-test-payload");
        let payload = std::env::current_exe().unwrap().with_file_name("payload");
        eprintln!("Test assets in {:?} adjacent to the test binary",payload);
        std::fs::create_dir_all(&payload).unwrap();
        std::fs::copy(source.join("Sunshine.msi"), payload.join("Sunshine.msi")).unwrap();
        std::fs::rename(source.join("Moonlight"), payload.join("Moonlight")).unwrap();
        let state = AppState::new(std::env::temp_dir().join("nodedesk-test"));
        sunshine::ensure_installed(&state.http).await.unwrap();
        sunshine::start_service().unwrap();
        assert!(sunshine::service_running());
        sunshine::initialize_windows_api(&state.http_local).await.unwrap();
        assert!(sunshine::has_credentials());
        sunshine::initialize_windows_api(&state.http_local).await.unwrap();
        let result = sunshine::approve_checked(&state.http_local,"1234",Some(&[])).await;
        let message = result.unwrap_err();
        assert!(message.starts_with("No pending request"), "{}", message);
        // Run both unmodified apps on the disposable host. Never route the
        // test outside loopback or accept a PIN request from the network.
        let exe = crate::moonlight::moonlight_exe(&state.config_dir).expect("Missing Moonlight");
        use rand::Rng;
        let pin = format!("{:04}", rand::rngs::OsRng.gen_range(0..10000));
        let mut pairing = Command::new(&exe).args(["pair","127.0.0.1","--pin",&pin])
            .stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let deadline = Instant::now() + Duration::from_secs(35);
        loop {
            let result = sunshine::approve_checked(&state.http_local, &pin, Some(&["127.0.0.1"])).await;
            match result {
                Ok(_) => break,
                Err(e) if e.starts_with("No pending request") && Instant::now() < deadline => {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
                Err(e) => panic!("Loopback pairing failed: {e}. Client status {:?}",pairing.try_wait()),
            }
        }
        tokio::time::sleep(Duration::from_secs(4)).await;
        let _ = pairing.kill();
        let _ = pairing.wait();
        let list = |exe: &PathBuf| {
            let mut command = Command::new(exe);
            command.args(["list","127.0.0.1"]).stdout(Stdio::null()).stderr(Stdio::null());
            let mut child = command.spawn().unwrap();
            for _ in 0..40 { if let Some(outcome) = child.try_wait().unwrap() {return outcome.success();} std::thread::sleep(Duration::from_millis(500)); }
            let _ = child.kill();
            panic!("Moonlight list did not exit");
        };
        assert!(list(&exe), "Moonlight could not verify saved pairing");
        eprintln!("Moonlight verified the pairing via its app list");
        // Verify launch and reconnection on the disposable interactive desktop.
        // No video, input, login URLs or raw service logs leave this machine.
        let log = PathBuf::from(std::env::var_os("ProgramFiles").unwrap())
            .join("Sunshine").join("config").join("sunshine.log");
        let settings = crate::state::Settings::default();
        let mut connected = 0;
        for attempt in 1..=2 {
            let prior = std::fs::read_to_string(&log).unwrap_or_default().matches("CLIENT CONNECTED").count();
            moonlight::start_stream(&state, exe.clone(), &settings, "127.0.0.1").unwrap();
            let mut busy = false;
            let mut joined = false;
            for _ in 0..30 {
                tokio::time::sleep(Duration::from_secs(1)).await;
                if moonlight::active_host(&state).unwrap().is_none() { break; }
                if let Ok(reply) = state.http_local.get("http://127.0.0.1:47989/serverinfo")
                    .timeout(Duration::from_secs(2)).send().await {
                    busy |= reply.text().await.unwrap_or_default().contains("SUNSHINE_SERVER_BUSY");
                }
                let data = std::fs::read_to_string(&log).unwrap_or_default();
                joined |= data.matches("CLIENT CONNECTED").count() > prior;
                if joined && busy { break; }
            }
            let lines = std::fs::read_to_string(&log).unwrap_or_default();
            eprintln!("Session {attempt}: busy {busy}, joined {joined}, log visible {}, encoder available {}",
                !lines.is_empty(), lines.contains("Found H.264 encoder"));
            if joined {
                tokio::time::sleep(Duration::from_secs(5)).await;
                if moonlight::active_host(&state).unwrap().is_some() {connected+=1;}
            }
            moonlight::stop_stream(&state, Some("127.0.0.1")).unwrap();
            assert_eq!(moonlight::active_host(&state).unwrap(),None);
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
        sunshine::revoke_all(&state.http_local).await.unwrap();
        assert!(!list(&exe), "revoked Moonlight client still accepted");
        eprintln!("Host revocation invalidated Moonlight's saved certificate");
        assert!(!state.settings.read().unwrap().onboarded);
        assert_eq!(connected,2,"Real session and reconnect need working desktop capture");
    }
}
