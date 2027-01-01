use super::*;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

// Made with the updater of Tauri and a key that was thrown away, for a file named NodeDesk-9.9.9.exe.
const SETUP: &[u8] = b"test installer";
const TEST_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDI1OEUzMkI4NzBEMDFCOTYKUldTV0c5Qnd1REtPSlVLb0Q4UVErbmpoSjBXNGlJWjkrN25wNTY3MmREN28rQjZBelZJVTdLWEcK";
const SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTV0c5Qnd1REtPSmF0a2U5T0lha2tzbnphY2h2ZGRZMEZpRUt2UWlJMEluTVU1cmUrK1JTN1RvR2s5MzRMM0dVdGQ5UmFtYlFyY0dTeTRwVFBsOE14VXp0UG9iTG1jWXdNPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MDQ5NzY1CWZpbGU6Tm9kZURlc2stOS45LjkuZXhlCkVZdmhYVU1IUTJEbHhFcTZOMUF4MHRHRUxpK1pUejZNQXVZbldOZGl3SzdqNXFEangzUUYxa3lQVlhpVXExUDlRSERnbm5vRzl4OHJWTzdUU21WRkR3PT0K";

/// A folder for the files, and a place among what Windows keeps for this person.
struct Folder(PathBuf, String);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("nodedesk-update-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        Self(folder, format!(r"Software\nodedesk-update-{name}-{}", std::process::id()))
    }

    fn user(&self) -> RegKey {
        RegKey::predef(HKEY_CURRENT_USER).create_subkey(&self.1).unwrap().0
    }

    /// What Windows would run after the next sign-in.
    fn once(&self) -> Option<String> {
        self.user().open_subkey(ONCE).and_then(|once| once.get_value("NodeDesk")).ok()
    }

    fn files(&self) -> Vec<String> {
        let names = fs::read_dir(&self.0).unwrap().map(|file| file.unwrap().file_name().into_string().unwrap());
        let mut names: Vec<_> = names.collect();
        names.sort();
        names
    }

    fn updater(&self) -> Updater {
        Updater::new(self.0.clone(), self.user(), |_| {})
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
        RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(&self.1).ok();
    }
}

fn version(text: &str) -> Version {
    Version::parse(text).unwrap()
}

fn state(updater: &Updater) -> Stage {
    hold(&updater.status).state
}

fn news(version: &str, url: &str) -> String {
    let offer = serde_json::json!({ "url": url, "signature": SIGNATURE });
    serde_json::json!({ "version": version, "platforms": { PLATFORM: offer } }).to_string()
}

/// Announces a version and hands out its setup file. Remembers from where on that was asked for.
async fn serve(version: &'static str, setup: &'static [u8]) -> (String, Arc<Mutex<Vec<usize>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (address, asked) = (format!("http://{}", listener.local_addr().unwrap()), Arc::<Mutex<Vec<usize>>>::default());
    let (here, seen) = (address.clone(), asked.clone());
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut request = vec![];
            while !request.ends_with(b"\r\n\r\n") {
                request.push(stream.read_u8().await.unwrap());
            }
            let request = String::from_utf8(request).unwrap().to_lowercase();
            let (status, body) = if request.starts_with("get /news ") {
                ("200 OK", news(version, &format!("{here}/setup")).into_bytes())
            } else {
                let range = request.lines().find_map(|line| line.strip_prefix("range: bytes=")?.strip_suffix('-'));
                let from = range.map_or(0, |from| from.parse().unwrap());
                hold(&seen).push(from);
                match (from, setup.get(from..)) {
                    (0, _) => ("200 OK", setup.to_vec()),
                    (_, Some(rest)) if !rest.is_empty() => ("206 Partial Content", rest.to_vec()),
                    _ => ("416 Range Not Satisfiable", vec![]),
                }
            };
            let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            stream.write_all(&[head.into_bytes(), body].concat()).await.unwrap();
            stream.shutdown().await.ok();
        }
    });
    (format!("{address}/news"), asked)
}

