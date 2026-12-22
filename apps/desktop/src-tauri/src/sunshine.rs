//! Managed Sunshine host: detection, install, configuration, PIN approval.
//!
//! NodeDesk deploys an unmodified upstream Sunshine build and drives its
//! documented interfaces (config CLI + local HTTPS API). Nothing here weakens
//! upstream security: pairing still requires the host user to type the PIN,
//! and the API credentials are machine-local secrets in OS secure storage.

use base64::Engine;
// Only the gated release structs derive it.
#[cfg(target_os = "linux")]
use serde::Deserialize;
use std::path::PathBuf;

const SUNSHINE_API: &str = "https://127.0.0.1:47990";

/// Sunshine API base URL — env-overridable so tests can run a mock Sunshine.
fn api_base() -> String {
    #[cfg(test)]
    if let Ok(url) = std::env::var("NODEDESK_SUNSHINE_API") { return url; }
    SUNSHINE_API.to_string()
}
const CREDS_KEY: &str = "sunshine-credentials"; // stored as "user:pass"
const FIXED_USER: &str = "nodedesk";

pub fn exe_path() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = vec![];
    #[cfg(windows)]
    {
        if let Ok(pf) = std::env::var("ProgramFiles") {
            candidates.push(PathBuf::from(pf).join("Sunshine").join("sunshine.exe"));
        }
        candidates.push(PathBuf::from(r"C:\Program Files\Sunshine\sunshine.exe"));
    }
    #[cfg(target_os = "linux")]
    {
        candidates.push(PathBuf::from("/usr/bin/sunshine"));
        candidates.push(PathBuf::from("/usr/local/bin/sunshine"));
    }
    #[cfg(target_os = "macos")]
    {
        candidates.push(PathBuf::from("/Applications/Sunshine.app/Contents/MacOS/Sunshine"));
    }
    candidates.into_iter().find(|p| p.exists())
}

pub fn is_installed() -> bool {
    exe_path().is_some()
}

fn run(cmd: &str, args: &[&str]) -> Result<String, String> {
    let mut command = std::process::Command::new(cmd);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let out = command.args(args)
        .output()
        .map_err(|e| format!("failed to run {cmd}: {e}"))?;
    Ok(format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    ))
}

#[cfg(windows)]
pub fn service_running() -> bool {
    run("sc", &["query", "SunshineService"])
        .map(|o| o.lines().any(|line| line.split_once(':').is_some_and(|(_, value)| value.split_whitespace().next() == Some("4"))))
        .unwrap_or(false)
}

#[cfg(target_os = "linux")]
pub fn service_running() -> bool {
    // Upstream ships a systemd user unit on Linux.
    run("systemctl", &["--user", "is-active", "sunshine"])
        .map(|o| o.trim().starts_with("active"))
        .unwrap_or(false)
}

#[cfg(target_os = "macos")]
pub fn service_running() -> bool {
    // Sunshine on macOS runs as a user process, not a service.
    run("pgrep", &["-x", "sunshine"])
        .map(|o| !o.trim().is_empty())
        .unwrap_or(false)
}

#[cfg(windows)]
pub fn start_service() -> Result<(), String> {
    if service_running() { return Ok(()); }
    let out = run("net", &["start", "SunshineService"])?;
    if service_running() || out.contains("already been started") {
        Ok(())
    } else {
        Err("Sunshine service did not start (try running NodeDesk as administrator once)".into())
    }
}

#[cfg(target_os = "linux")]
pub fn start_service() -> Result<(), String> {
    let _ = run("systemctl", &["--user", "enable", "--now", "sunshine"]);
    if service_running() {
        Ok(())
    } else {
        Err("Sunshine did not start — check `systemctl --user status sunshine`".into())
    }
}

#[cfg(target_os = "macos")]
pub fn start_service() -> Result<(), String> {
    if let Some(exe) = exe_path() {
        std::process::Command::new("open")
            .arg("-a")
            .arg(exe.parent().and_then(|p| p.parent()).unwrap_or(&exe))
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
    Err("Sunshine is not installed".into())
}

#[cfg(target_os = "linux")]
#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    assets: Vec<GithubAsset>,
}

#[cfg(target_os = "linux")]
#[derive(Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

#[cfg(target_os = "linux")]
async fn latest_release(client: &reqwest::Client) -> Result<GithubRelease, String> {
    client
        .get("https://api.github.com/repos/SunshineStream/Sunshine/releases/latest")
        .send()
        .await
        .map_err(|e| format!("cannot reach GitHub: {e}"))?
        .json()
        .await
        .map_err(|e| format!("cannot parse Sunshine release info: {e}"))
}

