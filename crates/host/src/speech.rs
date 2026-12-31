//! Turns what the person at a viewer says into text and sends that back. Neither the sound nor the text is kept, and the
//! log only says how long it took.

use crate::desk::{Desk, Heard};
use crate::Log;
use nodedesk_link::Reader;
use nodedesk_wire::{parse, SoundPacket, SpeechHead, ToViewer, SPEECH_RATE};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::time::{sleep_until, Instant};

/// The last words have to come within this time.
const LAST: Duration = Duration::from_secs(20);

/// Takes the streams of the viewer. Only the newest one counts.
pub async fn listen(desk: Arc<dyn Desk>, log: Log, mut streams: UnboundedReceiver<Reader>, say: UnboundedSender<ToViewer>) {
    let mut next = streams.recv().await;
    while let Some(stream) = next {
        let newer = tokio::select! {
            newer = streams.recv() => Some(newer),
            () = understand(&desk, &log, stream, &say) => None,
        };
        next = match newer {
            Some(newer) => newer,
            None => streams.recv().await,
        };
    }
}

async fn understand(desk: &Arc<dyn Desk>, log: &Log, mut stream: Reader, say: &UnboundedSender<ToViewer>) {
    let Some(SpeechHead { turn, language }) = stream.next().await.ok().and_then(|record| parse(&record)) else { return };
    let tell = |text: String, sure, end| drop(say.send(ToViewer::Speech { turn, text, sure, end }));
    let (told, mut heard) = unbounded_channel();
    let begun = tokio::task::spawn_blocking({
        let desk = desk.clone();
        move || {
            // The name goes to another program, so it has to be one of ours.
            let known = desk.languages().into_iter().find(|known| *known == language).ok_or("This PC does not know the language")?;
            desk.scribe(&known, Box::new(move |news| drop(told.send(news))))
        }
    });
    let mut scribe = match begun.await.unwrap_or_else(|_| Err("Something crashed".into())) {
        Ok(scribe) => scribe,
        Err(error) => {
            log.say(&format!("Speech is not turned into text: {error}"));
            return tell(String::new(), false, true);
        }
    };
    // Set when the person has stopped speaking.
    let mut last: Option<Instant> = None;
    let mut samples = 0;
    loop {
        tokio::select! {
            record = stream.next(), if last.is_none() => {
                // Half a second. Nobody waits so long before sending something.
                let packet = record.ok().and_then(|record| SoundPacket::from_body(&record));
                match packet.filter(|packet| packet.data.len() <= SPEECH_RATE as usize) {
                    Some(packet) => {
                        samples += packet.data.len() / 2;
                        scribe.hear(&packet.samples());
                    }
                    None => {
                        scribe.finish();
                        last = Some(Instant::now());
                    }
                }
            }
            news = heard.recv() => match news {
                Some(Heard::Ready) => tell(String::new(), false, false),
                Some(Heard::Perhaps(text)) => tell(text, false, false),
                Some(Heard::Sure(text)) => tell(text, true, false),
                Some(Heard::End(None)) if last.is_some() => {
                    let took = last.map(|last| last.elapsed().as_millis()).unwrap_or_default();
                    log.say(&format!("{} s of speech were turned into text, the last words after {took} ms", samples / SPEECH_RATE as usize));
                    return tell(String::new(), false, true);
                }
                Some(Heard::End(why)) => {
                    log.say(&format!("Speech is not turned into text any more: {}", why.as_deref().unwrap_or("it ended")));
                    return tell(String::new(), false, true);
                }
                None => return tell(String::new(), false, true),
            },
            () = sleep_until(last.unwrap_or_else(Instant::now) + LAST), if last.is_some() => {
                log.say("The last words of the speech took too long");
                return tell(String::new(), false, true);
            }
        }
    }
}
