//! A pretended line between two devices, below everything that the library does: it loses packets, holds them back and
//! stands still, like a bad network.

use iroh::endpoint::transports::{CustomEndpoint, CustomSender, CustomTransport, RecvInfo, Transmit};
use iroh_base::{CustomAddr, EndpointAddr, TransportAddr};
use n0_watcher::{Direct, Watchable};
use nodedesk_link::FORWARDED;
use noq_udp::RecvMeta;
use std::collections::HashMap;
use std::io::{self, IoSliceMut};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

/// What a line is like at the moment.
#[derive(Debug, Clone, Copy)]
pub struct Weather {
    /// Bits per second.
    pub rate: f64,
    /// In one direction.
    pub delay: Duration,
    /// How many of all packets get lost, from 0 to 1.
    pub loss: f64,
    /// So much may wait where the line begins. What does not fit in is lost too.
    pub queue: Duration,
}

struct Parcel {
    from: CustomAddr,
    data: Vec<u8>,
}

/// One direction.
#[derive(Debug)]
pub struct Lane {
    weather: Weather,
    /// Until then everything gets lost.
    dark: Option<Instant>,
    /// When the line has passed on what waits.
    free: Instant,
    dice: u64,
    put: Sender<(Instant, Parcel)>,
    sent: u64,
    lost: u64,
}

impl std::fmt::Debug for Parcel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} bytes", self.data.len())
    }
}

impl Lane {
    fn new(weather: Weather, dice: u64, out: UnboundedSender<Parcel>) -> Self {
        let (put, coming) = channel::<(Instant, Parcel)>();
        spawn(move || {
            for (at, parcel) in coming {
                sleep(at.saturating_duration_since(Instant::now()));
                if out.send(parcel).is_err() {
                    return;
                }
            }
        });
        Self { weather, dark: None, free: Instant::now(), dice, put, sent: 0, lost: 0 }
    }

    fn unlucky(&mut self) -> bool {
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 7;
        self.dice ^= self.dice << 17;
        ((self.dice >> 11) as f64 / (1u64 << 53) as f64) < self.weather.loss
    }

    fn send(&mut self, parcel: Parcel) {
        let now = Instant::now();
        self.sent += 1;
        let start = self.free.max(now);
        if start - now > self.weather.queue || self.dark.is_some_and(|until| now < until) {
            self.lost += 1;
            return;
        }
        // The head of a packet on a network.
        let bits = (parcel.data.len() + 28) as f64 * 8.0;
        self.free = start + Duration::from_secs_f64(bits / self.weather.rate);
        if self.unlucky() {
            self.lost += 1;
            return;
        }
        self.put.send((self.free + self.weather.delay, parcel)).ok();
    }
}

pub type Doors = Arc<Mutex<HashMap<Vec<u8>, Lane>>>;

/// The network with the two devices. Each one has a lane that leads to it.
#[derive(Debug, Clone, Default)]
pub struct Air {
    pub doors: Doors,
    pub forwarded: bool,
}

const DIRECT: u64 = 0x20;

impl Air {
    fn kind(&self) -> u64 {
        if self.forwarded { FORWARDED } else { DIRECT }
    }

    /// A device that everything reaches in this weather.
    pub fn device(&self, id: &str, weather: Weather, dice: u64) -> Arc<dyn CustomTransport> {
        let (out, coming) = unbounded_channel();
        self.doors.lock().unwrap().insert(id.as_bytes()[..32].to_vec(), Lane::new(weather, dice, out));
        let here = CustomAddr::from((self.kind(), &id.as_bytes()[..32]));
        Arc::new(Device { here, air: self.clone(), coming: Arc::new(Mutex::new(Some(coming))) })
    }

    /// Where the others find this device.
    pub fn address(&self, id: &str) -> EndpointAddr {
        let here = CustomAddr::from((self.kind(), &id.as_bytes()[..32]));
        EndpointAddr::from_parts(id.parse().unwrap(), [TransportAddr::Custom(here)])
    }

