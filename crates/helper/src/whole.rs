//! A conversation with a service that gets all of it every time and is asked to keep nothing.

use crate::action::Action;
use crate::talk::Reply;
use crate::{Model, Problem, Service};
use base64::{engine::general_purpose::STANDARD, Engine};
use nodedesk_screen::Still;
use reqwest::header::{HeaderValue, RETRY_AFTER};
use reqwest::{Client, Method};
use serde_json::Value;
use std::marker::PhantomData;
use std::time::Duration;
use tokio::time::{sleep, Instant};

pub const PROMPT: &str = include_str!("prompt.txt");
/// The longest answer, in tokens. One step needs a small part of it.
pub const LONGEST: u32 = 16_000;
/// How long one answer may take.
const PATIENCE: Duration = Duration::from_secs(120);
/// So often it asks again when the service is busy.
const TRIES: u32 = 3;
/// Whoever is asked to wait for longer than this tells the person instead.
const WAIT: Duration = Duration::from_secs(20);
/// After this time beginning again is cheaper.
const FRESH: Duration = Duration::from_secs(290);
/// All of them go there every time, so there must not be too many.
const PICTURES: usize = 40;
const OLD: &str = "(There is no new picture. The one above is from before.)";

/// One thing that the AI wants, which can consist of several actions.
pub struct Call {
    pub id: String,
    pub name: String,
    pub actions: Vec<Result<Action, String>>,
    /// What the service wants a person to agree to first, in its own words, and what it gets back then.
    pub risk: Option<(String, Value)>,
}

pub struct Answer {
    pub notes: Vec<String>,
    pub calls: Vec<Call>,
    /// What has to go there again next time, unchanged.
    pub items: Vec<Value>,
    /// Tokens: new ones, new ones that the service keeps, kept ones, and written ones.
    pub usage: [f64; 4],
}

/// What came of a call.
pub struct Outcome<'a> {
    pub error: Option<String>,
    /// The picture of this call.
    pub picture: Option<&'a str>,
    /// The newest one, if this call has none.
    pub latest: &'a str,
    pub agreed: bool,
}

/// How one service wants to be spoken to.
pub trait Dialect {
    const ADDRESS: &'static str;
    const ASK: &'static str;
    const HEADER: &'static str;
    /// Stands before the key.
    const BEFORE: &'static str;
    /// Every answer to a call must be a picture, so words have to go there beside it.
    const ONLY_PICTURES: bool;

    /// Where to ask whether a key works. It costs nothing.
    fn check(model: &str) -> String;
    /// `plain` leaves away what may be gone one day.
    fn question(model: &str, items: Vec<Value>, plain: bool) -> Value;
    fn text(text: &str) -> Value;
    fn picture(jpeg: &str) -> Value;
    fn person(parts: Vec<Value>) -> Value;
    fn result(call: &Call, outcome: Outcome) -> Value;
    fn read(answer: Value, picture: (u32, u32)) -> Result<Answer, Problem>;
    /// `code` and `words` are what the service says about it.
    fn problem(status: u16, code: &str, words: &str) -> Problem;
}

/// Why there is no answer.
struct Failure {
    problem: Problem,
    /// Asking in another way may help.
    odd: bool,
    /// The service is busy for so long.
    wait: Option<Duration>,
    /// Without anything that somebody wrote.
    line: String,
}

struct Line<D> {
    web: Client,
    address: String,
    key: HeaderValue,
    dialect: PhantomData<D>,
}

impl<D: Dialect> Line<D> {
    fn new(service: &Service) -> Result<Self, Problem> {
        let key = service.key.trim();
        if key.is_empty() {
            return Err(Problem::Key);
        }
        let mut key = HeaderValue::from_str(&format!("{}{key}", D::BEFORE)).map_err(|_| Problem::Key)?;
        key.set_sensitive(true);
        let web = nodedesk_account::web().ok_or(Problem::Unreachable)?;
        let web = web.redirect(reqwest::redirect::Policy::none()).timeout(PATIENCE).build();
        let address = service.address.as_deref().unwrap_or(D::ADDRESS).into();
        Ok(Self { web: web.map_err(|_| Problem::Unreachable)?, address, key, dialect: PhantomData })
    }

    async fn send(&self, method: Method, path: &str, body: Option<&Value>) -> Result<Value, Failure> {
        let mut ask = self.web.request(method, format!("{}{path}", self.address)).header(D::HEADER, self.key.clone());
        if let Some(body) = body {
            ask = ask.header("Content-Type", "application/json").body(body.to_string());
        }
        let silent = |error: reqwest::Error| Failure {
            problem: Problem::Unreachable,
            odd: false,
            wait: None,
            line: if error.is_timeout() { "the AI service does not answer" } else { "no connection to the AI service" }.into(),
        };
        let answer = ask.send().await.map_err(silent)?;
        let (status, wait) = (answer.status().as_u16(), answer.headers().get(RETRY_AFTER).cloned());
        let body: Value = serde_json::from_slice(&answer.bytes().await.map_err(silent)?).unwrap_or_default();
        if status == 200 {
            return Ok(body);
        }
        // Some services put the error into a list.
        let error = if body.is_array() { &body[0]["error"] } else { &body["error"] };
        let words = error["message"].as_str().unwrap_or_default();
        let code = ["code", "type", "status"].iter().find_map(|name| error[name].as_str()).unwrap_or_default();
        let problem = D::problem(status, code, words);
        let wait = wait.and_then(|wait| wait.to_str().ok()?.parse().ok()).map(Duration::from_secs);
        Err(Failure {
            problem,
            odd: status == 400 && problem == Problem::Other,
            wait: (problem == Problem::Busy).then(|| wait.unwrap_or_default()),
            line: format!("the AI service says {status}{}", tag(code)),
        })
    }
}

