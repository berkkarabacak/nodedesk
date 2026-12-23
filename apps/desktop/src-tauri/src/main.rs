//! NodeDesk desktop shell — Rust core and Tauri command surface.
//!
//! v1.0: the app orchestrates real upstream components (managed Sunshine host,
//! Moonlight-Qt controller) plus its own discovery, metrics agent, power
//! actions and Wake-on-LAN. Sunshine/Moonlight handle streaming and codecs.
//! NodeDesk handles per-session text and microphone sharing in personal mode.
//! Security model: docs/security.md.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agent;
mod assistance;
mod auth;
mod client;
mod discovery;
mod files;
mod headless;
mod monitor;
mod moonlight;
mod personal;
mod rdp;
mod sharing;
#[cfg(any(target_os = "linux", test))]
mod release;
mod safepath;
mod state;
mod sunshine;
mod terminal;
mod update;
mod voice;
mod wol;

#[cfg(test)]
mod sim_test;

use serde::Serialize;
use state::{AppState, Settings};
use tauri::{AppHandle, Emitter, Manager, State};

const ACCESS_CODE_KEY: &str = "host-access-code";

fn ensure_access_code() -> String {
    state::read_secret(ACCESS_CODE_KEY).unwrap_or_else(|| {
        let code = state::random_code(state::ACCESS_CODE_LEN);
        let _ = state::store_secret(ACCESS_CODE_KEY, &code);
        code
    })
}

// ---------------------------------------------------------------------------
// DTOs
// ---------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    version: String,
    onboarded: bool,
    mode: String,
    sunshine_installed: bool,
    sunshine_running: bool,
    moonlight_present: bool,
    host_name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ComputerDto {
    id: String,
    name: String,
    os: String,
    address: String,
    via: String,
    online: bool,
    specs: String,
    cpu_pct: Option<u8>,
    gpu_pct: Option<u8>,
    gpu_name: Option<String>,
    ram_used_gb: Option<f32>,
    ram_total_gb: Option<f32>,
    vram_used_gb: Option<f32>,
    vram_total_gb: Option<f32>,
    uptime: Option<String>,
    mac: Option<String>,
    has_access_code: bool,
    services: Vec<monitor::AiService>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DiagnosticsItem {
    label: String,
    ok: bool,
    detail: Option<String>,
}

fn fmt_uptime(secs: u64) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3600;
    if days > 0 {
        format!("{days} d {hours} h")
    } else {
        format!("{hours} h {} m", (secs % 3600) / 60)
    }
}

fn dto_from_metrics(m: &monitor::Metrics, address: &str, via: &str, has_code: bool) -> ComputerDto {
    let specs = match &m.gpu {
        Some(g) => format!("{} · {} GB RAM", g.name, m.ram_total_gb),
        None => format!("{} GB RAM", m.ram_total_gb),
    };
    ComputerDto {
        id: address.to_string(),
        name: m.host_name.clone(),
        os: m.os.clone(),
        address: address.to_string(),
        via: via.to_string(),
        online: true,
        specs,
        cpu_pct: Some(m.cpu_pct),
        gpu_pct: m.gpu.as_ref().map(|g| g.utilization_pct),
        gpu_name: m.gpu.as_ref().map(|g| g.name.clone()),
        ram_used_gb: Some(m.ram_used_gb),
        ram_total_gb: Some(m.ram_total_gb),
        vram_used_gb: m.gpu.as_ref().map(|g| (g.vram_used_mb as f32 / 1024.0 * 10.0).round() / 10.0),
        vram_total_gb: m.gpu.as_ref().map(|g| (g.vram_total_mb as f32 / 1024.0).round()),
        uptime: Some(fmt_uptime(m.uptime_secs)),
        mac: m.mac.clone(),
        has_access_code: has_code,
        services: m.services.clone(),
    }
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

#[tauri::command]
fn get_app_info(state: State<'_, AppState>) -> AppInfo {
    let settings = state.settings.read().map(|s| s.clone()).unwrap_or_default();
    AppInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        onboarded: settings.onboarded,
        mode: settings.mode,
        sunshine_installed: sunshine::is_installed(),
        sunshine_running: sunshine::service_running(),
        moonlight_present: moonlight::moonlight_exe(&state.config_dir).is_some(),
        host_name: sysinfo::System::host_name().unwrap_or_else(|| "Computer".into()),
    }
}

