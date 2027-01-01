//! How much may be on its way at once.
//!
//! The usual rule takes every lost packet for a sign that the line is full, and brakes hard. On Wi-Fi and on mobile
//! networks packets get lost although there is room, and then a line of 30 Mbit/s gave no more than three. A line that
//! really is full shows it in two ways: packets wait before they get lost, or very many get lost. So only then the
//! usual rule hears of it.
//!
//! That is so on a direct way. A forwarding server lets nothing wait: it throws away what is too much for it. So there
//! the usual rule hears of everything.

use iroh::endpoint::{Controller, ControllerFactory, ControllerMetrics, RttEstimator};
use noq_proto::congestion::{Cubic, CubicConfig};
use std::any::Any;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use crate::clock::{Duration, Instant};

/// The shortest trip counts for so long. The way may become a longer one.
const MEMORY: Duration = Duration::from_secs(10);
/// Packets that take so much longer than the shortest trip wait somewhere, ...
const WAITS: Duration = Duration::from_millis(15);
/// ... or this part of a long trip.
const PART: u32 = 4;
/// When more of all packets get lost than this, the line is too full, whatever the trip says.
const MANY: f64 = 0.12;
/// Where only files go, packets also wait behind every short pause of a Wi-Fi, and a few always get lost meanwhile. So
/// this part has to get lost besides. Files give way to others by themselves, see [`nodedesk_wire::window`].
const SOME: f64 = 0.01;
/// The part is worked out from the last packets, at least so many.
const ENOUGH: f64 = 60.0;
const RECENT: f64 = 400.0;

#[derive(Debug, Clone, Default)]
pub(crate) struct Fair;

impl ControllerFactory for Fair {
    fn build(self: Arc<Self>, now: Instant, mtu: u16) -> Box<dyn Controller> {
        Box::new(Rule {
            usual: usual(now, mtu),
            mtu,
            begun: false,
            least: [Duration::MAX; 2],
            turned: now,
            group: Duration::MAX,
            trip: None,
            sent: 0.0,
            lost: 0.0,
            line: Arc::default(),
        })
    }
}

fn usual(now: Instant, mtu: u16) -> Box<dyn Controller> {
    Box::new(Cubic::new(Arc::new(CubicConfig::default()), now, mtu))
}

#[derive(Debug)]
struct Rule {
    usual: Box<dyn Controller>,
    mtu: u16,
    /// It is known that only files go here.
    begun: bool,
    /// The shortest trip since `turned`, and in the time before.
    least: [Duration; 2],
    turned: Instant,
    /// The shortest one in the answer that is coming in.
    group: Duration,
    /// What a trip takes at the moment.
    trip: Option<Duration>,
    /// The last packets, and those of them that got lost.
    sent: f64,
    lost: f64,
    line: Arc<Line>,
}

/// What the rule and the connection tell each other about one way.
#[derive(Debug, Default)]
pub(crate) struct Line {
    /// No server is in between.
    pub(crate) direct: AtomicBool,
    /// Only files go here.
    pub(crate) files: AtomicBool,
    /// Packets wait at the moment, so nothing should go that is not needed.
    pub(crate) full: AtomicBool,
}

/// The line of this way, if it follows this rule.
pub(crate) fn line(rule: Box<dyn Controller>) -> Option<Arc<Line>> {
    rule.into_any().downcast::<Rule>().ok().map(|rule| rule.line)
}

impl Rule {
    fn trip(&mut self, took: Duration, now: Instant) {
        if now.saturating_duration_since(self.turned) >= MEMORY {
            (self.least, self.turned) = ([Duration::MAX, self.least[0]], now);
        }
        self.least[0] = self.least[0].min(took);
        self.trip = Some(self.trip.map_or(took, |trip| (trip * 7 + took) / 8));
    }

    /// Whether packets wait somewhere.
    fn waits(&self) -> bool {
        let least = self.least[0].min(self.least[1]);
        self.trip.is_none_or(|trip| trip.saturating_sub(least) > WAITS.max(least / PART))
    }

    /// Whether the line is full, or packets only get lost.
    fn full(&self) -> bool {
        let lose = |part: f64| self.sent >= ENOUGH && self.lost > self.sent * part;
        let waits = self.waits() && (!self.line.files.load(Relaxed) || lose(SOME));
        !self.line.direct.load(Relaxed) || waits || lose(MANY)
    }
}

impl Controller for Rule {
    fn on_sent(&mut self, now: Instant, bytes: u64, last: u64) {
        self.usual.on_sent(now, bytes, last);
    }

    fn on_packet_sent(&mut self, now: Instant, bytes: u16, number: u64) {
        self.sent += 1.0;
        if self.sent > RECENT {
            (self.sent, self.lost) = (self.sent / 2.0, self.lost / 2.0);
        }
        self.usual.on_packet_sent(now, bytes, number);
    }

    fn on_cwnd_limited(&mut self) {
        self.usual.on_cwnd_limited();
    }

    fn on_ack(&mut self, now: Instant, sent: Instant, bytes: u64, number: u64, idle: bool, rtt: &RttEstimator) {
        self.group = self.group.min(now.saturating_duration_since(sent));
        self.usual.on_ack(now, sent, bytes, number, idle, rtt);
    }

