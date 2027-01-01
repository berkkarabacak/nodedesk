//! Connects NodeDesk devices by their ids.
//!
//! Every installation has one permanent key. Its public half is the device's
//! id, so a connection always reaches exactly the device it was meant for and
//! nobody in between can read it. Devices talk directly where their networks
//! allow it. Otherwise a public forwarding server passes on the encrypted data.
//!
//! Whether two devices belong together is not decided here: a [`Knock`] says
//! who is at the door.

mod clock;
#[cfg(not(target_family = "wasm"))]
pub mod copied;
mod fair;
#[cfg(not(target_family = "wasm"))]
pub mod files;
#[cfg(not(target_family = "wasm"))]
mod ground;
mod mend;
#[cfg(not(target_family = "wasm"))]
mod near;
#[cfg(not(target_family = "wasm"))]
pub mod pasted;
mod session;
#[cfg(not(target_family = "wasm"))]
mod wake;
#[cfg(any(test, feature = "pretend"))]
pub mod slow;

#[cfg(feature = "pretend")]
pub use session::{DETOUR, FORWARDED, NO_PATCHES};
#[cfg(not(target_family = "wasm"))]
pub use session::{Arrival, Knock};
pub use session::{ConnectError, Gone, PostError, Reader, Session, Way, Writer};

use clock::{spawn, Duration};
use iroh::address_lookup::memory::MemoryLookup;
#[cfg(feature = "pretend")]
use iroh::endpoint::transports::CustomTransport;
use iroh::endpoint::{presets, QuicTransportConfig, VarInt};
use iroh::{Endpoint, EndpointId, SecretKey};
use nodedesk_wire::window::MOST_ALONE;
use std::sync::Arc;
#[cfg(not(target_family = "wasm"))]
use std::sync::PoisonError;
use tokio::sync::{watch, Mutex};
#[cfg(not(target_family = "wasm"))]
use tokio::sync::Notify;

const SESSION: &[u8] = b"nodedesk/session/1";
/// Only asks whether this device could connect.
const HERE: &[u8] = b"nodedesk/here/1";
/// Brings or fetches files, without a screen.
const POST: &[u8] = b"nodedesk/files/1";
/// Looks into the folders of a PC, without a screen.
const LOOK: &[u8] = b"nodedesk/look/1";
/// Asks this device to wake a PC next to it.
const WAKE: &[u8] = b"nodedesk/wake/1";

/// After this long without any answer the other side counts as gone.
pub const SILENCE: Duration = Duration::from_secs(12);
/// How often a quiet connection shows that it is alive. While the person is
/// looking, the two sides also say something every second.
const SIGN_OF_LIFE: Duration = Duration::from_secs(3);
/// So many bytes of a connection may be on their way, or wait here because nobody has read them yet. Pictures and sound
/// need room beside a file.
const AT_ONCE: u32 = MOST_ALONE + (4 << 20);

/// Where devices are looked up.
#[derive(Debug, Clone)]
pub enum Net {
    /// The internet and the local network.
    Public,
    /// Only the devices in this list, for tests.
    Only(MemoryLookup),
    /// The same behind a slow line.
    #[cfg(any(test, feature = "pretend"))]
    Slow(MemoryLookup, slow::Line),
    /// The same over a pretended line, with other rules for how much may be on its way.
    #[cfg(feature = "pretend")]
    Through(MemoryLookup, Arc<dyn CustomTransport>, Option<Rules>),
}

/// Decides how much may be on its way.
#[cfg(feature = "pretend")]
#[derive(Clone)]
pub struct Rules(pub Arc<dyn iroh::endpoint::ControllerFactory + Send + Sync>);

#[cfg(feature = "pretend")]
impl std::fmt::Debug for Rules {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Rules")
    }
}

impl Net {
    fn list(&self) -> Option<&MemoryLookup> {
        match self {
            Self::Public => None,
            Self::Only(list) => Some(list),
            #[cfg(any(test, feature = "pretend"))]
            Self::Slow(list, _) => Some(list),
            #[cfg(feature = "pretend")]
            Self::Through(list, ..) => Some(list),
        }
    }
}

/// This installation on the network. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Link(Arc<Inner>);

#[derive(Debug)]
struct Inner {
    key: SecretKey,
    net: Net,
    /// The one that counts. Another one can take its place, see [`Link::renew`].
    endpoint: watch::Sender<Endpoint>,
    /// Looks for a near forwarding server for this endpoint.
    #[cfg(not(target_family = "wasm"))]
    near: std::sync::Mutex<Option<near::Near>>,
    /// Tells it that a device waits for a direct way.
    #[cfg(not(target_family = "wasm"))]
    asked: Arc<Notify>,
    /// True after [`Link::close`]. Held while the endpoint is replaced or closed.
    closed: Mutex<bool>,
    /// Every network card that was called.
    #[cfg(any(test, feature = "pretend"))]
    woken: std::sync::Mutex<Vec<[u8; 6]>>,
}

/// A fresh permanent key. Keep it secret and never change it.
pub fn new_key() -> [u8; 32] {
    SecretKey::generate().to_bytes()
}

