//! The few requests that NodeDesk sends to Google.

use crate::Problem;
use reqwest::{Client, Method, RequestBuilder, StatusCode, Url};
use rustls::ClientConfig;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::time::sleep;

/// The only thing NodeDesk asks for: a folder of its own that nobody else sees.
pub(crate) const PERMISSION: &str = "https://www.googleapis.com/auth/drive.appdata";

/// The list of a thousand devices is much smaller.
const LONGEST: usize = 4 << 20;

/// Where Google is.
#[derive(Clone, Debug)]
pub struct Google {
    page: String,
    token: String,
    files: String,
    /// Where the content of a file goes.
    upload: String,
    about: String,
}

impl Google {
    pub fn real() -> Self {
        Self {
            page: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            token: "https://oauth2.googleapis.com/token".into(),
            files: "https://www.googleapis.com/drive/v3/files".into(),
            upload: "https://www.googleapis.com/upload/drive/v3/files".into(),
            about: "https://www.googleapis.com/drive/v3/about".into(),
        }
    }

    /// A pretended one, for tests.
    pub fn at(address: &str) -> Self {
        let address = address.trim_end_matches('/');
        Self {
            page: format!("{address}/page"),
            token: format!("{address}/token"),
            files: format!("{address}/files"),
            upload: format!("{address}/upload"),
            about: format!("{address}/about"),
        }
    }
}

/// What came in place of an answer.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Trouble {
    /// Nothing at all.
    Silence(String),
    /// Google has too much to do at the moment.
    Busy(String),
    /// The token does not count any more.
    Token,
    /// The permission to stay signed in is gone.
    Ended,
    /// There is no such file.
    Missing,
    /// The account has no space left for another file.
    Full,
    Other(String),
}

impl Trouble {
    pub fn problem(&self) -> Problem {
        match self {
            Self::Silence(_) => Problem::NoInternet,
            Self::Ended => Problem::Ended,
            Self::Full => Problem::Full,
            Self::Busy(_) | Self::Token | Self::Missing | Self::Other(_) => Problem::Failed,
        }
    }
}

type Answer<T> = Result<T, Trouble>;

/// A file in the hidden folder.
#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct File {
    pub id: String,
    #[serde(default)]
    pub properties: HashMap<String, String>,
    /// In a form whose alphabetical order is the order in time.
    #[serde(default, rename = "modifiedTime")]
    pub modified: String,
}

#[derive(Deserialize)]
pub(crate) struct Pass {
    pub access_token: String,
    pub expires_in: u64,
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub scope: String,
}

#[derive(Clone)]
pub(crate) struct Web {
    google: Google,
    /// `None` if this computer cannot make secure connections at all.
    client: Option<Client>,
}

impl Web {
    pub fn new(google: Google) -> Self {
        Self { google, client: client() }
    }

    /// Where the person allows it.
    pub fn page(&self) -> &str {
        &self.google.page
    }

    fn to(&self, method: Method, address: &str, query: &[(&str, &str)]) -> Answer<RequestBuilder> {
        let client = self.client.as_ref().ok_or_else(|| Trouble::Other("no secure connections".into()))?;
        let address = Url::parse_with_params(address, query).map_err(|error| Trouble::Other(error.to_string()))?;
        Ok(client.request(method, address))
    }

    /// Trades what the browser brought, or the permission to stay signed in, for a token.
    pub async fn pass(&self, fields: &[(&str, &str)]) -> Answer<Pass> {
        let body = form_urlencoded::Serializer::new(String::new()).extend_pairs(fields).finish();
        let request = self.to(Method::POST, &self.google.token, &[])?;
        ask(request.header("Content-Type", "application/x-www-form-urlencoded").body(body)).await
    }

    /// The e-mail address of the account.
    pub async fn email(&self, token: &str) -> Answer<Option<String>> {
        #[derive(Deserialize)]
        struct About {
            user: User,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct User {
            email_address: Option<String>,
        }
        let request = self.to(Method::GET, &self.google.about, &[("fields", "user(emailAddress)")])?;
        Ok(ask::<About>(request.bearer_auth(token)).await?.user.email_address)
    }

    pub async fn list(&self, token: &str) -> Answer<Vec<File>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Page {
            #[serde(default)]
            files: Vec<File>,
            next_page_token: Option<String>,
        }
        let mut all = vec![];
        let mut next = None;
        // Google may answer with few or no files at a time although there are more.
        for _ in 0..100 {
            let mut query = vec![
                ("spaces", "appDataFolder"),
                ("pageSize", "1000"),
                ("fields", "nextPageToken,files(id,properties,modifiedTime)"),
            ];
            query.extend(next.as_deref().map(|next| ("pageToken", next)));
            let page: Page = ask(self.to(Method::GET, &self.google.files, &query)?.bearer_auth(token)).await?;
            all.extend(page.files);
            next = page.next_page_token;
            if next.is_none() {
                return Ok(all);
            }
        }
        // Half a list would lock devices out.
        Err(Trouble::Other("an endless list".into()))
    }