#[tauri::command]
async fn complete_onboarding(app: AppHandle, state: State<'_, AppState>, mode: String) -> Result<(), String> {
    if !matches!(mode.as_str(), "controller" | "host" | "both") {
        return Err("Choose how to use this computer.".into());
    }
    let host = mode == "host" || mode == "both";
    // Never persist a failed setup or start a host while consent is pending.
    if host {
        bootstrap_host(app.clone()).await?;
    }
    {
        let mut settings = state.settings.write().map_err(|e| e.to_string())?;
        settings.mode = mode;
        settings.onboarded = true;
    }
    state.save_settings();
    set_autostart(state.settings.read().map(|s| s.start_on_boot).unwrap_or(true));
    if host {
        discovery::start_responder();
        tauri::async_runtime::spawn(agent::run(ensure_access_code()));
    }
    let _ = app.emit("bootstrap-done", true);
    Ok(())
}

#[tauri::command]
async fn bootstrap_host(app: AppHandle) -> Result<(), String> {
    let _ = app.emit("bootstrap-progress", "Installing Sunshine host…".to_string());
    let state = app.state::<AppState>();
    let tag = sunshine::ensure_installed(&state.http).await?;
    let _ = app.emit("bootstrap-progress", format!("Sunshine ready ({tag})"));
    #[cfg(not(windows))]
    sunshine::ensure_credentials()?;
    sunshine::start_service()?;
    #[cfg(windows)]
    sunshine::initialize_windows_api(&state.http_local).await?;
    Ok(())
}

#[tauri::command]
async fn list_computers(state: State<'_, AppState>) -> Result<Vec<ComputerDto>, String> {
    let settings = state.settings.read().map(|s| s.clone()).unwrap_or_default();

    // 1) LAN broadcast scan (blocking sockets → blocking thread).
    let lan = tauri::async_runtime::spawn_blocking(|| discovery::scan(800))
        .await
        .unwrap_or_default();

    // 2) Tailscale peers (if any).
    let mut candidates = lan;
    if settings.tailscale_enabled {
        for peer in discovery::tailscale_peers() {
            if !candidates.iter().any(|c| c.address == peer.address) {
                candidates.push(peer);
            }
        }
    }

    // 3) Manually added hosts.
    for manual in &settings.manual_hosts {
        if !candidates.iter().any(|c| c.address == manual.address) {
            candidates.push(discovery::FoundHost {
                name: manual.name.clone(),
                os: "unknown".into(),
                address: manual.address.clone(),
                via: "manual".into(),
            });
        }
    }

    // 4) Probe agents; metrics require the stored access code.
    let mut out: Vec<ComputerDto> = vec![];
    for host in candidates {
        let code = state::code_for_host(&state, &host.address);
        let metrics = match &code {
            Some(code) => fetch_metrics(&state.http, &host.address, code).await,
            None => None,
        };
        let present = metrics.is_some() || discovery::agent_present(&state.http, &host.address).await;
        match metrics {
            Some(m) => out.push(dto_from_metrics(&m, &host.address, &host.via, true)),
            None => {
                let manual = settings
                    .manual_hosts
                    .iter()
                    .find(|h| h.address == host.address);
                out.push(ComputerDto {
                    id: host.address.clone(),
                    name: host.name.clone(),
                    os: host.os.clone(),
                    address: host.address.clone(),
                    via: host.via.clone(),
                    online: present,
                    specs: manual
                        .map(|_| "Added manually".to_string())
                        .unwrap_or_else(|| "Found on network".to_string()),
                    cpu_pct: None,
                    gpu_pct: None,
                    gpu_name: None,
                    ram_used_gb: None,
                    ram_total_gb: None,
                    vram_used_gb: None,
                    vram_total_gb: None,
                    uptime: None,
                    mac: manual.and_then(|h| h.mac.clone()),
                    has_access_code: code.is_some(),
                    services: vec![],
                })
            }
        }
    }
    Ok(out)
}

