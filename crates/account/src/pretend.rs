//! A pretended Google on this computer, for tests and for trying NodeDesk without an account.
//!
//! It knows as many people as needed. Whoever comes with the token `person:ann@example.com` is Ann. In front of
//! the page for signing in sits one person at a time, who allows everything at once: Ann, until somebody asks for
//! `/pretend?person=bob@example.com`. Without a name after the `=` that person refuses. `/pretend?fault=silent`
//! and so on do what [`Server::fault`] does. Every answer to `/pretend` shows all files.

use crate::google::{client, PERMISSION};
use crate::http::{find, gone, write, Request};
use crate::{Account, Google, Me, Problem, State, Tokens, Wait};
use data_encoding::BASE64URL_NOPAD;
use ring::digest::{digest, SHA256};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::task::{AbortHandle, JoinSet};
use tokio::time::timeout;

/// Google may give back fewer files at a time than somebody asks for.
const AT_A_TIME: usize = 3;

/// What goes wrong at the moment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fault {
    #[default]
    None,
    /// It never answers.
    Silent,
    /// It has too much to do.
    Broken,
    /// It lets nobody in any more.
    Refuse,
    /// Every second answer gets lost on the way, beginning with the first.
    Flaky,
    /// New files are in the list only after this time.
    Late(Duration),
}

/// Runs until it is dropped.
pub struct Server {
    port: u16,
    world: Arc<Mutex<World>>,
    life: AbortHandle,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.life.abort();
    }
}

/// Always has a token for the person with this e-mail address.
pub struct Person(pub String);

impl Tokens for Person {
    fn token<'a>(&'a self, _: Option<&'a str>, refused: Option<&'a str>) -> Wait<'a, Result<String, Problem>> {
        let token = format!("person:{}", self.0);
        Box::pin(async move { if refused == Some(token.as_str()) { Err(Problem::Ended) } else { Ok(token) } })
    }

    fn forget(&self) {}
}

/// Does what a person does on the page for signing in, without a browser.
pub async fn allow(page: &str) {
    let Some(client) = client() else { return };
    let Ok(answer) = client.get(page).send().await else { return };
    if let Some(Ok(back)) = answer.headers().get("location").map(|address| address.to_str()) {
        client.get(back).send().await.ok();
    }
}

struct World {
    fault: Fault,
    /// Who sits in front of the page. `None` allows nothing.
    person: Option<String>,
    files: Vec<Kept>,
    /// What the browser brings back: the person, the question that belongs to it, and where it was sent.
    codes: HashMap<String, (String, String, String)>,
    /// Who holds which token, both kinds.
    passes: HashMap<String, String>,
    asked: usize,
    count: usize,
    /// The last answer got lost.
    lost: bool,
}

struct Kept {
    id: String,
    owner: String,
    properties: Map<String, Value>,
    content: String,
    modified: usize,
    made: Instant,
}

