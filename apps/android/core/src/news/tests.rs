use super::*;
use nodedesk_wire::files::Target;
use nodedesk_wire::{Picture, SoundFormat, SoundPacket};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use tokio::runtime::{Builder, Runtime};

// Made with a key that nobody has kept, in the way of the last step of publishing.
const TEST_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IGEga2V5IGZvciB0ZXN0cwpSV1FCQVFFQkFRRUJBZXBLYkdQaW5GSUt2dlZRZXhNdXhmbVZSM2F1dnI1N2trSWU2bWtVUnRJcwo=";
const OLD: (&str, &[u8], &str) = ("9.9.9", b"a new app, only for tests", "dW50cnVzdGVkIGNvbW1lbnQ6IGEgc2lnbmF0dXJlClJVUUJBUUVCQVFFQkFkT2NYdE0wMkhkbERjZjJ1amVMclgwaXcxTnJCSmNzckQzdTVwSE96NytMUUt5bzZlTlZqbk5XYWU3TUdBTXczRTQ0aThzbERoQkxSbVhBazQ4cjJBUT0KdHJ1c3RlZCBjb21tZW50OiB0aW1lc3RhbXA6MTc5ODQwNjg3NwlmaWxlOk5vZGVEZXNrLTkuOS45LmFwawpUN09XMmZvRVMvTFVwaTB0NC9WRVlhV1dsQkxXK251QTRweXl3MGhQWVhWSENnQ1U2S3NsUnY5Y3RBV2EzQVBLL0tMak5XcW9LdCthZGlDUW0vVGZCQT09Cg==");
const NEW: (&str, &[u8], &str) = ("9.9.10", b"an even newer app, only for tests", "dW50cnVzdGVkIGNvbW1lbnQ6IGEgc2lnbmF0dXJlClJVUUJBUUVCQVFFQkFlSFlVaWJyN1dqUXVWNXU2N1BXQVo3MTYzbjY4M1hESUpCek5tTVp5QksxRUFqWW9DVXlCZGFQdG1HQU5xUXEwMi8vTkoxclVWQVFjaTAxMDRkdDBnQT0KdHJ1c3RlZCBjb21tZW50OiB0aW1lc3RhbXA6MTc5ODQwNjg3NwlmaWxlOk5vZGVEZXNrLTkuOS4xMC5hcGsKcEh5N004amNraytvajVCODh6eTdUYkJ0S1YyK1pZNGpIazdnOWl2YnRwRlhjeUpDZVhqL2pHM0F4dWRXaFh0YzdkQ2lEbHVGbDFScnRkMTR6aUtVQ2c9PQo=");
const LIST: &str = "/updates/latest.json";
/// Longer than anything here takes, and long enough to say that nothing more comes.
const LONG: Duration = Duration::from_secs(20);
const SHORT: Duration = Duration::from_millis(300);

/// A file, and after how many bytes the server stops talking.
type Files = Arc<Mutex<HashMap<String, (Vec<u8>, usize)>>>;

/// A pretended place in the internet, on this computer.
struct Server {
    address: String,
    files: Files,
}

impl Server {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let files = Files::default();
        let known = files.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let known = known.clone();
                std::thread::spawn(move || answer(stream, &known));
            }
        });
        Self { address, files }
    }

    fn put(&self, path: &str, body: &[u8], stops: usize) {
        hold(&self.files).insert(path.into(), (body.into(), stops));
    }

    fn offer(&self, (version, app, signature): (&str, &[u8], &str)) {
        let url = format!("{}/updates/{version}.apk", self.address);
        let android = json!({ "url": url, "signature": signature, "size": app.len(), "sdk": 28 });
        self.put(LIST, json!({ "version": version, "platforms": { "android": android } }).to_string().as_bytes(), usize::MAX);
        self.put(&format!("/updates/{version}.apk"), app, usize::MAX);
    }
}