/// The id of the device with this permanent key, the same as [`Link::id`].
pub fn id_of(key: &[u8; 32]) -> String {
    SecretKey::from_bytes(key).public().to_string()
}

impl Link {
    /// Opens the network for the device with this permanent key.
    pub async fn open(key: &[u8; 32], net: Net) -> Result<Self, String> {
        let key = SecretKey::from_bytes(key);
        let endpoint = watch::Sender::new(bind(&key, &net).await?);
        let link = Self(Arc::new(Inner {
            key,
            net,
            endpoint,
            #[cfg(not(target_family = "wasm"))]
            near: std::sync::Mutex::default(),
            #[cfg(not(target_family = "wasm"))]
            asked: Arc::default(),
            closed: Mutex::new(false),
            #[cfg(any(test, feature = "pretend"))]
            woken: std::sync::Mutex::default(),
        }));
        link.look_near();
        Ok(link)
    }

    /// The one before ends.
    fn look_near(&self) {
        #[cfg(not(target_family = "wasm"))]
        {
            let near = matches!(self.0.net, Net::Public).then(|| near::Near::keep(&self.endpoint(), self.0.asked.clone()));
            *self.0.near.lock().unwrap_or_else(PoisonError::into_inner) = near;
        }
    }

    pub fn id(&self) -> String {
        self.0.key.public().to_string()
    }

    fn endpoint(&self) -> Endpoint {
        self.0.endpoint.borrow().clone()
    }

    /// Call this when something about the network of this device is different, but it is still the same network.
    /// Connections stay open.
    pub async fn network_changed(&self) {
        let endpoint = self.endpoint();
        #[cfg(not(target_family = "wasm"))]
        if let Ok(names) = endpoint.dns_resolver() {
            // It would go on asking the name servers from before.
            names.reset();
        }
        endpoint.network_change().await;
    }

    /// Starts from the beginning with the same key. A phone needs this on another network, because the
    /// library cannot see there what is different now. Open connections end at once.
    pub async fn renew(&self) {
        let closed = self.0.closed.lock().await;
        if *closed {
            return;
        }
        match bind(&self.0.key, &self.0.net).await {
            Ok(new) => {
                // Whoever waits at the old one finds the new one when the old one closes.
                let old = self.0.endpoint.send_replace(new);
                self.look_near();
                // This takes seconds if the old network is gone.
                spawn(async move { old.close().await });
            }
            Err(_) => self.network_changed().await,
        }
    }

    /// Says goodbye to every connected device.
    pub async fn close(&self) {
        let mut closed = self.0.closed.lock().await;
        *closed = true;
        #[cfg(not(target_family = "wasm"))]
        self.0.near.lock().unwrap_or_else(PoisonError::into_inner).take();
        self.endpoint().close().await;
    }
}

fn parse_id(id: &str) -> Option<EndpointId> {
    id.parse().ok()
}

async fn bind(key: &SecretKey, net: &Net) -> Result<Endpoint, String> {
    let quiet = VarInt::from_u32(SILENCE.as_millis() as u32);
    let transport = QuicTransportConfig::builder()
        .max_idle_timeout(Some(quiet.into()))
        .keep_alive_interval(SIGN_OF_LIFE)
        .default_path_keep_alive_interval(SIGN_OF_LIFE)
        .max_concurrent_bidi_streams(VarInt::from_u32(1))
        // Pictures, sound and a file, and another one of each that is just ending.
        .max_concurrent_uni_streams(VarInt::from_u32(6))
        // The library would stop a file at 1.25 MB on its way, which is 60 MB/s at best. A stranger who connects can
        // make this PC keep no more than `AT_ONCE`, whatever they send.
        .stream_receive_window(VarInt::from_u32(MOST_ALONE))
        .receive_window(VarInt::from_u32(AT_ONCE))
        .send_window(AT_ONCE.into())
        .congestion_controller_factory(Arc::new(fair::Fair));
    #[cfg(any(test, feature = "pretend"))]
    let transport = match net {
        Net::Slow(_, line) => transport.congestion_controller_factory(Arc::new(line.clone())),
        #[cfg(feature = "pretend")]
        Net::Through(_, _, Some(rules)) => transport.congestion_controller_factory(rules.0.clone()),
        _ => transport,
    };
    let builder = match net.list() {
        None => Endpoint::builder(presets::N0),
        Some(list) => Endpoint::builder(presets::Minimal).address_lookup(list.clone()),
    };
    #[cfg(feature = "pretend")]
    let builder = match net {
        Net::Through(_, line, _) => builder.clear_ip_transports().add_custom_transport(line.clone()),
        _ => builder,
    };
    let endpoint = builder
        .secret_key(key.clone())
        .alpns(vec![SESSION.to_vec(), HERE.to_vec(), POST.to_vec(), LOOK.to_vec(), WAKE.to_vec()])
        .transport_config(transport.build())
        .bind()
        .await
        .map_err(|e| format!("{e:#}"))?;
    if let Some(list) = net.list() {
        list.set_endpoint_info(endpoint.addr());
    }
    Ok(endpoint)
}
