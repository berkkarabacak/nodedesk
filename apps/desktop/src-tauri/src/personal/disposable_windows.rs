//! Integration tests for a disposable GitHub-hosted Windows VM.
//! The parent module only includes this file in Windows test builds.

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
        moonlight::start_stream(&state, exe.clone(), &settings, "127.0.0.1", None).unwrap();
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
