//! What this device can say about its network, and new tries to find a direct way.
//!
//! The library looks for a direct way when a connection begins, for about six seconds, and then only once a minute.
//! That is long for somebody who waits, so the device that connected has it look more often.

use crate::session::is_direct;
use crate::Link;
use iroh::endpoint::Connection;
use iroh::Endpoint;
use nodedesk_wire::ground::Ground;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;
use tokio::task::AbortHandle;
use tokio::time::{sleep, Instant};

/// So often in the beginning, and after [`LONG`] less often. One look takes about six seconds.
const OFTEN: Duration = Duration::from_secs(10);
const LONG: Duration = Duration::from_secs(120);
const SELDOM: Duration = Duration::from_secs(30);
/// The library looks again when something about the addresses of this device changes, and in no other way that it
/// offers. So this one comes and goes. It is one of those for examples in books: nobody has it.
const NOBODY: SocketAddr = SocketAddr::new(std::net::IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1)), 9);

/// Ends the work when it is dropped.
#[derive(Debug)]
pub(crate) struct Seek(AbortHandle, Endpoint);

impl Drop for Seek {
    fn drop(&mut self) {
        self.0.abort();
        let endpoint = self.1.clone();
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            // Another connection that still looks puts it back.
            runtime.spawn(async move { endpoint.remove_external_addr(&NOBODY).await });
        }
    }
}

impl Seek {
    /// `asked` is told that somebody waits for a direct way, see [`crate::near`].
    pub(crate) fn keep(endpoint: Endpoint, connection: Connection, asked: Arc<Notify>) -> Self {
        Self(tokio::spawn(seek(endpoint.clone(), connection, asked)).abort_handle(), endpoint)
    }
}

async fn seek(endpoint: Endpoint, connection: Connection, asked: Arc<Notify>) {
    let mut since = Instant::now();
    loop {
        sleep(if since.elapsed() < LONG { OFTEN } else { SELDOM }).await;
        if connection.close_reason().is_some() {
            return;
        }
        if is_direct(&connection) {
            since = Instant::now();
        } else {
            asked.notify_one();
            look_again(&endpoint).await;
        }
    }
}

async fn look_again(endpoint: &Endpoint) {
    if !endpoint.remove_external_addr(&NOBODY).await {
        endpoint.add_external_addr(NOBODY).await;
    }
}

/// An address that the internet sees, and not one inside a network.
pub(crate) fn is_outside(address: &SocketAddr) -> bool {
    let SocketAddr::V4(v4) = address else { return false };
    let ip = v4.ip();
    *address != NOBODY && !ip.is_loopback() && !ip.is_link_local() && !ip.is_private()
}

impl Link {
    /// Call this when a device is connected and there is no direct way to it yet.
    pub fn wants_direct_way(&self) {
        self.0.asked.notify_one();
    }

    /// The addresses of this device. Some of them may belong to its router.
    pub fn addresses(&self) -> Vec<std::net::IpAddr> {
        let mut all: Vec<_> = self.endpoint().addr().ip_addrs().filter(|address| **address != NOBODY).map(SocketAddr::ip).collect();
        all.sort();
        all.dedup();
        all
    }

    pub fn ground(&self) -> Ground {
        let mut ground = Ground::default();
        for address in self.endpoint().addr().ip_addrs() {
            let SocketAddr::V4(address) = address else { continue };
            match *address.ip() {
                ip if SocketAddr::V4(*address) == NOBODY || ip.is_loopback() || ip.is_link_local() => {}
                ip if ip.is_private() => ground.inside.push(ip),
                ip => ground.outside = Some(ip),
            }
        }
        #[cfg(windows)]
        {
            (ground.vpn, ground.tunnels) = cards::vpn();
        }
        ground
    }
}

#[cfg(windows)]
mod cards {
    use windows::Win32::NetworkManagement::IpHelper::{
        FreeMibTable, GetBestInterfaceEx, GetIfTable2, MIB_IF_ROW2, MIB_IF_TABLE2,
    };
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows::Win32::Networking::WinSock::{AF_INET, IN_ADDR, SOCKADDR, SOCKADDR_IN};

    /// Kinds of network cards, as Windows counts them.
    const LOOPBACK: u32 = 24;
    /// Bits of `InterfaceAndOperStatusFlags`.
    const HARDWARE: u8 = 1;
    const FILTER: u8 = 2;

    /// A card that no hardware belongs to, and that is not one for programs that pretend to be a PC.
    fn is_tunnel(card: &MIB_IF_ROW2) -> bool {
        let name = String::from_utf16_lossy(&card.Description).to_lowercase();
        let flags = card.InterfaceAndOperStatusFlags._bitfield;
        // Windows makes tunnels of its own for IPv6 and shares its Wi-Fi with a second card.
        let inside = ["hyper-v", "virtual switch", "vmware", "virtualbox", "wi-fi direct", "teredo", "6to4", "ip-https", "isatap", "wan miniport", "bluetooth", "multiplexor", "loopback"];
        flags & (HARDWARE | FILTER) == 0 && card.Type != LOOPBACK && !inside.iter().any(|word| name.contains(word))
    }

