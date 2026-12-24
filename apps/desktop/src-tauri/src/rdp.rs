//! Windows Remote Desktop is a separate connection path. Only an address and
//! explicit per-connection resource requests are passed to the inbox client.
//! Windows owns authentication, trust prompts, redirection and disconnection.
use crate::remote::Remote;
use serde::Deserialize;
use std::fs::OpenOptions;
use std::io::Write;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;
use tauri::State;

#[derive(Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "lowercase")]
pub enum Target {
    Direct(String),
}

const INVALID: &str = "Enter a PC name or a private IPv4 address on your network. Do not include a port.";
const UNREACHABLE: &str = "No private address found. Check the PC name or enter its private IPv4 address.";
const CLIENT: &str = "Windows Remote Desktop Connection is unavailable on this PC.";
const TEMP: &str = "Windows could not create the temporary Remote Desktop profile.";

fn private(ip: Ipv4Addr) -> bool {
    let [a, b, _, _] = ip.octets();
    ip.is_private() || (a == 100 && (64..128).contains(&b))
}

fn valid_name(name: &str) -> bool {
    name.len() <= 253 && name.bytes().any(|b| b.is_ascii_alphabetic()) &&
        name.split('.').all(|label| {
            (1..=63).contains(&label.len()) &&
            !label.starts_with('-') && !label.ends_with('-') &&
            label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

async fn direct_address(input: &str) -> Result<Ipv4Addr, String> {
    let name = input.trim_matches(' ');
    if let Ok(ip) = name.parse::<Ipv4Addr>() {
        return private(ip).then_some(ip).ok_or_else(|| INVALID.into());
    }
    if !valid_name(name) { return Err(INVALID.into()); }
    // Pin the resolved address. Never interpolate caller-supplied text into
    // an RDP file or allow a later DNS lookup to choose a public address.
    let mut addrs = tokio::time::timeout(Duration::from_secs(6),
        tokio::net::lookup_host((name, 3389))).await
        .map_err(|_| UNREACHABLE)?.map_err(|_| UNREACHABLE)?;
    addrs.find_map(|addr| match addr.ip() {
        std::net::IpAddr::V4(ip) if private(ip) => Some(ip),
        _ => None,
    }).ok_or_else(|| UNREACHABLE.into())
}

fn settings(ip: Ipv4Addr, microphone: bool, clipboard: bool) -> String {
    // Explicitly disable the unrelated redirections, including the ones
    // enabled by default in some versions of the Windows RDP client.
    [
        format!("full address:s:{ip}"),
        format!("audiocapturemode:i:{}", u8::from(microphone)),
        format!("redirectclipboard:i:{}", u8::from(clipboard)),
        "audiomode:i:0".into(),
        "screen mode id:i:2".into(),
        "authentication level:i:2".into(),
        "enablecredsspsupport:i:1".into(),
        "negotiate security layer:i:1".into(),
        "gatewayusagemethod:i:0".into(),
        "redirectprinters:i:0".into(),
        "redirectcomports:i:0".into(),
        "redirectsmartcards:i:0".into(),
        "redirectwebauthn:i:0".into(),
        "redirectdrives:i:0".into(),
        "redirectlocation:i:0".into(),
        "drivestoredirect:s:".into(),
        "devicestoredirect:s:".into(),
        "usbdevicestoredirect:s:".into(),
        "camerastoredirect:s:".into(),
        String::new(),
    ].join("\r\n")
}

struct Profile(PathBuf);

impl Profile {
    fn create(ip: Ipv4Addr, mic: bool, clip: bool) -> Result<Self, String> {
        if !private(ip) { return Err(INVALID.into()); }
        let random: String = nodedesk_link::new_key().iter().map(|byte| format!("{byte:02x}")).collect();
        let path = std::env::temp_dir().join(format!("NodeDesk-{random}.rdp"));
        if !path.is_absolute() { return Err(TEMP.into()); }
        let mut file = OpenOptions::new().write(true).create_new(true).open(&path).map_err(|_| TEMP)?;
        let profile = Self(path);
        let text = settings(ip, mic, clip);
        let data: Vec<u8> = std::iter::once(0xfeff).chain(text.encode_utf16())
            .flat_map(u16::to_le_bytes).collect();
        let result = file.write_all(&data);
        drop(file);
        result.map_err(|_| TEMP)?;
        Ok(profile)
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn system_root() -> Result<PathBuf, String> {
    if !cfg!(windows) { return Err(CLIENT.into()); }
    let root = PathBuf::from(std::env::var_os("SystemRoot").ok_or(CLIENT)?);
    if !root.is_absolute() { return Err(CLIENT.into()); }
    Ok(root)
}

fn mstsc() -> Result<Command, String> {
    let path = system_root()?.join("System32").join("mstsc.exe");
    if !path.is_file() { return Err(CLIENT.into()); }
    Ok(Command::new(path))
}

#[tauri::command]
pub async fn rdp_settings() -> Result<(), String> {
    // Only show Windows Settings. The user decides whether to enable hosting.
    let shown = crate::window::browse("ms-settings:remotedesktop");
    shown.then_some(()).ok_or_else(|| "Open Windows Settings → System → Remote Desktop.".into())
}

#[tauri::command]
pub async fn rdp_remembered(remote: State<'_, Remote>) -> Result<Option<String>, String> {
    Ok(remote.home.settings().last_pc)
}

/// Without a PC it forgets the one it remembered.
#[tauri::command]
pub async fn rdp_remember(remote: State<'_, Remote>, pc: Option<String>) -> Result<(), String> {
    remote.home.change(|settings| settings.last_pc = pc).map_err(|_| "This could not be saved.".into())
}

#[tauri::command]
pub async fn rdp_connect(target: Target, microphone: bool, clipboard: bool) -> Result<(), String> {
    let mut command = mstsc()?;
    let Target::Direct(input) = target;
    let ip = direct_address(&input).await?;
    let profile = Profile::create(ip, microphone, clipboard)?;
    // A watcher thread holds the file for the lifetime of the client. Never
    // wait on a desktop session on the UI thread or accept credentials here.
    let (tx, rx) = tokio::sync::oneshot::channel();
    std::thread::Builder::new().name("rdp-session".into()).spawn(move || {
        if let Ok(mut child) = command.arg(&profile.0).spawn() {
            let _ = tx.send(());
            let _ = child.wait();
        }
        drop(profile);
    }).map_err(|_| CLIENT)?;
    rx.await.map_err(|_| CLIENT.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn direct_routes_use_private_addresses_only() {
        for s in ["10.0.0.4","172.16.0.1","172.31.0.8","192.168.3.2","100.64.1.1","100.127.1.1"] {
            assert_eq!(direct_address(s).await.unwrap().to_string(), s);
        }
        for s in ["", "127.0.0.1","0.0.0.0","203.0.113.1","100.63.1.1","100.128.1.1",
            "172.32.0.1","169.254.1.1","::1","10.0.0.4:3389","/v:other","foo.rdp /admin",
            "10.0.0.1\r\nredirectdrives:i:1","laptop\0host","laptop..lan","https://pc","-edit"] {
            assert!(direct_address(s).await.is_err(), "{s:?}");
        }
        assert!(valid_name("Office-PC"));
        assert!(valid_name("laptop.home.arpa"));
        assert!(!valid_name(&"x".repeat(64)));
    }

    #[test]
    fn temporary_profiles_request_only_the_selected_resources() {
        let ip = Ipv4Addr::new(192,168,1,55);
        for mic in [false, true] {
            for clip in [false, true] {
                let profile = Profile::create(ip, mic, clip).unwrap();
                let path = profile.0.clone();
                let bytes = std::fs::read(&path).unwrap();
                assert_eq!(&bytes[..2], &[0xff, 0xfe]);
                let units: Vec<_> = bytes[2..].as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
                let content = String::from_utf16(&units).unwrap();
                assert!(content.starts_with("full address:s:192.168.1.55\r\n"));
                assert!(content.contains(&format!("audiocapturemode:i:{}\r\n", u8::from(mic))));
                assert!(content.contains(&format!("redirectclipboard:i:{}\r\n", u8::from(clip))));
                assert!(content.contains("enablecredsspsupport:i:1\r\n"));
                assert!(content.contains("authentication level:i:2\r\n"));
                for key in ["redirectcomports","redirectprinters","redirectsmartcards",
                    "redirectdrives","redirectlocation","redirectwebauthn"] {
                    assert!(content.contains(&format!("{key}:i:0\r\n")));
                }
                assert!(!content.contains("password") && !content.contains("username"));
                drop(profile);
                assert!(!path.exists());
            }
        }
        assert!(Profile::create(Ipv4Addr::LOCALHOST,true,true).is_err());
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "opens only the profile editor on a disposable Windows runner"]
    fn disposable_windows_native_rdp_profile_opens() {
        assert_eq!(std::env::var("GITHUB_ACTIONS").as_deref(), Ok("true"));
        assert_eq!(std::env::var("RUNNER_ENVIRONMENT").as_deref(), Ok("github-hosted"));
        let profile = Profile::create(Ipv4Addr::new(192,168,1,55),true,true).unwrap();
        // /edit opens the settings UI without connecting to any remote PC.
        let mut child = mstsc().unwrap().arg("/edit").arg(&profile.0).spawn().unwrap();
        std::thread::sleep(Duration::from_secs(4));
        let running = child.try_wait().unwrap().is_none();
        if running { let _ = child.kill(); }
        child.wait().unwrap();
        assert!(running, "The Windows Remote Desktop editor quit immediately.");
    }
}