async fn look(updater: &Updater, news: &str) -> Answer {
    let web = nodedesk_account::web().unwrap().build().unwrap();
    updater.look(&web, news, TEST_KEY, &version("2.0.0-preview.1")).await
}

#[test]
fn only_a_newer_version_for_this_pc_counts() {
    let newer = |offered: &str, mine: &str| {
        serde_json::from_str::<News>(&news(offered, "")).unwrap().newer(&version(mine)).is_some()
    };
    assert!(newer("2.0.0-preview.2", "2.0.0-preview.1"));
    assert!(newer("2.0.0-preview.10", "2.0.0-preview.9"));
    assert!(newer("2.0.0", "2.0.0-preview.9"));
    assert!(!newer("2.0.0-preview.1", "2.0.0-preview.1"));
    assert!(!newer("1.9.0", "2.0.0-preview.1"));
    assert!(!newer("../../evil", "2.0.0-preview.1"));
    let other = r#"{"version":"9.0.0","platforms":{}}"#;
    assert!(serde_json::from_str::<News>(other).unwrap().newer(&version("1.0.0")).is_none());
}

#[test]
fn only_the_signed_file_counts_and_only_as_its_own_version() {
    let folder = Folder::new("signed");
    let file = folder.0.join("setup");
    let is_right = |number: &str, signature: &str, key: &str| {
        check(&file, &Ready { version: version(number), signature: signature.into() }, key).is_some()
    };
    assert!(!is_right("9.9.9", SIGNATURE, TEST_KEY), "there is no file");
    fs::write(&file, SETUP).unwrap();
    assert!(is_right("9.9.9", SIGNATURE, TEST_KEY));
    assert!(!is_right("10.0.0", SIGNATURE, TEST_KEY), "an old one that is announced as new");
    assert!(!is_right("9.9.9", SIGNATURE, KEY), "signed by somebody else");
    for wrong in ["", "AAAA", &SIGNATURE[..SIGNATURE.len() - 8], TEST_KEY] {
        assert!(!is_right("9.9.9", wrong, TEST_KEY), "{wrong}");
    }
    for wrong in ["", "AAAA", &TEST_KEY[..TEST_KEY.len() - 8], SIGNATURE] {
        assert!(!is_right("9.9.9", SIGNATURE, wrong), "{wrong}");
    }
    // The comment is signed as well.
    let packed = String::from_utf8(BASE64.decode(SIGNATURE.as_bytes()).unwrap()).unwrap();
    assert!(packed.contains("9.9.9"));
    assert!(!is_right("9.9.8", &BASE64.encode(packed.replace("9.9.9", "9.9.8").as_bytes()), TEST_KEY));
    fs::write(&file, b"test installeR").unwrap();
    assert!(!is_right("9.9.9", SIGNATURE, TEST_KEY));
}

#[test]
fn the_key_of_the_project_can_be_read() {
    let text = String::from_utf8(BASE64.decode(KEY.trim().as_bytes()).unwrap()).unwrap();
    let key = BASE64.decode(text.lines().nth(1).unwrap().as_bytes()).unwrap();
    assert!(key.starts_with(b"Ed") && key.len() == 2 + 8 + 32);
}

#[tokio::test]
async fn a_new_version_is_fetched_once_and_replaces_older_ones() {
    let folder = Folder::new("fetched");
    fs::write(folder.0.join("NodeDesk-2.0.0-preview.1.exe"), "old").unwrap();
    let (news, asked) = serve("9.9.9", SETUP).await;
    let updater = folder.updater();
    look(&updater, &news).await.unwrap();
    look(&updater, &news).await.unwrap();
    // After a restart the file is still there.
    let again = folder.updater();
    look(&again, &news).await.unwrap();
    assert_eq!((state(&updater), state(&again)), (Stage::Ready, Stage::Ready));
    assert_eq!(*hold(&asked), [0]);
    assert_eq!(folder.files(), ["NodeDesk-9.9.9.exe"]);
    assert_eq!(fs::read(folder.0.join("NodeDesk-9.9.9.exe")).unwrap(), SETUP);
}

