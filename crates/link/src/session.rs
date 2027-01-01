//! An open connection between a viewer and a host.

use crate::clock::{sleep, timeout, Duration, Instant};
#[cfg(not(target_family = "wasm"))]
use crate::ground::Seek;
use crate::mend::{losses, Mended, Mends, Tailor, Tells};
use crate::{parse_id, Link, Net, HERE, LOOK, POST, SESSION};
use iroh::endpoint::{
    Path,
    ConnectError as Trouble, ConnectWithOptsError, ConnectingError, Connection, ConnectionError, RecvStream,
    SendStream, TransportErrorCode, VarInt,
};
#[cfg(not(target_family = "wasm"))]
use iroh::endpoint::Incoming;
#[cfg(feature = "pretend")]
use iroh::TransportAddr;
use iroh::{EndpointId, Watcher};
pub use nodedesk_wire::Way;
use nodedesk_wire::window::MOST_ALONE;
use nodedesk_wire::{End, Pace, COPIED, FILES, MARK, MAX_MESSAGE, MAX_PICTURE, PICTURES, SOUND, VOICE};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, OnceLock};

/// A device that does not finish connecting within this time is ignored.
#[cfg(not(target_family = "wasm"))]
const PATIENCE: Duration = Duration::from_secs(10);
/// A PC that says nothing for so long is not there.
pub(crate) const LISTEN: Duration = Duration::from_secs(6);
/// Goes with every answer, because a connection that just breaks off ends with the number that means yes.
pub(crate) const ANSWER: &[u8] = b"answer";
/// How urgent messages are, clicks and keys too. Everything else is below, see [`Session::open`].
const FIRST: i32 = 2;
/// Parts closer together than this came in together.
const TOGETHER: Duration = Duration::from_micros(500);
/// What a device answers that does not know the door somebody knocks at: "no application protocol" of TLS.
const NO_SUCH_DOOR: u8 = 0x78;

/// The other side is no longer there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gone;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectError {
    /// The PC is off, asleep, offline or NodeDesk is closed there.
    Unreachable,
    /// This device has no internet connection.
    NoInternet,
    /// The PC has sent this device away already.
    Refused(End),
}

/// Why the door for files stays closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostError {
    /// NodeDesk there is older and does not know this door.
    Older,
    /// Somebody is there and lets nobody in, whoever it is. That is what older phones do.
    Shut,
    Other(ConnectError),
}

/// Someone at the door, not yet known.
#[cfg(not(target_family = "wasm"))]
pub struct Arrival(Incoming);

/// A device that proved its id and waits for an answer.
#[cfg(not(target_family = "wasm"))]
pub struct Knock {
    pub(crate) connection: Connection,
}

#[derive(Debug, Clone)]
pub struct Session {
    connection: Connection,
    /// Counts what the other side said, in any stream.
    heard: Arc<AtomicU64>,
    /// How it ended, in words for the log.
    fate: Arc<OnceLock<String>>,
    /// Not for files, which nobody waits for one by one.
    mends: Option<Arc<Mends>>,
    /// Where there are no patches.
    _tells: Option<Arc<Tells>>,
    /// Only at the side that connected, because the library looks for direct ways there.
    #[cfg(not(target_family = "wasm"))]
    _seek: Option<Arc<Seek>>,
}

/// Sends records. Not cancel-safe: do not drop a `send` before it is done.
#[derive(Debug)]
pub struct Writer(SendStream, Option<Tailor>);

/// Receives records. `next` may be dropped at any time without losing anything.
#[derive(Debug)]
pub struct Reader {
    stream: Source,
    buffer: Vec<u8>,
    limit: usize,
    heard: Arc<AtomicU64>,
    clock: Clock,
}

#[derive(Debug)]
enum Source {
    Plain(RecvStream),
    Mended(Box<Mended>),
}

