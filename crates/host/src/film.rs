//! The short way to a browser: the connection that browsers have built in for video calls.
//!
//! A browser reaches this PC only through a forwarding server, see `crates/link`. There the two agree on this second
//! connection, which goes directly. The offer names the key that the browser proves here, so nobody in between can take
//! its place. The picture goes over it as a film, which the browser decodes and repairs by itself, and the messages
//! go over a channel next to it. Without a direct way everything stays as it was.

use nodedesk_wire::Picture;
use std::collections::VecDeque;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Once};
use std::time::{Duration, Instant};
use str0m::change::SdpOffer;
use str0m::channel::ChannelId;
use str0m::media::{MediaTime, Mid};
use str0m::net::{Protocol, Receive};
use str0m::rtp::Extension;
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc, RtcConfig};
use tokio::net::UdpSocket;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::task::{AbortHandle, JoinSet};
use tokio::time::{sleep, timeout};

/// A browser that takes so little that more than this waits for it is gone.
const MOST_WAITING: usize = 1024 * 1024;
/// An offer is a few kilobytes.
const LONGEST: usize = 32 * 1024;
/// Addresses of each side. More would only make more noise.
const MOST: usize = 12;
/// For everything that has to be asked before the answer goes out.
const ASKING: Duration = Duration::from_millis(900);
/// Says which address this PC has on the internet. Browsers ask the same one.
const MIRROR: &str = "stun.l.google.com:19302";
/// A direct way is found within this time or not at all.
const FINDING: Duration = Duration::from_secs(20);
/// A network may be away for so long.
const AWAY: Duration = Duration::from_secs(10);

type Fallible<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Ends the connection when it is dropped.
pub struct Film {
    /// For the browser.
    pub answer: String,
    pub out: Out,
    /// What the browser says, as messages in JSON. It is over when the connection is.
    pub heard: UnboundedReceiver<Vec<u8>>,
    life: AbortHandle,
}

impl Drop for Film {
    fn drop(&mut self) {
        self.life.abort();
    }
}

#[derive(Clone)]
pub struct Out {
    pub messages: UnboundedSender<Vec<u8>>,
    /// Records of [`Picture`].
    pub pictures: mpsc::Sender<Vec<u8>>,
    trip: Arc<AtomicU64>,
}

impl Out {
    /// The time to the browser and back.
    pub fn trip(&self) -> Duration {
        Duration::from_micros(self.trip.load(Relaxed))
    }
}

struct Door {
    socket: Arc<UdpSocket>,
    address: SocketAddr,
}

/// `addresses` are those of this PC.
pub async fn open(offer: &str, addresses: Vec<IpAddr>) -> Fallible<Film> {
    static CRYPTO: Once = Once::new();
    CRYPTO.call_once(|| str0m::crypto::from_feature_flags().install_process_default());
    if offer.len() > LONGEST {
        return Err("the offer is too long".into());
    }
    // Browsers hide their address inside a network behind a name that only this network knows.
    let (theirs, rest): (Vec<_>, Vec<_>) = offer.lines().partition(|line| line.starts_with("a=candidate:"));
    let offer = SdpOffer::from_sdp_string(&(rest.join("\r\n") + "\r\n"))?;
    let mut doors = vec![];
    for address in addresses.into_iter().take(MOST) {
        // The address on the internet is often not one of this PC.
        let Ok(socket) = UdpSocket::bind((address, 0)).await else { continue };
        doors.push(Door { address: socket.local_addr()?, socket: Arc::new(socket) });
    }
    if doors.is_empty() {
        return Err("no network".into());
    }
    let mut rtc = RtcConfig::new()
        .clear_codecs()
        .enable_h264(true)
        .set_extension(10, Extension::PlayoutDelay)
        .set_stats_interval(Some(Duration::from_millis(500)))
        .build(Instant::now());
    for door in &doors {
        rtc.add_local_candidate(Candidate::host(door.address, "udp")?);
    }
    let (outside, there) = tokio::join!(seen_from_outside(&doors), find(theirs));
    for (seen, base) in outside {
        if let Ok(candidate) = Candidate::server_reflexive(seen, base, "udp") {
            rtc.add_local_candidate(candidate);
        }
    }
    let answer = rtc.sdp_api().accept_offer(offer)?.to_sdp_string();
    for address in there {
        if let Ok(candidate) = Candidate::host(address, "udp") {
            rtc.add_remote_candidate(candidate);
        }
    }

    let (messages, message_box) = mpsc::unbounded_channel();
    let (pictures, picture_box) = mpsc::channel(2);
    let (hear, heard) = mpsc::unbounded_channel();
    let trip = Arc::new(AtomicU64::new(50_000));
    let peer = Peer {
        rtc,
        doors,
        talk: None,
        track: None,
        messages: message_box,
        waiting: VecDeque::new(),
        pictures: picture_box,
        hear,
        stamps: VecDeque::new(),
        begun: false,
        trip: trip.clone(),
        closed: false,
    };
    let life = tokio::spawn(async move { drop(peer.run().await) }).abort_handle();
    Ok(Film { answer, out: Out { messages, pictures, trip }, heard, life })
}

