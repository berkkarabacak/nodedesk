//! How the list and the files come from the internet.

use crate::Trouble;
use reqwest::redirect::Policy;
use reqwest::{Client, Error, Response, Url};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::Duration;
use tokio::time::timeout;

/// For the whole list, which is less than a kilobyte.
const PATIENCE: Duration = Duration::from_secs(20);
/// So long a file may bring nothing at all. Slow is fine.
const SILENCE: Duration = Duration::from_secs(60);
/// GitHub sends once from the project to where it keeps the file.
const HOPS: usize = 5;

/// Loads from GitHub and from nobody else.
pub struct Web {
    client: Client,
    pub(crate) patience: Duration,
    pub(crate) silence: Duration,
}

impl Web {
    /// `None` if this device cannot make secure connections at all.
    pub fn new() -> Option<Self> {
        let follow = Policy::custom(|attempt| {
            let from = attempt.previous();
            let fine = from.len() <= HOPS && from.last().is_some_and(|from| may_lead(from, attempt.url()));
            if fine { attempt.follow() } else { attempt.stop() }
        });
        let client = nodedesk_account::web()?.redirect(follow).build().ok()?;
        Some(Self { client, patience: PATIENCE, silence: SILENCE })
    }

    /// The whole answer, if it has at most `longest` bytes.
    pub(crate) async fn list(&self, url: &str, longest: usize) -> Result<Vec<u8>, Trouble> {
        let read = async {
            let mut answer = self.client.get(url).send().await.map_err(net)?;
            if answer.status() != 200 {
                return Err(refused(&answer));
            }
            let mut list = vec![];
            while let Some(some) = answer.chunk().await.map_err(net)? {
                if list.len() + some.len() > longest {
                    return Err(Trouble::Large);
                }
                list.extend_from_slice(&some);
            }
            Ok(list)
        };
        timeout(self.patience, read).await.unwrap_or_else(|_| Err(silent()))
    }
}

/// Whether one address may send on to the other: within the same place, or to GitHub, which keeps the files on
/// servers of its own. The privacy page names nobody else. Never without encryption.
pub(crate) fn may_lead(from: &Url, to: &Url) -> bool {
    let host = to.host_str().unwrap_or_default();
    let github = host == "github.com" || host.ends_with(".github.com") || host.ends_with(".githubusercontent.com");
    from.origin() == to.origin() || (github && to.scheme() == "https")
}

/// Goes on where an earlier download stopped. `tell` hears how many bytes are there. Whether they are the right
/// ones, only [`crate::check`] knows. Whoever drops this stops it, and what is loaded stays.
pub async fn fetch(
    web: &Web, url: &str, file: &Path, largest: u64, mut tell: impl FnMut(u64),
) -> Result<(), Trouble> {
    // On Android a folder has a length too.
    let have = fs::metadata(file).ok().filter(|data| data.is_file()).map_or(0, |data| data.len());
    let mut request = web.client.get(url);
    if have > 0 {
        request = request.header("Range", format!("bytes={have}-"));
    }
    let mut answer = timeout(web.silence, request.send()).await.map_err(|_| silent())?.map_err(net)?;
    let on = match answer.status().as_u16() {
        200 => false,
        206 if have > 0 && begins(&answer) == Some(have) => true,
        206 => {
            // Another part than the one that is missing. The next try begins anew.
            fs::remove_file(file).ok();
            return Err(refused(&answer));
        }
        // It is complete already.
        416 if have > 0 => return Ok(()),
        _ => return Err(refused(&answer)),
    };
    let mut size = if on { have } else { 0 };
    if answer.content_length().is_some_and(|rest| rest > largest.saturating_sub(size)) {
        fs::remove_file(file).ok();
        return Err(Trouble::Large);
    }
    let mut out = OpenOptions::new().create(true).write(true).append(on).truncate(!on).open(file)?;
    tell(size);
    while let Some(some) = timeout(web.silence, answer.chunk()).await.map_err(|_| silent())?.map_err(net)? {
        size += some.len() as u64;
        // In small pieces and not on another thread: when this is dropped, nothing may still be on its way.
        let written = if size > largest { Err(Trouble::Large) } else { out.write_all(&some).map_err(Trouble::Disk) };
        if written.is_err() {
            // It must not take the last space of a disk.
            drop(out);
            fs::remove_file(file).ok();
            return written;
        }
        tell(size);
    }
    // The file is read and checked again before every use, so nobody has to wait until the disk has it for good.
    Ok(())
}

/// The byte with which a part begins: `bytes 5-13/14`.
fn begins(answer: &Response) -> Option<u64> {
    let range = answer.headers().get("Content-Range")?.to_str().ok()?;
    range.strip_prefix("bytes ")?.split_once('-')?.0.parse().ok()
}

fn refused(answer: &Response) -> Trouble {
    match answer.status().as_u16() {
        status @ (404 | 410) => Trouble::Gone(status),
        status => Trouble::Answer(status),
    }
}

fn silent() -> Trouble {
    Trouble::Net("there was no answer".into())
}

/// In words of its own, because those of the library can hold addresses.
fn net(error: Error) -> Trouble {
    let why = match error {
        _ if error.is_connect() => "there is no connection",
        _ if error.is_body() || error.is_decode() => "the connection broke off",
        _ => "the request did not work",
    };
    Trouble::Net(why.into())
}