/// Measures how fast a record comes in. Networks hold data back and pass it
/// on in groups, so each group counts together with the pause before it.
#[derive(Debug, Default)]
struct Clock {
    /// When the newest part came in.
    last: Option<Instant>,
    /// The newest group and its pause. `None` during the first group, which
    /// nobody knows the pause of.
    group: Option<(Pace, Duration)>,
    /// Every finished group after the first one.
    all: Pace,
    /// The one with the longest pause.
    longest: (Pace, Duration),
}

impl Clock {
    fn part(&mut self, bytes: usize, now: Instant) {
        let part = |time| Pace { bytes: bytes as u32, time };
        let Some(last) = self.last.replace(now) else { return };
        let gap = now.saturating_duration_since(last);
        if gap >= TOGETHER {
            self.finish();
            self.group = Some((part(gap), gap));
        } else if let Some((group, _)) = &mut self.group {
            *group = group.and(part(gap));
        }
    }

    fn finish(&mut self) {
        if let Some((group, pause)) = self.group.take() {
            self.all = self.all.and(group);
            if pause > self.longest.1 {
                self.longest = (group, pause);
            }
        }
    }

    /// The pace of the record that ended with the newest part. If that part
    /// already belongs to the next record too, it is its first one.
    fn stop(&mut self, more: bool) -> Pace {
        self.finish();
        let done = std::mem::take(self);
        self.last = done.last.filter(|_| more);
        let longest = done.longest.0;
        Pace { bytes: done.all.bytes - longest.bytes, time: done.all.time - longest.time }
    }
}

impl Link {
    /// The next device at the door. `None` after [`Link::close`].
    #[cfg(not(target_family = "wasm"))]
    pub async fn accept(&self) -> Option<Arrival> {
        let mut endpoints = self.0.endpoint.subscribe();
        loop {
            let endpoint = endpoints.borrow_and_update().clone();
            if let Some(incoming) = endpoint.accept().await {
                return Some(Arrival(incoming));
            }
            if !endpoints.has_changed().unwrap_or(false) {
                return None;
            }
        }
    }

    pub(crate) async fn dial(&self, id: EndpointId, protocol: &[u8]) -> Result<Connection, Trouble> {
        let mut endpoints = self.0.endpoint.subscribe();
        loop {
            let endpoint = endpoints.borrow_and_update().clone();
            tokio::select! {
                biased;
                // This one is closed now and reaches nobody.
                Ok(()) = endpoints.changed() => {}
                result = endpoint.connect(id, protocol) => return result,
            }
        }
    }

    /// Connects to a PC. Whether the PC lets this device in shows in its first answer, or already here if
    /// the PC was faster than this device.
    pub async fn connect(&self, id: &str) -> Result<(Session, Writer, Reader), ConnectError> {
        self.call(id, SESSION).await.map_err(|error| match error {
            // Every version knows the first door.
            PostError::Older | PostError::Shut => ConnectError::Unreachable,
            PostError::Other(error) => error,
        })
    }

    /// Like [`Link::connect`], but at the door for files, which needs no screen there. The PC notices this device
    /// only when it says something, so it has to speak first. Read a stream of files with [`Reader::raw`]:
    /// [`Reader::next`] would keep up to 8 MiB of it in memory.
    pub async fn post(&self, id: &str) -> Result<(Session, Writer, Reader), PostError> {
        self.call(id, POST).await
    }

    /// Like [`Link::post`], but at the door of a PC for looking into its folders.
    pub async fn look(&self, id: &str) -> Result<(Session, Writer, Reader), PostError> {
        self.call(id, LOOK).await
    }