/// A code for the log file, if it can be nothing else.
fn tag(code: &str) -> String {
    let plain = code.len() < 60 && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if plain && !code.is_empty() { format!(" ({code})") } else { String::new() }
}

/// Asks the service whether this key works.
pub async fn check<D: Dialect>(service: &Service) -> Result<(), Problem> {
    let line = Line::<D>::new(service)?;
    line.send(Method::GET, &D::check(&service.model), None).await.map(drop).map_err(|failure| failure.problem)
}

pub struct Whole<D> {
    line: Line<D>,
    model: &'static Model,
    /// Everything so far, as the service wants it.
    items: Vec<Value>,
    /// What goes there next: what came of the calls, and then what the person sees and says.
    results: Vec<Value>,
    next: Vec<Value>,
    open: Vec<Call>,
    /// The newest picture.
    latest: String,
    size: (u32, u32),
    plain: bool,
    used: Instant,
    pictures: usize,
    pub spent: f64,
}

impl<D: Dialect> Whole<D> {
    pub fn new(service: &Service) -> Result<Self, Problem> {
        Ok(Self {
            line: Line::new(service)?,
            model: Model::of(&service.model),
            items: vec![],
            results: vec![],
            next: vec![],
            open: vec![],
            latest: String::new(),
            size: (1, 1),
            plain: false,
            used: Instant::now(),
            pictures: 0,
            spent: 0.0,
        })
    }

    pub fn is_fresh(&self) -> bool {
        self.used.elapsed() < FRESH && !self.is_full()
    }

    pub fn is_full(&self) -> bool {
        self.pictures >= PICTURES
    }

    pub fn say(&mut self, text: &str) {
        self.next.push(D::text(text));
    }

    pub fn show(&mut self, still: Still) {
        self.see(&still);
        self.pictures += 1;
        self.next.push(D::picture(&self.latest));
    }

    fn see(&mut self, still: &Still) {
        (self.size, self.latest) = (still.size, STANDARD.encode(&still.jpeg));
    }

    /// What came of the actions, in their order. `agreed` if the person said yes to them.
    pub fn take(&mut self, results: Vec<Result<Option<Still>, String>>, agreed: bool) {
        if let Some(still) = results.iter().rev().find_map(|result| result.as_ref().ok()?.as_ref()) {
            self.see(still);
        } else if D::ONLY_PICTURES && !self.open.is_empty() {
            self.say(OLD);
        }
        let mut results = results.into_iter();
        for call in std::mem::take(&mut self.open) {
            let count = call.actions.len();
            let (mut error, mut seen) = (None, false);
            for (n, result) in results.by_ref().take(count).enumerate() {
                match result {
                    Ok(still) => seen |= still.is_some(),
                    Err(why) if error.is_none() && count > 1 => error = Some(format!("Action {} of {count}: {why}", n + 1)),
                    Err(why) => _ = error.get_or_insert(why),
                }
            }
            if let Some(error) = error.as_deref().filter(|_| D::ONLY_PICTURES) {
                self.say(error);
            }
            self.pictures += usize::from(seen || D::ONLY_PICTURES);
            let picture = seen.then_some(self.latest.as_str());
            self.results.push(D::result(&call, Outcome { error, picture, latest: &self.latest, agreed }));
        }
    }

    /// Whoever stops waiting can go on later.
    pub async fn think(&mut self, log: &(dyn Fn(&str) + Send + Sync)) -> Result<Reply, Problem> {
        let mut news = self.results.clone();
        if !self.next.is_empty() {
            news.push(D::person(self.next.clone()));
        }
        let mut tries = 1;
        let answer = loop {
            let items = self.items.iter().chain(&news).cloned().collect();
            let question = D::question(self.model.id, items, self.plain);
            let failure = match self.line.send(Method::POST, D::ASK, Some(&question)).await {
                Ok(answer) => break answer,
                Err(failure) => failure,
            };
            log(&format!("Helper: {}", failure.line));
            let wait = failure.wait.map(|wait| wait.max(Duration::from_secs(1) * tries)).filter(|wait| *wait <= WAIT);
            match wait {
                Some(wait) if tries < TRIES => sleep(wait).await,
                _ if failure.odd && !self.plain => self.plain = true,
                _ => return Err(failure.problem),
            }
            tries += 1;
        };
        self.used = Instant::now();
        let answer = D::read(answer, self.size)?;
        self.spent += self.model.cost(answer.usage);
        if answer.notes.is_empty() && answer.calls.is_empty() {
            return Err(Problem::Other);
        }
        self.results.clear();
        self.next.clear();
        self.items.extend(news);
        self.items.extend(answer.items);
        let risks: Vec<&str> = answer.calls.iter().filter_map(|call| Some(call.risk.as_ref()?.0.trim())).collect();
        let reply = Reply {
            notes: answer.notes,
            calls: answer.calls.iter().flat_map(|call| call.actions.clone()).collect(),
            ask: (!risks.is_empty()).then(|| risks.join(" ").trim().into()),
        };
        self.open = answer.calls;
        Ok(reply)
    }
}

/// A number that may be missing.
pub fn count(value: &Value) -> f64 {
    value.as_f64().unwrap_or_default().max(0.0)
}