type Reply = (&'static str, Value);

const FINE: &str = "200 OK";

fn wrong(status: &'static str, reason: &str) -> Reply {
    (status, json!({ "error": { "errors": [{ "reason": reason }] } }))
}

impl Server {
    /// With 0 the computer chooses a free port.
    pub async fn start(port: u16) -> std::io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
        let port = listener.local_addr()?.port();
        let person = Some("ann@example.com".into());
        let (fault, files, codes, passes) = Default::default();
        let world = Arc::new(Mutex::new(World { fault, person, files, codes, passes, asked: 0, count: 0, lost: false }));
        let life = tokio::spawn(serve(listener, world.clone())).abort_handle();
        Ok(Self { port, world, life })
    }

    /// For programs that are not part of this one.
    pub fn address(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn google(&self) -> Google {
        Google::at(&self.address())
    }

    /// Opens an account in `folder` and waits until this person is signed in there.
    pub async fn sign_in(&self, folder: &Path, me: Me, person: &str) -> Account {
        let account = Account::open(folder, me, self.google(), Arc::new(Person(person.into())), |_| ());
        let mut changes = account.changes();
        if account.status().state == State::Out {
            account.sign_in(async { Ok(()) });
        }
        while account.status().state == State::Opening && changes.changed().await.is_ok() {}
        assert_eq!(account.status().state, State::In, "{:?}", account.status());
        account
    }

    /// Who signs in on the page from now on. `None` refuses.
    pub fn person(&self, email: Option<&str>) {
        lock(&self.world).person = email.map(String::from);
    }

    pub fn fault(&self, fault: Fault) {
        lock(&self.world).fault = fault;
    }

    /// Ends the sign-ins of all programs, as if everybody had taken back the permission at Google.
    pub fn end(&self) {
        lock(&self.world).passes.clear();
    }

    /// How many times somebody has read the list.
    pub fn asked(&self) -> usize {
        lock(&self.world).asked
    }

    /// The entries in the hidden folder of this person.
    pub fn entries(&self, person: &str) -> Vec<Value> {
        let world = lock(&self.world);
        world.files.iter().filter(|file| file.owner == person).map(|file| file.properties.clone().into()).collect()
    }

    /// What is in the files with settings of this person.
    pub fn settings(&self, person: &str) -> Vec<String> {
        let world = lock(&self.world);
        world.files.iter().filter(|file| file.owner == person && !file.content.is_empty()).map(|file| file.content.clone()).collect()
    }

    /// Puts a file with settings into the hidden folder of this person.
    pub fn add_settings(&self, person: &str, content: &str) {
        let mut world = lock(&self.world);
        world.create(person, &json!({ "properties": { "what": "settings" } }));
        if let Some(file) = world.files.last_mut() {
            file.content = content.into();
        }
    }

    /// Puts any file into the hidden folder of this person.
    pub fn add(&self, person: &str, properties: Value) {
        lock(&self.world).create(person, &json!({ "properties": properties }));
    }

    /// Takes the entry of a browser out of the hidden folder of this person.
    pub fn remove_browser(&self, person: &str, key: &str) {
        lock(&self.world).files.retain(|file| file.owner != person || file.properties.get("browser").and_then(Value::as_str) != Some(key));
    }
}

fn time(modified: usize) -> String {
    format!("2026-01-01T00:{:02}:{:02}.000Z", modified / 60 % 60, modified % 60)
}

fn lock(world: &Mutex<World>) -> MutexGuard<'_, World> {
    world.lock().unwrap_or_else(PoisonError::into_inner)
}

async fn serve(listener: TcpListener, world: Arc<Mutex<World>>) {
    let mut visits = JoinSet::new();
    loop {
        tokio::select! {
            visit = listener.accept() => {
                if let Ok((stream, _)) = visit {
                    visits.spawn(receive(stream, world.clone()));
                }
            }
            Some(_) = visits.join_next() => {}
        }
    }
}

async fn receive(mut stream: TcpStream, world: Arc<Mutex<World>>) {
    let Some(request) = Request::read(&mut stream).await else { return };
    let header = |name: &str| {
        let line = request.head.lines().find(|line| line.to_ascii_lowercase().starts_with(name))?;
        Some(line.split_once(':')?.1.trim().to_string())
    };
    let mut body = request.rest.clone();
    let length = header("content-length:").and_then(|length| length.parse().ok()).unwrap_or(0);
    while body.len() < length {
        if !matches!(stream.read_buf(&mut body).await, Ok(1..)) {
            return;
        }
    }
    let fault = lock(&world).fault;
    if fault == Fault::Silent && request.path != "/pretend" {
        // Until the other side has enough of it.
        while matches!(stream.read_buf(&mut body).await, Ok(1..)) {}
        return;
    }
    let bearer = header("authorization:").and_then(|line| Some(line.split_once(' ')?.1.to_string()));
    let method = request.head.split(' ').next().unwrap_or("");
    let mut more = String::new();
    let (status, reply) = {
        let mut world = lock(&world);
        match (method, request.path.as_str()) {
            ("GET", "/pretend") => world.told(&request),
            _ if fault == Fault::Broken => wrong("503 Service Unavailable", "backendError"),
            ("GET", "/page") => match world.page(&request) {
                Some(back) => {
                    more = format!("Location: {back}\r\n");
                    ("302 Found", Value::Null)
                }
                None => wrong("400 Bad Request", "invalid_request"),
            },
            ("POST", "/token") => world.token(&body),
            (method, path) => match world.whose(bearer.as_deref()) {
                Some(person) => world.files(method, path, &person, &request, &body),
                None => wrong("401 Unauthorized", "authError"),
            },
        }
    };
    if request.path != "/pretend" && lock(&world).loses() {
        return;
    }
    let text = match reply {
        Value::Null => String::new(),
        // What is in a file.
        Value::String(content) => content,
        reply => reply.to_string(),
    };
    let answer = async {
        // The network of Android's emulator swallows the last letter if this side is the first one to close.
        if write(&mut stream, status, "application/json", &more, &text).await {
            gone(&mut stream).await;
        }
    };
    timeout(Duration::from_secs(5), answer).await.ok();
}