    /// Whether what goes to the internet goes through a VPN, and how many are on.
    pub(super) fn vpn() -> (Option<bool>, u8) {
        // Any address on the internet. Nothing is sent there.
        let internet = SOCKADDR_IN { sin_family: AF_INET, sin_addr: IN_ADDR::from(std::net::Ipv4Addr::new(1, 1, 1, 1)), ..Default::default() };
        let (mut best, mut table) = (0, std::ptr::null_mut::<MIB_IF_TABLE2>());
        // SAFETY: the address lives longer than the call. Windows fills the table, it is read before it is freed, and
        // it has as many rows as it says.
        unsafe {
            let known = GetBestInterfaceEx(&raw const internet as *const SOCKADDR, &mut best) == 0;
            if GetIfTable2(&mut table).is_err() || table.is_null() {
                return (None, 0);
            }
            let cards = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
            let on = |card: &&MIB_IF_ROW2| card.OperStatus == IfOperStatusUp && is_tunnel(card);
            let all = known.then(|| cards.iter().filter(on).any(|card| card.InterfaceIndex == best));
            let tunnels = cards.iter().filter(on).count().min(u8::MAX.into()) as u8;
            FreeMibTable(table as *const _);
            (all, tunnels)
        }
    }

    #[test]
    fn this_pc_can_tell() {
        let (all, tunnels) = vpn();
        println!("through a VPN: {all:?}, {tunnels} on");
        assert!(tunnels < 20 && (all != Some(true) || tunnels > 0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iroh::endpoint::presets;

    #[tokio::test]
    async fn the_address_of_nobody_comes_and_goes_and_is_not_told() {
        let link = Link::open(&crate::new_key(), crate::Net::Only(Default::default())).await.unwrap();
        let endpoint = link.endpoint();
        let has = |endpoint: &Endpoint| endpoint.addr().ip_addrs().any(|address| *address == NOBODY);
        for turn in [true, false, true] {
            look_again(&endpoint).await;
            let begun = Instant::now();
            while has(&endpoint) != turn && begun.elapsed() < Duration::from_secs(3) {
                sleep(Duration::from_millis(20)).await;
            }
            assert_eq!(has(&endpoint), turn);
            assert_eq!(link.ground().outside, None);
        }
        link.close().await;
    }

    /// Prints when this device learns how the internet sees it, and when it forgets it again. `SECONDS` says for how long.
    #[tokio::test]
    #[ignore = "uses the internet"]
    async fn it_keeps_knowing_how_the_internet_sees_it() {
        let seconds = std::env::var("SECONDS").ok().and_then(|text| text.parse().ok()).unwrap_or(50);
        let link = Link::open(&crate::new_key(), crate::Net::Public).await.unwrap();
        let plain = Endpoint::builder(presets::N0).bind().await.unwrap();
        let outside = |endpoint: &Endpoint| endpoint.addr().ip_addrs().any(is_outside);
        let (begun, mut before, mut lost) = (Instant::now(), [false; 2], 0);
        while begun.elapsed() < Duration::from_secs(seconds) {
            let now = [outside(&link.endpoint()), outside(&plain)];
            if now != before {
                println!("{:>5} s  NodeDesk: {}, library alone: {}", begun.elapsed().as_secs(), now[0], now[1]);
                lost += u32::from(before[0] && !now[0]);
                before = now;
            }
            sleep(Duration::from_millis(250)).await;
        }
        println!("NodeDesk lost it {lost} times");
        assert!(before[0] && lost == 0);
    }

    /// Neither has a card, so only the forwarding server is left. The library counts how often it looked for more.
    #[tokio::test]
    #[ignore = "uses the internet"]
    async fn without_a_direct_way_it_looks_again_soon() {
        const DOOR: &[u8] = b"nodedesk/test";
        let there = Endpoint::builder(presets::N0).clear_ip_transports().alpns(vec![DOOR.to_vec()]).bind().await.unwrap();
        let here = Endpoint::builder(presets::N0).bind().await.unwrap();
        there.online().await;
        here.online().await;
        let door = there.clone();
        let other = tokio::spawn(async move { door.accept().await.unwrap().await.unwrap() });
        let connection = here.connect(there.addr(), DOOR).await.unwrap();
        let _other = other.await.unwrap();
        let _seek = Seek::keep(here.clone(), connection.clone(), Arc::default());
        sleep(Duration::from_secs(5)).await;
        let before = here.metrics().socket.holepunch_attempts.get();
        sleep(Duration::from_secs(30)).await;
        let more = here.metrics().socket.holepunch_attempts.get() - before;
        println!("{before} looks in the beginning, then {more} in 30 seconds");
        assert!(!is_direct(&connection) && more >= 3, "{more}");
    }
}