    /// Makes an empty file and returns its id.
    pub async fn create(&self, token: &str, properties: &Value) -> Answer<String> {
        let file = json!({ "name": "device", "parents": ["appDataFolder"], "properties": properties });
        let request = self.to(Method::POST, &self.google.files, &[("fields", "id")])?;
        Ok(ask::<File>(body(request.bearer_auth(token), &file)).await?.id)
    }

    /// Changes the properties that are given. `null` takes one away.
    pub async fn change(&self, token: &str, file: &str, properties: &Value) -> Answer<()> {
        let request = self.to(Method::PATCH, &self.file(file)?, &[("fields", "id")])?;
        ask::<File>(body(request.bearer_auth(token), &json!({ "properties": properties }))).await.map(drop)
    }

    /// A file that is not there any more is fine.
    pub async fn delete(&self, token: &str, file: &str) -> Answer<()> {
        let request = self.to(Method::DELETE, &self.file(file)?, &[])?;
        match send(request.bearer_auth(token)).await {
            Err(Trouble::Missing) => Ok(()),
            other => other.map(drop),
        }
    }

    /// Makes a file with something in it.
    pub async fn make(&self, token: &str, properties: &Value, text: &str) -> Answer<File> {
        let file = json!({ "name": "settings", "parents": ["appDataFolder"], "properties": properties });
        let query = [("uploadType", "multipart"), ("fields", "id,modifiedTime")];
        let request = self.to(Method::POST, &self.google.upload, &query)?.bearer_auth(token);
        // JSON has no line that begins with this.
        let part = "--part\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n";
        let both = format!("{part}{file}\r\n{part}{text}\r\n--part--\r\n");
        ask(request.header("Content-Type", "multipart/related; boundary=part").body(both)).await
    }

    /// Puts something else into a file.
    pub async fn write(&self, token: &str, file: &str, text: &str) -> Answer<File> {
        let address = format!("{}/{}", self.google.upload, plain(file)?);
        let request = self.to(Method::PATCH, &address, &[("uploadType", "media"), ("fields", "id,modifiedTime")])?;
        ask(request.bearer_auth(token).header("Content-Type", "application/json").body(text.to_string())).await
    }

    pub async fn content(&self, token: &str, file: &str) -> Answer<Vec<u8>> {
        send(self.to(Method::GET, &self.file(file)?, &[("alt", "media")])?.bearer_auth(token)).await
    }

    pub async fn exists(&self, token: &str, file: &str) -> Answer<bool> {
        let request = self.to(Method::GET, &self.file(file)?, &[("fields", "id")])?;
        match ask::<File>(request.bearer_auth(token)).await {
            Err(Trouble::Missing) => Ok(false),
            other => other.map(|_| true),
        }
    }

    fn file(&self, id: &str) -> Answer<String> {
        Ok(format!("{}/{}", self.google.files, plain(id)?))
    }
}

/// The id of a file came from Google or from a file on this disk and becomes a part of an address.
fn plain(id: &str) -> Answer<&str> {
    let plain = !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    plain.then_some(id).ok_or(Trouble::Missing)
}

pub(crate) fn client() -> Option<Client> {
    web()?.timeout(Duration::from_secs(20)).redirect(reqwest::redirect::Policy::none()).build().ok()
}

/// How NodeDesk speaks to the internet. It trusts whom this device trusts.
pub fn web() -> Option<reqwest::ClientBuilder> {
    // The library of the link brings this one along, and a second one would only make NodeDesk larger.
    #[allow(deprecated)]
    let ring = Arc::new(rustls::crypto::ring::default_provider());
    let config = ClientConfig::builder_with_provider(ring).with_safe_default_protocol_versions().ok()?;
    #[cfg(windows)]
    let config = {
        use rustls_platform_verifier::BuilderVerifierExt;
        config.with_platform_verifier().ok()?
    };
    #[cfg(not(windows))]
    let config = config.with_root_certificates(rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() });
    let web = Client::builder()
        .tls_backend_preconfigured(config.with_no_client_auth())
        .connect_timeout(Duration::from_secs(8))
        .no_proxy()
        // A connection that is kept may belong to a network that this device has left.
        .pool_max_idle_per_host(0)
        .user_agent("NodeDesk");
    Some(web)
}

fn body(request: RequestBuilder, value: &Value) -> RequestBuilder {
    request.header("Content-Type", "application/json").body(value.to_string())
}

async fn ask<T: DeserializeOwned>(request: RequestBuilder) -> Answer<T> {
    let answer = send(request).await?;
    serde_json::from_slice(&answer).map_err(|error| Trouble::Other(format!("an answer that makes no sense: {error}")))
}