    async fn call(&self, id: &str, protocol: &[u8]) -> Result<(Session, Writer, Reader), PostError> {
        let id = parse_id(id).ok_or(PostError::Other(ConnectError::Unreachable))?;
        let connection = self.dial(id, protocol).await.map_err(|trouble| match trouble {
            // The PC could not even be looked up.
            Trouble::Connect { source: ConnectWithOptsError::NoAddress { .. }, .. } if !self.has_internet() => {
                PostError::Other(ConnectError::NoInternet)
            }
            trouble if said(&trouble, TransportErrorCode::crypto(NO_SUCH_DOOR)) => PostError::Older,
            trouble if said(&trouble, TransportErrorCode::CONNECTION_REFUSED) => PostError::Shut,
            _ => PostError::Other(ConnectError::Unreachable),
        })?;
        let refused = |error| {
            PostError::Other(reason(error).map_or(ConnectError::Unreachable, ConnectError::Refused))
        };
        let (send, receive) = connection.open_bi().await.map_err(refused)?;
        // On a slow line a voice would take everything, and no click would ever arrive.
        send.set_priority(FIRST).ok();
        #[cfg(not(target_family = "wasm"))]
        let seek = matches!(self.0.net, Net::Public).then(|| Arc::new(Seek::keep(self.endpoint(), connection.clone(), self.0.asked.clone())));
        let (session, writer, reader) = Session::new(connection, send, receive);
        Ok((Session {
            #[cfg(not(target_family = "wasm"))]
            _seek: seek,
            ..session
        }, writer, reader))
    }

    /// Asks a PC whether this device could control it now. [`End::Closed`] means yes, [`End::Off`] and
    /// [`End::Removed`] say why not. `None` means that the PC is not there.
    pub async fn here(&self, id: &str) -> Option<End> {
        let id = parse_id(id)?;
        let answer = async {
            loop {
                if let Some(answer) = self.ask(id).await {
                    return answer;
                }
                // The network or NodeDesk over there may be starting just now.
                sleep(Duration::from_secs(1)).await;
            }
        };
        timeout(LISTEN, answer).await.ok()
    }

    async fn ask(&self, id: EndpointId) -> Option<End> {
        let connection = self.dial(id, HERE).await.ok()?;
        let ConnectionError::ApplicationClosed(close) = connection.closed().await else { return None };
        let answer = End::from_code(close.error_code.into_inner()).filter(|_| close.reason == ANSWER)?;
        matches!(answer, End::Closed | End::Off | End::Removed).then_some(answer)
    }

    /// True if the forwarding network can be reached, which needs a working internet connection.
    pub fn has_internet(&self) -> bool {
        match self.0.net {
            Net::Public => self.endpoint().home_relay_status().get().iter().any(|r| r.is_connected()),
            _ => true,
        }
    }
}

#[cfg(not(target_family = "wasm"))]
impl Arrival {
    pub async fn knock(self) -> Option<Knock> {
        let connection = timeout(PATIENCE, self.0).await.ok()?.ok()?;
        Some(Knock { connection })
    }
}

#[cfg(not(target_family = "wasm"))]
impl Knock {
    /// The proven permanent id of the device.
    pub fn id(&self) -> String {
        self.connection.remote_id().to_string()
    }

    /// The device does not want to connect. It only asks whether it could, see [`Link::here`].
    pub fn only_asks(&self) -> bool {
        self.connection.alpn() == HERE
    }

    /// The device brings files or wants some. It does not want to see the screen, see [`Link::post`].
    pub fn brings_files(&self) -> bool {
        self.connection.alpn() == POST
    }

    /// The device wants to see the folders of this PC, see [`Link::look`].
    pub fn looks(&self) -> bool {
        self.connection.alpn() == LOOK
    }

    /// Sends the device away. For one that only asks the reason is the answer.
    pub fn end(self, why: End) {
        self.connection.close(VarInt::from_u32(why.code()), ANSWER);
        // The close message is sent in the background as long as the connection is held.
        tokio::spawn(async move { self.connection.closed().await });
    }

    pub async fn welcome(self) -> Result<(Session, Writer, Reader), Gone> {
        let (send, receive) =
            timeout(PATIENCE, self.connection.accept_bi()).await.map_err(|_| Gone)?.map_err(|_| Gone)?;
        // What the person does and sees around the pictures must not wait for them.
        send.set_priority(FIRST).ok();
        Ok(Session::new(self.connection, send, receive))
    }
}

