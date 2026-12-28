//! Files in both directions while connected to a PC. Everything that the person
//! chose at once is one batch. When one file of it fails, the rest stops too.

use crate::{hold, Event, Viewer};
use nodedesk_link::{files, Reader, Session};
use nodedesk_wire::files::{clean, Source};
use nodedesk_wire::{FileHead, FileInfo, News, ToHost, Trouble, FILES};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::time::timeout;

/// So often the person sees how far it is.
const LOOK: Duration = Duration::from_millis(200);
/// How long to wait for the reason after the PC has broken a file off.
const LAST_WORD: Duration = Duration::from_secs(3);

/// In which direction files go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Job {
    /// To the PC.
    Send,
    /// From the PC.
    Save,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Going {
    Moving,
    Done,
    Failed,
}

/// How far a batch is.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub job: Job,
    pub state: Going,
    /// The present file, the one that failed, or the last one.
    pub name: String,
    pub nth: u32,
    pub count: u32,
    /// Of all files together.
    pub bytes: u64,
    pub size: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<Trouble>,
}

/// Something that the person or the PC wants from one of the two directions.
pub(crate) enum Order {
    Give(Vec<Source>),
    Save(u32, Vec<FileInfo>),
    News(u32, News),
    Stop,
}

/// The two directions of one connection.
pub(crate) struct Files {
    give: UnboundedSender<Order>,
    save: UnboundedSender<Order>,
    _helpers: [crate::Helper; 2],
}

impl Files {
    /// `say` leads to the PC, and `streams` brings the files that it sends.
    pub fn start(
        viewer: &Viewer,
        session: &Session,
        say: UnboundedSender<ToHost>,
        streams: UnboundedReceiver<Reader>,
    ) -> Self {
        let ((give, gives), (save, saves)) = (unbounded_channel(), unbounded_channel());
        let giving = Giving { batch: Batch::new(viewer, Job::Send), session: session.clone(), orders: gives };
        let saving = Saving { batch: Batch::new(viewer, Job::Save), session: session.clone(), say, orders: saves, streams };
        let helpers = [tokio::spawn(giving.go()), tokio::spawn(saving.go())].map(crate::Helper);
        Self { give, save, _helpers: helpers }
    }

    pub fn order(&self, job: Job, order: Order) {
        let to = if job == Job::Send { &self.give } else { &self.save };
        to.send(order).ok();
    }

    /// Something about a file. Every number belongs to one direction only, and the other one ignores it.
    pub fn news(&self, id: u32, news: News) {
        self.order(Job::Send, Order::News(id, news));
        self.order(Job::Save, Order::News(id, news));
    }
}

/// Tells the person how a batch goes. If it is dropped in the middle, the connection was lost.
pub(crate) struct Batch {
    viewer: Viewer,
    job: Job,
    now: Mutex<Option<(Progress, u64, Instant)>>,
}

impl Batch {
    pub fn new(viewer: &Viewer, job: Job) -> Self {
        Self { viewer: viewer.clone(), job, now: Mutex::new(None) }
    }

    /// More files. The first ones begin the batch.
    pub fn add<'a>(&self, files: impl Iterator<Item = (&'a str, u64)>) {
        let mut now = hold(&self.now);
        for (name, size) in files {
            let (progress, ..) = now.get_or_insert_with(|| {
                let progress = Progress {
                    job: self.job,
                    state: Going::Moving,
                    name: name.into(),
                    nth: 0,
                    count: 0,
                    bytes: 0,
                    size: 0,
                    why: None,
                };
                (progress, 0, Instant::now())
            });
            progress.count += 1;
            progress.size = progress.size.saturating_add(size);
        }
    }

    /// The turn of the next file. Everything before it is there.
    fn next(&self, name: &str) {
        if let Some((progress, before, told)) = &mut *hold(&self.now) {
            (progress.nth, *before) = (progress.nth + 1, progress.bytes);
            progress.name = name.into();
            *told = Instant::now();
            self.viewer.tell(Event::Files(progress.clone()));
        }
    }

    /// The present file is so far.
    fn moved(&self, bytes: u64) {
        if let Some((progress, before, told)) = &mut *hold(&self.now) {
            progress.bytes = before.saturating_add(bytes);
            if told.elapsed() >= LOOK {
                *told = Instant::now();
                self.viewer.tell(Event::Files(progress.clone()));
            }
        }
    }

    /// The present file is there. Perhaps it got another name.
    fn arrived(&self, name: Option<String>, size: u64) {
        self.moved(size);
        if let (Some((progress, ..)), Some(name)) = (&mut *hold(&self.now), name) {
            progress.name = name;
        }
    }

    /// The end of the batch, if there is one.
    pub fn end(&self, why: Option<Trouble>) {
        if let Some((mut progress, ..)) = hold(&self.now).take() {
            progress.state = if why.is_some() { Going::Failed } else { Going::Done };
            progress.why = why;
            self.viewer.tell(Event::Files(progress));
        }
    }
}

impl Drop for Batch {
    fn drop(&mut self) {
        self.end(Some(Trouble::Lost));
    }
}

/// The number of the next file. No two of them have the same one, so what comes late harms nobody.
fn number(viewer: &Viewer) -> u32 {
    viewer.0.files.fetch_add(1, Relaxed)
}

struct Giving {
    batch: Batch,
    session: Session,
    orders: UnboundedReceiver<Order>,
}

impl Giving {
    async fn go(mut self) {
        let mut waiting = VecDeque::new();
        loop {
            let Some(source) = waiting.pop_front() else {
                self.batch.end(None);
                match self.orders.recv().await {
                    Some(Order::Give(more)) => self.add(more, &mut waiting),
                    Some(_) => {}
                    None => return,
                }
                continue;
            };
            if let Err(why) = self.send(source, &mut waiting).await {
                waiting.clear();
                self.batch.end(Some(why));
            }
        }
    }

