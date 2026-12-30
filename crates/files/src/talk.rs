//! The beginning of a connection: `hello` and `welcome`, and who may offer. Who called gives, who was called takes.

use crate::queue::Wait;
use crate::{take, Inner, With};
use nodedesk_link::{ConnectError, Gone, Link, PostError, Reader, Session, Writer};
use nodedesk_wire::post::{Post, Why, VERSION};
use nodedesk_wire::{frame, parse, End};
use std::sync::Arc;
use std::time::Duration;
use tokio::time::{timeout, timeout_at, Instant};

/// For `hello`, `welcome`, and everything else that costs the other side no work.
pub const GREETING: Duration = Duration::from_secs(10);
/// For answers that may have to wait for a disk there.
pub const ANSWER: Duration = Duration::from_secs(60);
/// The network library needs so long at most to find out that somebody is not there. This is only to be sure.
const CALL: Duration = Duration::from_secs(45);
/// The reason of an end can come a little later than the end of a stream.
pub const LAST_WORD: Duration = Duration::from_secs(3);

/// A connection on which both sides have said who they are.
pub struct Line {
    pub session: Session,
    out: Writer,
    inn: Reader,
    /// The other side takes folders.
    pub folders: bool,
    /// The other side gives, and waits while everything is read again here.
    pub reads: bool,
}

/// Why nothing goes to a device now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missed {
    /// It is worth trying again.
    Wait(Wait),
    /// The device does not know this one.
    Removed,
}

impl From<End> for Missed {
    fn from(end: End) -> Self {
        match end {
            End::Off => Self::Wait(Wait::Off),
            End::OldVersion => Self::Wait(Wait::Older),
            End::Removed => Self::Removed,
            End::Closed | End::Replaced | End::EndedThere | End::Closing => Self::Wait(Wait::Away),
        }
    }
}

impl Line {
    /// Do not drop this before it is done.
    pub async fn say(&mut self, post: &Post) -> Result<(), Gone> {
        // Whoever does not listen must not hold up this side for ever.
        timeout(GREETING, self.out.send(&frame(post))).await.unwrap_or(Err(Gone))
    }

    pub async fn stop(&mut self, batch: &str, why: Why) -> Result<(), Gone> {
        self.say(&Post::Stop { batch: batch.into(), why }).await
    }

    /// The next message. May be dropped at any time.
    pub async fn hear(&mut self) -> Result<Post, Gone> {
        // One that cannot be read is as good as one from a newer version.
        self.inn.next().await.map(|record| parse(&record).unwrap_or(Post::Unknown))
    }

    /// The connection is of no use any more. Ends it, if the other side has not, and says why.
    pub async fn missed(&self) -> Missed {
        let end = timeout(LAST_WORD, self.session.ended()).await.ok().flatten();
        self.session.end(End::Closed);
        end.map_or(Missed::Wait(Wait::Away), Missed::from)
    }
}

/// Calls a device to give it something. `met` gets the connection as soon as there is one. `phone`: it is no PC.
pub async fn call<T>(link: &Link, to: &str, phone: bool, met: impl FnOnce(&Session) -> T) -> Result<(Line, T), Missed> {
    let away = Missed::Wait(Wait::Away);
    let (session, out, inn) = timeout(CALL, link.post(to)).await.map_err(|_| away)?.map_err(|error| match error {
        PostError::Older => Missed::Wait(Wait::Older),
        // Up to 2.4.0 a phone let nobody in. A PC says this only when far too many come at once.
        PostError::Shut => if phone { Missed::Wait(Wait::Older) } else { away },
        PostError::Other(ConnectError::NoInternet) => Missed::Wait(Wait::NoInternet),
        PostError::Other(ConnectError::Unreachable) => away,
        PostError::Other(ConnectError::Refused(end)) => end.into(),
    })?;
    let kept = met(&session);
    let mut line = Line { session, out, inn, folders: false, reads: false };
    // The PC notices nobody who says nothing.
    if line.say(&Post::Hello { version: VERSION, folders: true, reads: true }).await.is_err() {
        return Err(line.missed().await);
    }
    let until = Instant::now() + GREETING;
    loop {
        match timeout_at(until, line.hear()).await {
            Ok(Ok(Post::Welcome { version: VERSION, folders, .. })) => {
                line.folders = folders;
                return Ok((line, kept));
            }
            Ok(Ok(Post::Welcome { .. })) => {
                line.session.end(End::OldVersion);
                return Err(End::OldVersion.into());
            }
            Ok(Ok(_)) => {}
            Ok(Err(Gone)) => return Err(line.missed().await),
            Err(_) => {
                line.session.end(End::Closed);
                return Err(away);
            }
        }
    }
}

/// Looks after a device that was let in, until its connection is over.
pub async fn serve(inner: &Arc<Inner>, with: With, session: Session, out: Writer, inn: Reader) {
    let mut line = Line { session, out, inn, folders: false, reads: false };
    let why = greet(inner, &with, &mut line).await;
    // Letting go of a connection does not end it, because the host has a copy.
    line.session.end(why);
}

async fn greet(inner: &Arc<Inner>, with: &With, line: &mut Line) -> End {
    match timeout(GREETING, line.hear()).await {
        Ok(Ok(Post::Hello { version: VERSION, folders, reads })) => (line.folders, line.reads) = (folders, reads),
        Ok(Ok(Post::Hello { .. })) => return End::OldVersion,
        _ => return End::Closed,
    }
    if line.say(&Post::Welcome { version: VERSION, folders: true, waiting: 0 }).await.is_err() {
        return End::Closed;
    }
    loop {
        match line.hear().await {
            Ok(Post::Offer(offer)) => {
                // An older connection of this device may still be busy with its last bytes.
                let turn = inner.turn(&with.id);
                let _turn = turn.lock().await;
                if take::take(inner, with, line, offer).await.is_err() {
                    return End::Closed;
                }
            }
            // It was cancelled there while there was no connection.
            Ok(Post::Stop { batch, why: Why::Cancelled }) => {
                let turn = inner.turn(&with.id);
                let _turn = turn.lock().await;
                take::cancelled_there(inner, with, &batch).await;
            }
            // `fetch` is only a form for later.
            Ok(_) => {}
            Err(Gone) => return End::Closed,
        }
    }
}
