//! With keys that are thrown away and a server on this computer. Only the ignored test asks GitHub.

mod server;

use super::*;
use blake2::{Blake2b512, Digest};
use data_encoding::BASE64;
use ring::signature::{Ed25519KeyPair, KeyPair};
use serde_json::json;
use server::{Does, Server};
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::mpsc::channel;
use std::time::Duration;

// Made with the updater of Tauri and a key that was thrown away, for a file named NodeDesk-9.9.9.exe. The tests of
// the PC's `update.rs` have the same, so both read the same signature in the same way.
const SETUP: &[u8] = b"test installer";
const SETUP_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDI1OEUzMkI4NzBEMDFCOTYKUldTV0c5Qnd1REtPSlVLb0Q4UVErbmpoSjBXNGlJWjkrN25wNTY3MmREN28rQjZBelZJVTdLWEcK";
const SETUP_SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTV0c5Qnd1REtPSmF0a2U5T0lha2tzbnphY2h2ZGRZMEZpRUt2UWlJMEluTVU1cmUrK1JTN1RvR2s5MzRMM0dVdGQ5UmFtYlFyY0dTeTRwVFBsOE14VXp0UG9iTG1jWXdNPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MDQ5NzY1CWZpbGU6Tm9kZURlc2stOS45LjkuZXhlCkVZdmhYVU1IUTJEbHhFcTZOMUF4MHRHRUxpK1pUejZNQXVZbldOZGl3SzdqNXFEangzUUYxa3lQVlhpVXExUDlRSERnbm5vRzl4OHJWTzdUU21WRkR3PT0K";
/// The published list, as it was on 28 December 2026.
const PUBLISHED: &[u8] = include_bytes!("tests/2.1.1.json");

const PLATFORM: &str = "android";
const KIND: &str = ".apk";
/// What stands for the phone app.
const APP: &[u8] = b"the app of a phone, only much smaller";
const FILE: &str = "/v9.9.9/NodeDesk-Android.apk";
const LIST: &str = "/latest.json";
/// Long enough for a busy computer.
const LONG: Duration = Duration::from_secs(60);
const SHORT: Duration = Duration::from_secs(2);

/// Signs as the last step of publishing does.
struct Signer(Ed25519KeyPair);

impl Signer {
    fn new(seed: u8) -> Self {
        Self(Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap())
    }

    /// In the form of `update.pub`.
    fn key(&self) -> String {
        let line = BASE64.encode(&[&b"Ed"[..], &[1; 8], self.0.public_key().as_ref()].concat());
        BASE64.encode(format!("untrusted comment: a key for tests\n{line}\n").as_bytes())
    }

    fn sign(&self, comment: &str, file: &[u8]) -> String {
        let one = self.0.sign(&Blake2b512::digest(file));
        let both = self.0.sign(&[one.as_ref(), comment.as_bytes()].concat());
        pack(&[&b"ED"[..], &[1; 8], one.as_ref()].concat(), comment, both.as_ref())
    }

    fn app(&self, version: &str, file: &[u8]) -> String {
        self.sign(&format!("timestamp:1798406877\tfile:NodeDesk-{version}.apk"), file)
    }
}

fn pack(one: &[u8], comment: &str, both: &[u8]) -> String {
    let (one, both) = (BASE64.encode(one), BASE64.encode(both));
    BASE64.encode(format!("untrusted comment: a signature\n{one}\ntrusted comment: {comment}\n{both}\n").as_bytes())
}