/// Every way looks as if it went over a forwarding server. For tests, because there is none without the internet.
#[cfg(feature = "pretend")]
pub static DETOUR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Nobody gets patches. To compare with a version that knows none.
#[cfg(feature = "pretend")]
pub static NO_PATCHES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

impl Session {
    fn new(connection: Connection, send: SendStream, receive: RecvStream) -> (Self, Writer, Reader) {
        let mends = (connection.alpn() == SESSION).then(|| Mends::new(&connection));
        let tells = mends.is_none().then(|| Arc::new(Tells::new(&connection)));
        let session = Self {
            connection,
            heard: Arc::default(),
            fate: Arc::default(),
            mends,
            _tells: tells,
            #[cfg(not(target_family = "wasm"))]
            _seek: None,
        };
        let reader = session.reader(receive, 0, true, MAX_MESSAGE);
        let tailor = session.mends.as_ref().map(|mends| Tailor::new(mends, &send, 0, true));
        (session, Writer(send, tailor), reader)
    }

    /// `at`: so many bytes were read already. `records`: patches may come for it.
    fn reader(&self, stream: RecvStream, at: u64, records: bool, limit: usize) -> Reader {
        let stream = match self.mends.as_ref().filter(|_| records) {
            // The library lets no more than this come at once.
            Some(mends) => Source::Mended(Box::new(Mended::new(mends, stream, at, MOST_ALONE as usize + 1))),
            None => Source::Plain(stream),
        };
        Reader { stream, buffer: vec![], limit, heard: self.heard.clone(), clock: Clock::default() }
    }

    pub fn id(&self) -> String {
        self.connection.remote_id().to_string()
    }

    pub fn way(&self) -> Way {
        let paths = self.connection.paths();
        // Right after a change of the network the chosen one may be gone already.
        let used = paths.iter().find(|p| p.is_selected()).or_else(|| paths.iter().next());
        let direct = used.as_ref().is_some_and(|p| !forwarded(p));
        Way {
            direct,
            trip: used.map_or(Duration::ZERO, |p| p.rtt()),
        }
    }

    /// How many packets this side sent, and how many of them got lost on the way.
    pub fn losses(&self) -> (u64, u64) {
        losses(&self.connection)
    }

    /// The other side knows what to do with patches, see [`nodedesk_wire::mend`]. It gets some from now on.
    pub fn mend(&self) {
        #[cfg(feature = "pretend")]
        if NO_PATCHES.load(Relaxed) {
            return;
        }
        if let Some(mends) = &self.mends {
            mends.known();
        }
    }

    /// Grows with everything that the other side says, in any stream, also
    /// while a large record is still coming in.
    pub fn heard(&self) -> u64 {
        self.heard.load(Relaxed)
    }

    /// A one-way stream of pictures, sound or a file. See [`nodedesk_wire::PICTURES`].
    pub async fn open(&self, kind: u8) -> Result<Writer, Gone> {
        let mut stream = self.connection.open_uni().await.map_err(|_| Gone)?;
        let priority = match kind {
            // Everything goes before a file, also what a viewer says.
            FILES | COPIED => -1,
            PICTURES | MARK => 0,
            // Sound has gaps if it waits, a picture is only a little later.
            _ => 1,
        };
        stream.set_priority(priority).ok();
        stream.write_all(&[kind]).await.map_err(|_| Gone)?;
        let mends = self.mends.as_ref().filter(|_| in_records(kind));
        let tailor = mends.map(|mends| Tailor::new(mends, &stream, 1, false));
        Ok(Writer(stream, tailor))
    }

    /// Returns when the other side has what was sent before as sound. That takes at least one trip.
    pub async fn sound_arrived(&self) -> Result<(), Gone> {
        let mut mark = self.open(MARK).await?;
        mark.finish();
        mark.0.stopped().await.map(drop).map_err(|_| Gone)
    }

