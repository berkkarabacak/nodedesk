//! Sends patches along with a stream and uses those that come, see [`nodedesk_wire::mend`].

use crate::clock::{sleep, spawn, AbortHandle, Duration, Instant};
use crate::fair::{line, Line};
use crate::session::forwarded;
use iroh::endpoint::{Connection, PathId, ReadError, RecvStream, SendStream, UnorderedRecvStream, VarInt};
use nodedesk_wire::mend::{needed, patches, stream, Quilt, HEAD, MORE, ROWS};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::sync::mpsc::{channel, error::TrySendError, Receiver, Sender};
use tokio::sync::Notify;

/// Records up to this size are sent a second time instead, together with others that are as small.
const SMALL: usize = 900;
/// Patches go a bit later, or one of them would be in the same packet as what it is to bring back.
const LATER: Duration = Duration::from_millis(4);
/// The share of lost packets is worked out from about so many.
const RECENT: f64 = 800.0;
const LOOK: Duration = Duration::from_millis(100);
/// When the other side says nothing for longer than this and a trip, it is asked again and again. The library asks
/// too, but waits twice as long each time, and so it sees the end of a short break late.
const SILENT: Duration = Duration::from_millis(45);
const ASK: Duration = Duration::from_millis(40);
const ASK_FOR: Duration = Duration::from_secs(5);
/// Patches for streams that nobody reads yet.
const EARLY: usize = 32;
/// So many wait for the reader of a stream.
const WAITING: usize = 256;
/// With less room than this for more of them, the line is too full for patches.
const ROOM: usize = 512 << 10;

fn hold<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

fn number(stream: impl Into<VarInt>) -> u32 {
    stream.into().into_inner() as u32
}

/// What all streams of a connection share.
#[derive(Debug)]
pub(crate) struct Mends {
    connection: Connection,
    /// The other side knows patches.
    known: AtomicBool,
    share: Mutex<Share>,
    doors: Arc<Mutex<Doors>>,
    /// Something was sent, and nothing came back yet.
    waits: Arc<Notify>,
    /// They bring every patch to its stream, and ask when nothing comes back. They must not keep a connection open that
    /// nobody uses.
    workers: [AbortHandle; 2],
}

/// How many packets get lost.
#[derive(Debug)]
struct Share {
    looked: Instant,
    before: (u64, u64),
    sent: f64,
    lost: f64,
    /// The direct ways.
    lines: Vec<(PathId, Option<Arc<Line>>)>,
    /// Nothing else goes over this connection.
    files: bool,
    full: bool,
}

#[derive(Debug, Default)]
struct Doors {
    open: HashMap<u32, Sender<Vec<u8>>>,
    early: VecDeque<Vec<u8>>,
}

impl Share {
    fn new() -> Self {
        Self { looked: Instant::now(), before: (0, 0), sent: 0.0, lost: 0.0, lines: vec![], files: false, full: false }
    }

    /// Tells the rule of each way that it is a direct one, and asks it whether the line is full.
    fn look(&mut self, connection: &Connection) {
        self.full = false;
        for path in connection.paths().iter().filter(|path| !forwarded(path)) {
            let id = path.id();
            let known = self.lines.iter().position(|line| line.0 == id).unwrap_or_else(|| {
                self.lines.push((id, connection.congestion_state(id).and_then(line)));
                self.lines.len() - 1
            });
            if let Some(line) = &self.lines[known].1 {
                line.direct.store(true, Relaxed);
                line.files.store(self.files, Relaxed);
                self.full |= path.is_selected() && line.full.load(Relaxed);
            }
        }
    }
}

/// Tells the rule of each way that it is a direct one, for a connection without patches. Without this, a file would slow
/// down for every packet that gets lost. Ends when it is dropped.
#[derive(Debug)]
pub(crate) struct Tells(AbortHandle);