    fn on_end_acks(&mut self, now: Instant, flying: u64, idle: bool, last: Option<u64>) {
        if !self.begun && self.line.files.load(Relaxed) {
            // One packet that got lost during the greeting would keep the whole file slow for seconds.
            (self.begun, self.usual) = (true, usual(now, self.mtu));
        }
        let took = std::mem::replace(&mut self.group, Duration::MAX);
        if took != Duration::MAX {
            self.trip(took, now);
            self.line.full.store(self.waits(), Relaxed);
        }
        self.usual.on_end_acks(now, flying, idle, last);
    }

    fn on_congestion_event(&mut self, now: Instant, sent: Instant, gone: bool, marked: bool, bytes: u64, last: u64) {
        // A mark comes from the network itself: it is full.
        if marked || gone || self.full() {
            // After a break the line is as wide as before, most of the time.
            self.usual.on_congestion_event(now, sent, gone && self.full(), marked, bytes, last);
        }
    }

    fn on_packet_lost(&mut self, bytes: u16, number: u64, now: Instant) {
        self.lost += 1.0;
        self.usual.on_packet_lost(bytes, number, now);
    }

    fn on_spurious_congestion_event(&mut self) {
        self.usual.on_spurious_congestion_event();
    }

    fn on_mtu_update(&mut self, mtu: u16) {
        self.mtu = mtu;
        self.usual.on_mtu_update(mtu);
    }

    fn window(&self) -> u64 {
        self.usual.window()
    }

    fn metrics(&self) -> ControllerMetrics {
        self.usual.metrics()
    }

    fn clone_box(&self) -> Box<dyn Controller> {
        let (least, turned, group, trip) = (self.least, self.turned, self.group, self.trip);
        let (usual, sent, lost, line) = (self.usual.clone_box(), self.sent, self.lost, self.line.clone());
        Box::new(Self { usual, mtu: self.mtu, begun: self.begun, least, turned, group, trip, sent, lost, line })
    }

    fn initial_window(&self) -> u64 {
        self.usual.initial_window()
    }

    fn into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MTU: u16 = 1400;

    /// Sends 300 packets, of which every `nth` gets lost, and then says so. Returns whether that braked, and what the
    /// connection hears of the line.
    fn brakes(direct: bool, trip: impl Fn(u64) -> u64, nth: u64) -> (bool, bool) {
        brakes_for(false, direct, trip, nth)
    }

    /// `files`: nothing else goes there.
    fn brakes_for(files: bool, direct: bool, trip: impl Fn(u64) -> u64, nth: u64) -> (bool, bool) {
        let start = Instant::now();
        let line = Arc::<Line>::default();
        line.direct.store(direct, Relaxed);
        line.files.store(files, Relaxed);
        let usual = usual(start, MTU);
        let least = [Duration::MAX; 2];
        let (group, trip_now) = (Duration::MAX, None);
        let mut rule = Rule { usual, mtu: MTU, begun: false, least, turned: start, group, trip: trip_now, sent: 0.0, lost: 0.0, line };
        let mut now = start;
        for n in 0..300 {
            let sent = start + Duration::from_millis(n * 5);
            now = sent + Duration::from_millis(trip(n));
            rule.on_packet_sent(sent, MTU, n);
            if n % nth == nth - 1 {
                rule.on_packet_lost(MTU, n, now);
            } else {
                rule.group = now - sent;
                rule.on_end_acks(now, 0, false, Some(n));
            }
        }
        let before = rule.window();
        rule.on_congestion_event(now, now, false, false, MTU.into(), 300);
        // The connection sees the same line, although it only gets a copy of the rule.
        let line = super::line(rule.clone_box()).unwrap();
        (rule.window() < before, line.full.load(Relaxed))
    }

    #[test]
    fn a_loss_alone_does_not_brake() {
        assert_eq!(brakes(true, |_| 40, 20), (false, false));
        // Nor on a way whose trips are never the same.
        assert_eq!(brakes(true, |n| 40 + n % 9, 20), (false, false));
    }

    #[test]
    fn a_full_line_brakes() {
        assert_eq!(brakes(true, |n| 40 + n / 5, 20), (true, true));
        // Nothing waits, but very many get lost.
        assert_eq!(brakes(true, |_| 40, 5), (true, false));
    }

    #[test]
    fn a_file_brakes_only_if_packets_wait_and_some_get_lost() {
        let waits = |n| 40 + n / 5;
        assert_eq!(brakes_for(true, true, waits, 150), (false, true));
        assert_eq!(brakes_for(true, true, waits, 50), (true, true));
        // The same as for pictures.
        assert_eq!(brakes_for(true, true, |_| 40, 20), (false, false));
        assert_eq!(brakes_for(true, true, |_| 40, 5), (true, false));
        assert_eq!(brakes_for(true, false, |_| 40, 100), (true, false));
    }

    #[test]
    fn a_server_in_between_brakes_with_every_loss() {
        assert_eq!(brakes(false, |_| 40, 100), (true, false));
    }
}
