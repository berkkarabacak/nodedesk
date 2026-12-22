//! A single encrypted session inside the selected Tailscale connection.
//! The request mask is part of the handshake transcript. No clipboard or
//! microphone content is exchanged before the encrypted approval.
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc;
use tokio::time::{interval, timeout, MissedTickBehavior};

pub(super) const TEXT_LIMIT: usize = 60 * 1024;
pub(super) const PCM_BYTES: usize = 640; // 20 ms of signed 16-bit mono at 16 kHz
const MAX_CIPHER: usize = TEXT_LIMIT + 1 + 16;
const PATTERN: &str = "Noise_NN_25519_ChaChaPoly_BLAKE2s";
const FAILED: &str = "Sharing connection closed. Start a new session to reconnect.";
const INVALID: &str = "Invalid sharing message. Sharing stopped.";
const APPROVAL: &[u8] = b"approve/1";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) struct Features {
    pub clipboard: bool,
    pub microphone: bool,
}

impl Features {
    fn mask(self) -> u8 {
        u8::from(self.clipboard) | (u8::from(self.microphone) << 1)
    }

    fn from_mask(mask: u8) -> Result<Self, String> {
        if !(1..=3).contains(&mask) { return Err(INVALID.into()); }
        Ok(Self { clipboard: mask & 1 != 0, microphone: mask & 2 != 0 })
    }
}

// Intentionally no Debug/Serialize. Only the two session workers see this data.
pub(super) enum Data {
    Text(String),
    Voice(Vec<u8>),
}

fn parse(buf: &[u8], allowed: Features, receiver_is_controller: bool) -> Result<Option<Data>, String> {
    match buf {
        [0] => Ok(None),
        [1, text @ ..] if allowed.clipboard && (1..=TEXT_LIMIT).contains(&text.len())
            && !text.contains(&0) => {
            let text = std::str::from_utf8(text).map_err(|_| INVALID)?;
            Ok(Some(Data::Text(text.to_owned())))
        }
        [2, pcm @ ..] if allowed.microphone && !receiver_is_controller && pcm.len() == PCM_BYTES => {
            Ok(Some(Data::Voice(pcm.to_vec())))
        }
        _ => Err(INVALID.into()),
    }
}

async fn read_frame(reader: &mut (impl AsyncRead + Unpin), limit: usize) -> Result<Vec<u8>, String> {
    let len = reader.read_u16().await.map_err(|_| FAILED)? as usize;
    if len == 0 || len > limit { return Err(INVALID.into()); }
    let mut buffer = vec![0; len];
    reader.read_exact(&mut buffer).await.map_err(|_| FAILED)?;
    Ok(buffer)
}

async fn send_frame(writer: &mut (impl AsyncWrite + Unpin), bytes: &[u8]) -> Result<(), String> {
    let len = u16::try_from(bytes.len()).map_err(|_| INVALID)?;
    timeout(Duration::from_secs(3), async {
        writer.write_u16(len).await?;
        writer.write_all(bytes).await?;
        writer.flush().await
    }).await.map_err(|_| FAILED)?.map_err(|_| FAILED.into())
}

pub(super) struct Channel {
    transport: snow::TransportState,
    pub features: Features,
    pub code: String,
    controller: bool,
}

impl Channel {
    pub async fn negotiate<S: AsyncRead + AsyncWrite + Unpin>(
        io: &mut S, offer: Option<Features>,
    ) -> Result<Self, String> {
        let builder = snow::Builder::new(PATTERN.parse().map_err(|_| INVALID)?)
            .prologue(b"NodeDesk/personal-sharing/v1").map_err(|_| INVALID)?;
        let mut handshake = if offer.is_some() {
            builder.build_initiator()
        } else {
            builder.build_responder()
        }.map_err(|_| INVALID)?;
        let mut tmp = [0; 256];
        let features = if let Some(features) = offer {
            let request = [features.mask()];
            Features::from_mask(request[0])?;
            let n = handshake.write_message(&request, &mut tmp).map_err(|_| INVALID)?;
            send_frame(io, &tmp[..n]).await?;
            let reply = read_frame(io, 256).await?;
            if handshake.read_message(&reply, &mut tmp).map_err(|_| INVALID)? != 0 {
                return Err(INVALID.into());
            }
            features
        } else {
            let request = read_frame(io, 256).await?;
            if handshake.read_message(&request, &mut tmp).map_err(|_| INVALID)? != 1 {
                return Err(INVALID.into());
            }
            let features = Features::from_mask(tmp[0])?;
            let n = handshake.write_message(&[], &mut tmp).map_err(|_| INVALID)?;
            send_frame(io, &tmp[..n]).await?;
            features
        };
        let hash = handshake.get_handshake_hash();
        let number = u32::from_be_bytes([hash[0],hash[1],hash[2],hash[3]]) % 1_000_000;
        Ok(Self {
            transport: handshake.into_transport_mode().map_err(|_| INVALID)?,
            code: format!("{number:06}"), features, controller: offer.is_some(),
        })
    }

    async fn send(&mut self, writer: &mut (impl AsyncWrite + Unpin), msg: &[u8]) -> Result<(), String> {
        if msg.len() > TEXT_LIMIT + 1 { return Err(INVALID.into()); }
        let mut encrypted = vec![0; msg.len() + 16];
        let n = self.transport.write_message(msg, &mut encrypted).map_err(|_| INVALID)?;
        send_frame(writer, &encrypted[..n]).await
    }

    fn decrypt(&mut self, msg: &[u8]) -> Result<Vec<u8>, String> {
        if !(17..=MAX_CIPHER).contains(&msg.len()) { return Err(INVALID.into()); }
        let mut plain = vec![0; msg.len()];
        let n = self.transport.read_message(msg, &mut plain).map_err(|_| INVALID)?;
        plain.truncate(n);
        Ok(plain)
    }