fn answer(mut stream: TcpStream, files: &Files) -> Option<()> {
    let mut head = vec![];
    for line in BufReader::new(stream.try_clone().ok()?).lines() {
        match line.ok()? {
            line if line.is_empty() => break,
            line => head.push(line.to_lowercase()),
        }
    }
    let file = hold(files).get(head.first()?.split(' ').nth(1)?).cloned();
    let Some((body, stops)) = file else {
        return stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").ok();
    };
    let from = head.iter().find_map(|line| line.strip_prefix("range: bytes=")?.strip_suffix('-')?.parse().ok()).unwrap_or(0);
    let (status, rest) = if from > 0 { ("206 Partial Content", &body[from..]) } else { ("200 OK", &body[..]) };
    let range = format!("Content-Range: bytes {from}-{}/{}\r\n", body.len() - 1, body.len());
    write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{range}Connection: close\r\n\r\n", rest.len()).ok()?;
    stream.write_all(&rest[..rest.len().min(stops)]).ok()?;
    if stops < rest.len() {
        // Until the other side has gone.
        std::io::copy(&mut stream, &mut std::io::sink()).ok();
    }
    Some(())
}

struct Notes(Mutex<Sender<String>>);

impl Stage for Notes {
    fn event(&self, json: String) {
        hold(&self.0).send(json).ok();
    }
    fn restart(&self) {}
    fn picture(&self, _: Picture) {}
    fn sound_format(&self, _: SoundFormat) {}
    fn sound(&self, _: SoundPacket) {}
    fn save(&self, _: &str, _: u64) -> std::io::Result<Box<dyn Target>> {
        Err(ErrorKind::Unsupported.into())
    }
}

struct Phone {
    runtime: Runtime,
    news: Arc<News>,
    events: Receiver<String>,
    server: Server,
    folder: PathBuf,
}

impl Phone {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("nodedesk-phone-news-{name}-{}", std::process::id()));
        fs::remove_dir_all(&folder).ok();
        let (sender, events) = channel();
        let runtime = Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        Self { runtime, news: News::new(Arc::new(Notes(Mutex::new(sender)))), events, server: Server::new(), folder }
    }

    fn look_as(&self, mine: &str, sdk: u32) {
        let _inside = self.runtime.enter();
        self.news.look(mine, sdk, source(Some(self.server.address.clone() + LIST), Some(TEST_KEY.into())));
    }

    fn look(&self) -> Value {
        self.look_as("2.0.0-preview.13", 36);
        self.next()
    }

    fn load(&self) {
        let _inside = self.runtime.enter();
        self.news.load(self.folder.clone());
    }

    fn next(&self) -> Value {
        serde_json::from_str(&self.events.recv_timeout(LONG).expect("an event")).unwrap()
    }

    /// All events up to this one, in the way in which the app reads them.
    fn until(&self, state: &str) -> Vec<Value> {
        let mut heard = vec![];
        while heard.last().is_none_or(|event: &Value| event["state"] != state) {
            heard.push(self.next());
        }
        heard
    }

    fn quiet(&self) {
        assert_eq!(self.events.recv_timeout(SHORT), Err(RecvTimeoutError::Timeout));
    }

    fn files(&self) -> Vec<String> {
        let files = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        files.map(|file| file.file_name().into_string().unwrap()).collect()
    }
}

impl Drop for Phone {
    fn drop(&mut self) {
        self.news.stop(true);
        fs::remove_dir_all(&self.folder).ok();
    }
}

fn there((version, app, _): (&str, &[u8], &str)) -> Value {
    json!({ "e": "news", "state": "there", "version": version, "size": app.len() })
}

fn states(heard: &[Value]) -> Vec<&str> {
    heard.iter().map(|event| event["state"].as_str().unwrap()).collect()
}

