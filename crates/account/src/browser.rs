//! Signing in on a PC. The person allows it on a page of Google in their own browser, which then calls
//! back on this PC only. NodeDesk never sees a password.

use crate::google::{Google, Pass, Trouble, Web, PERMISSION};
use crate::http::{answer, Request};
use crate::{Log, Problem, Tokens, Wait};
use data_encoding::BASE64URL_NOPAD;
use ring::digest::{digest, SHA256};
use ring::rand::{SecureRandom, SystemRandom};
use reqwest::Url;
use std::net::Ipv4Addr;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout, Instant};

/// How long the page may stay open.
const PATIENCE: Duration = Duration::from_secs(600);

/// What NodeDesk is registered with at Google. Without an id this copy cannot sign in.
pub struct Client {
    pub id: String,
    /// Google gives one to every program for PCs and knows that it cannot stay secret there.
    pub secret: String,
}

/// Keeps one secret text, for example in the credential store of Windows.
pub trait Safe: Send + Sync + 'static {
    fn read(&self) -> std::io::Result<Option<String>>;
    fn write(&self, secret: &str) -> std::io::Result<()>;
    fn clear(&self) -> std::io::Result<()>;
}

pub struct Browser {
    web: Web,
    client: Client,
    /// Holds what lets this PC into the account until the person signs out.
    safe: Box<dyn Safe>,
    /// The last token and until when it counts.
    token: Mutex<Option<(String, Instant)>>,
    page: Mutex<Option<String>>,
    log: Log,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Takes the page away when nobody waits for it any more, however that ends.
struct Waiting<'a>(&'a Mutex<Option<String>>);

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        *lock(self.0) = None;
    }
}

impl Browser {
    pub fn new(google: Google, client: Client, safe: Box<dyn Safe>, log: impl Fn(&str) + Send + Sync + 'static) -> Self {
        let (token, page) = Default::default();
        Self { web: Web::new(google), client, safe, token, page, log: Box::new(log) }
    }

    /// The address of the page while somebody has to do something there.
    pub fn page(&self) -> Option<String> {
        lock(&self.page).clone()
    }

    /// Opens the page with `open`, which says whether that worked, and waits until the person has decided. For
    /// [`crate::Account::sign_in`].
    pub async fn ask(&self, open: impl FnOnce(&str) -> bool + Send) -> Result<(), Problem> {
        if self.client.id.is_empty() {
            return Err(Problem::Unavailable);
        }
        let trouble = |error: std::io::Error| self.failed(&format!("no answer from the browser is possible: {error}"));
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.map_err(trouble)?;
        let back = format!("http://127.0.0.1:{}", listener.local_addr().map_err(trouble)?.port());
        let (Some(state), Some(proof)) = (random(), random()) else { return Err(self.failed("no random numbers")) };
        let question = [
            ("client_id", self.client.id.as_str()),
            ("redirect_uri", &back),
            ("response_type", "code"),
            ("scope", PERMISSION),
            ("state", &state),
            ("code_challenge", &BASE64URL_NOPAD.encode(digest(&SHA256, proof.as_bytes()).as_ref())),
            ("code_challenge_method", "S256"),
            ("prompt", "select_account"),
        ];
        let page = Url::parse_with_params(self.web.page(), question).map_err(|error| self.failed(&error.to_string()))?;
        *lock(&self.page) = Some(page.to_string());
        let waiting = Waiting(&self.page);
        if !open(page.as_str()) {
            return Err(self.failed("the browser could not be opened"));
        }
        let (code, stream) = timeout(PATIENCE, visit(&listener, &state)).await.unwrap_or(Err(Problem::Cancelled))?;
        drop(waiting);
        let done = self.trade(&code, &proof, &back).await;
        tokio::spawn(say(stream, done));
        done
    }

    /// Turns what the browser brought into the permission to stay signed in.
    async fn trade(&self, code: &str, proof: &str, back: &str) -> Result<(), Problem> {
        let mut fields = self.fields("authorization_code");
        fields.extend([("code", code), ("code_verifier", proof), ("redirect_uri", back)]);
        let pass = self.web.pass(&fields).await.map_err(|trouble| match self.trouble(&trouble) {
            // Nothing has begun yet that could end.
            Problem::Ended => Problem::Failed,
            other => other,
        })?;
        if !pass.scope.is_empty() && !pass.scope.split(' ').any(|scope| scope == PERMISSION) {
            return Err(Problem::Cancelled);
        }
        let Some(stay) = &pass.refresh_token else { return Err(self.failed("no permission to stay signed in")) };
        self.safe.write(stay).map_err(|error| self.failed(&format!("the sign-in could not be saved: {error}")))?;
        self.hold(pass);
        Ok(())
    }

