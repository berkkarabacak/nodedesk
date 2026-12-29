//! Keeps this device at a forwarding server that is near.
//!
//! The library looks for the nearest one with UDP packets. Some networks lose exactly those to one server, although
//! everything that is forwarded goes over TCP and gets there. It then takes the next one, perhaps on another
//! continent, and every picture needs twice as long. So the time over TCP is measured here, and servers that are
//! much farther away than the nearest one leave the list of the library. Devices that use one of those stay
//! reachable: the list only says where this device itself may be found.

use iroh::endpoint::RelayMode;
use iroh::{Endpoint, RelayConfig, RelayUrl, Watcher};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{lookup_host, TcpStream};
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

/// Ends the work when it is dropped.
#[derive(Debug)]
pub(crate) struct Near(AbortHandle);

impl Drop for Near {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Near {
    pub(crate) fn keep(endpoint: &Endpoint) -> Self {
        Self(tokio::spawn(keep(endpoint.clone())).abort_handle())
    }
}

async fn keep(endpoint: Endpoint) {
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
        let lost = timeout(SELDOM, gone(&endpoint)).await.is_ok();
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

    #[tokio::test]
    #[ignore = "uses the internet"]
    async fn the_nearest_server_is_used() {
        let endpoint = Endpoint::builder(iroh::endpoint::presets::N0).bind().await.unwrap();
        let _near = Near::keep(&endpoint);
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