#[test]
fn a_look_always_has_an_answer() {
    let phone = Phone::new("look");
    assert_eq!(phone.look(), failed("gone", false), "there is no list");
    phone.server.offer(OLD);
    assert_eq!(phone.look(), there(OLD));
    phone.look_as("9.9.9", 36);
    assert_eq!(phone.next(), json!({ "e": "news", "state": "none" }));
    phone.look_as("2.0.0", 27);
    assert_eq!(phone.next(), json!({ "e": "news", "state": "tooNew", "version": "9.9.9" }));
    phone.look_as("two", 36);
    assert_eq!(phone.next(), failed("failed", false));
    phone.server.put(LIST, b"{}", usize::MAX);
    assert_eq!(phone.look(), failed("wrong", false));
    let _inside = phone.runtime.enter();
    phone.news.look("2.0.0", 36, source(Some("http://127.0.0.1:1/latest.json".into()), None));
    assert_eq!(phone.next(), failed("noInternet", false));
    phone.quiet();
}

#[test]
fn a_version_that_somebody_else_signed_is_never_offered() {
    let phone = Phone::new("other-key");
    phone.server.offer(OLD);
    let _inside = phone.runtime.enter();
    // With the key of this project.
    phone.news.look("2.0.0", 36, source(Some(phone.server.address.clone() + LIST), None));
    assert_eq!(phone.next(), failed("wrong", false));
}

#[test]
fn published_copies_know_only_the_list_of_this_project() {
    assert_eq!(format!("{:?}", source(None, None)), format!("{:?}", Source::real()));
    // A key alone changes nothing.
    assert_eq!(format!("{:?}", source(None, Some(TEST_KEY.into()))), format!("{:?}", Source::real()));
}

#[test]
fn the_newest_version_is_loaded_and_checked() {
    let phone = Phone::new("load");
    phone.server.offer(OLD);
    assert_eq!(phone.look(), there(OLD));
    phone.load();
    let heard = phone.until("ready");
    let mut kinds = states(&heard);
    kinds.dedup();
    assert_eq!(kinds, ["moving", "checking", "ready"]);
    let size = OLD.1.len();
    assert_eq!(heard[0], json!({ "e": "news", "state": "moving", "version": "9.9.9", "bytes": 0, "size": size }));
    let ready = &heard[heard.len() - 1];
    assert_eq!((&ready["version"], &ready["size"]), (&json!("9.9.9"), &json!(size)));
    let file = Path::new(ready["file"].as_str().unwrap());
    assert_eq!((file.parent(), fs::read(file).unwrap()), (Some(phone.folder.as_path()), OLD.1.to_vec()));

    // Before every installation it is checked again, and nothing has to be loaded for that.
    phone.load();
    assert_eq!(states(&phone.until("ready")), ["checking", "ready"]);
    fs::write(file, b"somebody was here").unwrap();
    phone.load();
    assert_eq!(phone.until("failed")[1..], [failed("wrong", true)]);
    assert_eq!(phone.files(), [""; 0]);
}

#[test]
fn an_even_newer_version_is_announced_and_loaded() {
    let phone = Phone::new("newer");
    phone.server.offer(OLD);
    phone.look();
    phone.server.offer(NEW);
    phone.load();
    let heard = phone.until("ready");
    assert_eq!(heard[0], there(NEW));
    assert!(heard.iter().all(|event| event["version"] == "9.9.10"));
    assert_eq!(phone.files(), ["NodeDesk-9.9.10.apk"]);
}

