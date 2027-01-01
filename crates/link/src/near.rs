//! Keeps this device at a forwarding server that is near.
//!
//! The library looks for the nearest one with UDP packets. Some networks lose exactly those to one server, although
//! everything that is forwarded goes over TCP and gets there. It then takes the next one, perhaps on another
//! continent, and every picture needs twice as long. So the time over TCP is measured here, and servers that are
//! much farther away than the nearest one leave the list of the library. Devices that use one of those stay
//! reachable: the list only says where this device itself may be found.
//!
//! The library also asks the servers of its list how the internet sees this device, which every direct way between two
//! networks needs. Not every server answers that, and the near one may be one that does not. So what the library
//! forgets is kept here, and a server that is not in the list is asked when nobody knows or a device waits for a
//! direct way.

use iroh::endpoint::RelayMode;
use iroh::{Endpoint, RelayConfig, RelayUrl, Watcher};
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{lookup_host, TcpStream};
use tokio::sync::Notify;
use tokio::task::{AbortHandle, JoinSet};
use tokio::time::{sleep, timeout, Instant};

/// A server that needs longer does not count.
const PATIENCE: Duration = Duration::from_secs(2);
/// So often each address is tried. The quickest time counts, because a busy network only makes it longer.
const TRIES: usize = 3;
/// A server is much farther away if it needs so much more time than the nearest one, in both ways of counting.
const TIMES: f64 = 1.5;
const MORE: Duration = Duration::from_millis(25);
/// Without its server for so long, this device may use every other one again.
const LOST: Duration = Duration::from_secs(8);
/// How long to wait before the next choice after a server was lost. Twice as long every time, up to the second one.
const AGAIN: Duration = Duration::from_secs(15);
const SELDOM: Duration = Duration::from_secs(1800);
/// A server of another place is in the list for so long. It answers in less, and the library takes about three seconds
/// for its choice. It does not choose a server that is gone by then.
const VISIT: Duration = Duration::from_millis(1500);
/// So long until the library says what it learned, counted from the end of the visit.
const ANSWER: Duration = Duration::from_secs(4);
/// The next question, if somebody waits for a direct way, and if only nobody knows how the internet sees this device.
/// The second one doubles up to the last.
const WAITS: Duration = Duration::from_secs(20);
const BLIND: Duration = Duration::from_secs(10);
const BLIND_LONG: Duration = Duration::from_secs(900);

/// Ends the work when it is dropped.
#[derive(Debug)]
pub(crate) struct Near([AbortHandle; 2]);

impl Drop for Near {
    fn drop(&mut self) {
        self.0.iter().for_each(AbortHandle::abort);
    }
}

impl Near {
    /// `asked`: somebody waits for a direct way.
    pub(crate) fn keep(endpoint: &Endpoint, asked: Arc<Notify>) -> Self {
        let keeper = tokio::spawn(keep(endpoint.clone(), asked)).abort_handle();
        Self([keeper, tokio::spawn(remember(endpoint.clone())).abort_handle()])
    }
}

async fn keep(endpoint: Endpoint, asked: Arc<Notify>) {
    let all: Vec<RelayUrl> = RelayMode::Default.relay_map().urls();
    let mut away = HashMap::new();
    let mut pause = AGAIN;
    loop {
        let times = measure(&all).await;
        let far = far(&times);
        for url in &all {
            if far.contains(url) {
                if let Some(config) = endpoint.remove_relay(url).await {
                    away.insert(url.clone(), config);
                }
            } else if let Some(config) = away.remove(url) {
                endpoint.insert_relay(url.clone(), config).await;
            }
        }
        let chosen = Instant::now();
        // Where the device is may change without losing the server, so look again now and then.
        let lost = {
            let mut others: Vec<RelayUrl> = away.keys().cloned().collect();
            others.sort_by_key(|url| times.get(url));
            tokio::select! {
                () = gone(&endpoint) => true,
                () = sleep(SELDOM) => false,
                () = ask(&endpoint, &away, others.into(), &asked) => false,
            }
        };
        // A visit may have been interrupted.
        for url in away.keys() {
            endpoint.remove_relay(url).await;
        }
        if !lost {
            pause = AGAIN;
            continue;
        }
        put_back(&endpoint, &mut away).await;
        pause = if chosen.elapsed() > SELDOM / 6 { AGAIN } else { (pause * 2).min(SELDOM) };
        connected(&endpoint).await;
        sleep(pause).await;
    }
}