impl Drop for Tells {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Tells {
    pub(crate) fn new(connection: &Connection) -> Self {
        let connection = connection.clone();
        Self(
            spawn(async move {
                let mut share = Share { files: true, ..Share::new() };
                while connection.close_reason().is_none() {
                    share.look(&connection);
                    sleep(LOOK).await;
                }
            })
            .abort_handle(),
        )
    }
}

impl Drop for Mends {
    fn drop(&mut self) {
        self.workers.iter().for_each(AbortHandle::abort);
    }
}

impl Mends {
    pub(crate) fn new(connection: &Connection) -> Arc<Self> {
        let doors = Arc::<Mutex<Doors>>::default();
        let porter = spawn({
            let (connection, doors) = (connection.clone(), doors.clone());
            async move {
                while let Ok(patch) = connection.read_datagram().await {
                    let Some(stream) = stream(&patch) else { continue };
                    let mut doors = hold(&doors);
                    match doors.open.get(&stream) {
                        Some(door) => {
                            // What does not fit in is late anyway.
                            if let Err(TrySendError::Closed(_)) = door.try_send(patch.to_vec()) {
                                doors.open.remove(&stream);
                            }
                        }
                        None => {
                            if doors.early.len() >= EARLY {
                                doors.early.pop_front();
                            }
                            doors.early.push_back(patch.to_vec());
                        }
                    }
                }
            }
        })
        .abort_handle();
        let share = Mutex::new(Share::new());
        let waits = Arc::new(Notify::new());
        let asker = spawn(ask(connection.clone(), waits.clone())).abort_handle();
        let (connection, known) = (connection.clone(), AtomicBool::new(false));
        Arc::new(Self { connection, known, share, doors, waits, workers: [porter, asker] })
    }

    pub(crate) fn known(&self) {
        self.known.store(true, Relaxed);
    }

    /// The part of the last packets that got lost. Nothing while the line is full: then patches would make it worse.
    fn lost(&self) -> f64 {
        let mut share = hold(&self.share);
        if share.looked.elapsed() >= LOOK {
            share.looked = Instant::now();
            let now = losses(&self.connection);
            share.sent += now.0.saturating_sub(share.before.0) as f64;
            share.lost += now.1.saturating_sub(share.before.1) as f64;
            share.before = now;
            if share.sent > RECENT {
                (share.sent, share.lost) = (share.sent / 2.0, share.lost / 2.0);
            }
            share.look(&self.connection);
        }
        if share.full {
            return 0.0;
        }
        (share.lost / share.sent.max(1.0)).min(0.5)
    }

    fn send(&self, patches: Vec<Vec<u8>>) {
        for patch in patches {
            if self.connection.datagram_send_buffer_space() < ROOM {
                return;
            }
            self.connection.send_datagram(patch.into()).ok();
        }
    }
}

/// Asks a silent device every few milliseconds whether it is there. Whatever it answers shows the library what got lost.
async fn ask(connection: Connection, waits: Arc<Notify>) {
    let heard = || connection.stats().udp_rx.datagrams;
    loop {
        waits.notified().await;
        let (before, since) = (heard(), Instant::now());
        let trip = connection.paths().iter().find(|path| path.is_selected()).map_or(Duration::ZERO, |path| path.rtt());
        sleep(trip + SILENT).await;
        while heard() == before && since.elapsed() < ASK_FOR {
            connection.send_datagram(vec![0].into()).ok();
            sleep(ASK).await;
        }
    }
}

/// How many packets this side sent, and how many of them got lost on the way.
pub(crate) fn losses(connection: &Connection) -> (u64, u64) {
    connection.paths().iter().map(|path| path.stats()).fold((0, 0), |(sent, lost), path| {
        (sent + path.sent_packets, lost + path.lost_packets)
    })
}

/// Makes the patches for one stream.
#[derive(Debug)]
pub(crate) struct Tailor {
    mends: Arc<Mends>,
    stream: u32,
    /// Where the next record begins.
    at: u64,
    /// Small records are sent again even when nothing gets lost, because a person waits for each of them.
    always: bool,
    last: Arc<Mutex<Last>>,
}

/// The small records that were not sent a second time yet.
#[derive(Debug, Default)]
struct Last {
    start: u64,
    bytes: Vec<u8>,
    /// Somebody will send them soon.
    waits: bool,
}

impl Tailor {
    /// `at`: so many bytes of the stream were sent already.
    pub(crate) fn new(mends: &Arc<Mends>, stream: &SendStream, at: u64, always: bool) -> Self {
        Self { mends: mends.clone(), stream: number(stream.id()), at, always, last: Arc::default() }
    }