    /// The next one-way stream of the other side and its kind.
    pub async fn next_stream(&self) -> Result<(u8, Reader), Gone> {
        let mut stream = self.connection.accept_uni().await.map_err(|_| Gone)?;
        let mut kind = [0];
        stream.read_exact(&mut kind).await.map_err(|_| Gone)?;
        Ok((kind[0], self.reader(stream, 1, in_records(kind[0]), MAX_PICTURE)))
    }

    pub fn end(&self, why: End) {
        // Closing hides what happened before.
        self.fate.set(match self.connection.close_reason() {
            None => format!("ended here, {why:?}"),
            Some(ConnectionError::ApplicationClosed(_)) => "the other device ended it".into(),
            Some(ConnectionError::TimedOut) => "nothing was heard any more".into(),
            Some(_) => "the connection broke".into(),
        }).ok();
        self.connection.close(VarInt::from_u32(why.code()), b"");
    }

    /// How the connection ended, in words for the log. It is known after the first [`Self::end`].
    pub fn fate(&self) -> &str {
        self.fate.get().map_or("not yet", String::as_str)
    }

    /// The connection has ended, on this side or on the other one.
    pub fn over(&self) -> bool {
        self.connection.close_reason().is_some()
    }

    /// Waits for the end. `None` means that the connection was lost.
    pub async fn ended(&self) -> Option<End> {
        reason(self.connection.closed().await)
    }
}

/// No server is in between at the moment.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn is_direct(connection: &Connection) -> bool {
    connection.paths().iter().any(|path| path.is_selected() && !forwarded(&path))
}

/// Whether a server is in between.
pub(crate) fn forwarded(path: &Path) -> bool {
    #[cfg(feature = "pretend")]
    if let TransportAddr::Custom(line) = path.remote_addr() {
        return line.id() == FORWARDED;
    }
    #[cfg(feature = "pretend")]
    if DETOUR.load(Relaxed) {
        return true;
    }
    !path.is_ip()
}

/// A pretended way with this number leads through a server.
#[cfg(feature = "pretend")]
pub const FORWARDED: u64 = 0x21;

/// Whether a stream of this kind has records that somebody waits for.
fn in_records(kind: u8) -> bool {
    matches!(kind, PICTURES | SOUND | VOICE)
}

/// Only such an answer proves that somebody is there.
fn said(trouble: &Trouble, code: TransportErrorCode) -> bool {
    let error = match trouble {
        Trouble::Connecting { source: ConnectingError::ConnectionError { source, .. }, .. } => source,
        Trouble::Connection { source, .. } => source,
        _ => return false,
    };
    matches!(error, ConnectionError::ConnectionClosed(close) if close.error_code == code)
}

fn reason(error: ConnectionError) -> Option<End> {
    match error {
        ConnectionError::ApplicationClosed(close) => End::from_code(close.error_code.into_inner()),
        ConnectionError::LocallyClosed => Some(End::Closed),
        _ => None,
    }
}

impl Writer {
    /// `record` already starts with its length, as everything in [`nodedesk_wire`] does.
    pub async fn send(&mut self, record: &[u8]) -> Result<(), Gone> {
        self.0.write_all(record).await.map_err(|_| Gone)?;
        if let Some(tailor) = &mut self.1 {
            tailor.sent(record);
        }
        Ok(())
    }

    /// Sends the beginning of `data` and returns how much that was. May be dropped at any time.
    pub async fn some(&mut self, data: &[u8]) -> Result<usize, Gone> {
        self.0.write(data).await.map_err(|_| Gone)
    }

    /// Nothing more comes, and the other side has everything.
    pub fn finish(&mut self) {
        self.0.finish().ok();
    }

    /// Nothing more comes, and what came before counts for nothing.
    pub fn break_off(&mut self) {
        self.0.reset(VarInt::from_u32(0)).ok();
    }
}

impl Reader {
    /// The next record without its length.
    pub async fn next(&mut self) -> Result<Vec<u8>, Gone> {
        self.measured().await.map(|(record, _)| record)
    }

