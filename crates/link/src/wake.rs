//! Wakes PCs that are asleep.
//!
//! The network card of a sleeping PC listens for one thing only: a packet with its own number, sent to everybody in
//! the same network. So it has to come from a device next to it. That is this one, or another one of the same person
//! that is asked to do it.

use crate::session::{Knock, ANSWER, LISTEN};
use crate::{parse_id, Link, Net, WAKE};
use iroh::endpoint::{ConnectionError, VarInt};
use nodedesk_wire::End;
use std::collections::BTreeSet;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::time::Duration;
use tokio::time::{sleep, timeout};

/// The most network cards of one PC. What comes after them is left out.
const MOST: usize = 8;
/// So many digits has the number of a card, and a comma follows each but the last.
const DIGITS: usize = 12;
/// The packets are sent so many times, because nobody says whether one has arrived.
const TIMES: usize = 3;
const APART: Duration = Duration::from_millis(200);
/// The port does not matter to the card. This one is usual, and nothing listens there.
const PORT: u16 = 9;

type Card = [u8; 6];

/// The number of a network card, from twelve hexadecimal digits.
fn card(text: &str) -> Option<Card> {
    if text.len() != DIGITS || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut card = [0; 6];
    for (byte, at) in card.iter_mut().zip((0..).step_by(2)) {
        *byte = u8::from_str_radix(&text[at..at + 2], 16).ok()?;
    }
    // The lowest bit is set for groups of cards.
    (card != [0; 6] && card[0] & 1 == 0).then_some(card)
}

/// Six times the largest byte, and then the number of the card sixteen times.
fn packet(card: Card) -> Vec<u8> {
    [&[0xff; 6][..], &card.repeat(16)].concat()
}

/// Sends the packets from this address to `everybody`.
fn send(from: Ipv4Addr, everybody: SocketAddr, cards: &[Card]) -> std::io::Result<()> {
    let socket = UdpSocket::bind((from, 0))?;
    socket.set_broadcast(true)?;
    for card in cards {
        socket.send_to(&packet(*card), everybody)?;
    }
    Ok(())
}

impl Link {
    /// Calls the PC with these network cards in every network that this device is in. Nobody answers.
    pub async fn wake(&self, cards: &[String]) {
        let cards: Vec<_> = cards.iter().filter_map(|text| card(text)).take(MOST).collect();
        #[cfg(any(test, feature = "pretend"))]
        self.0.woken.lock().unwrap().extend(&cards);
        if cards.is_empty() || !matches!(self.0.net, Net::Public) {
            return;
        }
        let mut places = BTreeSet::new();
        for address in self.endpoint().addr().ip_addrs() {
            if let SocketAddr::V4(address) = address {
                places.insert(*address.ip());
            }
        }
        for _ in 0..TIMES {
            for place in &places {
                // Some of the addresses belong to the router, and nothing can be sent from those here.
                send(*place, (Ipv4Addr::BROADCAST, PORT).into(), &cards).ok();
            }
            sleep(APART).await;
        }
    }

    /// Asks another device of the person to do the same where it is. False if it did not.
    pub async fn ask_to_wake(&self, id: &str, cards: &[String]) -> bool {
        let Some(id) = parse_id(id) else { return false };
        let ask = async {
            let connection = self.dial(id, WAKE).await.ok()?;
            let mut stream = connection.open_uni().await.ok()?;
            let text = cards.iter().take(MOST).cloned().collect::<Vec<_>>().join(",");
            stream.write_all(text.as_bytes()).await.ok()?;
            stream.finish().ok()?;
            let ConnectionError::ApplicationClosed(close) = connection.closed().await else { return None };
            Some(close.error_code == VarInt::from_u32(End::Closed.code()) && close.reason == ANSWER)
        };
        timeout(2 * LISTEN, ask).await.ok().flatten().unwrap_or(false)
    }

    /// The network cards that this device was asked to wake, or wanted to wake itself.
    #[cfg(any(test, feature = "pretend"))]
    pub fn woken(&self) -> Vec<Card> {
        self.0.woken.lock().unwrap().clone()
    }
}

impl Knock {
    /// The device does not want to connect. It asks this one to wake another PC, see [`Link::ask_to_wake`].
    pub fn asks_to_wake(&self) -> bool {
        self.connection.alpn() == WAKE
    }

    /// The network cards of that PC.
    pub async fn cards(&self) -> Option<Vec<String>> {
        let read = async {
            let mut stream = self.connection.accept_uni().await.ok()?;
            let text = stream.read_to_end(MOST * (DIGITS + 1)).await.ok()?;
            Some(String::from_utf8(text).ok()?.split(',').map(str::to_string).collect())
        };
        timeout(LISTEN, read).await.ok()?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_number_of_one_card_counts() {
        assert_eq!(card("a0B1c2d3e4f5"), Some([0xa0, 0xb1, 0xc2, 0xd3, 0xe4, 0xf5]));
        for wrong in ["", "a0b1c2d3e4f", "a0b1c2d3e4f5a", "a0:b1:c2:d3:", "+0b1c2d3e4f5", "000000000000", "ffffffffffff", "ä0b1c2d3e4f"] {
            assert_eq!(card(wrong), None, "{wrong:?}");
        }
    }

    #[test]
    fn the_packet_is_what_a_card_listens_for() {
        let listener = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        send(Ipv4Addr::LOCALHOST, listener.local_addr().unwrap(), &[[2, 3, 4, 5, 6, 7], [8; 6]]).unwrap();
        let mut heard = [0; 200];
        assert_eq!(listener.recv(&mut heard).unwrap(), 102);
        assert_eq!(heard[..6], [0xff; 6]);
        assert!(heard[6..102].chunks(6).all(|part| part == [2, 3, 4, 5, 6, 7]));
        assert_eq!(listener.recv(&mut heard).unwrap(), 102);
        assert_eq!(heard[6..12], [8; 6]);
    }
}