#[test]
fn what_was_taken_back_or_changed_is_not_loaded() {
    let phone = Phone::new("back");
    phone.server.offer(OLD);
    phone.look();
    phone.server.put(LIST, br#"{"version":"0.0.0","platforms":{}}"#, usize::MAX);
    phone.load();
    assert_eq!(phone.next(), failed("gone", true));

    phone.server.offer(OLD);
    let mut other = OLD.1.to_vec();
    other[3] ^= 1;
    phone.server.put("/updates/9.9.9.apk", &other, usize::MAX);
    phone.load();
    assert_eq!(phone.until("failed").last(), Some(&failed("wrong", true)));
    assert_eq!(phone.files(), [""; 0]);
}

#[test]
fn nothing_is_heard_of_a_loading_that_was_stopped() {
    let phone = Phone::new("stop");
    phone.server.offer(OLD);
    phone.look();
    phone.server.put("/updates/9.9.9.apk", OLD.1, 7);
    let begin = || {
        phone.load();
        assert_eq!(phone.next()["state"], "moving");
        while fs::read(phone.folder.join("NodeDesk-9.9.9.part")).map_or(0, |part| part.len()) < 7 {
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    begin();
    // It goes on alone, whatever else the app asks for.
    phone.load();
    phone.look_as("2.0.0", 36);
    phone.quiet();
    phone.news.stop(false);
    phone.quiet();
    assert_eq!(phone.files(), ["NodeDesk-9.9.9.part"]);

    // What was loaded is not loaded again.
    phone.server.put("/updates/9.9.9.apk", OLD.1, usize::MAX);
    phone.load();
    assert_eq!(phone.until("ready")[0]["bytes"], 7);

    phone.news.stop(true);
    assert_eq!(phone.files(), [""; 0]);
    phone.server.put("/updates/9.9.9.apk", OLD.1, 7);
    begin();
    phone.news.stop(true);
    phone.quiet();
    assert_eq!(phone.files(), [""; 0]);
    assert_eq!(phone.look(), there(OLD));
}

#[test]
fn a_loading_takes_the_place_of_a_look() {
    let phone = Phone::new("both");
    phone.load();
    assert_eq!(phone.next(), failed("failed", true), "nobody has looked");
    phone.server.offer(OLD);
    phone.look();
    for _ in 0..50 {
        phone.look_as("2.0.0", 36);
        phone.load();
        let heard = phone.until("ready");
        // The look may have been quicker.
        assert!(!states(&heard)[1..].contains(&"there"), "{heard:?}");
    }
    // Stopping a loading leaves a look alone.
    phone.look_as("2.0.0", 36);
    phone.news.stop(true);
    assert_eq!(phone.next(), there(OLD));
    phone.quiet();
}

#[test]
fn every_trouble_has_a_reason_that_the_app_knows() {
    let disk = |kind: ErrorKind| why(&Trouble::Disk(kind.into()));
    assert_eq!([disk(ErrorKind::StorageFull), disk(ErrorKind::QuotaExceeded)], ["full"; 2]);
    assert_eq!([disk(ErrorKind::PermissionDenied), why(&Trouble::Answer(500))], ["failed"; 2]);
    assert_eq!([why(&Trouble::Large), why(&Trouble::Damaged)], ["wrong"; 2]);
    assert_eq!((why(&Trouble::Net(String::new())), why(&Trouble::Gone(404))), ("noInternet", "gone"));
}

/// Which fields come with which state.
fn forms(events: &[Value]) -> BTreeMap<String, BTreeSet<String>> {
    let form = |it: &Value| (it["state"].as_str().unwrap().into(), it.as_object().unwrap().keys().cloned().collect());
    events.iter().map(form).collect()
}

#[test]
fn the_app_knows_every_event_by_an_example() {
    let phone = Phone::new("examples");
    let mut said = Vec::new();
    phone.server.offer(OLD);
    for (mine, sdk) in [("2.0.0", 27), ("9.9.9", 36), ("2.0.0", 36)] {
        phone.look_as(mine, sdk);
        said.push(phone.next());
    }
    phone.load();
    said.extend(phone.until("ready"));
    phone.look_as("nothing", 36);
    said.push(phone.next());
    let all: Vec<Value> = serde_json::from_str(include_str!("../../../../../crates/wire/tests/messages.json")).unwrap();
    let examples: Vec<Value> = all.iter().filter(|line| line["json"]["e"] == "news").map(|line| line["json"].clone()).collect();
    let (mine, theirs) = (forms(&said), forms(&examples));
    for (state, form) in &mine {
        assert_eq!(Some(form), theirs.get(state), "{state}");
    }
    assert_eq!(theirs.len(), 7);
}