    fn fields(&self, kind: &'static str) -> Vec<(&'static str, &str)> {
        let mut fields = vec![("grant_type", kind), ("client_id", self.client.id.as_str())];
        if !self.client.secret.is_empty() {
            fields.push(("client_secret", &self.client.secret));
        }
        fields
    }

    fn hold(&self, pass: Pass) -> String {
        // A little less, so that a token does not run out on its way.
        let left = Duration::from_secs(pass.expires_in.clamp(60, 3600) - 30);
        *lock(&self.token) = Some((pass.access_token.clone(), Instant::now() + left));
        pass.access_token
    }

    fn failed(&self, why: &str) -> Problem {
        (self.log)(&format!("Signing in: {why}"));
        Problem::Failed
    }

    fn trouble(&self, trouble: &Trouble) -> Problem {
        (self.log)(&format!("Signing in: {trouble:?}"));
        trouble.problem()
    }
}

impl Tokens for Browser {
    fn token<'a>(&'a self, _: Option<&'a str>, refused: Option<&'a str>) -> Wait<'a, Result<String, Problem>> {
        Box::pin(async move {
            let held = lock(&self.token).clone();
            if let Some((token, until)) = held {
                if refused != Some(token.as_str()) && Instant::now() < until {
                    return Ok(token);
                }
            }
            let stay = match self.safe.read() {
                Ok(Some(stay)) => stay,
                Ok(None) => return Err(Problem::Ended),
                Err(error) => return Err(self.failed(&format!("the sign-in could not be read: {error}"))),
            };
            let mut fields = self.fields("refresh_token");
            fields.push(("refresh_token", &stay));
            let pass = self.web.pass(&fields).await.map_err(|trouble| self.trouble(&trouble))?;
            Ok(self.hold(pass))
        })
    }

    fn forget(&self) {
        *lock(&self.token) = None;
        if let Err(error) = self.safe.clear() {
            self.failed(&format!("the sign-in could not be deleted: {error}"));
        }
    }
}

/// 32 bytes that nobody can guess, as text.
fn random() -> Option<String> {
    let mut bytes = [0; 32];
    SystemRandom::new().fill(&mut bytes).ok()?;
    Some(BASE64URL_NOPAD.encode(&bytes))
}

/// Waits for the browser to come back from Google. `state` proves that it is an answer to this question.
async fn visit(listener: &TcpListener, state: &str) -> Result<(String, TcpStream), Problem> {
    // Browsers open connections ahead of time and say nothing on them, so several are read at once.
    let mut visits = JoinSet::new();
    loop {
        tokio::select! {
            visit = listener.accept(), if visits.len() < 32 => match visit {
                Ok((mut stream, _)) => {
                    visits.spawn(async move {
                        let request = timeout(Duration::from_secs(30), Request::read(&mut stream)).await.ok()??;
                        Some((request, stream))
                    });
                }
                Err(_) => sleep(Duration::from_millis(100)).await,
            },
            Some(visit) = visits.join_next() => {
                let Ok(Some((request, stream))) = visit else { continue };
                if request.path != "/" || request.get("state") != Some(state) {
                    tokio::spawn(timeout(Duration::from_secs(5), answer(stream, "404 Not Found", "text/plain", "", "")));
                    continue;
                }
                if let Some(code) = request.get("code") {
                    return Ok((code.to_string(), stream));
                }
                let denied = request.get("error") == Some("access_denied");
                let problem = if denied { Problem::Cancelled } else { Problem::Failed };
                tokio::spawn(say(stream, Err(problem)));
                return Err(problem);
            }
        }
    }
}

/// Tells the person in the browser how it went.
async fn say(stream: TcpStream, done: Result<(), Problem>) {
    let (title, text) = match done {
        // NodeDesk still has to read the list and to add this PC.
        Ok(()) => ("Go back to NodeDesk", "It finishes signing in by itself. You can close this page."),
        Err(Problem::Cancelled) => ("You are not signed in", "Go back to NodeDesk when you want to try again."),
        Err(_) => ("That did not work", "Go back to NodeDesk and try again."),
    };
    let page = format!(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>NodeDesk</title><style>\
         body{{margin:0;min-height:100vh;display:grid;place-content:center;text-align:center;\
         font:16px/1.5 \"Segoe UI\",sans-serif;background:#09090b;color:#fafafa}}\
         h1{{margin:0 0 8px;font-size:24px}}p{{margin:0;color:#a1a1aa}}</style><h1>{title}</h1><p>{text}</p></html>"
    );
    let headers = "Referrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\n";
    timeout(Duration::from_secs(5), answer(stream, "200 OK", "text/html", headers, &page)).await.ok();
}