impl World {
    fn fresh(&mut self, kind: &str) -> String {
        self.count += 1;
        format!("{kind}-{}", self.count)
    }

    fn loses(&mut self) -> bool {
        self.lost = self.fault == Fault::Flaky && !self.lost;
        self.lost
    }

    fn told(&mut self, request: &Request) -> Reply {
        if let Some(person) = request.get("person") {
            self.person = Some(person.to_string()).filter(|person| !person.is_empty());
        }
        let seconds = request.get("seconds").and_then(|seconds| seconds.parse().ok()).unwrap_or(5);
        match request.get("fault") {
            None => {}
            Some("none") => self.fault = Fault::None,
            Some("silent") => self.fault = Fault::Silent,
            Some("broken") => self.fault = Fault::Broken,
            Some("refuse") => self.fault = Fault::Refuse,
            Some("flaky") => self.fault = Fault::Flaky,
            Some("late") => self.fault = Fault::Late(Duration::from_secs(seconds)),
            Some(_) => return wrong("400 Bad Request", "fault: none, silent, broken, refuse, flaky, late"),
        }
        if request.get("end").is_some() {
            self.passes.clear();
        }
        let show = |file: &Kept| json!({ "id": file.id, "owner": file.owner, "properties": file.properties, "content": file.content });
        let files: Vec<_> = self.files.iter().map(show).collect();
        (FINE, json!({ "person": self.person, "asked": self.asked, "files": files }))
    }

    /// The page for signing in. Returns where the browser goes next.
    fn page(&mut self, request: &Request) -> Option<String> {
        let get = |name| request.get(name).filter(|value| !value.is_empty());
        let (back, state, challenge) = (get("redirect_uri")?, get("state")?, get("code_challenge")?);
        get("client_id")?;
        let right = [("response_type", "code"), ("scope", PERMISSION), ("code_challenge_method", "S256")];
        if !back.starts_with("http://127.0.0.1:") || right.iter().any(|(name, value)| get(name) != Some(value)) {
            return None;
        }
        let mut answer = vec![("state", state.to_string())];
        match self.person.clone() {
            Some(person) => {
                let code = self.fresh("code");
                self.codes.insert(code.clone(), (person, challenge.into(), back.into()));
                answer.extend([("code", code), ("scope", PERMISSION.into())]);
            }
            None => answer.push(("error", "access_denied".into())),
        }
        Some(format!("{back}/?{}", form_urlencoded::Serializer::new(String::new()).extend_pairs(answer).finish()))
    }

    fn token(&mut self, body: &[u8]) -> Reply {
        let fields: Vec<_> = form_urlencoded::parse(body).into_owned().collect();
        let get = |name| find(&fields, name).unwrap_or("");
        let person = match get("grant_type") {
            "authorization_code" => self.codes.remove(get("code")).and_then(|(person, challenge, back)| {
                let proof = BASE64URL_NOPAD.encode(digest(&SHA256, get("code_verifier").as_bytes()).as_ref());
                (proof == challenge && back == get("redirect_uri")).then_some(person)
            }),
            "refresh_token" => self.passes.get(get("refresh_token")).cloned(),
            _ => None,
        };
        let refused = self.fault == Fault::Refuse || get("client_id").is_empty();
        let Some(person) = person.filter(|_| !refused) else {
            return ("400 Bad Request", json!({ "error": "invalid_grant", "error_description": "Bad Request" }));
        };
        let token = self.fresh("access");
        self.passes.insert(token.clone(), person.clone());
        let mut reply = json!({
            "access_token": token, "expires_in": 3599, "scope": PERMISSION, "token_type": "Bearer",
        });
        if get("grant_type") == "authorization_code" {
            let stay = self.fresh("refresh");
            self.passes.insert(stay.clone(), person);
            reply["refresh_token"] = stay.into();
        }
        (FINE, reply)
    }

    fn whose(&self, token: Option<&str>) -> Option<String> {
        let token = token.filter(|_| self.fault != Fault::Refuse)?;
        token.strip_prefix("person:").map(String::from).or_else(|| self.passes.get(token).cloned())
    }

