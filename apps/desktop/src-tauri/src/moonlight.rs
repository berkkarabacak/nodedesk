//! Moonlight-Qt controller integration.
//!
//! NodeDesk drives the real, unmodified Moonlight client for pairing and
//! streaming. That gives v1 hardware H.264/HEVC/AV1 decoding, 4K, HDR, high
//! refresh, gamepad/mouse/keyboard input and clipboard sync — all upstream.

use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

use crate::state::{AppState, Settings};

const GITHUB_RELEASE: &str = "https://api.github.com/repos/moonlight-stream/moonlight-qt/releases/latest";

#[derive(Deserialize)]
struct GithubRelease {
    assets: Vec<GithubAsset>,
}

#[derive(Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

/// Locates a Moonlight executable: previously downloaded portable copy,
/// a system install, or PATH.
pub fn moonlight_exe(config_dir: &Path) -> Option<PathBuf> {
    let portable_root = config_dir.join("moonlight");
    if portable_root.exists() {
        if let Some(found) = find_moonlight_in(&portable_root, 3) {
            return Some(found);
        }
    }
    let mut candidates: Vec<PathBuf> = vec![];
    #[cfg(windows)]
    {
        if let Ok(pf) = std::env::var("ProgramFiles") {
            candidates.push(
                PathBuf::from(pf)
                    .join("Moonlight Game Streaming")
                    .join("Moonlight.exe"),
            );
        }
    }
    #[cfg(target_os = "macos")]
    {
        candidates.push(PathBuf::from("/Applications/Moonlight.app/Contents/MacOS/Moonlight"));
    }
    #[cfg(target_os = "linux")]
    {
        candidates.push(PathBuf::from("/usr/bin/moonlight"));
    }
    candidates
        .into_iter()
        .find(|p| p.exists())
        .or_else(|| which_in_path(if cfg!(windows) { "moonlight.exe" } else { "moonlight" }))
}

fn find_moonlight_in(dir: &Path, depth: u8) -> Option<PathBuf> {
    if depth == 0 {
        return None;
    }
    let entries = std::fs::read_dir(dir).ok()?;
    let mut dirs: Vec<PathBuf> = vec![];
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            dirs.push(path);
        } else if entry.file_name().to_string_lossy().eq_ignore_ascii_case("moonlight.exe") {
            return Some(path);
        }
    }
    dirs.iter().find_map(|d| find_moonlight_in(d.as_path(), depth - 1))
}

fn which_in_path(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    std::env::split_paths(&path_var).find_map(|dir| {
        let candidate = dir.join(name);
        if candidate.exists() {
            Some(candidate)
        } else {
            None
        }
    })
}

/// Downloads the Moonlight-Qt portable build and extracts it under the
/// NodeDesk config directory. No installer, no system changes.
pub async fn ensure_available(client: &reqwest::Client, config_dir: &Path) -> Result<PathBuf, String> {
    if let Some(exe) = moonlight_exe(config_dir) {
        return Ok(exe);
    }
    if !cfg!(windows) {
        return Err(
            "Automatic Moonlight download is Windows-only for now — install Moonlight from moonlight-stream.org and NodeDesk will use it"
                .into(),
        );
    }

    let release: GithubRelease = client
        .get(GITHUB_RELEASE)
        .send()
        .await
        .map_err(|e| format!("cannot reach GitHub: {e}"))?
        .json()
        .await
        .map_err(|e| format!("cannot parse Moonlight release info: {e}"))?;

    let asset = release
        .assets
        .iter()
        .find(|a| {
            let n = a.name.to_lowercase();
            n.contains("portable") && n.ends_with(".zip") && !n.contains("arm")
        })
        .ok_or("no portable Windows build found in the latest Moonlight release")?;

    crate::release::safe_asset_name(&asset.name)?;
    crate::release::verify_asset_url(
        &asset.browser_download_url,
        "moonlight-stream",
        "moonlight-qt",
    )?;
    let bytes = client
        .get(&asset.browser_download_url)
        .send()
        .await
        .map_err(|e| format!("download failed: {e}"))?
        .bytes()
        .await
        .map_err(|e| format!("download failed: {e}"))?;

    let zip_path = std::env::temp_dir().join("nodedesk-moonlight-portable.zip");
    std::fs::write(&zip_path, &bytes).map_err(|e| e.to_string())?;

    let target = config_dir.join("moonlight");
    let _ = std::fs::remove_dir_all(&target);
    std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;

    let file = std::fs::File::open(&zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("invalid Moonlight archive: {e}"))?;
    archive
        .extract(&target)
        .map_err(|e| format!("failed to extract Moonlight: {e}"))?;
    let _ = std::fs::remove_file(&zip_path);

    moonlight_exe(config_dir).ok_or_else(|| "Moonlight.exe not found after extraction".into())
}

/// Moonlight presents its own dialogs. Closing either the success or error
/// dialog can return zero, so confirm trust with its authenticated app list.
async fn run_bounded(mut command: Command, seconds: u64) -> Result<(), String> {
    let mut child = command.stdout(Stdio::null()).stderr(Stdio::null())
        .spawn().map_err(|e| format!("Could not start Moonlight: {e}"))?;
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) => return Err("Moonlight could not verify the host. Check Sunshine and pairing.".into()),
            Ok(None) if Instant::now() < deadline => tokio::time::sleep(Duration::from_millis(200)).await,
            result => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(match result {
                    Err(e) => e.to_string(),
                    _ => "Moonlight timed out. Check the host and retry.".into(),
                });
            }
        }
    }
}