async fn fetch_metrics(client: &reqwest::Client, address: &str, code: &str) -> Option<monitor::Metrics> {
    client::AgentRequest::get(address, discovery::agent_port(), "/metrics")
        .timeout(std::time::Duration::from_millis(1500))
        .send_ok(client, code)
        .await
        .ok()?
        .json()
        .await
        .ok()
}

#[tauri::command]
async fn add_manual_host(state: State<'_, AppState>, address: String, code: String) -> Result<String, String> {
    let metrics = fetch_metrics(&state.http, &address, &code)
        .await
        .ok_or("Can't reach a NodeDesk host at that address — check the address and access code")?;
    state::store_host_code(&address, &code)?;
    let mut settings = state.settings.write().map_err(|e| e.to_string())?;
    if let Some(host) = settings.manual_hosts.iter_mut().find(|h| h.address == address) {
        host.name = metrics.host_name.clone();
        host.mac = metrics.mac.clone();
    } else {
        settings.manual_hosts.push(state::ManualHost {
            name: metrics.host_name.clone(),
            address: address.clone(),
            mac: metrics.mac.clone(),
        });
    }
    drop(settings);
    state.save_settings();
    Ok(metrics.host_name)
}

/// Forgets a computer: deletes its stored access code and removes it from the
/// saved list. Without this there is no way to revoke a code once shared.
#[tauri::command]
fn forget_host(state: State<'_, AppState>, address: String) -> Result<(), String> {
    state::forget_host_code(&address)?;
    {
        let mut settings = state.settings.write().map_err(|e| e.to_string())?;
        settings.manual_hosts.retain(|h| h.address != address);
        settings.legacy_host_codes.remove(&address);
    }
    state.save_settings();
    Ok(())
}

#[tauri::command]
async fn approve_pairing(state: State<'_, AppState>, pin: String) -> Result<(), String> {
    sunshine::approve_pin(&state.http_local, &pin).await
}

#[tauri::command]
async fn pair_computer(app: AppHandle, address: String, name: Option<String>) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _setup = state.moonlight_setup.try_lock().map_err(|_| "Moonlight is busy. Try again shortly.")?;
    let exe = moonlight::ensure_available(&state.http, &state.config_dir).await?;
    moonlight::pair(app.clone(), exe, address.clone()).await?;
    // Moonlight owns the trust certificate. Save only a bookmark here.
    {
        let mut settings = state.settings.write().map_err(|e| e.to_string())?;
        if !settings.manual_hosts.iter().any(|h| h.address == address) {
            settings.manual_hosts.push(state::ManualHost {
                name: name.unwrap_or_else(|| address.clone()),
                address,
                mac: None,
            });
        }
    }
    state.save_settings();
    Ok(())
}

#[tauri::command]
async fn connect_computer(app: AppHandle, address: String) -> Result<(), String> {
    launch(app, address, None).await
}

async fn launch(app: AppHandle, address: String, personal: Option<String>) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _setup = state.moonlight_setup.try_lock().map_err(|_| "Moonlight is busy. Try again shortly.")?;
    let exe = moonlight::ensure_available(&state.http, &state.config_dir).await?;
    let settings = state.settings.read().map(|s| s.clone()).unwrap_or_default();
    moonlight::start_stream(&state, exe, &settings, &address, personal)?;
    tokio::time::sleep(std::time::Duration::from_millis(750)).await;
    if moonlight::active_host(&state)?.as_deref() != Some(&address) {
        return Err("Moonlight exited during startup. Check pairing and host display settings.".into());
    }
    Ok(())
}

#[tauri::command]
fn active_stream(state: State<'_, AppState>) -> Result<Option<String>, String> {
    moonlight::active_host(&state)
}

