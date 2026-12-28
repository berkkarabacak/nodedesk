//! One file on its way. Both sides use the same two functions, in either
//! direction. What the receiver says goes through the control stream, so the
//! caller passes it on.

use crate::session::{Gone, Reader, Session, Writer};
use nodedesk_wire::files::{Source, Target};
use nodedesk_wire::window::Window;
use nodedesk_wire::{frame, FileHead, News, Trouble};
use std::io::Read;
use std::time::Duration;
use tokio::sync::mpsc::{channel, Sender, UnboundedReceiver};
use tokio::task::spawn_blocking;
use tokio::time::{sleep_until, timeout, Instant};

/// So often the receiver says how much it has.
const ANSWER: Duration = Duration::from_millis(10);
/// How long to wait for the reason after the other side has stopped.
const LAST_WORD: Duration = Duration::from_secs(3);
const PIECE: usize = 128 << 10;

/// Sends a file and waits until the other side has all of it. `kind` is the first byte of its stream. `news` brings what
/// the other side says about it, and `moved` hears how much has arrived. Dropping this breaks the file off.
pub async fn give(
    session: &Session,
    kind: u8,
    id: u32,
    source: Source,
    news: &mut UnboundedReceiver<News>,
    moved: impl Fn(u64) + Send,
) -> Result<(), Trouble> {
    let Source { name, size, open } = source;
    let (pieces, mut inbox) = channel(2);
    spawn_blocking(move || read(open, size, &pieces));
    // One that cannot be opened is not announced.
    let mut piece = inbox.recv().await.ok_or(Trouble::Failed)??;
    let mut out = Outgoing { stream: session.open(kind).await.map_err(|_| Trouble::Lost)?, whole: false };
    out.stream.send(&frame(&FileHead { id, name, size })).await.map_err(|_| Trouble::Lost)?;
    let (begun, mut window) = (Instant::now(), Window::new());
    let (mut from, mut left) = (0, size);
    if left == 0 {
        out.finish();
    }
    loop {
        let rest = piece.get(from..).unwrap_or_default();
        let next = &rest[..rest.len().min(window.room())];
        tokio::select! {
            said = news.recv() => match said {
                Some(News::Got { bytes, held }) => {
                    window.answered(bytes, Duration::from_millis(held.into()), begun.elapsed());
                    moved(bytes.min(size));
                }
                Some(News::Done) if left == 0 => return Ok(()),
                Some(News::Failed { why }) => return Err(why),
                Some(News::Done | News::Unknown) => {}
                None => return Err(Trouble::Lost),
            },
            new = inbox.recv(), if rest.is_empty() && left > 0 => {
                (piece, from) = (new.ok_or(Trouble::Failed)??, 0);
            }
            sent = out.stream.some(next), if !next.is_empty() => match sent {
                Ok(sent) => {
                    window.sent(sent, begun.elapsed());
                    from += sent;
                    left = left.saturating_sub(sent as u64);
                    if left == 0 {
                        out.finish();
                    }
                }
                Err(Gone) => return Err(last_word(session, news).await),
            },
        }
    }
}

/// Breaks the file off if it is dropped before the end. Otherwise the stream would look complete.
struct Outgoing {
    stream: Writer,
    whole: bool,
}

impl Outgoing {
    fn finish(&mut self) {
        self.stream.finish();
        self.whole = true;
    }
}

impl Drop for Outgoing {
    fn drop(&mut self) {
        if !self.whole {
            self.stream.break_off();
        }
    }
}

type Piece = Result<Vec<u8>, Trouble>;

/// Reads exactly `size` bytes. The first piece is empty and says that the file could be opened.
fn read(open: impl FnOnce() -> std::io::Result<Box<dyn Read + Send>>, size: u64, pieces: &Sender<Piece>) {
    let result = (|| {
        let mut file = open()?;
        let mut left = size;
        let mut piece = vec![];
        loop {
            if pieces.blocking_send(Ok(std::mem::take(&mut piece))).is_err() || left == 0 {
                return Ok(());
            }
            piece.resize(PIECE.min(usize::try_from(left).unwrap_or(PIECE)), 0);
            let read = file.read(&mut piece)?;
            if read == 0 {
                return Err(Trouble::Changed);
            }
            piece.truncate(read);
            left -= read as u64;
        }
    })();
    if let Err(why) = result {
        pieces.blocking_send(Err(why)).ok();
    }
}

/// Why the other side does not take any more. It says so in another stream.
async fn last_word(session: &Session, news: &mut UnboundedReceiver<News>) -> Trouble {
    let said = async {
        while let Some(said) = news.recv().await {
            if let News::Failed { why } = said {
                return why;
            }
        }
        Trouble::Lost
    };
    match timeout(LAST_WORD, said).await {
        Ok(why) => why,
        Err(_) if session.over() => Trouble::Lost,
        Err(_) => Trouble::Failed,
    }
}

/// Reads what comes before the bytes of a file.
pub async fn head(reader: &mut Reader) -> Option<FileHead> {
    let record = timeout(Duration::from_secs(10), reader.next()).await.ok()?.ok()?;
    nodedesk_wire::parse(&record)
}

/// Receives the `size` bytes after the [`FileHead`] and returns the name that the file got. `got` brings what
/// the other side has to know meanwhile. [`Trouble::Lost`] if they end too early, also when the other side
/// broke the file off. Dropping this leaves nothing behind.
pub async fn take(
    reader: &mut Reader,
    size: u64,
    mut target: Box<dyn Target>,
    got: impl Fn(News) + Send,
) -> Result<String, Trouble> {
    let mut buffer = vec![0; PIECE];
    let (mut total, mut told, mut due, mut came) = (0u64, 0u64, Instant::now(), Instant::now());
    loop {
        tokio::select! {
            part = reader.raw(&mut buffer) => {
                let Some(read) = part.map_err(|Gone| Trouble::Lost)? else { break };
                came = Instant::now();
                total = total.saturating_add(read as u64);
                if total > size {
                    return Err(Trouble::Changed);
                }
                let written = spawn_blocking(move || {
                    let result = target.write(&buffer[..read]);
                    result.map(|()| (target, buffer))
                });
                (target, buffer) = written.await.map_err(|_| Trouble::Failed)??;
            }
            () = sleep_until(due), if total > told => {
                got(News::Got { bytes: total, held: came.elapsed().as_millis() as u32 });
                (told, due) = (total, Instant::now() + ANSWER);
            }
        }
    }
    if total != size {
        return Err(Trouble::Changed);
    }
    Ok(spawn_blocking(move || target.finish()).await.map_err(|_| Trouble::Failed)??)
}