pub async fn pair(app: AppHandle, exe: PathBuf, host: String) -> Result<(), String> {
    use rand::Rng;
    let pin = format!("{:04}", rand::rngs::OsRng.gen_range(0..10000));
    let mut pair = Command::new(&exe);
    pair.args(["pair", &host, "--pin", &pin]);
    app.emit("pair-pin", &pin).map_err(|e| e.to_string())?;
    run_bounded(pair, 120).await?;
    let mut check = Command::new(exe);
    check.args(["list", &host]);
    run_bounded(check, 20).await
}

/// Builds `moonlight stream` arguments from user settings.
pub fn stream_args(settings: &Settings, host: &str) -> Vec<String> {
    let mut args = vec!["stream".into(), host.to_string(), "Desktop".into()];
    match settings.resolution.as_str() {
        "1080p" => args.push("-1080".into()),
        "1440p" => args.push("-1440".into()),
        "4k" => args.push("-4K".into()),
        _ => {}
    }
    if settings.fps > 0 {
        args.push("-fps".into());
        args.push(settings.fps.to_string());
    }
    if settings.bitrate_mbps > 0 {
        args.push("-bitrate".into());
        args.push((settings.bitrate_mbps * 1000).to_string());
    }
    if settings.codec != "auto" {
        args.push("--video-codec".into());
        args.push(match settings.codec.as_str() {
            "h264" => "H.264".into(),
            codec => codec.to_owned(),
        });
    }
    if settings.hdr {
        args.push("-hdr".into());
    }
    args
}

pub struct Stream {
    host: String,
    child: Child,
}

/// Reap a finished client before reporting its state or launching a replacement.
fn running(slot: &mut Option<Stream>) -> Result<Option<String>, String> {
    let Some(stream) = slot else { return Ok(None) };
    if stream.child.try_wait().map_err(|e| e.to_string())?.is_some() {
        *slot = None;
        return Ok(None);
    }
    Ok(Some(stream.host.clone()))
}

pub fn active_host(state: &AppState) -> Result<Option<String>, String> {
    let mut slot = state.stream_child.lock().map_err(|e| e.to_string())?;
    running(&mut slot)
}

pub fn start_stream(state: &AppState, exe: PathBuf, settings: &Settings, host: &str) -> Result<(), String> {
    let mut slot = state.stream_child.lock().map_err(|e| e.to_string())?;
    if let Some(active) = running(&mut slot)? {
        return Err(format!("Moonlight is already open for {active}. Disconnect it first."));
    }
    let child = Command::new(exe)
        .args(stream_args(settings, host))
        .spawn()
        .map_err(|e| format!("failed to start Moonlight: {e}"))?;
    *slot = Some(Stream { host: host.to_owned(), child });
    Ok(())
}

pub fn stop_stream(state: &AppState, host: Option<&str>) -> Result<(), String> {
    let mut slot = state.stream_child.lock().map_err(|e| e.to_string())?;
    if let Some(stream) = slot.as_mut() {
        if host.is_some_and(|target| target != stream.host) {
            return Err("Another computer is using Moonlight.".into());
        }
        if let Err(e) = stream.child.kill() {
            if stream.child.try_wait().map_err(|e| e.to_string())?.is_none() {
                return Err(e.to_string());
            }
        }
        stream.child.wait().map_err(|e| e.to_string())?;
        *slot = None;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exited_client_releases_the_slot_for_reconnect() {
        for _ in 0..10 {
            let child = Command::new(std::env::current_exe().unwrap())
                .args(["--list", "--exact", "no-such-test"])
                .stdout(Stdio::null()).spawn().unwrap();
            let mut slot = Some(Stream { host: "laptop".into(), child });
            slot.as_mut().unwrap().child.wait().unwrap();
            assert_eq!(running(&mut slot).unwrap(), None);
            assert!(slot.is_none());
        }
    }

    #[test]
    fn h264_uses_the_moonlight_codec_name() {
        let settings = Settings { codec: "h264".into(), ..Default::default() };
        let args = stream_args(&settings, "laptop");
        assert!(args.windows(2).any(|pair| pair == ["--video-codec", "H.264"]));
    }

    #[test]
    fn stream_arg_mapping() {
        let s = Settings {
            resolution: "4k".into(),
            fps: 120,
            bitrate_mbps: 80,
            codec: "hevc".into(),
            hdr: true,
            ..Default::default()
        };
        let args = stream_args(&s, "ai-pc");
        assert!(args.contains(&"-4K".to_string()));
        assert!(args.contains(&"-fps".to_string()));
        assert!(args.contains(&"120".to_string()));
        assert!(args.contains(&"80000".to_string()));
        assert!(args.contains(&"hevc".to_string()));
        assert!(args.contains(&"-hdr".to_string()));
        assert_eq!(&args[..3], ["stream", "ai-pc", "Desktop"]);
    }
}
