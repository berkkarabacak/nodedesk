//! What a device knows about the network that it is in. Two devices tell each other, so that both can say why there is
//! no direct way between them. Addresses never get into a log.

use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;
use std::time::Duration;

/// The most addresses of one device that count.
const MOST: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ground {
    /// How the internet sees this device over UDP, which every direct way needs. `None`: nothing came back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outside: Option<Ipv4Addr>,
    /// Its addresses inside its networks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inside: Vec<Ipv4Addr>,
    /// What goes to the internet goes through a VPN. `None` if this device cannot tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vpn: Option<bool>,
    /// So many connections of a VPN are on, also those that only some things go through.
    #[serde(default, skip_serializing_if = "is_none")]
    pub tunnels: u8,
}

fn is_none(number: &u8) -> bool {
    *number == 0
}

/// Watches whether a connection is direct and says what is worth a line in the log.
#[derive(Debug, Default)]
pub struct Watch {
    /// What it was at the last look. It begins as forwarded.
    direct: bool,
    /// Somebody was told that there is no direct way.
    said: bool,
    /// The time with a direct way, up to the last look.
    time: Duration,
    looked: Duration,
}

/// Until then nobody wonders. Most connections find the direct way in the first seconds.
pub const PATIENCE: Duration = Duration::from_secs(10);

impl Watch {
    /// `now` counts from the beginning of the connection. True if something should be said.
    pub fn look(&mut self, direct: bool, now: Duration) -> bool {
        if self.direct {
            self.time += now.saturating_sub(self.looked);
        }
        self.looked = now;
        let turned = direct != self.direct;
        self.direct = direct;
        if turned {
            self.said = !direct;
            return true;
        }
        let late = !direct && !self.said && now >= PATIENCE;
        self.said |= late;
        late
    }

    /// Everything goes the long way, and that is not only the beginning.
    pub fn far(&self) -> bool {
        !self.direct && self.looked >= PATIENCE
    }

    /// A line for the end.
    pub fn sum(&self) -> String {
        format!("Direct for {} of {} s", self.time.as_secs(), self.looked.as_secs())
    }
}

/// Why everything between two devices goes the long way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Detour {
    /// A VPN is on at this device.
    VpnHere,
    /// Or at the other one.
    VpnThere,
    /// Nobody knows. A network or a security program does not let anything through.
    Other,
}

impl Ground {
    pub fn has_vpn(&self) -> bool {
        self.vpn == Some(true) || self.tunnels > 0
    }

    /// Both are behind the same router. `None` if one of them does not know how the internet sees it.
    fn same_router(&self, other: &Self) -> Option<bool> {
        Some(self.outside? == other.outside?)
    }

    /// Both have an address in the same small network. Many homes use the same ones, so this alone proves nothing.
    fn same_network(&self, other: &Self) -> bool {
        let place = |address: &Ipv4Addr| (u32::from(*address)) >> 8;
        self.inside.iter().take(MOST).any(|one| other.inside.iter().take(MOST).any(|two| place(one) == place(two)))
    }

    /// `other`: what the other device said, if it did.
    pub fn detour(&self, other: Option<&Self>) -> Detour {
        match other {
            _ if self.has_vpn() => Detour::VpnHere,
            Some(other) if other.has_vpn() => Detour::VpnThere,
            _ => Detour::Other,
        }
    }

    fn words(&self) -> String {
        let vpn = match (self.vpn, self.tunnels) {
            (Some(true), _) => "everything goes through a VPN",
            (_, 1..) => "a VPN is on for some things",
            (Some(false), _) => "no VPN",
            (None, _) => "VPN not known",
        };
        format!("{}, {vpn}", if self.outside.is_some() { "UDP works" } else { "UDP does not get through" })
    }

    /// A line for the log, without any address.
    pub fn compare(&self, other: Option<&Self>) -> String {
        let Some(other) = other else {
            return format!("Here: {}. The other device does not say", self.words());
        };
        let router = match self.same_router(other) {
            Some(true) => "the same router",
            Some(false) => "different routers",
            None => "router not known",
        };
        let network = if self.same_network(other) { "addresses of the same network" } else { "no common network" };
        format!("Here: {}. There: {}. Both: {router}, {network}", self.words(), other.words())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ground(outside: Option<[u8; 4]>, inside: &[[u8; 4]], vpn: Option<bool>, tunnels: u8) -> Ground {
        let inside = inside.iter().map(|a| Ipv4Addr::from(*a)).collect();
        Ground { outside: outside.map(Ipv4Addr::from), inside, vpn, tunnels }
    }

    #[test]
    fn the_reason_is_a_vpn_if_there_is_one() {
        let home = ground(Some([203, 0, 113, 7]), &[[192, 168, 1, 5]], Some(false), 0);
        let work = ground(None, &[[192, 168, 1, 9], [10, 1, 2, 3]], Some(true), 1);
        let phone = ground(Some([203, 0, 113, 7]), &[[192, 168, 1, 8]], None, 0);
        assert_eq!(home.detour(Some(&work)), Detour::VpnThere);
        assert_eq!(work.detour(Some(&home)), Detour::VpnHere);
        assert_eq!(home.detour(Some(&phone)), Detour::Other);
        assert_eq!(home.detour(None), Detour::Other);
        assert_eq!(serde_json::to_string(&Detour::VpnThere).unwrap(), r#""vpnThere""#);
    }

    #[test]
    fn a_connection_that_is_not_direct_is_noticed_after_a_while() {
        let at = Duration::from_secs;
        let mut watch = Watch::default();
        let turns = [(false, 1), (false, 9), (false, 10), (false, 11), (true, 30), (true, 40), (false, 50), (false, 90)];
        let said: Vec<_> = turns.iter().filter(|(direct, now)| watch.look(*direct, at(*now))).map(|(_, now)| *now).collect();
        assert_eq!(said, [10, 30, 50]);
        assert!(watch.far());
        assert_eq!(watch.sum(), "Direct for 20 of 90 s");
        // Nobody hears about the first seconds of one that becomes direct.
        let mut watch = Watch::default();
        assert!(!watch.look(false, at(1)) && !watch.far() && watch.look(true, at(2)) && !watch.look(true, at(60)) && !watch.far());
    }

    #[test]
    fn the_log_says_what_is_the_same_and_no_address() {
        let home = ground(Some([203, 0, 113, 7]), &[[192, 168, 1, 5], [172, 27, 0, 1]], Some(false), 0);
        let phone = ground(Some([203, 0, 113, 7]), &[[192, 168, 1, 8]], None, 0);
        let away = ground(Some([198, 51, 100, 1]), &[[10, 0, 0, 1]], Some(false), 1);
        let shut = ground(None, &[], Some(true), 0);
        assert_eq!(home.compare(Some(&phone)), "Here: UDP works, no VPN. There: UDP works, VPN not known. Both: the same router, addresses of the same network");
        assert_eq!(home.compare(Some(&away)), "Here: UDP works, no VPN. There: UDP works, a VPN is on for some things. Both: different routers, no common network");
        for other in [Some(&phone), Some(&away), Some(&shut), None] {
            let line = home.compare(other);
            assert!(!line.contains(|c: char| c.is_ascii_digit()), "{line}");
        }
    }
}