    /// What comes next, whatever it is, after the last record. `None` at the end. May be dropped at any time.
    pub async fn raw(&mut self, into: &mut [u8]) -> Result<Option<usize>, Gone> {
        if !self.buffer.is_empty() {
            let count = self.buffer.len().min(into.len());
            into[..count].copy_from_slice(&self.buffer[..count]);
            self.buffer.drain(..count);
            return Ok(Some(count));
        }
        let read = match &mut self.stream {
            Source::Plain(stream) => stream.read(into).await.map_err(|_| Gone)?,
            // Files never come like this.
            Source::Mended(_) => return Err(Gone),
        };
        self.heard.fetch_add(1, Relaxed);
        Ok(read)
    }

    /// The next record without its length, and how fast it came in.
    pub async fn measured(&mut self) -> Result<(Vec<u8>, Pace), Gone> {
        loop {
            if let Some(head) = self.buffer.first_chunk::<4>() {
                let length = u32::from_be_bytes(*head) as usize;
                if length > self.limit {
                    return Err(Gone);
                }
                if self.buffer.len() >= 4 + length {
                    let rest = self.buffer.split_off(4 + length);
                    let mut record = std::mem::replace(&mut self.buffer, rest);
                    record.drain(..4);
                    return Ok((record, self.clock.stop(!self.buffer.is_empty())));
                }
            }
            let came = match &mut self.stream {
                Source::Plain(stream) => stream.read_chunk(64 * 1024).await.map(|chunk| {
                    self.buffer.extend_from_slice(chunk.as_deref()?);
                    chunk.map(|chunk| chunk.len())
                }),
                Source::Mended(mended) => mended.more(&mut self.buffer).await,
            };
            let Ok(Some(bytes)) = came else { return Err(Gone) };
            self.heard.fetch_add(1, Relaxed);
            // A patch says nothing about how fast the stream itself is.
            if bytes > 0 {
                self.clock.part(bytes, Instant::now());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pace of a record whose parts came in after these pauses, in microseconds.
    fn pace(parts: &[(u64, usize)]) -> (u32, u64) {
        let (mut clock, mut now) = (Clock::default(), Instant::now());
        for (pause, bytes) in parts {
            now += Duration::from_micros(*pause);
            clock.part(*bytes, now);
        }
        let pace = clock.stop(false);
        (pace.bytes, pace.time.as_micros() as u64)
    }

    #[test]
    fn the_speed_of_a_record() {
        // One part every 5 ms: the first one and the longest pause tell nothing.
        assert_eq!(pace(&[(0, 1200), (5000, 1200), (5001, 1200), (5000, 1200)]), (2400, 10_000));
        // Too little to tell.
        assert_eq!(pace(&[(0, 1200)]), (0, 0));
        assert_eq!(pace(&[(0, 1200), (5000, 1200)]), (0, 0));
        // A network that passes on three parts every 40 ms carries 90 kB per second, not more.
        let groups = [(0, 1200), (10, 1200), (10, 1200), (40_000, 1200), (10, 1200), (10, 1200)];
        let again = [(39_000, 1200), (10, 1200), (10, 1200)];
        assert_eq!(pace(&[&groups[..], &again[..]].concat()), (3600, 39_020));
        // One that stops for two seconds is not a slow one.
        let steady = [(2000, 1200); 9];
        assert_eq!(pace(&[&steady[..], &[(2_000_000, 1200)], &steady[..]].concat()), (17 * 1200, 34_000));
    }

    #[test]
    fn a_part_that_belongs_to_two_records() {
        let (mut clock, start) = (Clock::default(), Instant::now());
        let at = |n| start + Duration::from_millis(n);
        clock.part(1200, at(0));
        assert_eq!(clock.stop(true), Pace::default());
        for n in 1..=3 {
            clock.part(1200, at(10 * n));
        }
        assert_eq!(clock.stop(false), Pace { bytes: 2400, time: Duration::from_millis(20) });
        // The time until the next record begins is not a slow network.
        clock.part(1200, at(900));
        assert_eq!(clock.stop(false), Pace::default());
    }
}