    /// This was just sent.
    pub(crate) fn sent(&mut self, record: &[u8]) {
        let start = self.at;
        self.at += record.len() as u64;
        // Also tells the rule about the way, whether the other side knows patches or not.
        let lost = self.mends.lost();
        if !self.mends.known.load(Relaxed) {
            return;
        }
        self.mends.waits.notify_one();
        let Some(room) = self.mends.connection.max_datagram_size() else { return };
        if record.len() <= SMALL {
            if self.always || needed(1, lost) > 0 {
                self.again(start, record, room);
            }
            return;
        }
        let rows = record.len().div_ceil(room.saturating_sub(HEAD).max(1) + MORE);
        if needed(1, lost) == 0 {
            return;
        }
        let size = record.len().div_ceil(rows.div_ceil(ROWS));
        let count = needed(rows.min(ROWS), lost);
        let parts = record.chunks(size).enumerate();
        let all = parts.flat_map(|(n, part)| patches(self.stream, start + (n * size) as u64, part, count, room)).collect();
        let mends = Arc::downgrade(&self.mends);
        spawn(async move {
            sleep(LATER).await;
            if let Some(mends) = mends.upgrade() {
                mends.send(all);
            }
        });
    }

    /// Sends a small record a second time, a bit later.
    fn again(&self, start: u64, record: &[u8], room: usize) {
        let mut last = hold(&self.last);
        if last.start + last.bytes.len() as u64 != start || last.bytes.len() + record.len() > SMALL {
            let (from, bytes) = (last.start, std::mem::take(&mut last.bytes));
            self.mends.send(patches(self.stream, from, &bytes, 1, room));
            last.start = start;
        }
        last.bytes.extend(record);
        if std::mem::replace(&mut last.waits, true) {
            return;
        }
        let (last, mends, stream) = (self.last.clone(), Arc::downgrade(&self.mends), self.stream);
        spawn(async move {
            sleep(LATER).await;
            let (start, bytes) = {
                let mut last = hold(&last);
                last.waits = false;
                let start = last.start;
                last.start += last.bytes.len() as u64;
                (start, std::mem::take(&mut last.bytes))
            };
            if let Some(mends) = mends.upgrade() {
                mends.send(patches(stream, start, &bytes, 1, room));
            }
        });
    }
}

/// A stream that is put together from what comes, in any order.
#[derive(Debug)]
pub(crate) struct Mended {
    stream: UnorderedRecvStream,
    patches: Receiver<Vec<u8>>,
    quilt: Quilt,
    ended: bool,
}

impl Mended {
    /// `at`: so many bytes of the stream were read already. Never keeps more than `most`.
    pub(crate) fn new(mends: &Mends, stream: RecvStream, at: u64, most: usize) -> Self {
        let (door, patches) = channel(WAITING);
        let id = number(stream.id());
        let mut doors = hold(&mends.doors);
        for patch in std::mem::take(&mut doors.early) {
            if nodedesk_wire::mend::stream(&patch) == Some(id) {
                door.try_send(patch).ok();
            } else {
                doors.early.push_back(patch);
            }
        }
        doors.open.retain(|_, door| !door.is_closed());
        doors.open.insert(id, door);
        Self { stream: stream.into_unordered(), patches, quilt: Quilt::new(at, most), ended: false }
    }

    /// Waits for more. Returns how many bytes came with the stream itself, and puts everything that can be read now
    /// behind `into`. `None` at the end. May be dropped at any time without losing anything.
    pub(crate) async fn more(&mut self, into: &mut Vec<u8>) -> Result<Option<usize>, ReadError> {
        let came = tokio::select! {
            piece = self.stream.read_chunk(64 << 10), if !self.ended => match piece? {
                Some(piece) if self.quilt.piece(piece.offset, &piece.bytes) => piece.bytes.len(),
                Some(_) => return Ok(None),
                None => { self.ended = true; 0 }
            },
            Some(patch) = self.patches.recv(), if !self.ended => { self.quilt.patch(&patch); 0 }
            else => return Ok(None),
        };
        into.extend_from_slice(self.quilt.take());
        Ok(Some(came))
    }
}