#[tokio::test]
async fn two_looks_at_once_fetch_it_only_once() {
    let folder = Folder::new("twice");
    let updater = folder.updater();
    let (news, asked) = serve("9.9.9", SETUP).await;
    let (one, other) = tokio::join!(look(&updater, &news), look(&updater, &news));
    assert_eq!((one, other), (Ok(()), Ok(())));
    assert_eq!((state(&updater), hold(&asked).len()), (Stage::Ready, 1));
    assert_eq!(folder.files(), ["NodeDesk-9.9.9.exe"]);
}

#[tokio::test]
async fn nothing_is_left_when_there_is_nothing_newer() {
    let folder = Folder::new("newest");
    fs::write(folder.0.join("NodeDesk-2.0.0-preview.1.exe"), "old").unwrap();
    let updater = folder.updater();
    look(&updater, &serve("2.0.0-preview.1", SETUP).await.0).await.unwrap();
    assert_eq!((state(&updater), folder.files().len()), (Stage::None, 0));
}

#[tokio::test]
async fn a_version_that_was_taken_back_is_forgotten() {
    let folder = Folder::new("taken-back");
    let updater = folder.updater();
    look(&updater, &serve("9.9.9", SETUP).await.0).await.unwrap();
    assert_eq!(state(&updater), Stage::Ready);
    look(&updater, &serve("2.0.0-preview.1", SETUP).await.0).await.unwrap();
    assert_eq!((state(&updater), hold(&updater.ready).clone(), folder.files().len()), (Stage::None, None, 0));
}

#[tokio::test]
async fn a_download_goes_on_where_it_stopped() {
    let folder = Folder::new("goes-on");
    let (news, asked) = serve("9.9.9", SETUP).await;
    for have in [5, SETUP.len()] {
        fs::write(folder.0.join("NodeDesk-9.9.9.part"), &SETUP[..have]).unwrap();
        look(&folder.updater(), &news).await.unwrap();
        assert_eq!(fs::read(folder.0.join("NodeDesk-9.9.9.exe")).unwrap(), SETUP);
        fs::remove_file(folder.0.join("NodeDesk-9.9.9.exe")).unwrap();
    }
    assert_eq!(*hold(&asked), [5, SETUP.len()]);
}

#[tokio::test]
async fn a_wrong_file_is_never_offered_and_not_fetched_for_ever() {
    let folder = Folder::new("wrong");
    let (news, asked) = serve("9.9.9", b"evil installer").await;
    let updater = folder.updater();
    for _ in 0..TRIES {
        assert!(look(&updater, &news).await.is_err());
        assert_eq!(state(&updater), Stage::None);
    }
    look(&updater, &news).await.unwrap();
    assert_eq!((state(&updater), hold(&updater.ready).clone()), (Stage::Failed, None));
    assert_eq!(hold(&asked).len(), TRIES as usize);
    assert_eq!(folder.files(), ["tries.json"]);
}

#[tokio::test]
async fn what_is_ready_stays_until_something_newer_is_there() {
    let folder = Folder::new("stays");
    let updater = folder.updater();
    look(&updater, &serve("9.9.9", SETUP).await.0).await.unwrap();
    // The signature belongs to 9.9.9, so this one cannot be used.
    let (newer, _) = serve("9.9.10", SETUP).await;
    for _ in 0..=TRIES {
        look(&updater, &newer).await.ok();
        let ready = hold(&updater.ready).clone().map(|ready| ready.version);
        assert_eq!((state(&updater), ready), (Stage::Ready, Some(version("9.9.9"))));
        assert!(folder.0.join("NodeDesk-9.9.9.exe").is_file());
    }
}

#[tokio::test]
async fn a_setup_that_fails_is_tried_a_few_times() {
    // It is signed, but it is no program, so Windows cannot run it.
    let folder = Folder::new("fails");
    let (news, asked) = serve("9.9.9", SETUP).await;
    let updater = folder.updater();
    for _ in 0..TRIES {
        look(&updater, &news).await.unwrap();
        assert_eq!(state(&updater), Stage::Ready);
        assert_eq!(updater.install(TEST_KEY).await, Err(FAILED.into()));
        assert_eq!(folder.once(), None);
    }
    assert_eq!(state(&updater), Stage::Failed);
    look(&updater, &news).await.unwrap();
    assert_eq!((state(&updater), hold(&asked).len()), (Stage::Failed, 1));
    // Nothing is ready, so there is nothing to do.
    assert_eq!(updater.install(TEST_KEY).await, Ok(()));
}