async fn put_back(endpoint: &Endpoint, away: &mut HashMap<RelayUrl, Arc<RelayConfig>>) {
    for (url, config) in away.drain() {
        endpoint.insert_relay(url, config).await;
    }
}

/// Lets a server of another place say how the internet sees this device, whenever that is needed. Never ends.
async fn ask(
    endpoint: &Endpoint,
    away: &HashMap<RelayUrl, Arc<RelayConfig>>,
    mut others: VecDeque<RelayUrl>,
    asked: &Notify,
) {
    let (mut last, mut pause) = (Instant::now(), BLIND);
    loop {
        let waits = tokio::select! {
            () = asked.notified() => true,
            () = sleep(Duration::from_secs(1)) => false,
        };
        let blind = outside(endpoint).is_empty();
        if !(blind && last.elapsed() >= pause || waits && (blind || last.elapsed() >= WAITS)) || !is_connected(endpoint) {
            continue;
        }
        let Some(url) = others.front() else { continue };
        // Only one at a time: if more of them answered, the library would be quicker and could choose one.
        endpoint.insert_relay(url.clone(), away[url].clone()).await;
        sleep(VISIT).await;
        endpoint.remove_relay(url).await;
        let begun = Instant::now();
        while outside(endpoint).is_empty() && begun.elapsed() < ANSWER {
            sleep(Duration::from_millis(100)).await;
        }
        if outside(endpoint).is_empty() {
            others.rotate_left(1);
            pause = (pause * 2).min(BLIND_LONG);
        } else {
            pause = BLIND;
        }
        last = Instant::now();
    }
}

/// How the internet sees this device.
fn outside(endpoint: &Endpoint) -> BTreeSet<SocketAddr> {
    endpoint.addr().ip_addrs().filter(|address| crate::ground::is_outside(address)).copied().collect()
}

/// The addresses of this device inside its networks.
fn inside(endpoint: &Endpoint) -> BTreeSet<IpAddr> {
    let all = endpoint.addr();
    let inside = all.ip_addrs().filter(|address| address.is_ipv4() && !crate::ground::is_outside(address));
    inside.map(SocketAddr::ip).collect()
}

/// Keeps what the library forgets about how the internet sees this device, as long as it stays in its network.
async fn remember(endpoint: Endpoint) {
    let (mut memory, mut place) = (Memory::default(), inside(&endpoint));
    loop {
        sleep(Duration::from_millis(250)).await;
        let now = inside(&endpoint);
        let moved = now != place;
        place = now;
        let before = memory.mine;
        memory.look(outside(&endpoint), moved);
        if memory.mine != before {
            if let Some(old) = before {
                endpoint.remove_external_addr(&old).await;
            }
            if let Some(new) = memory.mine {
                endpoint.add_external_addr(new).await;
            }
        }
    }
}

#[derive(Debug, Default)]
struct Memory {
    /// What the library knew at the last look.
    library: BTreeSet<SocketAddr>,
    /// What it forgot. This device tells it itself now.
    mine: Option<SocketAddr>,
}

impl Memory {
    /// `moved`: this device has other addresses inside its networks, so it may be in another one.
    fn look(&mut self, mut now: BTreeSet<SocketAddr>, moved: bool) {
        if let Some(mine) = &self.mine {
            now.remove(mine);
        }
        let news = now.iter().any(|address| !self.library.contains(address));
        let forgotten = self.library.iter().find(|address| !now.contains(address)).copied();
        if moved || news {
            self.mine = None;
        } else if forgotten.is_some() {
            self.mine = forgotten;
        }
        self.library = now;
    }
}