fn unpack(signature: &str) -> String {
    String::from_utf8(BASE64.decode(signature.as_bytes()).unwrap()).unwrap()
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("nodedesk-news-{name}-{}", std::process::id()));
        fs::remove_dir_all(&folder).ok();
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn files(&self) -> Vec<String> {
        let names = fs::read_dir(&self.0).unwrap().map(|file| file.unwrap().file_name().into_string().unwrap());
        let mut names: Vec<_> = names.collect();
        names.sort();
        names
    }

    fn part(&self) -> PathBuf {
        self.0.join("NodeDesk-9.9.9.part")
    }

    fn whole(&self) -> PathBuf {
        self.0.join("NodeDesk-9.9.9.apk")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn version(text: &str) -> Version {
    Version::parse(text).unwrap()
}

fn offer(number: &str, signature: &str) -> Offer {
    Offer { version: version(number), url: String::new(), signature: signature.into(), size: None, sdk: None }
}

/// The real one, only with another patience.
fn web(patience: Duration) -> Web {
    let mut web = Web::new().unwrap();
    (web.patience, web.silence) = (patience, patience);
    web
}

/// A list as section 2 of the plan has it.
fn list(number: &str, url: &str, signature: &str) -> Value {
    json!({
        "version": number,
        "pub_date": "2027-01-04T20:00:00Z",
        "platforms": {
            "windows-x86_64": { "signature": SETUP_SIGNATURE, "url": "https://example.com/NodeDesk-Setup-x64.exe" },
            PLATFORM: { "signature": signature, "url": url, "size": APP.len(), "code": 20012, "sdk": 28 },
        }
    })
}

/// A server that offers the app in version 9.9.9, and who trusts it.
async fn world() -> (Server, Source) {
    let (server, signer) = (Server::new().await, Signer::new(7));
    server.put(LIST, list("9.9.9", &server.at(FILE), &signer.app("9.9.9", APP)).to_string(), Does::Right);
    server.put(FILE, APP, Does::Right);
    let source = Source::at(&server.at(LIST), &signer.key());
    (server, source)
}

async fn find(source: &Source, web: &Web) -> Result<Option<Offer>, Trouble> {
    source.find(web, PLATFORM, KIND, &version("2.0.0-preview.12")).await
}

/// Looks and loads, as after a touch on the button. Also says which steps there were.
async fn touch(source: &Source, web: &Web, folder: &Folder) -> (Result<PathBuf, Trouble>, Vec<Step>) {
    let (offer, mut steps) = (find(source, web).await.unwrap().unwrap(), vec![]);
    let done = source.load(web, &offer, KIND, &folder.0, |step| steps.push(step)).await;
    (done, steps)
}

fn is_answer(trouble: &Trouble, status: u16, gone: bool) -> bool {
    match trouble {
        Trouble::Gone(it) => gone && *it == status,
        Trouble::Answer(it) => !gone && *it == status,
        _ => false,
    }
}

// ----- the list -----

#[test]
fn only_a_newer_version_counts() {
    let newer = |offered: &str, mine: &str| {
        newer(list(offered, "", "").to_string().as_bytes(), PLATFORM, &version(mine)).unwrap().is_some()
    };
    assert!(newer("2.0.0-preview.2", "2.0.0-preview.1"));
    assert!(newer("2.0.0-preview.10", "2.0.0-preview.9"));
    assert!(newer("2.0.0", "2.0.0-preview.9"));
    assert!(!newer("2.0.0-preview.1", "2.0.0-preview.1"));
    assert!(!newer("2.0.0-preview.9", "2.0.0-preview.10"));
    assert!(!newer("1.9.0", "2.0.0-preview.1"));
}

#[test]
fn everything_in_the_offer_is_read() {
    let mine = version("2.0.0-preview.11");
    let read = |list: Value| newer(list.to_string().as_bytes(), PLATFORM, &mine).unwrap().unwrap();
    let full = read(list("2.0.0-preview.12", "https://here", "proof"));
    let (url, size) = ("https://here".into(), Some(APP.len() as u64));
    assert_eq!(full, Offer { url, size, sdk: Some(28), ..offer("2.0.0-preview.12", "proof") });
    // The first PCs had only these two fields.
    let short = json!({ "version": "9.9.9", "platforms": { PLATFORM: { "url": "a", "signature": "b" } } });
    assert_eq!((read(short.clone()).size, read(short).sdk), (None, None));
    // Three times this, and a phone would believe it has room.
    let mut huge = list("9.9.9", "", "");
    huge["platforms"][PLATFORM]["size"] = json!(u64::MAX);
    assert_eq!(read(huge).size, None);
}

#[test]
fn a_version_for_a_newer_android_is_noticed() {
    let needs = |sdk| Offer { sdk, ..offer("9.9.9", "") };
    assert!(needs(None).fits(28) && needs(Some(28)).fits(28) && needs(Some(28)).fits(36));
    assert!(!needs(Some(29)).fits(28) && !needs(Some(u32::MAX)).fits(36));
}

#[test]
fn a_list_can_take_a_version_back() {
    let mine = version("2.0.0-preview.12");
    let nothing = |text: &str| newer(text.as_bytes(), PLATFORM, &mine).unwrap().is_none();
    assert!(nothing(r#"{"version":"0.0.0","platforms":{}}"#));
    // Only for the phone.
    assert!(nothing(r#"{"version":"9.9.9","platforms":{"windows-x86_64":{"url":"a","signature":"b"}}}"#));
}

#[test]
fn a_mistake_in_the_entry_for_the_pc_does_not_harm_the_phone() {
    for broken in [json!(null), json!(7), json!({}), json!({ "url": 5 })] {
        let mut list = list("9.9.9", "a", "b");
        list["platforms"]["windows-x86_64"] = broken;
        assert!(newer(list.to_string().as_bytes(), PLATFORM, &version("1.0.0")).unwrap().is_some());
    }
}

#[test]
fn a_damaged_list_offers_nothing() {
    let read = |list: &[u8]| newer(list, PLATFORM, &version("1.0.0"));
    let good = list("9.9.9", "a", "b");
    let with = |name: &str, value: Value| {
        let mut list = good.clone();
        list["platforms"][PLATFORM][name] = value;
        list
    };
    let mut wrong = vec![
        vec![],
        vec![0xff; 100],
        b"<html>Not here</html>".to_vec(),
        b"[]".to_vec(),
        b"null".to_vec(),
        b"{}".to_vec(),
        b"{\"version\":\"9.9.9\"}".to_vec(),
        "[".repeat(60_000).into_bytes(),
        good.to_string().as_bytes()[..200].to_vec(),
    ];
    for number in ["../../evil", "", "9", "9.9.9/../..", "v9.9.9", " 9.9.9", "99999999999999999999.0.0"] {
        wrong.push(list(number, "a", "b").to_string().into());
    }
    for (name, value) in [
        ("url", json!(null)),
        ("signature", json!(["b"])),
        ("size", json!(-1)),
        ("sdk", json!("28")),
        ("sdk", json!(1u64 << 40)),
    ] {
        wrong.push(with(name, value).to_string().into());
    }
    for wrong in wrong {
        assert!(matches!(read(&wrong), Err(Trouble::Damaged)), "{}", String::from_utf8_lossy(&wrong));
    }
    let long = |length: usize| format!("{good}{}", " ".repeat(length - good.to_string().len()));
    assert!(read(long(64 << 10).as_bytes()).unwrap().is_some());
    assert!(matches!(read(long(65 << 10).as_bytes()), Err(Trouble::Large)));
}

/// The PCs since preview.3 read every entry, and one without these two fields leaves all of them without updates.
/// So this is about the check in `installer/windows/sign-update.sh` before anything is published.
#[test]
fn the_installed_pcs_can_still_read_the_list() {
    // As in `update.rs` of preview.3, and in every version since then.
    #[derive(Deserialize)]
    struct News {
        version: String,
        platforms: HashMap<String, OldOffer>,
    }
    #[derive(Deserialize)]
    struct OldOffer {
        url: String,
        signature: String,
    }
    let good = list("2.0.0-preview.12", "https://here", "proof");
    let mut news: News = serde_json::from_str(&good.to_string()).unwrap();
    let setup = news.platforms.remove("windows-x86_64").unwrap();
    assert_eq!((news.version.as_str(), setup.signature.as_str()), ("2.0.0-preview.12", SETUP_SIGNATURE));
    assert!(setup.url.ends_with(".exe"));
    for field in ["url", "signature"] {
        let mut bad = good.clone();
        bad["platforms"][PLATFORM].as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_str::<News>(&bad.to_string()).is_err(), "without {field}");
    }
}

// ----- the signature -----

#[test]
fn the_published_signature_proves_its_version_without_the_file() {
    let offer = newer(PUBLISHED, "windows-x86_64", &version("2.1.0")).unwrap().unwrap();
    assert_eq!(offer.version, version("2.1.1"));
    // This also holds the key: with another one in `update.pub`, no installed NodeDesk gets a new version any more.
    assert!(named(&offer, ".exe", KEY));
    assert!(!named(&offer, ".apk", KEY), "the one for the PC is none for a phone");
    assert!(!named(&offer, "", KEY));
    for number in ["2.1.0", "2.1.2", "2.1.1-preview.1", "2.1.1+1"] {
        assert!(!named(&Offer { version: version(number), ..offer.clone() }, ".exe", KEY), "{number}");
    }
    for key in [SETUP_KEY, &Signer::new(7).key()] {
        assert!(!named(&offer, ".exe", key), "somebody else's key");
    }
}

/// `installer/windows/sign-update.sh` runs this with the file `NodeDesk-<version>.exe` or `.apk` and its `.sig` beside it.
#[test]
#[ignore = "needs a file that was signed"]
fn what_was_just_signed_is_accepted() {
    let file = std::path::PathBuf::from(std::env::var("NODEDESK_SIGNED").unwrap());
    let key = std::env::var("NODEDESK_SIGNED_KEY").unwrap();
    let name = file.file_name().unwrap().to_str().unwrap();
    let (number, kind) = name.strip_prefix("NodeDesk-").unwrap().split_at(name.len() - "NodeDesk-".len() - 4);
    let signature = fs::read_to_string(file.with_file_name(format!("{name}.sig"))).unwrap();
    assert!(check(&file, &version(number), kind, &signature, &key).is_some());
    assert!(check(&file, &version("99.0.0"), kind, &signature, &key).is_none(), "only as its own version");
}

#[test]
fn only_the_signed_file_counts_and_only_as_its_own_version() {
    let folder = Folder::new("signed");
    let file = folder.0.join("setup");
    let is_right = |number: &str, kind: &str, signature: &str, key: &str| {
        let whole = check(&file, &version(number), kind, signature, key).is_some();
        // What is right with the file must be right without it.
        assert!(!whole || named(&offer(number, signature), kind, key));
        whole
    };
    assert!(!is_right("9.9.9", ".exe", SETUP_SIGNATURE, SETUP_KEY), "there is no file");
    fs::write(&file, SETUP).unwrap();
    assert!(is_right("9.9.9", ".exe", SETUP_SIGNATURE, SETUP_KEY));
    assert!(!is_right("10.0.0", ".exe", SETUP_SIGNATURE, SETUP_KEY), "an old one that is announced as new");
    assert!(!is_right("9.9.9", ".apk", SETUP_SIGNATURE, SETUP_KEY), "a setup file is no app");
    assert!(!is_right("9.9.9", ".exe", SETUP_SIGNATURE, KEY), "signed by somebody else");
    for wrong in [&b"test installeR"[..], b"", b"test installer ", b"test installe"] {
        fs::write(&file, wrong).unwrap();
        assert!(!is_right("9.9.9", ".exe", SETUP_SIGNATURE, SETUP_KEY));
        assert!(named(&offer("9.9.9", SETUP_SIGNATURE), ".exe", SETUP_KEY), "without the file nobody can know");
    }
    // And the app of a phone is no setup file.
    let signer = Signer::new(7);
    fs::write(&file, APP).unwrap();
    assert!(is_right("9.9.9", ".apk", &signer.app("9.9.9", APP), &signer.key()));
    assert!(!is_right("9.9.9", ".exe", &signer.app("9.9.9", APP), &signer.key()));
}

#[test]
fn a_changed_signature_proves_nothing() {
    let signer = Signer::new(7);
    let (good, key) = (signer.app("9.9.9", APP), signer.key());
    let proves = |signature: &str, key: &str| named(&offer("9.9.9", signature), KIND, key);
    assert!(proves(&good, &key) && proves(&format!("\n {good} \r\n"), &format!("{key}\n")));
    for wrong in ["", " ", "AAAA", "ä", &good[..good.len() - 8], &good[..4], &key] {
        assert!(!proves(wrong, &key), "{wrong}");
    }
    for wrong in ["", " ", "AAAA", "ä", &key[..key.len() - 8], &good, &Signer::new(8).key()] {
        assert!(!proves(&good, wrong), "{wrong}");
    }
    let text = unpack(&good);
    for (from, to) in [
        ("9.9.9", "9.9.8"),
        (".apk", ".exe"),
        ("timestamp:1", "timestamp:2"),
        ("trusted comment: t", "t"),
        ("RUQ", "RWQ"),
    ] {
        assert!(text.contains(from), "{from}");
        assert!(!proves(&BASE64.encode(text.replace(from, to).as_bytes()), &key), "{from}");
    }
    // The old one, passed off as a new one.
    let old = BASE64.encode(unpack(&signer.app("9.9.8", APP)).replace("9.9.8", "9.9.9").as_bytes());
    assert!(!proves(&old, &key));
}

/// The second signature is about the first one and the line, without a border in between.
#[test]
fn nobody_can_move_the_border_between_signature_and_name() {
    let signer = Signer::new(7);
    let comment = "timestamp:1798406877\tfile:NodeDesk-9.9.9.apk";
    let one = signer.0.sign(&Blake2b512::digest(APP));
    let both = signer.0.sign(&[one.as_ref(), comment.as_bytes()].concat());
    let head = [b"ED", &[1; 8][..], one.as_ref()].concat();
    let proves = |head: &[u8], comment: &str| {
        named(&offer("9.9.9", &pack(head, comment, both.as_ref())), KIND, &signer.key())
    };
    assert!(proves(&head, comment));
    let (moved, rest) = comment.split_at(comment.find("file:").unwrap());
    assert!(!proves(&[&head, moved.as_bytes()].concat(), rest));
}

/// Somebody who can change the list has all signatures that were ever published, and can put them together anew.
#[test]
fn signatures_of_two_versions_cannot_be_mixed() {
    let (folder, signer) = (Folder::new("mixed"), Signer::new(7));
    let (key, file) = (signer.key(), folder.0.join("app"));
    fs::write(&file, APP).unwrap();
    let old = unpack(&signer.app("9.9.8", b"the app of version 9.9.8"));
    let new = unpack(&signer.app("9.9.9", APP));
    let lines: Vec<_> = old.lines().zip(new.lines()).collect();
    for mix in 0..16 {
        let pick = |at: usize| if mix >> at & 1 == 1 { lines[at].1 } else { lines[at].0 };
        let mixed = BASE64.encode([pick(0), pick(1), pick(2), pick(3)].join("\n").as_bytes());
        // Nobody has signed the first line, and it says nothing.
        let (all_old, all_new) = (mix >> 1 == 0, mix >> 1 == 7);
        assert_eq!(named(&offer("9.9.8", &mixed), KIND, &key), all_old, "{mix}");
        assert_eq!(named(&offer("9.9.9", &mixed), KIND, &key), all_new, "{mix}");
        assert_eq!(check(&file, &version("9.9.9"), KIND, &mixed, &key).is_some(), all_new, "{mix}");
        assert!(check(&file, &version("9.9.8"), KIND, &mixed, &key).is_none(), "{mix}");
    }
}

#[test]
fn the_name_must_be_the_whole_name() {
    let signer = Signer::new(7);
    let proves = |comment: &str| named(&offer("9.9.9", &signer.sign(comment, APP)), KIND, &signer.key());
    assert!(proves("file:NodeDesk-9.9.9.apk") && proves("timestamp:1\tfile:NodeDesk-9.9.9.apk\thashed"));
    for other in [
        "",
        "NodeDesk-9.9.9.apk",
        "file:NodeDesk-9.9.9.apk.old",
        "file:old-NodeDesk-9.9.9.apk",
        "file:NodeDesk-9.9.9.apk ",
    ] {
        assert!(!proves(other), "{other}");
    }
}

// ----- the offer -----

#[test]
fn only_files_of_this_project_are_offered() {
    let signer = Signer::new(7);
    let real = Source { key: signer.key(), ..Source::real() };
    let offers = |source: &Source, url: &str| {
        let list = list("9.9.9", url, &signer.app("9.9.9", APP)).to_string();
        match source.choose(list.as_bytes(), PLATFORM, KIND, &version("2.0.0")) {
            Ok(offer) => offer.is_some_and(|offer| offer.url == url),
            Err(trouble) => {
                assert!(matches!(trouble, Trouble::Damaged));
                false
            }
        }
    };
    assert!(offers(&real, "https://github.com/berkkarabacak/nodedesk/releases/download/v9.9.9/NodeDesk-Android.apk"));
    for wrong in [
        "", "NodeDesk-Android.apk",
        "http://github.com/berkkarabacak/nodedesk/releases/download/v9.9.9/NodeDesk-Android.apk",
        "https://github.com/berkkarabacak/nodedesk/releases/download/v9.9.8/NodeDesk-Android.apk",
        "https://github.com/berkkarabacak/nodedesk/releases/download/v9.9.90/NodeDesk-Android.apk",
        "https://github.com/berkkarabacak/nodedesk/releases/download/v9.9.9/",
        "https://github.com/berkkarabacak/nodedesk/releases/download/v9.9.9/../../../../../evil/app/releases/download/v1/a.apk",
        "https://github.com/berkkarabacak/nodedesk/releases/download/v9.9.9/%2e%2e/a.apk",
        "https://github.com/berkkarabacak/nodedesk/releases/download/v9.9.9/.\t./a.apk",
        "https://github.com/berkkarabacak/nodedesk/releases/download/v9.9.9/..\\a.apk",
        "https://github.com/berkkarabacak/nodedesk/releases/download/v9.9.9//a.apk",
        "https://github.com/berkkarabacak/nodedesk/releases/download/v9.9.9/a.apk?b",
        "https://github.com/berkkarabacak/nodedesk/releases/download/v9.9.9/a.apk#b",
        "https://github.com/somebody/nodedesk/releases/download/v9.9.9/NodeDesk-Android.apk",
        "https://github.com.example.com/berkkarabacak/nodedesk/releases/download/v9.9.9/NodeDesk-Android.apk",
        "https://github.com@example.com/berkkarabacak/nodedesk/releases/download/v9.9.9/NodeDesk-Android.apk",
        " https://github.com/berkkarabacak/nodedesk/releases/download/v9.9.9/NodeDesk-Android.apk",
    ] {
        assert!(!offers(&real, wrong), "{wrong}");
    }
    // A pretended list may only offer what lies beside it.
    for list in ["http://10.0.2.2:8812/try/latest.json", "http://10.0.2.2:8812/try/latest.json?a/b"] {
        let pretended = Source::at(list, &signer.key());
        for (url, fine) in [
            ("http://10.0.2.2:8812/try/a.apk", true),
            ("http://10.0.2.2:8812/try/v9.9.9/a.apk", true),
            ("http://10.0.2.2:8812/a.apk", false),
            ("http://10.0.2.2:8813/try/a.apk", false),
        ] {
            assert_eq!(offers(&pretended, url), fine, "{url}");
        }
    }
    assert!(!offers(&Source::at("http://10.0.2.2:8812", &signer.key()), "http://10.0.2.3/a.apk"));
}

#[test]
fn only_the_key_of_this_project_counts() {
    let source = Source::real();
    assert_eq!((source.list.as_str(), source.key.as_str(), &source.folder), (NEWS, KEY, &None));
    let url = format!("{HOME}v9.9.9/NodeDesk-Android.apk");
    let list = list("9.9.9", &url, &Signer::new(7).app("9.9.9", APP)).to_string();
    let offer = source.choose(list.as_bytes(), PLATFORM, KIND, &version("2.0.0"));
    assert!(matches!(offer, Err(Trouble::Damaged)), "signed by somebody else");
    // And whoever builds NodeDesk with a key of their own gets nothing from the published list.
    let other = Source { key: Signer::new(7).key(), ..Source::real() };
    let ask = |source: &Source| source.choose(PUBLISHED, "windows-x86_64", ".exe", &version("2.1.0"));
    assert!(ask(&source).unwrap().is_some());
    assert!(matches!(ask(&other), Err(Trouble::Damaged)));
}

#[tokio::test]
async fn a_new_version_is_found_and_loaded_once() {
    let (folder, web, (server, source)) = (Folder::new("found"), web(LONG), world().await);
    let found = find(&source, &web).await.unwrap().unwrap();
    assert_eq!((found.version.to_string(), found.size, found.sdk), ("9.9.9".into(), Some(APP.len() as u64), Some(28)));
    assert_eq!(server.asked(), [LIST], "nothing is loaded before somebody wants it");
    fs::write(folder.0.join("NodeDesk-9.9.8.apk"), "old").unwrap();
    fs::write(folder.0.join("NodeDesk-9.9.7.part"), "older").unwrap();
    fs::write(folder.0.join("something else"), "").unwrap();
    let (done, steps) = touch(&source, &web, &folder).await;
    assert_eq!(done.unwrap(), folder.whole());
    assert_eq!(fs::read(folder.whole()).unwrap(), APP);
    assert_eq!(folder.files(), ["NodeDesk-9.9.9.apk", "something else"]);
    assert_eq!(server.asked(), [LIST, FILE]);
    assert_eq!(steps[0], Step::Moving(0));
    assert_eq!(steps[steps.len() - 2..], [Step::Moving(APP.len() as u64), Step::Checking]);
    // Before every installation the list is read again, and the whole file is checked again.
    let (again, steps) = touch(&source, &web, &folder).await;
    assert_eq!((again.unwrap(), steps, server.asked()), (folder.whole(), vec![Step::Checking], vec![LIST.into()]));
}

#[tokio::test]
async fn a_file_that_changed_on_the_disk_is_deleted() {
    let (folder, web, (server, source)) = (Folder::new("changed"), web(LONG), world().await);
    touch(&source, &web, &folder).await.0.unwrap();
    let mut changed = APP.to_vec();
    changed[3] ^= 1;
    fs::write(folder.whole(), changed).unwrap();
    server.asked();
    assert!(matches!(touch(&source, &web, &folder).await.0, Err(Trouble::Damaged)));
    assert_eq!((folder.files().len(), server.asked()), (0, vec![LIST.into()]));
    touch(&source, &web, &folder).await.0.unwrap();
    // The same number, but published once more with another file.
    let (signer, other) = (Signer::new(7), b"the same number, another file");
    server.put(LIST, list("9.9.9", &server.at(FILE), &signer.app("9.9.9", other)).to_string(), Does::Right);
    server.put(FILE, other, Does::Right);
    assert!(matches!(touch(&source, &web, &folder).await.0, Err(Trouble::Damaged)));
    touch(&source, &web, &folder).await.0.unwrap();
    assert_eq!(fs::read(folder.whole()).unwrap(), other);
}

#[tokio::test]
async fn whatever_happens_to_the_file_before_the_check_is_noticed() {
    let (folder, web, (_server, source)) = (Folder::new("before"), web(LONG), world().await);
    let offer = find(&source, &web).await.unwrap().unwrap();
    // First the one that was just loaded, then the one that was there already.
    for file in [folder.part(), folder.whole()] {
        let load = async |change: &dyn Fn()| {
            if file == folder.whole() {
                fs::write(&file, APP).unwrap();
            }
            source.load(&web, &offer, KIND, &folder.0, |step| if step == Step::Checking { change() }).await
        };
        assert!(matches!(load(&|| fs::write(&file, "another").unwrap()).await, Err(Trouble::Damaged)));
        assert!(folder.files().is_empty());
        // Android may empty the folder at any time. The person should not read that the file was damaged.
        let gone = load(&|| fs::remove_file(&file).unwrap()).await;
        assert!(matches!(gone, Err(Trouble::Disk(why)) if why.kind() == std::io::ErrorKind::NotFound));
        assert!(load(&|| {}).await.is_ok());
        fs::remove_file(folder.whole()).unwrap();
    }
}

/// Somebody taps twice, or the first call has not ended yet when the second one begins.
#[tokio::test]
async fn two_at_the_same_time_load_it_only_once() {
    let (folder, web, (server, source)) = (Folder::new("twice"), web(LONG), world().await);
    let offer = find(&source, &web).await.unwrap().unwrap();
    server.asked();
    fs::write(folder.part(), &APP[..5]).unwrap();
    let load = async || {
        let mut steps = vec![];
        (source.load(&web, &offer, KIND, &folder.0, |step| steps.push(step)).await.unwrap(), steps)
    };
    let (one, other) = tokio::join!(load(), load());
    assert_eq!((one.0, one.1[0]), (folder.whole(), Step::Moving(5)));
    assert_eq!(other, (folder.whole(), vec![Step::Checking]));
    assert_eq!((server.asked(), fs::read(folder.whole()).unwrap()), (vec![format!("{FILE} 5")], APP.to_vec()));
}

#[tokio::test]
async fn the_file_of_another_version_is_never_kept() {
    let (folder, web, (server, source)) = (Folder::new("other"), web(LONG), world().await);
    // It is signed as well, but it is not the one that was announced.
    server.put(FILE, b"the app of version 9.9.8", Does::Right);
    assert!(matches!(touch(&source, &web, &folder).await.0, Err(Trouble::Damaged)));
    assert!(folder.files().is_empty());
    // Its signature does not help either, because it names the version.
    let old = Signer::new(7).app("9.9.8", b"the app of version 9.9.8");
    server.put(LIST, list("9.9.9", &server.at(FILE), &old).to_string(), Does::Right);
    assert!(matches!(find(&source, &web).await, Err(Trouble::Damaged)));
}

#[tokio::test]
async fn an_offer_without_a_proof_is_not_even_loaded() {
    let (folder, web, (server, source)) = (Folder::new("proof"), web(LONG), world().await);
    let good = find(&source, &web).await.unwrap().unwrap();
    let elsewhere = Server::new().await;
    server.asked();
    for wrong in [
        Offer { version: version("9.9.10"), ..good.clone() },
        Offer { signature: SETUP_SIGNATURE.into(), ..good.clone() },
        Offer { url: elsewhere.at(FILE), ..good.clone() },
    ] {
        let done = source.load(&web, &wrong, KIND, &folder.0, |_| panic!("nothing should happen")).await;
        assert!(matches!(done, Err(Trouble::Damaged)));
    }
    assert!(server.asked().is_empty() && elsewhere.asked().is_empty() && folder.files().is_empty());
}

#[tokio::test]
async fn a_list_that_is_slow_large_or_missing_offers_nothing() {
    let (server, source) = world().await;
    let good = list("9.9.9", &server.at(FILE), &Signer::new(7).app("9.9.9", APP)).to_string();
    let long = format!("{good}{}", " ".repeat(65 << 10));
    let hasty = web(SHORT);
    for does in [Does::Silent, Does::Stops(20), Does::Drips(Duration::from_millis(20))] {
        server.put(LIST, &good, does);
        assert!(matches!(find(&source, &hasty).await, Err(Trouble::Net(_))), "{does:?}");
    }
    let web = web(LONG);
    for does in [Does::Right, Does::Endless] {
        server.put(LIST, &long, does);
        assert!(matches!(find(&source, &web).await, Err(Trouble::Large)), "{does:?}");
    }
    server.put(LIST, &good, Does::Breaks(300));
    assert!(matches!(find(&source, &web).await, Err(Trouble::Net(_))));
    for (status, gone) in
        [(404, true), (410, true), (500, false), (403, false), (204, false), (206, false), (304, false)]
    {
        server.put(LIST, &good, Does::Says(status));
        assert!(is_answer(&find(&source, &web).await.unwrap_err(), status, gone), "{status}");
    }
    server.put(LIST, r#"{"version":"0.0.0","platforms":{}}"#, Does::Right);
    assert_eq!(find(&source, &web).await.unwrap(), None);
}

// ----- the file -----

#[tokio::test]
async fn a_download_goes_on_where_it_stopped() {
    let (folder, web, (server, source)) = (Folder::new("goes-on"), web(LONG), world().await);
    server.put(FILE, APP, Does::Breaks(5));
    assert!(matches!(touch(&source, &web, &folder).await.0, Err(Trouble::Net(_))));
    assert_eq!(fs::read(folder.part()).unwrap(), &APP[..5]);
    server.put(FILE, APP, Does::Breaks(9));
    assert!(matches!(touch(&source, &web, &folder).await.0, Err(Trouble::Net(_))));
    server.put(FILE, APP, Does::Right);
    let (done, steps) = touch(&source, &web, &folder).await;
    assert_eq!((done.unwrap(), steps[0]), (folder.whole(), Step::Moving(9)));
    assert_eq!(fs::read(folder.whole()).unwrap(), APP);
    let file = |from: &str| format!("{FILE}{from}");
    assert_eq!(server.asked(), [LIST.into(), file(""), LIST.into(), file(" 5"), LIST.into(), file(" 9")]);
}

#[tokio::test]
async fn the_connection_may_break_at_every_byte() {
    let (folder, web, (server, source)) = (Folder::new("every"), web(LONG), world().await);
    let offer = find(&source, &web).await.unwrap().unwrap();
    let load = async || source.load(&web, &offer, KIND, &folder.0, |_| {}).await;
    for end in 0..APP.len() {
        server.put(FILE, APP, Does::Breaks(end));
        assert!(matches!(load().await, Err(Trouble::Net(_))), "{end}");
        assert_eq!(fs::read(folder.part()).unwrap(), &APP[..end]);
    }
    // Also before the first byte of the file, and with a head that never ends.
    let last = APP.len() - 1;
    let range = format!("Content-Length: 1\r\nContent-Range: bytes {last}-{last}/{}", APP.len());
    let head = format!("HTTP/1.1 206 Partial Content\r\n{range}\r\n\r\n");
    let mut heads: Vec<_> = (0..=head.len()).map(|end| head[..end].to_string()).collect();
    heads.push(format!("HTTP/1.1 206 Partial Content\r\nMore: {}", "a".repeat(4 << 20)));
    for head in heads {
        server.put(FILE, &head, Does::Raw);
        assert!(matches!(load().await, Err(Trouble::Net(_))), "{}", head.len());
        assert_eq!(fs::read(folder.part()).unwrap(), &APP[..last]);
    }
    server.put(FILE, APP, Does::Right);
    assert_eq!(fs::read(load().await.unwrap()).unwrap(), APP);
    let list = list("9.9.9", &server.at(FILE), "").to_string();
    for end in 0..list.len() {
        server.put(LIST, &list, Does::Breaks(end));
        assert!(matches!(find(&source, &web).await, Err(Trouble::Net(_))), "{end}");
    }
}

#[tokio::test]
async fn a_file_that_was_complete_before_is_only_checked() {
    let (folder, web, (server, source)) = (Folder::new("complete"), web(LONG), world().await);
    // The app was closed after the last byte and before the check.
    fs::write(folder.part(), APP).unwrap();
    let (done, steps) = touch(&source, &web, &folder).await;
    assert_eq!((done.unwrap(), steps), (folder.whole(), vec![Step::Checking]));
    assert_eq!(server.asked(), [LIST.into(), format!("{FILE} {}", APP.len())]);
    // More than complete is wrong, and so is another beginning.
    for wrong in [[APP, b"more"].concat(), b"THE APP".to_vec()] {
        fs::remove_file(folder.whole()).ok();
        fs::write(folder.part(), wrong).unwrap();
        assert!(matches!(touch(&source, &web, &folder).await.0, Err(Trouble::Damaged)));
        assert!(folder.files().is_empty());
        touch(&source, &web, &folder).await.0.unwrap();
    }
}

#[tokio::test]
async fn a_server_that_cannot_go_on_begins_again() {
    let (folder, web, (server, source)) = (Folder::new("again"), web(LONG), world().await);
    fs::write(folder.part(), &APP[..5]).unwrap();
    server.put(FILE, APP, Does::Everything);
    let (done, steps) = touch(&source, &web, &folder).await;
    assert_eq!((fs::read(done.unwrap()).unwrap(), steps[0]), (APP.to_vec(), Step::Moving(0)));
    // It sends another part than the missing one. That must not be put together.
    for from in [0, 4, 6] {
        fs::remove_file(folder.whole()).ok();
        fs::write(folder.part(), &APP[..5]).unwrap();
        server.put(FILE, APP, Does::RestFrom(from));
        assert!(matches!(touch(&source, &web, &folder).await.0, Err(Trouble::Answer(206))));
        assert!(folder.files().is_empty());
    }
    // Nobody asked for a part here, or said that there is one.
    assert!(matches!(touch(&source, &web, &folder).await.0, Err(Trouble::Answer(206))));
    server.put(FILE, APP, Does::Says(416));
    assert!(matches!(touch(&source, &web, &folder).await.0, Err(Trouble::Answer(416))));
    assert!(folder.files().is_empty());
}

#[tokio::test]
async fn too_much_is_never_kept() {
    let (folder, web, server) = (Folder::new("much"), web(LONG), Server::new().await);
    let file = folder.0.join("file");
    let load = async |does, have: &[u8], largest| {
        server.put("/file", APP, does);
        fs::write(&file, have).unwrap();
        let mut most = 0;
        let done = fetch(&web, &server.at("/file"), &file, largest, |bytes| most = most.max(bytes)).await;
        assert!(most <= largest);
        done
    };
    let size = APP.len() as u64;
    // It says so before, or it does not. It goes on, or it begins.
    for (does, have, largest) in [
        (Does::Right, &b""[..], size - 1),
        (Does::Right, &APP[..5], size - 1),
        (Does::Right, &APP[..5], 3),
        (Does::Everything, &APP[..5], size - 1),
        (Does::Announces(LARGEST + 1), b"", LARGEST),
        (Does::Announces(1 << 60), b"some", LARGEST),
        (Does::Endless, b"", 100_000),
        (Does::Endless, b"some", 100_000),
    ] {
        assert!(matches!(load(does, have, largest).await, Err(Trouble::Large)), "{does:?}");
        assert!(!file.exists(), "{does:?}");
    }
    assert!(load(Does::Right, b"", size).await.is_ok() && load(Does::Right, &APP[..5], size).await.is_ok());
    assert_eq!(fs::read(&file).unwrap(), APP);
}

#[tokio::test]
async fn the_limits_are_those_of_the_plan() {
    let web = Web::new().unwrap();
    assert_eq!((web.patience, web.silence), (Duration::from_secs(20), Duration::from_secs(60)));
    assert_eq!((LONGEST, LARGEST), (64 << 10, 300 << 20));
    let (folder, (server, source)) = (Folder::new("limits"), world().await);
    server.put(FILE, APP, Does::Announces(LARGEST + 1));
    assert!(matches!(touch(&source, &web, &folder).await.0, Err(Trouble::Large)));
    assert!(folder.files().is_empty());
}

#[tokio::test]
async fn a_file_that_is_gone_or_refused_leaves_what_was_there() {
    let (folder, web, (server, source)) = (Folder::new("gone"), web(LONG), world().await);
    fs::write(folder.part(), &APP[..5]).unwrap();
    for (status, gone) in [(404, true), (410, true), (403, false), (429, false), (503, false), (204, false)] {
        server.put(FILE, APP, Does::Says(status));
        assert!(is_answer(&touch(&source, &web, &folder).await.0.unwrap_err(), status, gone), "{status}");
    }
    assert_eq!(folder.files(), ["NodeDesk-9.9.9.part"]);
}

#[tokio::test]
async fn silence_ends_and_slowness_does_not() {
    let (folder, hasty, (server, source)) = (Folder::new("silence"), web(SHORT), world().await);
    for (does, there) in [(Does::Silent, 0), (Does::Stops(7), 7), (Does::Stops(7), 7)] {
        server.put(FILE, APP, does);
        assert!(matches!(touch(&source, &hasty, &folder).await.0, Err(Trouble::Net(_))), "{does:?}");
        assert_eq!(fs::metadata(folder.part()).map_or(0, |data| data.len()), there);
    }
    // All of it needs much longer than the time in which something has to come.
    fs::remove_file(folder.part()).unwrap();
    server.put(FILE, APP, Does::Drips(Duration::from_millis(80)));
    let begun = std::time::Instant::now();
    touch(&source, &hasty, &folder).await.0.unwrap();
    assert!(begun.elapsed() > SHORT);
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_stops_can_go_on_later() {
    let (folder, (server, source)) = (Folder::new("stopped"), world().await);
    let offer = find(&source, &web(LONG)).await.unwrap().unwrap();
    server.put(FILE, APP, Does::Stops(7));
    let (told, steps) = channel();
    let (one, other, place) = (source.clone(), offer.clone(), folder.0.clone());
    let loading = tokio::spawn(async move {
        one.load(&web(LONG), &other, KIND, &place, |step| _ = told.send(step)).await.map(drop)
    });
    while fs::metadata(folder.part()).map_or(0, |data| data.len()) < 7 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    loading.abort();
    assert!(loading.await.unwrap_err().is_cancelled());
    let heard: Vec<_> = steps.iter().collect();
    assert_eq!(heard.last(), Some(&Step::Moving(7)), "nobody is there any more who could say more");
    server.put(FILE, APP, Does::Right);
    let mut first = None;
    source.load(&web(LONG), &offer, KIND, &folder.0, |step| _ = first.get_or_insert(step)).await.unwrap();
    assert_eq!((first, fs::read(folder.whole()).unwrap()), (Some(Step::Moving(7)), APP.to_vec()));
}

#[test]
fn forgetting_leaves_the_files_of_others() {
    let folder = Folder::new("forget");
    for file in ["NodeDesk-9.9.9.apk", "NodeDesk-9.9.9.apk.part", "NodeDesk-9.9.8.apk", "photo.jpg"] {
        fs::write(folder.0.join(file), b"something").unwrap();
    }
    forget(&folder.0);
    assert_eq!(folder.files(), ["photo.jpg"]);
    // Nothing is there any more, and then not even the folder.
    forget(&folder.0);
    forget(&folder.0.join("never made"));
    assert_eq!(folder.files(), ["photo.jpg"]);
}

#[tokio::test]
async fn a_disk_that_does_not_work_is_named_as_the_reason() {
    let (folder, web, (_server, source)) = (Folder::new("disk"), web(LONG), world().await);
    let offer = find(&source, &web).await.unwrap().unwrap();
    // A file where the folder should be, and a folder where the file should be.
    let file = folder.0.join("no folder");
    fs::write(&file, "").unwrap();
    assert!(matches!(source.load(&web, &offer, KIND, &file, |_| {}).await, Err(Trouble::Disk(_))));
    fs::create_dir(folder.part()).unwrap();
    assert!(matches!(source.load(&web, &offer, KIND, &folder.0, |_| {}).await, Err(Trouble::Disk(_))));
}

/// Stands for a full disk: the file can be opened, but Windows lets nobody else write into it.
#[cfg(windows)]
#[tokio::test]
async fn what_cannot_be_written_is_deleted() {
    let (folder, web, (server, source)) = (Folder::new("full"), web(LONG), world().await);
    fs::write(folder.part(), &APP[..5]).unwrap();
    let held = fs::File::open(folder.part()).unwrap();
    held.lock().unwrap();
    let (done, steps) = touch(&source, &web, &folder).await;
    assert!(matches!(done, Err(Trouble::Disk(_))));
    assert_eq!((steps, folder.files().len()), (vec![Step::Moving(5)], 0), "it would keep the last space");
    drop(held);
    server.asked();
    assert!(touch(&source, &web, &folder).await.0.is_ok());
    assert_eq!(server.asked(), [LIST, FILE], "from the beginning");
}

// ----- other places -----

#[tokio::test]
async fn nobody_is_sent_to_another_place() {
    let (folder, web, (server, source)) = (Folder::new("sent"), web(LONG), world().await);
    let elsewhere = Server::new().await;
    let good = list("9.9.9", &server.at(FILE), &Signer::new(7).app("9.9.9", APP)).to_string();
    elsewhere.put(LIST, &good, Does::Right);
    elsewhere.put(FILE, APP, Does::Right);
    server.put(LIST, elsewhere.at(LIST), Does::Leads);
    assert!(matches!(find(&source, &web).await, Err(Trouble::Answer(302))));
    server.put(LIST, &good, Does::Right);
    server.put(FILE, elsewhere.at(FILE), Does::Leads);
    assert!(matches!(touch(&source, &web, &folder).await.0, Err(Trouble::Answer(302))));
    assert!(elsewhere.asked().is_empty() && folder.files().is_empty(), "not even asked");
    // Within the same place it is fine, also when it goes on in the middle.
    server.put("/kept", APP, Does::Right);
    server.put(FILE, "/kept", Does::Leads);
    fs::write(folder.part(), &APP[..5]).unwrap();
    server.asked();
    touch(&source, &web, &folder).await.0.unwrap();
    assert_eq!(server.asked(), [LIST.into(), format!("{FILE} 5"), "/kept 5".into()]);
    // In a circle it is not.
    fs::remove_file(folder.whole()).unwrap();
    server.put(FILE, FILE, Does::Leads);
    assert!(matches!(touch(&source, &web, &folder).await.0, Err(Trouble::Answer(302))));
    assert!(server.asked().len() < 10);
}

#[test]
fn github_may_send_to_its_own_servers_and_only_with_encryption() {
    let leads = |from: &str, to: &str| crate::web::may_lead(&Url::parse(from).unwrap(), &Url::parse(to).unwrap());
    for fine in [
        "https://release-assets.githubusercontent.com/a?b=c",
        "https://objects.githubusercontent.com/a",
        "https://github.com/a",
        "https://codeload.github.com/a",
    ] {
        assert!(leads(NEWS, fine), "{fine}");
        assert!(!leads(NEWS, &fine.replace("https", "http")), "{fine}");
    }
    for wrong in [
        "https://example.com/a", "https://githubusercontent.com.example.com/a", "https://evilgithub.com/a",
        "https://github.com@example.com/a", "https://somebody.github.io/a", "https://github.com.example.com/a",
        "https://127.0.0.1/a", "file:///a", "data:,a",
    ] {
        assert!(!leads(NEWS, wrong), "{wrong}");
    }
}

#[tokio::test]
async fn the_log_never_hears_an_address() {
    let (folder, hasty, (server, source)) = (Folder::new("log"), web(SHORT), world().await);
    let mut said = vec![];
    // Nobody listens there any more. Windows needs two seconds to say so.
    let gone = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let url = format!("http://{gone}/secret");
    said.push(fetch(&web(LONG), &url, &folder.part(), LARGEST, |_| {}).await.unwrap_err());
    assert_eq!(said[0].to_string(), "there is no connection");
    said.push(fetch(&hasty, "no address/secret", &folder.part(), LARGEST, |_| {}).await.unwrap_err());
    said.push(fetch(&hasty, &server.at("/secret"), &folder.part(), LARGEST, |_| {}).await.unwrap_err());
    for does in [Does::Silent, Does::Breaks(5), Does::Says(500), Does::Leads] {
        server.put(FILE, "http://example.com/secret", does);
        said.push(touch(&source, &hasty, &folder).await.0.unwrap_err());
    }
    fs::write(folder.0.join("secret"), "").unwrap();
    let offer = find(&source, &hasty).await.unwrap().unwrap();
    said.push(source.load(&hasty, &offer, KIND, &folder.0.join("secret"), |_| {}).await.unwrap_err());
    said.extend([Trouble::Large, Trouble::Damaged]);
    for trouble in said {
        let words = trouble.to_string();
        let tells = ["secret", "http", "127.0", "nodedesk-news"].iter().any(|word| words.contains(word));
        assert!(!words.is_empty() && !tells, "{words}");
    }
}

// ----- nonsense -----

/// Random enough for this, and it needs no library (xorshift).
struct Dice(u64);

impl Dice {
    fn new(seed: u64) -> Self {
        // Similar seeds would begin with similar numbers, and zero would stay zero.
        Self((seed + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15))
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, end: usize) -> usize {
        (self.next() >> 16) as usize % end.max(1)
    }

    /// Changes, adds, removes or repeats something in a few places.
    fn spoil(&mut self, bytes: &mut Vec<u8>) {
        for _ in 0..=self.below(3) {
            let (at, length) = (self.below(bytes.len()), 1 + self.below(20));
            let end = (at + length).min(bytes.len());
            match self.below(6) {
                0 if at < bytes.len() => bytes[at] ^= 1 << self.below(8),
                1 if at < bytes.len() => bytes[at] = self.next() as u8,
                2 => bytes.insert(at, self.next() as u8),
                3 => _ = bytes.drain(at..end),
                4 => bytes.extend_from_within(at..end),
                _ => bytes.truncate(at),
            }
        }
    }
}

/// Runs `check` with many seeds. A failure prints the one that made it.
fn many(check: impl Fn(&mut Dice)) {
    for seed in 0..2000u64 {
        if let Err(panic) = catch_unwind(AssertUnwindSafe(|| check(&mut Dice::new(seed)))) {
            eprintln!("It was the seed {seed}.");
            resume_unwind(panic);
        }
    }
}

#[test]
fn a_spoiled_list_never_offers_anything_else() {
    let signer = Signer::new(7);
    let (url, signature) = ("http://10.0.2.2:8812/v9.9.9/NodeDesk-Android.apk", signer.app("9.9.9", APP));
    let source = Source::at("http://10.0.2.2:8812/latest.json", &signer.key());
    let good = list("9.9.9", url, &signature).to_string();
    let offers = std::cell::Cell::new(0);
    many(|dice| {
        let mut list = good.clone().into_bytes();
        dice.spoil(&mut list);
        if let Ok(Some(offer)) = source.choose(&list, PLATFORM, KIND, &version("2.0.0")) {
            assert_eq!(offer.version, version("9.9.9"));
            assert!(offer.url.starts_with("http://10.0.2.2:8812/") && offer.size.is_none_or(|size| size <= LARGEST));
            offers.set(offers.get() + 1);
        }
    });
    // Some changes hit only the date or the entry for the PC. If none passed, this would not test much.
    assert!((1..1000).contains(&offers.get()), "{}", offers.get());
}

#[test]
fn a_spoiled_signature_never_proves_anything_else() {
    let (folder, signer) = (Folder::new("spoiled"), Signer::new(7));
    let (right, wrong) = (folder.0.join("right"), folder.0.join("wrong"));
    fs::write(&right, APP).unwrap();
    fs::write(&wrong, b"another file").unwrap();
    let (good, key, mine) = (signer.app("9.9.9", APP), signer.key(), version("9.9.9"));
    let lines: Vec<String> = unpack(&good).lines().map(String::from).collect();
    many(|dice| {
        // In the packed text, in the text, or in what is packed in its lines, so that every step gets nonsense.
        let mut packed = good.clone().into_bytes();
        match dice.below(3) {
            0 => dice.spoil(&mut packed),
            1 => {
                let mut text = lines.join("\n").into_bytes();
                dice.spoil(&mut text);
                packed = BASE64.encode(&text).into_bytes();
            }
            _ => {
                let (mut lines, at) = (lines.clone(), 1 + 2 * dice.below(2));
                let mut inner = BASE64.decode(lines[at].as_bytes()).unwrap();
                dice.spoil(&mut inner);
                lines[at] = BASE64.encode(&inner);
                packed = BASE64.encode(lines.join("\n").as_bytes()).into_bytes();
            }
        }
        let packed = String::from_utf8_lossy(&packed);
        for (number, kind) in [("9.9.8", KIND), ("9.9.10", KIND), ("9.9.9", ".exe")] {
            assert!(!named(&offer(number, &packed), kind, &key));
        }
        assert!(check(&wrong, &mine, KIND, &packed, &key).is_none());
        // A line that nobody has signed may change. The rest may not.
        if check(&right, &mine, KIND, &packed, &key).is_some() {
            let signed = |text: &str| text.lines().skip(1).map(|line| line.trim().to_string()).collect::<Vec<_>>();
            assert_eq!(signed(&unpack(packed.trim()))[..3], lines[1..4]);
        }
        // The key comes from this project, but nonsense in its place must not end the app either.
        let mut other = key.clone().into_bytes();
        dice.spoil(&mut other);
        named(&offer("9.9.9", &good), KIND, &String::from_utf8_lossy(&other));
    });
}

#[test]
fn a_spoiled_file_is_never_right() {
    let (folder, signer) = (Folder::new("file"), Signer::new(7));
    let (file, signature, key) = (folder.0.join("app"), signer.app("9.9.9", APP), signer.key());
    many(|dice| {
        let mut app = APP.to_vec();
        dice.spoil(&mut app);
        fs::write(&file, &app).unwrap();
        assert_eq!(check(&file, &version("9.9.9"), KIND, &signature, &key).is_some(), app == APP);
    });
}

#[tokio::test]
async fn a_spoiled_answer_ends_nothing_but_the_download() {
    let (folder, web, server) = (Folder::new("answer"), web(LONG), Server::new().await);
    let (file, signer) = (folder.0.join("file"), Signer::new(7));
    let (size, signature, largest) = (APP.len(), signer.app("9.9.9", APP), 1000);
    let range = format!("Content-Length: {}\r\nContent-Range: bytes 5-{}/{size}", size - 5, size - 1);
    let head = format!("HTTP/1.1 206 Partial Content\r\n{range}\r\n\r\n");
    let mut right = 0;
    for seed in 0..500u64 {
        let mut dice = Dice::new(seed);
        // Mostly the head, because that is what decides.
        let (mut head, mut body) = (head.clone().into_bytes(), APP[5..].to_vec());
        let place = if dice.below(4) > 0 { &mut head } else { &mut body };
        dice.spoil(place);
        server.put("/file", [head, body].concat(), Does::Raw);
        fs::write(&file, &APP[..5]).unwrap();
        let done = fetch(&web, &server.at("/file"), &file, largest, |_| {}).await;
        assert!(fs::metadata(&file).map_or(0, |data| data.len()) <= largest, "seed {seed}");
        if done.is_ok() && check(&file, &version("9.9.9"), KIND, &signature, &signer.key()).is_some() {
            assert_eq!(fs::read(&file).unwrap(), APP, "seed {seed}");
            right += 1;
        }
    }
    // Some changes do no harm.
    assert!((1..400).contains(&right), "{right}");
}

/// The library for the internet reads the address of the next place itself, and it must not end the app over it.
#[tokio::test]
async fn a_spoiled_address_ends_nothing_but_the_download() {
    let (folder, web, server) = (Folder::new("address"), web(LONG), Server::new().await);
    let file = folder.0.join("file");
    server.put("/kept", APP, Does::Right);
    let mut right = 0;
    for seed in 0..500u64 {
        let mut dice = Dice::new(seed);
        let good = ["/kept", "/kept?a=b%20c#d", "/a/../kept", &server.at("/kept")][dice.below(4)].to_string();
        let mut address = good.into_bytes();
        dice.spoil(&mut address);
        let head = [&b"HTTP/1.1 302 Found\r\nContent-Length: 0\r\nLocation: "[..], &address, b"\r\n\r\n"].concat();
        server.put("/file", head, Does::Raw);
        fs::remove_file(&file).ok();
        if fetch(&web, &server.at("/file"), &file, LARGEST, |_| {}).await.is_ok() {
            assert_eq!(fs::read(&file).unwrap(), APP, "seed {seed}");
            right += 1;
        }
    }
    // Some lead there in spite of it.
    assert!((1..400).contains(&right), "{right}");
}

/// A file as large as the real one, in more pieces than one.
#[tokio::test]
async fn a_large_file_arrives_whole() {
    let (folder, web, (server, source)) = (Folder::new("large"), web(LONG), world().await);
    let app: Vec<u8> = (0..21_389_837u32).map(|number| (number.wrapping_mul(2_654_435_761) >> 24) as u8).collect();
    server.put(LIST, list("9.9.9", &server.at(FILE), &Signer::new(7).app("9.9.9", &app)).to_string(), Does::Right);
    server.put(FILE, &app, Does::Breaks(9_000_001));
    assert!(matches!(touch(&source, &web, &folder).await.0, Err(Trouble::Net(_))));
    server.put(FILE, &app, Does::Right);
    let (done, steps) = touch(&source, &web, &folder).await;
    assert!(fs::read(done.unwrap()).unwrap() == app);
    assert!(matches!(steps[0], Step::Moving(9_000_001)) && steps.is_sorted_by_key(|step| match step {
        Step::Moving(bytes) => *bytes,
        Step::Checking => u64::MAX,
    }));
}

#[tokio::test]
#[ignore = "needs the internet, and reads the published list"]
async fn the_published_list_can_be_read() {
    let web = Web::new().unwrap();
    let source = Source::real();
    let offer = source.find(&web, "windows-x86_64", ".exe", &version("2.0.0-preview.1")).await.unwrap().unwrap();
    eprintln!("The newest version is {}", offer.version);
    assert!(source.find(&web, "windows-x86_64", ".exe", &offer.version).await.unwrap().is_none());
    // GitHub goes on in the middle, also after it has sent the phone on to where it keeps the file. The list is a
    // file like the app, only small.
    let (folder, all) = (Folder::new("published"), web.list(NEWS, LONGEST).await.unwrap());
    fs::write(folder.part(), &all[..100]).unwrap();
    let mut first = None;
    fetch(&web, NEWS, &folder.part(), LARGEST, |bytes| _ = first.get_or_insert(bytes)).await.unwrap();
    assert_eq!((first, fs::read(folder.part()).unwrap()), (Some(100), all));
    // Now it is complete.
    fetch(&web, NEWS, &folder.part(), LARGEST, |_| panic!("nothing should come")).await.unwrap();
}