#[tauri::command]
fn disconnect_computer(state: State<'_, AppState>, address: Option<String>) -> Result<(), String> {
    state.sharing.stop();
    moonlight::stop_stream(&state, address.as_deref())
}

#[tauri::command]
async fn power_action(state: State<'_, AppState>, address: String, action: String) -> Result<(), String> {
    let code = state::code_for_host(&state, &address)
        .ok_or("No access code stored for this computer — add it again with its code")?;
    // `send_ok` fails on a rejected request, so the UI cannot report a
    // shutdown the host actually refused.
    client::AgentRequest::post(&address, discovery::agent_port(), "/power")
        .json(&serde_json::json!({ "action": action }))?
        .timeout(std::time::Duration::from_millis(2500))
        .send_ok(&state.http, &code)
        .await?;
    Ok(())
}

#[tauri::command]
fn wake_computer(state: State<'_, AppState>, address: String) -> Result<(), String> {
    let mac = state
        .settings
        .read()
        .ok()
        .and_then(|s| s.manual_hosts.iter().find(|h| h.address == address).and_then(|h| h.mac.clone()));
    let mac = mac.ok_or("No MAC address known for this computer — connect once while it is online, or re-add it")?;
    wol::wake(&mac)
}

#[tauri::command]
fn local_metrics() -> monitor::Metrics {
    monitor::collect()
}