fn is_connected(endpoint: &Endpoint) -> bool {
    endpoint.home_relay_status().get().iter().any(|relay| relay.is_connected())
}

async fn connected(endpoint: &Endpoint) {
    while !is_connected(endpoint) {
        sleep(Duration::from_secs(1)).await;
    }
}

/// Returns when this device has been without a server for a while.
async fn gone(endpoint: &Endpoint) {
    let mut seen = Instant::now();
    while seen.elapsed() < LOST {
        sleep(Duration::from_secs(1)).await;
        if is_connected(endpoint) {
            seen = Instant::now();
        }
    }
}

/// How far away the servers are that answer.
async fn measure(all: &[RelayUrl]) -> HashMap<RelayUrl, Duration> {
    let mut tasks = JoinSet::new();
    for url in all.iter().cloned() {
        tasks.spawn(async move {
            let host = url.host_str()?.trim_end_matches('.').to_owned();
            let port = url.port_or_known_default()?;
            let addresses = timeout(PATIENCE, lookup_host((host, port))).await.ok()?.ok()?;
            Some((url, trip(addresses.collect()).await?))
        });
    }
    let mut times = HashMap::new();
    while let Some(done) = tasks.join_next().await {
        times.extend(done.ok().flatten());
    }
    times
}

/// The shortest time to open a connection to one of these addresses, which is one trip there and back.
async fn trip(addresses: Vec<SocketAddr>) -> Option<Duration> {
    let mut best = None;
    for address in addresses {
        for _ in 0..TRIES {
            let begun = Instant::now();
            // An address that does not answer would only cost time again.
            let Ok(Ok(_)) = timeout(PATIENCE, TcpStream::connect(address)).await else { break };
            let took = begun.elapsed();
            best = Some(best.map_or(took, |best: Duration| best.min(took)));
        }
    }
    best
}