#[tokio::test]
async fn a_file_that_changed_on_the_disk_is_not_run() {
    let folder = Folder::new("changed");
    let updater = folder.updater();
    look(&updater, &serve("9.9.9", SETUP).await.0).await.unwrap();
    fs::write(folder.0.join("NodeDesk-9.9.9.exe"), b"test installeR").unwrap();
    assert!(updater.install(TEST_KEY).await.is_err());
    assert!(folder.files().is_empty(), "{:?}", folder.files());
}

#[test]
fn windows_finishes_what_was_interrupted() {
    let folder = Folder::new("interrupted");
    let updater = folder.updater();
    updater.finish_later(None);
    assert_eq!(folder.once(), None);
    updater.finish_later(Some(Path::new(r"C:\Users\Ann B\NodeDesk-9.9.9.exe")));
    assert_eq!(folder.once().unwrap(), r#""C:\Users\Ann B\NodeDesk-9.9.9.exe" /S /NS /R /ARGS --background"#);
    updater.finish_later(None);
    assert_eq!(folder.once(), None);
}

#[test]
fn only_a_complete_installation_counts() {
    let folder = Folder::new("complete");
    let updater = folder.updater();
    let installed = || updater.installed(&version("2.0.0-preview.2")).to_string();
    assert_eq!(installed(), "2.0.0-preview.2", "Windows knows nothing about it");
    let (entry, _) = folder.user().create_subkey(INSTALLED).unwrap();
    for (noted, counts) in [
        ("2.0.0-preview.1", "2.0.0-preview.1"),
        ("1.8.0-preview.1", "1.8.0-preview.1"),
        ("2.0.0-preview.2", "2.0.0-preview.2"),
        ("2.0.0", "2.0.0-preview.2"),
        ("something else", "2.0.0-preview.2"),
    ] {
        entry.set_value("DisplayVersion", &noted).unwrap();
        assert_eq!(installed(), counts, "{noted}");
    }
}

#[test]
fn windows_says_how_much_space_is_left() {
    assert!(free(&std::env::temp_dir()).unwrap() > 0);
    assert_eq!(free(Path::new(r"C:\no such folder\here")), None);
}

#[test]
fn an_update_waits_a_day_for_files_and_not_longer() {
    let (mut patience, start) = (Patience::default(), Instant::now());
    let at = |hours: u64| start + Duration::from_secs(hours * 60 * 60);
    assert!(!patience.waits(false, at(0)));
    assert!(patience.waits(true, at(1)) && patience.waits(true, at(24)));
    assert!(!patience.waits(true, at(25)) && !patience.waits(true, at(26)));
    assert!(!patience.waits(false, at(27)), "they are done");
    assert!(patience.waits(true, at(28)) && patience.waits(true, at(51)), "others have a day of their own");
    assert!(include_str!("../../../../../docs/one-app.md").contains(FILES));
}

#[test]
fn a_running_setup_is_noticed() {
    let folder = Folder::new("running");
    assert!(!runs_in(&folder.0) && !runs_in(&folder.0.join("missing")));
    let program = folder.0.join("NodeDesk-9.9.9.exe");
    fs::copy(PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(r"System32\PING.EXE"), &program).unwrap();
    assert!(!runs_in(&folder.0));
    let mut run = Command::new(&program).args(["-n", "30", "127.0.0.1"]).stdout(Stdio::null()).spawn().unwrap();
    assert!(runs_in(&folder.0));
    run.kill().unwrap();
    run.wait().unwrap();
    // Windows may hold the file for a moment longer.
    assert!((0..50).any(|_| {
        std::thread::sleep(Duration::from_millis(100));
        !runs_in(&folder.0)
    }));
}