#[tauri::command]
async fn run_diagnostics(state: State<'_, AppState>) -> Result<Vec<DiagnosticsItem>, String> {
    let sunshine_installed = sunshine::is_installed();
    let sunshine_running = sunshine::service_running();
    let api_ok = sunshine::api_reachable(&state.http_local).await;
    let gpu = monitor::collect();
    let tailscale_installed = std::process::Command::new("tailscale")
        .arg("version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    let moonlight_ok = moonlight::moonlight_exe(&state.config_dir).is_some();
    let headless = headless::status();

    Ok(vec![
        DiagnosticsItem {
            label: "Host service".into(),
            ok: sunshine_installed && sunshine_running,
            detail: Some(if sunshine_running {
                "Sunshine host is running".into()
            } else if sunshine_installed {
                "Sunshine installed but not running".into()
            } else {
                "Sunshine not installed yet".into()
            }),
        },
        DiagnosticsItem {
            label: "Host API".into(),
            ok: api_ok,
            detail: Some(if api_ok { "Local Sunshine API responding".into() } else { "Not reachable on this machine".into() }),
        },
        DiagnosticsItem {
            label: "Controller".into(),
            ok: moonlight_ok,
            detail: Some(if moonlight_ok { "Moonlight client ready".into() } else { "Controller unavailable".into() }),
        },
        DiagnosticsItem {
            label: "GPU".into(),
            ok: gpu.gpu.is_some(),
            detail: Some(match &gpu.gpu {
                Some(g) => format!("{} detected", g.name),
                None => "No NVIDIA GPU found — encoding support verified on first stream".into(),
            }),
        },
        DiagnosticsItem {
            label: "Network".into(),
            ok: gpu.lan_ip.is_some(),
            detail: gpu.lan_ip.map(|ip| format!("LAN address {ip}")),
        },
        DiagnosticsItem {
            label: "Tailscale".into(),
            ok: tailscale_installed,
            detail: Some(if tailscale_installed { "Installed".into() } else { "Not installed (optional)".into() }),
        },
        DiagnosticsItem {
            label: "Virtual display".into(),
            ok: !headless.supported || headless.display_count > 0,
            detail: Some(if !headless.supported {
                "Automatic display checks are available on Windows".into()
            } else if headless.virtual_active {
                "Virtual display active".into()
            } else if headless.display_count > 0 {
                format!("{} active display(s), no active virtual display", headless.display_count)
            } else {
                headless.recovery_error.unwrap_or_else(|| "No active display. Check headless mode in Settings.".into())
            }),
        },
    ])
}

#[tauri::command]
async fn export_diagnostics(state: State<'_, AppState>) -> Result<String, String> {
    // Never includes credentials, keys, tokens or clipboard contents.
    let items = run_diagnostics(state.clone()).await?;
    let metrics = monitor::collect();
    let mut text = String::from("NodeDesk diagnostic report\n");
    text.push_str(&format!("version: {}\n\n", env!("CARGO_PKG_VERSION")));
    for item in items {
        text.push_str(&format!(
            "{}: {} ({})\n",
            item.label,
            if item.ok { "OK" } else { "PROBLEM" },
            item.detail.unwrap_or_default()
        ));
    }
    text.push_str(&format!(
        "\nsystem: {} · {} · {:.0} GB RAM · gpu: {}\n",
        metrics.host_name,
        metrics.os,
        metrics.ram_total_gb,
        metrics.gpu.map(|g| g.name).unwrap_or_else(|| "none".into())
    ));
    let path = state.config_dir.join("nodedesk-diagnostics.txt");
    std::fs::write(&path, &text).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings.read().map(|s| s.clone()).unwrap_or_default()
}

#[tauri::command]
fn save_settings(state: State<'_, AppState>, settings: Settings) -> Result<(), String> {
    set_autostart(settings.start_on_boot);
    {
        let mut guard = state.settings.write().map_err(|e| e.to_string())?;
        guard.apply_preferences(settings);
    }
    state.save_settings();
    Ok(())
}

#[tauri::command]
fn get_access_code() -> String {
    ensure_access_code()
}

#[tauri::command]
fn regenerate_access_code() -> Result<String, String> {
    let code = state::random_code(state::ACCESS_CODE_LEN);
    state::store_secret(ACCESS_CODE_KEY, &code)?;
    // Rotate the running listener too. A code that keeps working until the
    // next restart has not actually been revoked.
    agent::rotate_access_code(&code);
    Ok(code)
}

// ---------------------------------------------------------------------------
// File transfer & terminal commands
// ---------------------------------------------------------------------------

#[tauri::command]
async fn list_files(state: State<'_, AppState>, address: String, path: String) -> Result<Vec<files::FileEntry>, String> {
    let code = state::code_for_host(&state, &address)
        .ok_or("No access code stored for this computer")?;
    client::AgentRequest::get(&address, discovery::agent_port(), "/files/list")
        .query(vec![("path", path)])
        .timeout(std::time::Duration::from_millis(3000))
        .send_ok(&state.http, &code)
        .await?
        .json::<Vec<files::FileEntry>>()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn send_files(app: AppHandle, address: String, paths: Vec<String>) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _hold = update::hold();
    let app2 = app.clone();
    files::send_files(&state, &address, paths, &move |p| {
        let _ = app2.emit("transfer-progress", p);
    })
    .await
}

#[tauri::command]
async fn download_file(app: AppHandle, address: String, path: String) -> Result<String, String> {
    let state = app.state::<AppState>();
    let _hold = update::hold();
    let app2 = app.clone();
    files::download_file(&state, &address, &path, &move |p| {
        let _ = app2.emit("transfer-progress", p);
    })
    .await
}

#[tauri::command]
fn cancel_transfer(state: State<'_, AppState>) {
    state.transfer_cancel.store(true, std::sync::atomic::Ordering::SeqCst);
}

#[tauri::command]
fn headless_status() -> headless::HeadlessStatus {
    headless::status()
}

#[tauri::command]
fn open_driver_setup() -> Result<(), String> {
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg("https://github.com/VirtualDrivers/Virtual-Display-Driver/releases/latest")
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(windows))]
    Err("Virtual display setup is Windows-only".into())
}

#[tauri::command]
async fn terminal_exec(state: State<'_, AppState>, address: String, command: String, cwd: String) -> Result<terminal::TerminalResult, String> {
    let code = state::code_for_host(&state, &address)
        .ok_or("No access code stored for this computer")?;
    client::AgentRequest::post(&address, discovery::agent_port(), "/terminal")
        .json(&serde_json::json!({ "command": command, "cwd": cwd }))?
        .timeout(std::time::Duration::from_secs(35))
        .send_ok(&state.http, &code)
        .await?
        .json::<terminal::TerminalResult>()
        .await
        .map_err(|e| e.to_string())
}

