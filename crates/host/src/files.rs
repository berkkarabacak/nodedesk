//! Files in both directions while a device is connected.

use crate::desk::Desk;
use crate::Log;
use nodedesk_link::{files, Reader, Session};
use nodedesk_wire::files::{clean, Source};
use nodedesk_wire::{FileInfo, News, ToViewer, Trouble, FILES, MAX_FILES};
use std::collections::VecDeque;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::time::sleep;

/// When no other file begins for so long, the person at the PC hears of those that arrived.
const QUIET: Duration = Duration::from_millis(1500);
/// More than this never waits.
const WAITING: usize = 4 * MAX_FILES;

/// Saves what the viewer on this device sends, one file after the other, until the connection is over.
pub async fn receive(
    device: String,
    mut streams: UnboundedReceiver<Reader>,
    desk: Arc<dyn Desk>,
    log: Log,
    say: UnboundedSender<ToViewer>,
) {
    let mut arrived = vec![];
    loop {
        let mut stream = tokio::select! {
            next = streams.recv() => match next {
                Some(stream) => stream,
                None => break,
            },
            () = sleep(QUIET), if !arrived.is_empty() => {
                desk.arrived(&device, &std::mem::take(&mut arrived));
                continue;
            }
        };
        let Some(head) = files::head(&mut stream).await else { continue };
        let tell = |news| {
            say.send(ToViewer::File { id: head.id, news }).ok();
        };
        let place = desk.clone();
        let target = tokio::task::spawn_blocking(move || place.save(&head.name, head.size)).await;
        let result = match target {
            Ok(Ok(target)) => files::take(&mut stream, head.size, target, tell).await,
            Ok(Err(error)) => Err(error.into()),
            Err(_) => Err(Trouble::Failed),
        };
        match result {
            Ok(name) => {
                tell(News::Done);
                arrived.push(name);
            }
            Err(why) => {
                log.say(&format!("A file did not arrive: {why:?}"));
                tell(News::Failed { why });
            }
        }
    }
    if !arrived.is_empty() {
        desk.arrived(&device, &arrived);
    }
}

pub enum Order {
    /// These files and folders were copied, or something else if there are none.
    Copied(Vec<PathBuf>),
    /// What there is to know about them.
    Known(Offer),
    Fetch { offer: u32, file: u32, id: u32 },
    News(u32, News),
}

/// Files that somebody copied on the PC. The viewer knows only their place in this list.
pub struct Offer {
    number: u32,
    files: Vec<(PathBuf, FileInfo)>,
    folders: bool,
    more: bool,
}

/// May take long, for example when a file is on another computer.
fn look_at(number: u32, paths: Vec<PathBuf>) -> Offer {
    let mut offer = Offer { number, files: vec![], folders: false, more: false };
    for path in paths {
        if offer.files.len() == MAX_FILES {
            offer.more = true;
            break;
        }
        match Source::at(&path) {
            Ok(Source { name, size, .. }) => offer.files.push((path, FileInfo { name, size })),
            Err(error) => offer.folders |= error.kind() == ErrorKind::IsADirectory,
        }
    }
    offer
}

struct Counter<'a> {
    session: &'a Session,
    say: &'a UnboundedSender<ToViewer>,
    back: UnboundedSender<Order>,
    log: Log,
    offer: Offer,
    /// The number of the newest offer, also if nothing is known about it yet.
    newest: u32,
    /// What the viewer asked for. It goes on when something else is copied.
    waiting: VecDeque<(u32, Source)>,
}

/// Offers what is copied on the PC, and sends what the viewer asks for. `back` leads to `orders`.
pub async fn offer(
    session: Session,
    log: Log,
    say: UnboundedSender<ToViewer>,
    back: UnboundedSender<Order>,
    mut orders: UnboundedReceiver<Order>,
) {
    let offer = Offer { number: 0, files: vec![], folders: false, more: false };
    let mut counter =
        Counter { session: &session, say: &say, back, log, offer, newest: 0, waiting: VecDeque::new() };
    loop {
        if let Some((id, source)) = counter.waiting.pop_front() {
            counter.send(id, source, &mut orders).await;
        } else if let Some(order) = orders.recv().await {
            counter.take(order);
        } else {
            return;
        }
    }
}

impl Counter<'_> {
    fn tell(&self, id: u32, why: Trouble) {
        self.say.send(ToViewer::File { id, news: News::Failed { why } }).ok();
    }

    async fn send(&mut self, id: u32, source: Source, orders: &mut UnboundedReceiver<Order>) {
        let (hear, mut heard) = unbounded_channel();
        let moving = files::give(self.session, FILES, id, source, &mut heard, |_| {});
        tokio::pin!(moving);
        let result = loop {
            tokio::select! {
                result = &mut moving => break result,
                order = orders.recv() => match order {
                    Some(Order::News(about, News::Failed { why })) if about == id => break Err(why),
                    Some(Order::News(about, news)) if about == id => drop(hear.send(news)),
                    Some(order) => self.take(order),
                    None => break Err(Trouble::Lost),
                }
            }
        };
        if let Err(why) = result {
            self.log.say(&format!("A file was not sent: {why:?}"));
            self.tell(id, why);
        }
    }

    fn take(&mut self, order: Order) {
        match order {
            Order::Copied(paths) => {
                self.newest += 1;
                let (number, back) = (self.newest, self.back.clone());
                tokio::task::spawn_blocking(move || back.send(Order::Known(look_at(number, paths))).ok());
            }
            // Something newer was copied in the meantime.
            Order::Known(offer) if offer.number != self.newest => {}
            Order::Known(offer) => {
                let empty = |offer: &Offer| offer.files.is_empty() && !offer.folders;
                if !empty(&offer) || !empty(&self.offer) {
                    let files = offer.files.iter().map(|(_, about)| about.clone()).collect();
                    let (folders, more) = (offer.folders, offer.more);
                    self.say.send(ToViewer::Files { offer: offer.number, files, folders, more }).ok();
                }
                self.offer = offer;
            }
            Order::Fetch { offer, file, id } => match self.find(offer, file) {
                Some(source) if self.waiting.len() < WAITING => self.waiting.push_back((id, source)),
                _ => self.tell(id, Trouble::Gone),
            },
            // The person does not want it any more, or cannot save it.
            Order::News(id, News::Failed { .. }) => self.waiting.retain(|(waits, _)| *waits != id),
            Order::News(..) => {}
        }
    }

    /// Only what is in the present offer.
    fn find(&self, offer: u32, file: u32) -> Option<Source> {
        let (path, FileInfo { name, size }) = self.offer.files.get(file as usize).filter(|_| offer == self.offer.number)?;
        let (path, size) = (path.clone(), *size);
        // The disk is asked only when its turn comes.
        let open = move || {
            let source = Source::at(&path)?;
            if source.size == size { (source.open)() } else { Err(ErrorKind::InvalidData.into()) }
        };
        Some(Source { name: clean(name), size, open: Box::new(open) })
    }
}
