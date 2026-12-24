//! Just enough of a web server to hear back from the browser on this PC.

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// A browser sends far less than this.
const LONGEST: usize = 32 << 10;

pub(crate) struct Request {
    pub path: String,
    pub query: Vec<(String, String)>,
    /// The first line and the headers, for the pretended Google.
    #[cfg_attr(not(feature = "pretend"), allow(dead_code))]
    pub head: String,
    /// What came after the headers so far.
    #[cfg_attr(not(feature = "pretend"), allow(dead_code))]
    pub rest: Vec<u8>,
}

impl Request {
    /// `None` if the other side goes away or sends something else.
    pub async fn read(stream: &mut TcpStream) -> Option<Self> {
        let mut all = vec![];
        let end = loop {
            if let Some(end) = all.windows(4).position(|four| four == b"\r\n\r\n") {
                break end;
            }
            if all.len() > LONGEST || stream.read_buf(&mut all).await.ok()? == 0 {
                return None;
            }
        };
        let rest = all.split_off(end + 4);
        let head = String::from_utf8(all).ok()?;
        let target = head.split(' ').nth(1)?;
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let query = form_urlencoded::parse(query.as_bytes()).into_owned().collect();
        Some(Self { path: path.into(), query, head, rest })
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        find(&self.query, name)
    }
}

pub(crate) fn find<'a>(pairs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    pairs.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
}

pub(crate) async fn answer(mut stream: TcpStream, status: &str, kind: &str, more: &str, body: &str) {
    if write(&mut stream, status, kind, more, body).await && stream.shutdown().await.is_ok() {
        // The answer could get lost if this side closed before the other one has read it.
        gone(&mut stream).await;
    }
}

/// `status` is the number with its words, `more` further headers with their line ends.
pub(crate) async fn write(stream: &mut TcpStream, status: &str, kind: &str, more: &str, body: &str) -> bool {
    let length = body.len();
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}; charset=utf-8\r\nContent-Length: {length}\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n{more}\r\n"
    );
    stream.write_all(format!("{head}{body}").as_bytes()).await.is_ok()
}

/// Waits until the other side has closed the connection.
pub(crate) async fn gone(stream: &mut TcpStream) {
    let mut nothing = [0; 512];
    while matches!(stream.read(&mut nothing).await, Ok(1..)) {}
}