    fn files(&mut self, method: &str, path: &str, person: &str, request: &Request, body: &[u8]) -> Reply {
        let one = path.strip_prefix("/files/").or(path.strip_prefix("/upload/"));
        let at = one.and_then(|id| self.files.iter().position(|file| file.id == id && file.owner == person));
        let text = String::from_utf8_lossy(body).into_owned();
        let body: Value = serde_json::from_slice(body).unwrap_or_default();
        match (method, path, at) {
            ("POST", "/upload", _) if request.get("uploadType") == Some("multipart") => self.make(person, &text),
            ("PATCH", _, Some(at)) if path.starts_with("/upload/") => self.write(at, text),
            ("GET", _, Some(at)) if request.get("alt") == Some("media") => (FINE, self.files[at].content.clone().into()),
            ("GET", "/about", _) => (FINE, json!({ "user": { "emailAddress": person } })),
            ("GET", "/files", _) => self.list(person, request),
            ("POST", "/files", _) if body["parents"] == json!(["appDataFolder"]) => self.create(person, &body),
            ("PATCH", _, Some(at)) => self.change(at, &body),
            ("GET", _, Some(at)) => (FINE, json!({ "id": self.files[at].id })),
            ("DELETE", _, Some(at)) => {
                self.files.remove(at);
                ("204 No Content", Value::Null)
            }
            _ => wrong("404 Not Found", "notFound"),
        }
    }

    fn list(&mut self, person: &str, request: &Request) -> Reply {
        if request.get("spaces") != Some("appDataFolder") {
            return (FINE, json!({ "files": [] }));
        }
        let begin: usize = request.get("pageToken").and_then(|begin| begin.parse().ok()).unwrap_or(0);
        self.asked += usize::from(begin == 0);
        let late = match self.fault {
            Fault::Late(late) => late,
            _ => Duration::ZERO,
        };
        let shown = |file: &&Kept| file.owner == person && file.made.elapsed() >= late;
        let all: Vec<_> = self.files.iter().filter(shown).collect();
        let show = |file: &&Kept| {
            json!({ "id": file.id, "properties": file.properties, "modifiedTime": time(file.modified) })
        };
        let some: Vec<_> = all.iter().skip(begin).take(AT_A_TIME).map(show).collect();
        let next = begin + some.len();
        let mut reply = json!({ "files": some });
        if next < all.len() {
            reply["nextPageToken"] = next.to_string().into();
        }
        (FINE, reply)
    }

    fn create(&mut self, person: &str, body: &Value) -> Reply {
        let id = self.fresh("file");
        let made = Instant::now();
        self.files.push(Kept { id, owner: person.into(), properties: Map::new(), content: String::new(), modified: 0, made });
        self.change(self.files.len() - 1, body)
    }

    /// A file with something in it: first what it is, then the content.
    fn make(&mut self, person: &str, both: &str) -> Reply {
        let boundary = both.lines().next().unwrap_or("-");
        let parts: Vec<_> = both.split(boundary).filter_map(|part| Some(part.split_once("\r\n\r\n")?.1.trim_end())).collect();
        let [what, content] = parts[..] else { return wrong("400 Bad Request", "badContent") };
        let what: Value = serde_json::from_str(what).unwrap_or_default();
        if what["parents"] != json!(["appDataFolder"]) {
            return wrong("403 Forbidden", "insufficientFilePermissions");
        }
        self.create(person, &what);
        self.write(self.files.len() - 1, content.into())
    }

    fn write(&mut self, at: usize, content: String) -> Reply {
        self.count += 1;
        let file = &mut self.files[at];
        (file.content, file.modified) = (content, self.count);
        (FINE, json!({ "id": file.id, "modifiedTime": time(file.modified) }))
    }

    fn change(&mut self, at: usize, body: &Value) -> Reply {
        self.count += 1;
        let file = &mut self.files[at];
        file.modified = self.count;
        for (key, value) in body["properties"].as_object().into_iter().flatten() {
            match value.as_str() {
                Some(text) if key.len() + text.len() > 124 => return wrong("403 Forbidden", "propertyTooLong"),
                Some(_) => drop(file.properties.insert(key.clone(), value.clone())),
                None => drop(file.properties.remove(key)),
            }
        }
        (FINE, json!({ "id": file.id }))
    }
}