/// The addresses that a browser gave, as far as this PC can reach them.
async fn find(lines: Vec<&str>) -> Vec<SocketAddr> {
    let mut found = JoinSet::new();
    for line in lines.into_iter().take(MOST) {
        // a=candidate:<number> <part> udp <weight> <address> <port> typ …
        let parts: Vec<_> = line.split(' ').collect();
        let (Some(kind), Some(host), Some(Ok(port))) = (parts.get(2), parts.get(4), parts.get(5).map(|port| port.parse::<u16>()))
        else {
            continue;
        };
        if !kind.eq_ignore_ascii_case("udp") || port == 0 {
            continue;
        }
        if let Ok(ip) = host.parse::<IpAddr>() {
            found.spawn(async move { vec![SocketAddr::new(ip, port)] });
        } else if is_hidden(host) {
            let host = host.to_string();
            found.spawn(async move { tokio::net::lookup_host((host, port)).await.map(Iterator::collect).unwrap_or_default() });
        }
    }
    let mut all = vec![];
    let deadline = tokio::time::Instant::now() + ASKING;
    while let Ok(Some(some)) = tokio::time::timeout_at(deadline, found.join_next()).await {
        for address in some.into_iter().flatten().filter(|address: &SocketAddr| !address.ip().is_multicast() && !address.ip().is_unspecified()) {
            if !all.contains(&address) && all.len() < 2 * MOST {
                all.push(address);
            }
        }
    }
    all
}