    /// From now on every lane is like this.
    pub fn becomes(&self, change: impl Fn(&mut Weather)) {
        self.doors.lock().unwrap().values_mut().for_each(|lane| change(&mut lane.weather));
    }

    /// Nothing gets through for so long.
    pub fn stops(&self, time: Duration) {
        let until = Some(Instant::now() + time);
        self.doors.lock().unwrap().values_mut().for_each(|lane| lane.dark = until);
    }

    /// The network is busy with something else for so long. Nothing gets lost, it only waits.
    #[allow(dead_code)] // For `crates/files/tests/wifi.rs`, which uses this file too.
    pub fn holds(&self, time: Duration) {
        let now = Instant::now();
        self.doors.lock().unwrap().values_mut().for_each(|lane| lane.free = lane.free.max(now) + time);
    }

    /// The packets to this device, and how many of them got lost.
    pub fn count(&self, id: &str) -> (u64, u64) {
        let doors = self.doors.lock().unwrap();
        doors.get(&id.as_bytes()[..32]).map_or((0, 0), |lane| (lane.sent, lane.lost))
    }
}

#[derive(Debug)]
struct Device {
    here: CustomAddr,
    air: Air,
    coming: Arc<Mutex<Option<UnboundedReceiver<Parcel>>>>,
}

impl CustomTransport for Device {
    fn bind(&self) -> io::Result<Box<dyn CustomEndpoint>> {
        let coming = self.coming.lock().unwrap().take().ok_or(io::ErrorKind::AddrInUse)?;
        let here = self.here.clone();
        Ok(Box::new(Open { all: Watchable::new(vec![here.clone()]), here, air: self.air.clone(), coming }))
    }
}

#[derive(Debug)]
struct Open {
    here: CustomAddr,
    all: Watchable<Vec<CustomAddr>>,
    air: Air,
    coming: UnboundedReceiver<Parcel>,
}

impl CustomEndpoint for Open {
    fn watch_local_addrs(&self) -> Direct<Vec<CustomAddr>> {
        self.all.watch()
    }

    fn create_sender(&self) -> Arc<dyn CustomSender> {
        Arc::new(Out { here: self.here.clone(), air: self.air.clone() })
    }

    fn poll_recv(
        &mut self,
        cx: &mut Context,
        bufs: &mut [IoSliceMut<'_>],
        metas: &mut [RecvMeta],
        infos: &mut [RecvInfo],
    ) -> Poll<io::Result<usize>> {
        let mut parcels = vec![];
        match self.coming.poll_recv_many(cx, &mut parcels, bufs.len()) {
            Poll::Pending => return Poll::Pending,
            Poll::Ready(0) => return Poll::Ready(Err(io::ErrorKind::BrokenPipe.into())),
            Poll::Ready(_) => {}
        }
        let count = parcels.len();
        for (n, parcel) in parcels.into_iter().enumerate() {
            let length = parcel.data.len();
            bufs[n][..length].copy_from_slice(&parcel.data);
            (metas[n].len, metas[n].stride) = (length, length);
            infos[n] = RecvInfo::new(parcel.from, Some(self.here.clone()));
        }
        Poll::Ready(Ok(count))
    }
}

#[derive(Debug)]
struct Out {
    here: CustomAddr,
    air: Air,
}

impl CustomSender for Out {
    fn is_valid_send_addr(&self, to: &CustomAddr) -> bool {
        to.id() == self.air.kind()
    }

    fn poll_send(
        &self,
        _: &mut Context,
        to: &CustomAddr,
        _: Option<&CustomAddr>,
        transmit: &Transmit<'_>,
    ) -> Poll<io::Result<()>> {
        if let Some(lane) = self.air.doors.lock().unwrap().get_mut(to.data()) {
            let size = transmit.segment_size.unwrap_or(transmit.contents.len()).max(1);
            for data in transmit.contents.chunks(size) {
                lane.send(Parcel { from: self.here.clone(), data: data.to_vec() });
            }
        }
        Poll::Ready(Ok(()))
    }
}
