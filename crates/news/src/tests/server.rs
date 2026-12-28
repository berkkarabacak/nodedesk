//! A pretended place in the internet, on this computer.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::sleep;

/// How it answers.
#[derive(Clone, Copy, Debug)]
pub enum Does {
    /// Like GitHub: all, only the rest, or that there is no more.
    Right,
    /// Always sends all, whatever somebody asks for.
    Everything,
    /// Sends the rest from this byte on, whatever somebody asks for.
    RestFrom(usize),
    /// Announces all, sends so many bytes and hangs up.
    Breaks(usize),
    /// The same, but it stays on the line and says nothing more.
    Stops(usize),
    /// Takes the request and never answers.
    Silent,
    /// One byte at a time, with so much time after each.
    Drips(Duration),
    /// Never ends, and does not say so before.
    Endless,
    /// Announces so many bytes.
    Announces(u64),
    Says(u16),
    /// Says that the file is at the address in the body.
    Leads,
    /// The body is the whole answer, with its head.
    Raw,
}

type Files = HashMap<String, (Vec<u8>, Does)>;

#[derive(Clone)]
pub struct Server {
    pub address: String,
    files: Arc<Mutex<Files>>,
    asked: Arc<Mutex<Vec<String>>>,
}

fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Server {
    pub async fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let server = Self { address, files: Arc::default(), asked: Arc::default() };
        let answers = server.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let server = answers.clone();
                // Whoever asked may be gone already.
                tokio::spawn(async move { server.answer(stream).await.ok() });
            }
        });
        server
    }

    pub fn put(&self, path: &str, body: impl AsRef<[u8]>, does: Does) {
        hold(&self.files).insert(path.into(), (body.as_ref().to_vec(), does));
    }

    pub fn at(&self, path: &str) -> String {
        format!("{}{path}", self.address)
    }

    /// What was asked for since the last time: the path, and from which byte on.
    pub fn asked(&self) -> Vec<String> {
        std::mem::take(&mut hold(&self.asked))
    }

    async fn answer(&self, mut stream: TcpStream) -> std::io::Result<()> {
        let mut request = vec![];
        while !request.ends_with(b"\r\n\r\n") {
            request.push(stream.read_u8().await?);
        }
        let request = String::from_utf8(request).unwrap();
        let path = request.split(' ').nth(1).unwrap().to_string();
        let range = request.lines().find_map(|line| line.to_lowercase().strip_prefix("range: ").map(str::to_string));
        let start = |range: &str| range.strip_prefix("bytes=").unwrap().strip_suffix('-').unwrap().parse().unwrap();
        let from: Option<usize> = range.as_deref().map(start);
        hold(&self.asked).push(from.map_or_else(|| path.clone(), |from| format!("{path} {from}")));
        let (body, does) = hold(&self.files).get(&path).cloned().unwrap_or((vec![], Does::Says(404)));

        let size = body.len();
        let all = format!("200 OK\r\nContent-Length: {size}");
        let part = |from: usize| {
            let (rest, last) = (size - from, size - 1);
            format!("206 Partial Content\r\nContent-Length: {rest}\r\nContent-Range: bytes {from}-{last}/{size}")
        };
        let nothing = |status: &str| (format!("{status}\r\nContent-Length: 0"), vec![]);
        let (head, body) = match (does, from) {
            (Does::Right, Some(from)) if from >= size => nothing("416 Range Not Satisfiable"),
            (Does::Right, Some(from)) => (part(from), body[from..].to_vec()),
            (Does::RestFrom(from), _) => (part(from), body[from..].to_vec()),
            (Does::Breaks(end) | Does::Stops(end), from) => {
                let from = from.unwrap_or_default();
                (if from > 0 { part(from) } else { all }, body[from..end.max(from)].to_vec())
            }
            (Does::Announces(size), _) => (format!("200 OK\r\nContent-Length: {size}"), body),
            (Does::Endless, _) => ("200 OK\r\nTransfer-Encoding: chunked".into(), vec![]),
            (Does::Says(status), _) => nothing(&format!("{status} Something")),
            (Does::Leads, _) => nothing(&format!("302 Found\r\nLocation: {}", String::from_utf8(body).unwrap())),
            (Does::Silent | Does::Drips(_), _) => (all, vec![]),
            _ => (all, body),
        };
        if let Does::Silent = does {
            return stay(stream).await;
        }
        if let Does::Raw = does {
            stream.write_all(&body).await?;
            return stream.shutdown().await;
        }
        stream.write_all(format!("HTTP/1.1 {head}\r\nConnection: close\r\n\r\n").as_bytes()).await?;
        stream.write_all(&body).await?;
        match does {
            Does::Stops(_) | Does::Announces(_) => return stay(stream).await,
            Does::Drips(wait) => {
                let body = hold(&self.files).get(&path).unwrap().0.clone();
                for byte in body {
                    stream.write_all(&[byte]).await?;
                    sleep(wait).await;
                }
            }
            Does::Endless => loop {
                stream.write_all(b"1000\r\n").await?;
                stream.write_all(&[7; 0x1000]).await?;
                stream.write_all(b"\r\n").await?;
            },
            _ => {}
        }
        stream.shutdown().await
    }
}

/// Keeps the line until the other side hangs up.
async fn stay(mut stream: TcpStream) -> std::io::Result<()> {
    while stream.read(&mut [0; 64]).await? > 0 {}
    Ok(())
}