/// Only such a name is looked up, and never one that somebody could have made up to learn something.
fn is_hidden(host: &str) -> bool {
    host.strip_suffix(".local").is_some_and(|name| name.len() == 36 && name.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
}

/// Each address on the internet, and the door that it leads to.
async fn seen_from_outside(doors: &[Door]) -> Vec<(SocketAddr, SocketAddr)> {
    let ask = async {
        let mirror = tokio::net::lookup_host(MIRROR).await.ok()?.find(SocketAddr::is_ipv4)?;
        let mut asked = JoinSet::new();
        for door in doors.iter().filter(|door| door.address.is_ipv4() && !door.address.ip().is_loopback()) {
            let (socket, base) = (door.socket.clone(), door.address);
            asked.spawn(async move { Some((mirrored(&socket, mirror).await?, base)) });
        }
        let mut all = vec![];
        let deadline = tokio::time::Instant::now() + ASKING / 2;
        while let Ok(Some(one)) = tokio::time::timeout_at(deadline, asked.join_next()).await {
            all.extend(one.ok().flatten().filter(|(seen, base)| seen != base));
        }
        Some(all)
    };
    timeout(ASKING, ask).await.ok().flatten().unwrap_or_default()
}

const COOKIE: [u8; 4] = 0x2112_A442u32.to_be_bytes();

async fn mirrored(socket: &UdpSocket, mirror: SocketAddr) -> Option<SocketAddr> {
    let number: [u8; 32] = nodedesk_link::new_key();
    let mut question = vec![0, 1, 0, 0];
    question.extend(COOKIE);
    question.extend(&number[..12]);
    let mut buffer = [0; 600];
    loop {
        socket.send_to(&question, mirror).await.ok()?;
        let Ok(answer) = timeout(Duration::from_millis(150), socket.recv_from(&mut buffer)).await else { continue };
        let Ok((count, from)) = answer else { continue };
        if from == mirror {
            if let Some(address) = reflection(&buffer[..count], &number[..12]) {
                return Some(address);
            }
        }
    }
}

/// The address in the answer of a mirror, see RFC 8489.
fn reflection(answer: &[u8], number: &[u8]) -> Option<SocketAddr> {
    if answer.get(..2)? != [1, 1] || answer.get(4..8)? != COOKIE || answer.get(8..20)? != number {
        return None;
    }
    let mut rest = answer.get(20..)?;
    loop {
        let length = usize::from(u16::from_be_bytes([*rest.get(2)?, *rest.get(3)?]));
        let value = rest.get(4..4 + length)?;
        if rest[..2] == [0, 0x20] && length == 8 && value[1] == 1 {
            let port = u16::from_be_bytes([value[2] ^ COOKIE[0], value[3] ^ COOKIE[1]]);
            let ip: [u8; 4] = std::array::from_fn(|n| value[4 + n] ^ COOKIE[n]);
            return Some(SocketAddr::new(IpAddr::from(ip), port));
        }
        rest = rest.get(4 + length.next_multiple_of(4)..)?;
    }
}

struct Peer {
    rtc: Rtc,
    doors: Vec<Door>,
    talk: Option<ChannelId>,
    track: Option<Mid>,
    messages: UnboundedReceiver<Vec<u8>>,
    /// Messages that the library had no room for.
    waiting: VecDeque<Vec<u8>>,
    pictures: mpsc::Receiver<Vec<u8>>,
    hear: UnboundedSender<Vec<u8>>,
    /// The time stamps of the pictures on the track and their numbers. A browser knows only the stamp.
    stamps: VecDeque<(u32, u32)>,
    /// A key picture has gone out.
    begun: bool,
    trip: Arc<AtomicU64>,
    /// The browser closed the channel for messages.
    closed: bool,
}

/// A time stamp that comes after this one, also after they began again at zero.
fn is_later(stamp: u32, than: u32) -> bool {
    stamp != than && stamp.wrapping_sub(than) < u32::MAX / 2
}

impl Peer {
    async fn run(mut self) -> Fallible<()> {
        let (arrive, mut arrived) = mpsc::channel(256);
        let mut readers = JoinSet::new();
        for (n, door) in self.doors.iter().enumerate() {
            let (socket, arrive) = (door.socket.clone(), arrive.clone());
            readers.spawn(async move {
                let mut buffer = vec![0; 2000];
                loop {
                    match socket.recv_from(&mut buffer).await {
                        Ok((count, from)) => {
                            if arrive.send((n, from, buffer[..count].to_vec())).await.is_err() {
                                return;
                            }
                        }
                        // Windows reports here that an earlier packet found nobody.
                        Err(_) => sleep(Duration::from_millis(1)).await,
                    }
                }
            });
        }
        // Not connected since then, and how long that may last.
        let mut away = Some((Instant::now(), FINDING));
        loop {
            self.talk_on()?;
            if self.closed || self.waiting.iter().map(Vec::len).sum::<usize>() > MOST_WAITING {
                return Ok(());
            }
            let wake = loop {
                match self.rtc.poll_output()? {
                    Output::Timeout(at) => break at,
                    Output::Transmit(packet) => {
                        if let Some(door) = self.doors.iter().find(|door| door.address == packet.source) {
                            door.socket.send_to(&packet.contents, packet.destination).await.ok();
                        }
                    }
                    Output::Event(Event::IceConnectionStateChange(state)) => match state {
                        IceConnectionState::Connected | IceConnectionState::Completed => away = None,
                        IceConnectionState::Disconnected => away = Some((Instant::now(), AWAY)),
                        _ => {}
                    },
                    Output::Event(event) => self.event(event),
                }
            };
            if !self.rtc.is_alive() || away.is_some_and(|(since, most)| since.elapsed() > most) {
                return Ok(());
            }
            let wake = wake.min(Instant::now() + Duration::from_secs(1));
            tokio::select! {
                Some((n, source, packet)) = arrived.recv() => {
                    if let Ok(contents) = packet.as_slice().try_into() {
                        let packet = Receive { proto: Protocol::Udp, source, destination: self.doors[n].address, contents };
                        let input = Input::Receive(Instant::now(), packet);
                        if self.rtc.accepts(&input) {
                            self.rtc.handle_input(input)?;
                        }
                    }
                }
                message = self.messages.recv() => match message {
                    Some(message) => self.waiting.push_back(message),
                    None => return Ok(()),
                },
                Some(record) = self.pictures.recv() => self.picture(&record)?,
                () = tokio::time::sleep_until(wake.into()) => {}
            }
            self.rtc.handle_input(Input::Timeout(Instant::now()))?;
        }
    }

    fn event(&mut self, event: Event) {
        match event {
            Event::ChannelOpen(id, _) => self.talk = Some(id),
            Event::ChannelClose(id) if Some(id) == self.talk => self.closed = true,
            Event::MediaAdded(media) => self.track = Some(media.mid),
            Event::ChannelData(data) if Some(data.id) == self.talk => self.heard(data.data),
            Event::KeyframeRequest(_) => drop(self.hear.send(br#"{"t":"needKey"}"#.to_vec())),
            Event::PeerStats(stats) => {
                let trip = stats.selected_candidate_pair.and_then(|pair| pair.current_round_trip_time).or(stats.rtt);
                if let Some(trip) = trip {
                    self.trip.store(trip.as_micros() as u64, Relaxed);
                }
            }
            _ => {}
        }
    }

    fn heard(&mut self, text: Vec<u8>) {
        #[derive(serde::Deserialize)]
        struct Shown {
            stamp: u32,
        }
        let Ok(Shown { stamp }) = serde_json::from_slice(&text) else {
            self.hear.send(text).ok();
            return;
        };
        let mut shown = None;
        while let Some((_, id)) = self.stamps.pop_front_if(|(other, _)| !is_later(*other, stamp)) {
            shown = Some(id);
        }
        if let Some(id) = shown {
            self.hear.send(format!(r#"{{"t":"ack","id":{id}}}"#).into_bytes()).ok();
        }
    }

    fn talk_on(&mut self) -> Fallible<()> {
        while let (Some(message), Some(mut talk)) = (self.waiting.front(), self.talk.and_then(|id| self.rtc.channel(id))) {
            if !talk.write(false, message)? {
                break;
            }
            self.waiting.pop_front();
        }
        Ok(())
    }

    /// `record` is one of [`Picture`].
    fn picture(&mut self, record: &[u8]) -> Fallible<()> {
        let picture = record.get(4..).and_then(Picture::from_body).ok_or("a damaged picture")?;
        self.begun |= picture.key;
        let Some(writer) = self.track.and_then(|mid| self.rtc.writer(mid)).filter(|_| self.begun) else { return Ok(()) };
        let stamp = picture.at * 9 / 100;
        // The last ones that a browser names can do the most.
        let best = writer.payload_params().filter(|p| p.spec().format.packetization_mode == Some(1));
        let kind = best.max_by_key(|p| p.spec().format.profile_level_id).map(|p| p.pt()).ok_or("no such pictures there")?;
        writer.playout_delay(MediaTime::ZERO, MediaTime::ZERO).write(
            kind,
            Instant::now(),
            MediaTime::from_90khz(stamp),
            picture.data,
        )?;
        self.stamps.push_back((stamp as u32, picture.id));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mirror_says_the_address() {
        let number = [7; 12];
        let mut answer = vec![1, 1, 0, 20];
        answer.extend(COOKIE);
        answer.extend(number);
        // Something else first, which is filled up to four bytes.
        answer.extend([0x80, 0x22, 0, 3, b'a', b'b', b'c', 0]);
        answer.extend([0, 0x20, 0, 8, 0, 1, 0x12, 0x34]);
        answer.extend([203 ^ 0x21, 0x12, 113 ^ 0xA4, 9 ^ 0x42]);
        let port = u16::from_be_bytes([0x12 ^ 0x21, 0x34 ^ 0x12]);
        assert_eq!(reflection(&answer, &number), Some(SocketAddr::from(([203, 0, 113, 9], port))));
        assert_eq!(reflection(&answer, &[8; 12]), None, "an answer to another question");
        for length in 0..answer.len() {
            assert_eq!(reflection(&answer[..length], &number), None);
        }
    }

    #[test]
    fn only_hidden_names_are_looked_up() {
        assert!(is_hidden("2f1b4a66-0d5e-4c3a-9a57-0c1d2e3f4a5b.local"));
        for name in ["example.com", "printer.local", "secret.example.local", "2f1b4a66-0d5e-4c3a-9a57-0c1d2e3f4a5b.example.com"] {
            assert!(!is_hidden(name), "{name}");
        }
    }

    #[test]
    fn stamps_begin_again_at_zero() {
        assert!(is_later(5, 4) && is_later(3, u32::MAX - 3) && !is_later(4, 4) && !is_later(4, 5));
    }

    /// Does what a browser does.
    async fn browse(mut rtc: Rtc, socket: UdpSocket, mut say: VecDeque<Vec<u8>>, told: UnboundedSender<Event>) -> Fallible<()> {
        let here = socket.local_addr()?;
        let (mut talk, mut buffer) = (None, vec![0; 2000]);
        loop {
            while let (Some(text), Some(mut talk)) = (say.front(), talk.and_then(|id| rtc.channel(id))) {
                if !talk.write(false, text)? {
                    break;
                }
                say.pop_front();
            }
            let wake = match rtc.poll_output()? {
                Output::Timeout(at) => at,
                Output::Transmit(packet) => {
                    socket.send_to(&packet.contents, packet.destination).await?;
                    continue;
                }
                Output::Event(event) => {
                    if let Event::ChannelOpen(id, _) = &event {
                        talk = Some(*id);
                    }
                    if let Event::MediaData(data) = &event {
                        say.push_back(format!(r#"{{"stamp":{}}}"#, data.time.numer() as u32).into_bytes());
                    }
                    told.send(event).ok();
                    continue;
                }
            };
            tokio::select! {
                got = socket.recv_from(&mut buffer) => if let Ok((count, source)) = got {
                    let packet = Receive { proto: Protocol::Udp, source, destination: here, contents: buffer[..count].try_into()? };
                    rtc.handle_input(Input::Receive(Instant::now(), packet))?;
                },
                () = tokio::time::sleep_until(wake.into()) => {}
            }
            rtc.handle_input(Input::Timeout(Instant::now()))?;
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_browser_gets_messages_and_pictures_and_answers() {
        str0m::crypto::from_feature_flags().install_process_default();
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let mut rtc = RtcConfig::new().clear_codecs().enable_h264(true).build(Instant::now());
        rtc.add_local_candidate(Candidate::host(socket.local_addr().unwrap(), "udp").unwrap());
        let mut change = rtc.sdp_api();
        change.add_channel("talk".into());
        change.add_media(str0m::media::MediaKind::Video, str0m::media::Direction::RecvOnly, None, None, None);
        let (offer, pending) = change.apply().unwrap();
        let offer = offer.to_sdp_string();
        assert!(open("nonsense", vec![[127, 0, 0, 1].into()]).await.is_err());
        assert!(open(&"a".repeat(LONGEST + 1), vec![[127, 0, 0, 1].into()]).await.is_err());
        assert!(open(&offer, vec![[203, 0, 113, 9].into()]).await.is_err(), "no address of this PC");

        let mut film = open(&offer, vec![[127, 0, 0, 1].into(), [203, 0, 113, 9].into()]).await.unwrap();
        let answer = str0m::change::SdpAnswer::from_sdp_string(&film.answer).unwrap();
        rtc.sdp_api().accept_answer(pending, answer).unwrap();
        let (told, mut events) = mpsc::unbounded_channel();
        let browser = tokio::spawn(browse(rtc, socket, [br#"{"t":"needKey"}"#.to_vec()].into(), told));

        let all = async {
            assert_eq!(film.heard.recv().await.unwrap(), br#"{"t":"needKey"}"#);
            film.out.messages.send(b"hello".to_vec()).unwrap();
            // The first one does not begin with a whole picture, so it is of no use.
            for (id, key, data) in [(4, false, &[0, 0, 0, 1, 0x41, 1][..]), (5, true, &[0, 0, 0, 1, 0x65, 2, 3]), (6, false, &[0, 0, 0, 1, 0x41, 4])] {
                let picture = Picture { id, key, at: 1_000_000 + u64::from(id) * 16_667, data: data.to_vec() };
                film.out.pictures.send(picture.to_bytes()).await.unwrap();
            }
            let (mut message, mut pictures) = (false, vec![]);
            while !message || pictures.len() < 2 {
                match events.recv().await.unwrap() {
                    Event::ChannelData(data) => message = data.data == b"hello",
                    Event::MediaData(data) => pictures.push(data.data.to_vec()),
                    _ => {}
                }
            }
            assert!(pictures[0].ends_with(&[0x65, 2, 3]) && pictures[1].ends_with(&[0x41, 4]), "{pictures:?}");
            let mut last = vec![];
            while last != br#"{"t":"ack","id":6}"# {
                last = film.heard.recv().await.unwrap();
            }
        };
        timeout(Duration::from_secs(20), all).await.expect("it took too long");
        browser.abort();
    }
}