    // Only the approving host sends the grant. Returning an Active channel
    // is the only way to enter the data pump.
    pub async fn approved<S: AsyncRead + AsyncWrite + Unpin>(
        mut self, io: &mut S,
    ) -> Result<Active, String> {
        if self.controller {
            let record = read_frame(io, 64).await?;
            if self.decrypt(&record)? != APPROVAL { return Err(INVALID.into()); }
        } else {
            self.send(io, APPROVAL).await?;
        }
        Ok(Active(self))
    }
}

pub(super) struct Active(Channel);

impl Active {
    pub async fn pump<S: AsyncRead + AsyncWrite + Unpin>(
        self, io: S, mut outgoing: mpsc::Receiver<Data>, incoming: mpsc::Sender<Data>,
    ) -> Result<(), String> {
        let mut channel = self.0;
        let (mut reader, mut writer) = tokio::io::split(io);
        let mut pulse = interval(Duration::from_secs(2));
        pulse.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            // Keep the entire length-prefixed read alive across sends. Cancelling
            // read_exact on an outgoing microphone packet would corrupt framing.
            let record = timeout(Duration::from_secs(9), read_frame(&mut reader, MAX_CIPHER));
            tokio::pin!(record);
            let encrypted = loop {
                tokio::select! {
                    result = &mut record => break result.map_err(|_| FAILED)??,
                    _ = pulse.tick() => channel.send(&mut writer, &[0]).await?,
                    packet = outgoing.recv() => {
                        let mut buf = Vec::new();
                        match packet.ok_or(FAILED)? {
                            Data::Text(t) if channel.features.clipboard => {
                                buf.push(1);
                                buf.extend_from_slice(t.as_bytes());
                            }
                            Data::Voice(pcm) if channel.features.microphone && channel.controller && pcm.len() == PCM_BYTES => {
                                buf.push(2);
                                buf.extend_from_slice(&pcm);
                            }
                            _ => return Err(INVALID.into()),
                        }
                        channel.send(&mut writer, &buf).await?;
                    }
                }
            };
            let plain = channel.decrypt(&encrypted)?;
            if let Some(data) = parse(&plain, channel.features, channel.controller)? {
                match incoming.try_send(data) {
                    Ok(()) | Err(mpsc::error::TrySendError::Full(Data::Voice(_))) => {}
                    Err(_) => return Err("The receiving device is unavailable or too slow.".into()),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const BOTH: Features = Features { clipboard:true, microphone:true };

    #[test]
    fn rejects_wrong_direction_unrequested_content_and_invalid_text() {
        let mic = vec![2; PCM_BYTES+1];
        assert!(parse(&mic, BOTH, true).is_err());
        assert!(parse(&mic, Features::from_mask(1).unwrap(), false).is_err());
        assert!(parse(&[1, 65], Features::from_mask(2).unwrap(), false).is_err());
        for v in [vec![], vec![1], vec![1,255], vec![1,0], vec![1; TEXT_LIMIT+2], vec![2; 2], vec![9]] {
            assert!(parse(&v,BOTH,false).is_err());
        }
        assert!(Features::from_mask(0).is_err());
        assert!(Features::from_mask(4).is_err());
    }

    #[tokio::test]
    async fn encrypted_duplex_text_and_one_way_pcm_require_approval() {
        let (mut a, mut b) = tokio::io::duplex(1024);
        let (first, second) = tokio::join!(Channel::negotiate(&mut a,Some(BOTH)),Channel::negotiate(&mut b,None));
        let (first,second)=(first.unwrap(),second.unwrap());
        assert_eq!(first.code,second.code);
        assert_eq!(first.code.len(),6);
        assert_eq!(second.features,BOTH);
        let mut waiting=Box::pin(first.approved(&mut a));
        assert!(timeout(Duration::from_millis(40),waiting.as_mut()).await.is_err());
        let host=second.approved(&mut b).await.unwrap();
        let client=waiting.await.unwrap();
        let (atx,arx)=mpsc::channel(10);
        let (btx,brx)=mpsc::channel(10);
        let (ao,mut ai)=mpsc::channel(10);
        let (bo,mut bi)=mpsc::channel(10);
        let one=tokio::spawn(client.pump(a,arx,ao));
        let two=tokio::spawn(host.pump(b,brx,bo));
        let sample="İstanbul ✓ 東京".to_owned();
        let big="x".repeat(TEXT_LIMIT);
        let pcm=vec![42;PCM_BYTES];
        atx.send(Data::Text(big.clone())).await.unwrap();
        atx.send(Data::Voice(pcm.clone())).await.unwrap();
        btx.send(Data::Text(sample.clone())).await.unwrap();
        timeout(Duration::from_secs(5), async {
            assert!(matches!(bi.recv().await, Some(Data::Text(t)) if t==big));
            assert!(matches!(ai.recv().await, Some(Data::Text(t)) if t==sample));
            assert!(matches!(bi.recv().await, Some(Data::Voice(p)) if p==pcm));
            for i in 0..50_u8 {
                let frame = vec![i; PCM_BYTES];
                atx.send(Data::Voice(frame.clone())).await.unwrap();
                if i % 10 == 0 {
                    btx.send(Data::Text(sample.clone())).await.unwrap();
                    assert!(matches!(ai.recv().await, Some(Data::Text(t)) if t==sample));
                }
                assert!(matches!(bi.recv().await, Some(Data::Voice(p)) if p==frame));
            }
            drop(atx);
            assert!(one.await.unwrap().is_err());
            assert!(two.await.unwrap().is_err());
        }).await.unwrap();
    }
}