#[cfg(target_os = "linux")]
async fn download_asset(
    client: &reqwest::Client,
    url: &str,
    dest: &std::path::Path,
) -> Result<(), String> {
    // This file gets executed with installer privileges; make sure it is
    // really an upstream Sunshine asset before it lands on disk.
    crate::release::verify_asset_url(url, "SunshineStream", "Sunshine")?;
    let bytes = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("download failed: {e}"))?
        .bytes()
        .await
        .map_err(|e| format!("download failed: {e}"))?;
    std::fs::write(dest, &bytes).map_err(|e| e.to_string())
}

#[cfg(windows)]
const INSTALLER_HASH: &str = "1d7fed8beecd5889dc7ff14cf9f42d6d38f37c3066c13c6c2a5f4e91847e0ccf";

#[cfg(windows)]
pub(crate) fn install_verified(installer: &std::path::Path, expected: &str, network: bool) -> Result<(), String> {
    use sha2::{Digest, Sha256};
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::process::CommandExt;
    // Keep the file open, denying writes or deletion through the UAC prompt.
    let mut file = std::fs::OpenOptions::new().read(true).share_mode(1).open(installer)
        .map_err(|_| "Host component missing. Run NodeDesk Setup again.")?;
    let mut hash = Sha256::new();
    std::io::copy(&mut file, &mut hash).map_err(|e| e.to_string())?;
    if crate::auth::hex(&hash.finalize()) != expected {
        return Err("Component checksum mismatch. Download a fresh copy of NodeDesk Setup.".into());
    }
    let system = PathBuf::from(std::env::var_os("SystemRoot").ok_or("Missing Windows directory")?).join("System32");
    let status = std::process::Command::new(system.join(r"WindowsPowerShell\v1.0\powershell.exe"))
        .env("NODEDESK_INSTALLER", installer)
        .env("NODEDESK_EXTRA", if network { " TS_WINUI=0 TS_NOLAUNCH=1" } else { "" })
        .current_dir(&system)
        .creation_flags(0x08000000)
        .args(["-NoProfile", "-NonInteractive", "-Command",
            r#"$ErrorActionPreference='Stop'; $argsMsi='/i "' + $env:NODEDESK_INSTALLER + '" /qn /norestart' + $env:NODEDESK_EXTRA; $p=Start-Process -FilePath "$env:SystemRoot\System32\msiexec.exe" -ArgumentList $argsMsi -Verb RunAs -Wait -PassThru; exit $p.ExitCode"#])
        .status().map_err(|e| format!("Cannot open Windows Installer: {e}"))?;
    match status.code() {
        Some(0) => Ok(()),
        Some(3010) => Err("Restart Windows to finish setup, then open NodeDesk again.".into()),
        Some(1618) => Err("Another installation is running. Wait for it to finish and try again.".into()),
        _ => Err("Setup was cancelled or failed. Retry and approve the Windows Installer prompt.".into()),
    }
}

/// Windows ships the pinned MSI. It only runs after the user selects a host role.
pub async fn ensure_installed(client: &reqwest::Client) -> Result<String, String> {
    if is_installed() {
        return Ok("already installed".into());
    }

    #[cfg(windows)]
    {
        let _ = client;
        let installer = std::env::current_exe().map_err(|e| e.to_string())?
            .with_file_name("payload").join("Sunshine.msi");
        install_verified(&installer, INSTALLER_HASH, false)?;
        if !is_installed() {
            return Err("Sunshine did not finish installing. Try setup again.".into());
        }
        Ok("included with NodeDesk".into())
    }

    #[cfg(target_os = "linux")]
    {
        // Debian/Ubuntu .deb packages from the upstream release. Other
        // distros: clear instructions instead of a wrong guess.
        let os_release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
        let version_id = os_release
            .lines()
            .find(|l| l.starts_with("VERSION_ID="))
            .map(|l| l.trim_start_matches("VERSION_ID=").trim_matches('"').to_string())
            .unwrap_or_default();
        let is_deb = os_release.contains("ubuntu") || os_release.contains("debian");
        if !is_deb {
            return Err(
                "Automatic Sunshine install supports Debian/Ubuntu in this release — see docs for other distros"
                    .into(),
            );
        }

        let release = latest_release(client).await?;
        let wanted = format!("ubuntu-{version_id}");
        let asset = release
            .assets
            .iter()
            .find(|a| a.name.to_lowercase().contains(&wanted) && a.name.ends_with(".deb"))
            .or_else(|| {
                release
                    .assets
                    .iter()
                    .find(|a| a.name.to_lowercase().contains("ubuntu") && a.name.ends_with(".deb"))
            })
            .ok_or("no matching Ubuntu package in the latest Sunshine release")?;

        crate::release::safe_asset_name(&asset.name)?;
        let deb = std::env::temp_dir().join("nodedesk-sunshine.deb");
        download_asset(client, &asset.browser_download_url, &deb).await?;

        // Package install needs root; try non-interactive sudo first.
        let installed = std::process::Command::new("sudo")
            .args(["-n", "apt-get", "install", "-y"])
            .arg(&deb)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        let _ = std::fs::remove_file(&deb);

        if !installed && !is_installed() {
            return Err(
                "Sunshine downloaded but needs root to install — run: sudo apt install <downloaded .deb>"
                    .into(),
            );
        }
        Ok(release.tag_name)
    }

    #[cfg(target_os = "macos")]
    {
        let _ = client; // controller-only: nothing to download
        Err("macOS is controller-only for now — no Sunshine host install".into())
    }
}

/// Generates random web-UI credentials and writes them via Sunshine's CLI.
/// Stored in OS secure storage; never logged or exported.
#[cfg(not(windows))]
pub fn ensure_credentials() -> Result<(), String> {
    if crate::state::read_secret(CREDS_KEY).is_some() {
        return Ok(());
    }
    let exe = exe_path().ok_or("Sunshine is not installed")?;
    let password = crate::state::random_code(20);
    let status = std::process::Command::new(exe)
        .args(["--creds", FIXED_USER, &password])
        .status()
        .map_err(|e| format!("failed to set Sunshine credentials: {e}"))?;
    if !status.success() {
        return Err("Sunshine rejected credential setup".into());
    }
    crate::state::store_secret(CREDS_KEY, &format!("{FIXED_USER}:{password}"))
}

/// Configure only a fresh local service. The CLI credential writer can
/// replace an existing user's login and does not update the live service.
#[cfg(windows)]
pub async fn initialize_windows_api(client: &reqwest::Client) -> Result<(), String> {
    for _ in 0..20 {
        let result = client.get(format!("{SUNSHINE_API}/api/config"))
            .timeout(std::time::Duration::from_secs(2)).send().await;
        if let Ok(response) = result {
            // An existing account is managed by its owner. PIN approval can
            // still be completed in Sunshine when NodeDesk has no credentials.
            if response.status() == reqwest::StatusCode::UNAUTHORIZED {
                return Ok(());
            }
            if response.status().is_redirection()
                && response.headers().get("location").is_some_and(|v| v == "/welcome")
            {
                let password = crate::state::random_code(24);
                let reply = client.post(format!("{SUNSHINE_API}/api/password"))
                    .header("Origin", SUNSHINE_API)
                    .json(&serde_json::json!({
                        "newUsername": FIXED_USER,
                        "newPassword": password,
                        "confirmNewPassword": password,
                    }))
                    .send().await.and_then(reqwest::Response::error_for_status)
                    .map_err(|e| format!("Sunshine initialization failed: {e}"))?
                    .json::<serde_json::Value>().await.map_err(|e| e.to_string())?;
                if reply["status"] != true && reply["status"] != "true" {
                    return Err("Sunshine rejected initial account setup".into());
                }
                return crate::state::store_secret(CREDS_KEY, &format!("{FIXED_USER}:{password}"));
            }
            return Err(format!("Unexpected Sunshine setup response ({})", response.status()));
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    Err("Sunshine did not become ready. Check its service and retry.".into())
}

fn auth_header() -> Result<String, String> {
    let creds = crate::state::read_secret(CREDS_KEY).ok_or("Approve the PIN in your existing Sunshine web interface at https://localhost:47990/pin")?;
    Ok(format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(creds)
    ))
}

/// Normalizes a user-typed PIN: digits only, exactly four.
pub fn clean_pin(pin: &str) -> Option<String> {
    let clean: String = pin.chars().filter(|c| c.is_ascii_digit()).collect();
    if clean.len() == 4 {
        Some(clean)
    } else {
        None
    }
}

/// Older Sunshine builds only accept POST on /api/pin. Never fall back
/// after an authentication failure or an ambiguous pending request.
async fn pairing_info(client: &reqwest::Client, path: &str) -> Result<Option<serde_json::Value>, String> {
    let response = client.get(format!("{}/api/{path}", api_base()))
        .header("Authorization", auth_header()?)
        .send().await.map_err(|e| format!("Cannot reach Sunshine: {e}"))?;
    if matches!(response.status().as_u16(), 404 | 405) {
        return Ok(None);
    }
    let response = response.error_for_status().map_err(|e| format!("Sunshine access failed: {e}"))?;
    response.json().await.map(Some).map_err(|_| "Check Sunshine web credentials on this host.".into())
}

fn pending_id(info: &serde_json::Value) -> Result<&str, String> {
    let requests = info["pairings"].as_array().ok_or("Invalid Sunshine pairing response")?;
    match requests.as_slice() {
        [] => Err("No pending request yet. Wait for Moonlight to show the PIN, then retry.".into()),
        [request] => request["id"].as_str()
            .filter(|id| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or_else(|| "Invalid Sunshine pairing identifier".into()),
        _ => Err("Multiple clients are pairing. Close other pairing windows and retry.".into()),
    }
}

pub async fn approve_pin(client: &reqwest::Client, pin: &str) -> Result<(), String> {
    approve_checked(client, pin, None).await
}

pub fn has_credentials() -> bool {
    crate::state::read_secret(CREDS_KEY).is_some()
}

fn check_source(info: &serde_json::Value, allowed: &[&str]) -> Result<(), String> {
    pending_id(info)?;
    let source = info["pairings"][0]["address"].as_str().ok_or("Missing pairing address")?;
    if !allowed.contains(&source) {
        return Err("That request is not from an online Windows PC on your account.".into());
    }
    Ok(())
}

pub async fn approve_checked(client: &reqwest::Client, pin: &str, allowed: Option<&[&str]>) -> Result<(), String> {
    let clean = clean_pin(pin).ok_or("PIN must be the 4 digits shown on the other computer")?;
    let mut payload = serde_json::json!({ "pin": clean, "name": "NodeDesk" });
    if let Some(info) = pairing_info(client, "pin").await? {
        payload["pairing_id"] = pending_id(&info)?.into();
        if let Some(allowed) = allowed { check_source(&info, allowed)?; }
    } else if allowed.is_some() {
        return Err("This Sunshine version cannot verify the requesting PC. Update Sunshine first.".into());
    }
    let mut request = client.post(format!("{}/api/pin", api_base()))
        .header("Origin", api_base())
        .header("Authorization", auth_header()?);
    if let Some(csrf) = pairing_info(client, "csrf-token").await? {
        let token = csrf["csrf_token"].as_str().ok_or("Invalid Sunshine CSRF response")?;
        request = request.header("X-CSRF-Token", token);
    }
    let response = request.json(&payload).send().await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| format!("Sunshine rejected the request: {e}"))?;
    let body: serde_json::Value = response.json().await.map_err(|e| e.to_string())?;
    if body["status"] == true || body["status"] == "true" {
        Ok(())
    } else {
        Err("Sunshine rejected the PIN. Check it matches the other computer.".into())
    }
}

pub async fn revoke_all(client: &reqwest::Client) -> Result<(), String> {
    let csrf = pairing_info(client, "csrf-token").await?.ok_or("Update Sunshine to revoke access here.")?;
    let token = csrf["csrf_token"].as_str().ok_or("Invalid Sunshine CSRF response")?;
    let response = client.post(format!("{}/api/clients/unpair-all", api_base()))
        .header("Origin", api_base())
        .header("Authorization", auth_header()?)
        .header("X-CSRF-Token", token)
        .json(&serde_json::json!({})).send().await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| format!("Unable to revoke Sunshine pairings: {e}"))?;
    let body: serde_json::Value = response.json().await.map_err(|e| e.to_string())?;
    if body["status"] != true && body["status"] != "true" {
        return Err("Sunshine did not confirm revocation.".into());
    }
    Ok(())
}

pub async fn api_reachable(client: &reqwest::Client) -> bool {
    client
        .get(format!("{}/api/config", api_base()))
        .header("Authorization", auth_header().unwrap_or_default())
        .send()
        .await
        .map(|r| r.status().is_success())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn personal_pin_approval_requires_one_owned_source() {
        let entry = serde_json::json!({"id": "a".repeat(32), "address":"100.88.4.2"});
        let one = serde_json::json!({"pairings":[entry]});
        assert!(check_source(&one, &["100.88.4.2"]).is_ok());
        assert!(check_source(&one, &["100.88.4.21"]).is_err());
        assert!(check_source(&one, &[]).is_err());
        assert!(check_source(&serde_json::json!({"pairings":[entry,entry]}), &["100.88.4.2"]).is_err());
    }

    #[test]
    fn requires_exactly_one_valid_pending_request() {
        let request = serde_json::json!({"id":"0123456789abcdef0123456789abcdef"});
        for requests in [serde_json::json!([]), serde_json::json!([{"id":"bad"}]), serde_json::json!([request,request])] {
            assert!(pending_id(&serde_json::json!({"pairings":requests})).is_err());
        }
    }

    #[test]
    fn pin_cleaning() {
        assert_eq!(clean_pin("1234"), Some("1234".to_string()));
        assert_eq!(clean_pin(" 1 2 3 4 "), Some("1234".to_string()));
        assert_eq!(clean_pin("12-34"), Some("1234".to_string()));
        assert_eq!(clean_pin("123"), None);
        assert_eq!(clean_pin("12345"), None);
        assert_eq!(clean_pin("abcd"), None);
    }
}