/// Sends it, and again after a pause if Google is busy or the connection breaks. Whoever has waited for nothing
/// does not wait once more.
async fn send(request: RequestBuilder) -> Answer<Vec<u8>> {
    for pause in [1, 3] {
        let Some(request) = request.try_clone() else { break };
        let begin = Instant::now();
        match send_once(request).await {
            Err(Trouble::Busy(_)) => {}
            Err(Trouble::Silence(_)) if begin.elapsed() < Duration::from_secs(2) => {}
            answer => return answer,
        }
        sleep(Duration::from_secs(pause)).await;
    }
    send_once(request).await
}

async fn send_once(request: RequestBuilder) -> Answer<Vec<u8>> {
    // The address in the error could hold something private.
    let silence = |error: reqwest::Error| Trouble::Silence(reasons(&error.without_url()));
    let mut answer = request.send().await.map_err(silence)?;
    let status = answer.status();
    let mut all = vec![];
    while let Some(part) = answer.chunk().await.map_err(silence)? {
        if all.len() + part.len() > LONGEST {
            return Err(Trouble::Other("an endless answer".into()));
        }
        all.extend_from_slice(&part);
    }
    if status.is_success() { Ok(all) } else { Err(trouble(status, &all)) }
}

fn reasons(error: &dyn std::error::Error) -> String {
    let mut all = error.to_string();
    let mut next = error.source();
    while let Some(error) = next {
        all = format!("{all}: {error}");
        next = error.source();
    }
    all
}

/// Both kinds of errors that Google sends: `{"error":"invalid_grant"}` when it is about signing in, and
/// `{"error":{"errors":[{"reason":"storageQuotaExceeded"}]}}` when it is about files.
fn trouble(status: StatusCode, body: &[u8]) -> Trouble {
    let body: Value = serde_json::from_slice(body).unwrap_or_default();
    let error = &body["error"];
    let reason = error.as_str().or(error["errors"][0]["reason"].as_str()).or(error["status"].as_str()).unwrap_or("");
    let short = nodedesk_wire::cut(reason, 60);
    let what = format!("{} {short}", status.as_u16());
    match (status, reason) {
        (_, "invalid_grant") => Trouble::Ended,
        (_, "storageQuotaExceeded") => Trouble::Full,
        (StatusCode::UNAUTHORIZED, "invalid_client") => Trouble::Other(what),
        (StatusCode::UNAUTHORIZED, _) => Trouble::Token,
        (StatusCode::NOT_FOUND, _) => Trouble::Missing,
        (_, "rateLimitExceeded" | "userRateLimitExceeded") => Trouble::Busy(what),
        (StatusCode::TOO_MANY_REQUESTS | StatusCode::REQUEST_TIMEOUT, _) => Trouble::Busy(what),
        _ if status.is_server_error() => Trouble::Busy(what),
        _ => Trouble::Other(what),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn google_says_in_different_ways_what_is_wrong() {
        let about = |status: u16, body: &str| trouble(StatusCode::from_u16(status).unwrap(), body.as_bytes());
        assert_eq!(about(400, r#"{"error":"invalid_grant","error_description":"Token has been revoked."}"#), Trouble::Ended);
        assert_eq!(about(401, r#"{"error":"invalid_client"}"#), Trouble::Other("401 invalid_client".into()));
        assert_eq!(about(401, r#"{"error":{"code":401,"status":"UNAUTHENTICATED"}}"#), Trouble::Token);
        let limit = r#"{"error":{"code":403,"errors":[{"domain":"usageLimits","reason":"userRateLimitExceeded"}]}}"#;
        assert_eq!(about(403, limit), Trouble::Busy("403 userRateLimitExceeded".into()));
        let full = r#"{"error":{"code":403,"errors":[{"domain":"usageLimits","reason":"storageQuotaExceeded"}]}}"#;
        assert_eq!(about(403, full), Trouble::Full);
        assert_eq!(about(403, r#"{"error":{"status":"PERMISSION_DENIED"}}"#), Trouble::Other("403 PERMISSION_DENIED".into()));
        assert_eq!(about(404, "gone"), Trouble::Missing);
        assert_eq!(about(503, ""), Trouble::Busy("503 ".into()));
    }

    #[test]
    fn secure_connections_can_be_made_here() {
        assert!(client().is_some());
    }

    #[test]
    fn a_strange_file_id_never_gets_into_an_address() {
        let web = Web::new(Google::real());
        assert_eq!(web.file("1aB_-9"), Ok("https://www.googleapis.com/drive/v3/files/1aB_-9".into()));
        for strange in ["", "..", "a/b", "a?b", "ä"] {
            assert_eq!(web.file(strange), Err(Trouble::Missing), "{strange}");
        }
    }
}