#[cfg(windows)]
fn set_autostart(enabled: bool) {
    let Ok(exe) = std::env::current_exe() else { return };
    let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    let Ok((key, _)) = hkcu.create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run") else {
        return;
    };
    if enabled {
        let _ = key.set_value("NodeDesk", &exe.to_string_lossy().to_string());
    } else {
        let _ = key.delete_value("NodeDesk");
    }
}

#[cfg(target_os = "linux")]
fn set_autostart(enabled: bool) {
    let Some(config) = dirs::config_dir() else { return };
    let dir = config.join("autostart");
    let file = dir.join("nodedesk.desktop");
    if enabled {
        let Ok(exe) = std::env::current_exe() else { return };
        let _ = std::fs::create_dir_all(&dir);
        let desktop = format!(
            "[Desktop Entry]\nType=Application\nName=NodeDesk\nExec={}\nX-GNOME-Autostart-enabled=true\n",
            exe.to_string_lossy()
        );
        let _ = std::fs::write(&file, desktop);
    } else {
        let _ = std::fs::remove_file(&file);
    }
}

#[cfg(target_os = "macos")]
fn set_autostart(enabled: bool) {
    let Some(home) = dirs::home_dir() else { return };
    let dir = home.join("Library/LaunchAgents");
    let file = dir.join("dev.nodedesk.app.plist");
    if enabled {
        let Ok(exe) = std::env::current_exe() else { return };
        let _ = std::fs::create_dir_all(&dir);
        let plist = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\n<key>Label</key><string>dev.nodedesk.app</string>\n<key>ProgramArguments</key><array><string>{}</string></array>\n<key>RunAtLoad</key><true/>\n</dict></plist>\n",
            exe.to_string_lossy()
        );
        let _ = std::fs::write(&file, plist);
    } else {
        let _ = std::fs::remove_file(&file);
    }
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let dir = app
                .path()
                .app_config_dir()
                .unwrap_or_else(|_| std::path::PathBuf::from("."));
            let app_state = AppState::new(dir);
            let onboarded = app_state.settings.read().map(|s| s.onboarded).unwrap_or(false);
            let mode = app_state.settings.read().map(|s| s.mode.clone()).unwrap_or_default();
            app.manage(app_state);
            #[cfg(windows)]
            headless::start_monitor(app.handle().clone());
            update::start(app.handle().clone());

            if onboarded && (mode == "host" || mode == "both") {
                discovery::start_responder();
                let code = ensure_access_code();
                tauri::async_runtime::spawn(agent::run(code));
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            personal::personal_status,
            personal::personal_login,
            personal::account_page,
            personal::personal_enable,
            personal::personal_power,
            personal::personal_unattended,
            personal::personal_approve,
            personal::personal_revoke,
            personal::personal_pair,
            personal::personal_connect,
            rdp::rdp_connect,
            rdp::rdp_settings,
            sharing::sharing_status,
            sharing::sharing_offer,
            sharing::sharing_join,
            sharing::sharing_approve,
            sharing::sharing_stop,
            voice::voice_start,
            voice::voice_stop,
            voice::voice_status,
            assistance::request_control,
            assistance::support_input,
            assistance::end_control,
            get_app_info,
            complete_onboarding,
            bootstrap_host,
            list_computers,
            add_manual_host,
            forget_host,
            approve_pairing,
            pair_computer,
            connect_computer,
            disconnect_computer,
            power_action,
            wake_computer,
            local_metrics,
            run_diagnostics,
            export_diagnostics,
            get_settings,
            save_settings,
            get_access_code,
            regenerate_access_code,
            update::update_status,
            update::update_install,
            update::support_active,
            list_files,
            send_files,
            download_file,
            cancel_transfer,
            terminal_exec,
            headless_status,
            open_driver_setup,
            active_stream,
        ])
        .build(tauri::generate_context!())
        .expect("error while running NodeDesk")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                let _ = voice::voice_stop();
                update::on_exit(app);
            }
        });
}
