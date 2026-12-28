//! Pictures that somebody copied, in either direction. Only the newest one counts, so it takes the place of one that is
//! still on its way. What the receiver says goes through the control stream, so the caller passes it on.

use crate::files::{give, head, take};
use crate::session::{Reader, Session};
use nodedesk_wire::files::{Memory, Source};
use nodedesk_wire::{News, Trouble, COPIED, FIRST_COPIED, MAX_COPIED};
use std::future::Future;
use std::io::Cursor;
use std::sync::Arc;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

/// Sends every picture that comes, as PNG, until one of the senders is gone. `None` if something else was copied: what
/// is on its way then must not arrive any more. `news` brings what the other side says about these pictures, and
/// `there` hears whether the last one can be pasted over there now.
pub async fn send(
    session: Session,
    mut pictures: UnboundedReceiver<Option<Arc<[u8]>>>,
    mut news: UnboundedReceiver<(u32, News)>,
    there: impl Fn(bool) + Send,
) {
    let (mut id, mut next) = (FIRST_COPIED, None);
    loop {
        let picture = match next.take() {
            Some(picture) => picture,
            None => match pictures.recv().await {
                Some(Some(picture)) => picture,
                Some(None) => continue,
                None => return,
            },
        };
        if picture.len() > MAX_COPIED {
            there(false);
            continue;
        }
        id = id.wrapping_add(1) | FIRST_COPIED;
        let source = Source {
            name: String::new(),
            size: picture.len() as u64,
            open: Box::new(move || Ok(Box::new(Cursor::new(picture)))),
        };
        let (hear, mut heard) = unbounded_channel();
        let giving = give(&session, COPIED, id, source, &mut heard, |_| {});
        tokio::pin!(giving);
        loop {
            tokio::select! {
                result = &mut giving => {
                    there(result.is_ok());
                    break;
                }
                newer = pictures.recv() => match newer {
                    Some(newer) => {
                        next = newer;
                        break;
                    }
                    None => return,
                },
                said = news.recv() => match said {
                    Some((about, news)) if about == id => drop(hear.send(news)),
                    Some(_) => {}
                    None => return,
                },
            }
        }
    }
}

/// Takes the pictures of the other side, one after the other. One that is not `wanted` ends at once. `put` brings one
/// onto the clipboard and says whether that worked. Only then the other side hears that it is there, because its person
/// may be waiting to paste it.
pub async fn receive<F: Future<Output = bool>>(
    mut streams: UnboundedReceiver<Reader>,
    wanted: impl Fn() -> bool,
    tell: impl Fn(u32, News) + Send + Sync,
    put: impl Fn(Vec<u8>) -> F,
) {
    while let Some(mut stream) = streams.recv().await {
        let Some(head) = head(&mut stream).await else { continue };
        let memory = Memory::default();
        let result = if !wanted() {
            Err(Trouble::Gone)
        } else if head.size > MAX_COPIED as u64 {
            Err(Trouble::Full)
        } else {
            take(&mut stream, head.size, Box::new(memory.clone()), |news| tell(head.id, news)).await
        };
        let news = match result {
            // A newer one is waiting already.
            Ok(_) if !streams.is_empty() => News::Failed { why: Trouble::Gone },
            Ok(_) if put(memory.take()).await => News::Done,
            Ok(_) => News::Failed { why: Trouble::Failed },
            Err(why) => News::Failed { why },
        };
        tell(head.id, news);
    }
}