    fn add(&self, more: Vec<Source>, waiting: &mut VecDeque<Source>) {
        self.batch.add(more.iter().map(|source| (source.name.as_str(), source.size)));
        waiting.extend(more);
    }

    async fn send(&mut self, source: Source, waiting: &mut VecDeque<Source>) -> Result<(), Trouble> {
        let (id, size) = (number(&self.batch.viewer), source.size);
        self.batch.next(&source.name);
        let (hear, mut heard) = unbounded_channel();
        let session = self.session.clone();
        let batch = &self.batch;
        let moving = files::give(&session, FILES, id, source, &mut heard, |bytes| batch.moved(bytes));
        tokio::pin!(moving);
        loop {
            tokio::select! {
                result = &mut moving => return result.inspect(|()| batch.arrived(None, size)),
                order = self.orders.recv() => match order {
                    Some(Order::Give(more)) => {
                        batch.add(more.iter().map(|source| (source.name.as_str(), source.size)));
                        waiting.extend(more);
                    }
                    Some(Order::News(about, news)) if about == id => drop(hear.send(news)),
                    Some(Order::Stop) => return Err(Trouble::Cancelled),
                    Some(_) => {}
                    None => return Err(Trouble::Lost),
                }
            }
        }
    }
}

struct Saving {
    batch: Batch,
    session: Session,
    say: UnboundedSender<ToHost>,
    orders: UnboundedReceiver<Order>,
    streams: UnboundedReceiver<Reader>,
}

/// A file that the PC was asked for.
struct Asked {
    id: u32,
    about: FileInfo,
}

impl Saving {
    async fn go(mut self) {
        let mut waiting = VecDeque::new();
        loop {
            let Some(asked) = waiting.pop_front() else {
                self.batch.end(None);
                match self.orders.recv().await {
                    Some(Order::Save(offer, files)) => ask(&self.batch, &self.say, offer, files, &mut waiting),
                    Some(_) => {}
                    None => return,
                }
                continue;
            };
            if let Err(why) = self.save(&asked, &mut waiting).await {
                // The PC need not send what nobody waits for.
                for Asked { id, .. } in std::iter::once(asked).chain(waiting.drain(..)) {
                    self.say.send(ToHost::File { id, news: News::Failed { why } }).ok();
                }
                self.batch.end(Some(why));
            }
        }
    }

    async fn save(&mut self, asked: &Asked, waiting: &mut VecDeque<Asked>) -> Result<(), Trouble> {
        let Self { batch, session, say, orders, streams } = self;
        let (id, size) = (asked.id, asked.about.size);
        batch.next(&asked.about.name);
        let result = {
            let taking = take(batch, say, streams, asked);
            tokio::pin!(taking);
            loop {
                tokio::select! {
                    result = &mut taking => break result,
                    order = orders.recv() => match order {
                        Some(Order::Save(offer, files)) => ask(batch, say, offer, files, waiting),
                        Some(Order::News(about, News::Failed { why }))
                            if about == id || waiting.iter().any(|other| other.id == about) => break Err(why),
                        Some(Order::Stop) => break Err(Trouble::Cancelled),
                        Some(_) => {}
                        None => break Err(Trouble::Lost),
                    }
                }
            }
        };
        match result {
            Ok(name) => {
                say.send(ToHost::File { id, news: News::Done }).ok();
                batch.arrived(Some(name), size);
                Ok(())
            }
            // The PC broke it off. It says why in another stream.
            Err(Trouble::Lost) if !session.over() => Err(timeout(LAST_WORD, reason(id, orders)).await.unwrap_or(Trouble::Failed)),
            Err(why) => Err(why),
        }
    }
}

fn ask(
    batch: &Batch,
    say: &UnboundedSender<ToHost>,
    offer: u32,
    files: Vec<FileInfo>,
    waiting: &mut VecDeque<Asked>,
) {
    batch.add(files.iter().map(|about| (about.name.as_str(), about.size)));
    for (file, about) in (0..).zip(files) {
        let id = number(&batch.viewer);
        say.send(ToHost::Fetch { offer, file, id }).ok();
        waiting.push_back(Asked { id, about });
    }
}

async fn reason(id: u32, orders: &mut UnboundedReceiver<Order>) -> Trouble {
    while let Some(order) = orders.recv().await {
        match order {
            Order::News(about, News::Failed { why }) if about == id => return why,
            Order::Stop => return Trouble::Cancelled,
            _ => {}
        }
    }
    Trouble::Lost
}

/// Waits for the file and saves it. Returns the name that it got.
async fn take(
    batch: &Batch,
    say: &UnboundedSender<ToHost>,
    streams: &mut UnboundedReceiver<Reader>,
    Asked { id, about }: &Asked,
) -> Result<String, Trouble> {
    let mut stream = loop {
        let mut stream = streams.recv().await.ok_or(Trouble::Lost)?;
        match files::head(&mut stream).await {
            // The name is known already, and the size has to be what the person agreed to.
            Some(FileHead { id: its, size, .. }) if its == *id => {
                if size != about.size {
                    return Err(Trouble::Changed);
                }
                break stream;
            }
            // One that nobody waits for any more.
            _ => {}
        }
    };
    let (stage, name, size) = (batch.viewer.0.stage.clone(), clean(&about.name), about.size);
    let target = tokio::task::spawn_blocking(move || stage.save(&name, size)).await.map_err(|_| Trouble::Failed)??;
    files::take(&mut stream, size, target, |news| {
        if let News::Got { bytes, .. } = news {
            batch.moved(bytes);
        }
        say.send(ToHost::File { id: *id, news }).ok();
    })
    .await
}