/// The servers that are much farther away than the nearest one. None if there is nothing to compare.
fn far(times: &HashMap<RelayUrl, Duration>) -> Vec<RelayUrl> {
    let Some(nearest) = times.values().min() else { return vec![] };
    let most = nearest.mul_f64(TIMES).max(*nearest + MORE);
    times.iter().filter(|(_, time)| **time > most).map(|(url, _)| url.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    fn url(name: &str) -> RelayUrl {
        format!("https://{name}.example.").parse().unwrap()
    }

    fn times(all: &[(&str, u64)]) -> HashMap<RelayUrl, Duration> {
        all.iter().map(|(name, ms)| (url(name), Duration::from_millis(*ms))).collect()
    }

    fn sorted(mut urls: Vec<RelayUrl>) -> Vec<RelayUrl> {
        urls.sort();
        urls
    }

    #[test]
    fn servers_on_other_continents_are_not_used() {
        // As measured in the owner's home, where the library had chosen the east of America.
        let home = times(&[("europe", 50), ("east", 135), ("west", 250), ("asia", 215)]);
        assert_eq!(sorted(far(&home)), [url("asia"), url("east"), url("west")]);
    }

    #[test]
    fn servers_that_are_about_as_near_stay() {
        assert_eq!(far(&times(&[("one", 80), ("two", 110), ("three", 190)])), [url("three")]);
        // A few milliseconds more are nothing, also if that is twice as much.
        assert_eq!(far(&times(&[("one", 4), ("two", 20)])), []);
    }

    #[test]
    fn without_a_comparison_everything_stays() {
        assert_eq!(far(&times(&[])), []);
        assert_eq!(far(&times(&[("one", 300)])), []);
        // Something in between answers for all of them, as in some companies.
        assert_eq!(far(&times(&[("one", 2), ("two", 2), ("three", 3)])), []);
    }

    #[test]
    fn what_the_library_forgets_is_kept() {
        let [one, two, three]: [SocketAddr; 3] = [1, 2, 3].map(|n| SocketAddr::from(([203, 0, 113, n], 4000)));
        let set = |all: &[SocketAddr]| all.iter().copied().collect::<BTreeSet<_>>();
        let mut memory = Memory::default();
        let mut look = |now: &[SocketAddr], moved| {
            memory.look(set(now), moved);
            memory.mine
        };
        assert_eq!(look(&[], false), None);
        assert_eq!(look(&[one], false), None);
        // The library forgets it, and from now on it is there because this device says it.
        assert_eq!(look(&[], false), Some(one));
        assert_eq!(look(&[one], false), Some(one));
        // It changed, and the library knows the new one. Then it forgets that, too.
        assert_eq!(look(&[one, two], false), None);
        assert_eq!(look(&[two], false), None);
        assert_eq!(look(&[], false), Some(two));
        // In another network it is worth nothing.
        assert_eq!(look(&[two], true), None);
        assert_eq!(look(&[], false), None);
        // One of two is forgotten, and one is replaced at once.
        assert_eq!(look(&[one, two], false), None);
        assert_eq!(look(&[one], false), Some(two));
        assert_eq!(look(&[three, two], false), None);
    }

    #[tokio::test]
    async fn only_servers_that_answer_have_a_time() {
        let open = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let shut = TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap();
        let address = open.local_addr().unwrap();
        assert!(trip(vec![address]).await.unwrap() < Duration::from_secs(1));
        assert!(trip(vec![shut, address]).await.is_some());
        assert_eq!(trip(vec![shut]).await, None);
        assert_eq!(trip(vec![]).await, None);
    }

    /// Nobody remembers anything here, so the address is there only for a moment after each question.
    #[tokio::test]
    #[ignore = "uses the internet"]
    async fn a_server_of_another_place_is_asked_and_not_used() {
        let endpoint = Endpoint::builder(iroh::endpoint::presets::N0).bind().await.unwrap();
        let all: Vec<RelayUrl> = RelayMode::Default.relay_map().urls();
        let times = measure(&all).await;
        let (mut away, mut others) = (HashMap::new(), VecDeque::new());
        for url in far(&times) {
            away.insert(url.clone(), endpoint.remove_relay(&url).await.unwrap());
            others.push_back(url);
        }
        others.make_contiguous().sort_by_key(|url| times.get(url));
        assert!(!others.is_empty(), "all servers are about as near");
        sleep(Duration::from_secs(9)).await;
        let home = endpoint.home_relay_status().get()[0].url().clone();
        let known = !outside(&endpoint).is_empty();
        let asked = Arc::new(Notify::new());
        let (door, there) = (asked.clone(), endpoint.clone());
        let task = tokio::spawn(async move { ask(&there, &away, others, &door).await });
        let (begun, mut learned) = (Instant::now(), vec![]);
        while begun.elapsed() < Duration::from_secs(32) {
            if begun.elapsed().as_millis() % 1000 < 110 {
                asked.notify_one();
            }
            if !outside(&endpoint).is_empty() && learned.last().is_none_or(|at| begun.elapsed().as_secs() > at + 8) {
                learned.push(begun.elapsed().as_secs());
            }
            assert!(endpoint.home_relay_status().get().iter().all(|relay| *relay.url() == home && relay.is_connected()));
            sleep(Duration::from_millis(100)).await;
        }
        task.abort();
        println!("known before: {known}, learned after {learned:?} s");
        assert!(!learned.is_empty());
        endpoint.close().await;
    }

    #[tokio::test]
    #[ignore = "uses the internet"]
    async fn the_nearest_server_is_used() {
        let endpoint = Endpoint::builder(iroh::endpoint::presets::N0).bind().await.unwrap();
        let _near = Near::keep(&endpoint, Arc::default());
        let all: Vec<RelayUrl> = RelayMode::Default.relay_map().urls();
        let times = measure(&all).await;
        println!("{times:?}");
        sleep(Duration::from_secs(8)).await;
        let home = endpoint.home_relay_status().get();
        println!("{home:?}");
        let used = home.iter().find(|relay| relay.is_connected()).expect("online");
        assert!(!far(&times).contains(used.url()));
        endpoint.close().await;
    }
}
