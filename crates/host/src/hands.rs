//! The threads for pointer, keyboard, clipboard and sound.

use crate::delay::Delay;
use crate::desk::{Dark, Desk, Fetch, Fit, Quiet, Refused, Sound, Wish};
use crate::Log;
use nodedesk_wire::{Entry, Input, SoundFormat, SoundPacket, ToViewer};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{Sender, UnboundedSender};
use tokio::sync::oneshot;

pub enum Touch {
    /// The next input of the person arrived at this time, and they wait for what it does.
    Came(Instant),
    /// From the person who watches.
    Input(Input),
    /// From the helper.
    Help(Input),
    Display(u32),
    Paste(String),
    /// A picture that was copied at the viewer, as PNG. The answer says whether it can be pasted now.
    Picture(Vec<u8>, oneshot::Sender<bool>),
    /// These were copied at the viewer and can be pasted now, or something else was if there are none.
    Files(Vec<Entry>, Fetch),
    /// Whether the screens of the PC should be black.
    Dark(bool),
    /// The screen takes the shape of the viewer, or gets its own one back.
    Fit(Option<(Wish, bool)>),
    /// Whether [`Touch::Clicked`] is going to come.
    Fields(bool),
    /// The input just before was a click of the person, at this time of their viewer. They want to hear if it went
    /// into a field for text.
    Clicked(u32),
    /// Everything before this is done.
    Done(oneshot::Sender<()>),
}

/// When more than this waits, of several moves in a row only the last one is made. Otherwise a program that
/// makes Windows slow would leave the pointer further and further behind the finger.
const MANY: usize = 100;

impl Touch {
    fn is_move(&self) -> bool {
        matches!(self, Touch::Input(Input::Move { .. }))
    }
}

/// Runs until the session is `over`, then lets go of every key. What still
/// waits at that moment is dropped: a device that was just removed must not
/// go on typing. `copied` hears which files and which picture were copied, and nothing at all when the person does not
/// share that any more.
#[allow(clippy::too_many_arguments)]
pub fn hands(
    desk: Arc<dyn Desk>,
    display: u32,
    browser: bool,
    touches: Receiver<Touch>,
    say: UnboundedSender<ToViewer>,
    log: &Log,
    delay: &Delay,
    copied: impl Fn(Option<Vec<PathBuf>>, Option<Vec<u8>>),
    over: impl Fn() -> bool,
) {
    let mut hands = desk.hands(display);
    let mut looked = Instant::now();
    let mut waiting = VecDeque::new();
    let mut came = None;
    let mut shared = true;
    let mut dark: Option<Box<dyn Dark>> = None;
    let mut fit: Option<Box<dyn Fit>> = None;
    let mut wanted: Option<(Wish, bool)> = None;
    let mut display = display;
    let mut promise: Option<Box<dyn Send>> = None;
    while !over() {
        waiting.extend(touches.try_iter());
        let next = match waiting.pop_front() {
            Some(touch) => Ok(touch),
            None => touches.recv_timeout(Duration::from_millis(10)),
        };
        // Like the helper, a browser does not get to programs that run as administrator.
        hands.person_acts(!browser && !matches!(next, Ok(Touch::Help(_))));
        // It does not get to the lock screen either.
        let next = match next {
            Ok(Touch::Input(_) | Touch::Paste(_)) if browser && desk.locked() => Ok(Touch::Input(Input::Release)),
            next => next,
        };
        let measured = if matches!(next, Ok(Touch::Input(_))) { came.take() } else { None };
        match next {
            Ok(touch) if waiting.len() > MANY && touch.is_move() && waiting[0].is_move() => {}
            Ok(Touch::Input(Input::Text { text }) | Touch::Help(Input::Text { text })) => hands.write(&text, &|| !over()),
            Ok(Touch::Input(input) | Touch::Help(input)) => hands.apply(&input),
            Ok(Touch::Came(at)) => came = Some(at),
            Ok(Touch::Display(id)) => {
                hands.show(id);
                // The screen that the person looks at now is the one that has to fit.
                let other = std::mem::replace(&mut display, id) != id;
                if other && (fit.is_some() || wanted.as_ref().is_some_and(|(_, unseen)| *unseen)) {
                    fit.take().into_iter().for_each(|old| old.end());
                    fit = shape(&*desk, id, None, wanted.as_ref(), &say, log);
                }
            }
            Ok(Touch::Paste(text)) if desk.shares() => hands.paste(&text),
            Ok(Touch::Picture(png, done)) if desk.shares() => {
                hands.paste_picture(png, Box::new(|there| _ = done.send(there)));
            }
            Ok(Touch::Files(files, fetch)) if desk.shares() => {
                // The old one would take the new one off the clipboard.
                drop(promise.take());
                promise = if files.is_empty() { None } else { desk.promise(files, fetch) };
            }
            Ok(Touch::Paste(_) | Touch::Picture(..) | Touch::Files(..)) => {}
            Ok(Touch::Dark(on)) => {
                dark = if on { dark.or_else(|| desk.dark()) } else { None };
                say.send(ToViewer::Dark { on: dark.is_some() }).ok();
            }
            Ok(Touch::Fit(wish)) => {
                wanted = wish;
                fit = shape(&*desk, display, fit.take(), wanted.as_ref(), &say, log);
            }
            Ok(Touch::Fields(on)) => hands.fields(on),
            Ok(Touch::Clicked(at)) => hands.clicked(at),
            Ok(Touch::Done(done)) => drop(done.send(())),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if let Some(came) = measured {
            delay.handed(came, Instant::now(), nodedesk_screen::now());
        }
        if looked.elapsed() >= Duration::from_millis(10) {
            looked = Instant::now();
            if dark.take_if(|dark| !dark.holds()).is_some() {
                say.send(ToViewer::Dark { on: false }).ok();
            }
            let shares = desk.shares();
            if shares != std::mem::replace(&mut shared, shares) {
                say.send(ToViewer::Share { on: shares }).ok();
                // Takes back what was offered before.
                copied(None, None);
                promise = None;
            }
            for news in hands.look() {
                if shares || !matches!(news, ToViewer::Clipboard { .. }) {
                    say.send(news).ok();
                }
            }
            if let Some(paths) = hands.copied() {
                let picture = hands.picture();
                if shares {
                    copied(Some(paths), picture);
                }
            }
            for line in hands.lines() {
                log.say(line);
            }
        }
    }
    hands.release();
}

/// Gives the screen the wanted shape, and tells the viewer how it is now.
fn shape(
    desk: &dyn Desk,
    display: u32,
    fit: Option<Box<dyn Fit>>,
    wish: Option<&(Wish, bool)>,
    say: &UnboundedSender<ToViewer>,
    log: &Log,
) -> Option<Box<dyn Fit>> {
    let off = |taken| drop(say.send(ToViewer::Fit { on: false, taken, size: None, scale: 0, sizes: vec![], scales: vec![] }));
    // The person at the PC sees a real screen.
    let Some((wish, _)) = wish.filter(|(_, unseen)| !unseen || desk.unseen(display)) else {
        fit.into_iter().for_each(|fit| fit.end());
        off(false);
        return None;
    };
    desk.learn(display, wish);
    let done = match fit {
        Some(fit) => match fit.change(wish) {
            Ok(shape) => Ok((fit, shape)),
            Err(why) => {
                fit.end();
                Err(why)
            }
        },
        None => desk.fit(display, wish),
    };
    match done {
        Ok((fit, now)) => {
            log.say(&format!("Screen {display} fits the viewer: {}x{} at {} %", now.size.0, now.size.1, now.scale));
            let (size, scale, sizes, scales) = (Some(now.size), now.scale, now.sizes, now.scales);
            say.send(ToViewer::Fit { on: true, taken: false, size, scale, sizes, scales }).ok();
            Some(fit)
        }
        Err(why) => {
            if let Refused::Not(why) = why {
                log.say(&format!("Screen {display} cannot fit the viewer: {why}"));
            }
            off(why == Refused::Taken);
            None
        }
    }
}

#[derive(Debug)]
pub enum Noise {
    /// Everything after this has this format.
    Format(SoundFormat),
    Packet(SoundPacket),
}

const AWHILE: Duration = Duration::from_secs(2);

/// How the viewer wants to hear the PC.
#[derive(Debug, Clone, Copy, Default)]
pub struct Hearing {
    pub on: bool,
    /// The PC itself plays nothing aloud, whether the viewer hears it or not. Somebody may be in the room.
    pub quiet: bool,
}

/// Runs until the sender of `switch` is dropped. Sound starts and stops with its values.
pub fn sound(desk: Arc<dyn Desk>, log: Log, switch: Receiver<Hearing>, out: Sender<Noise>) {
    let mut on = false;
    let mut silence: Option<Box<dyn Quiet>> = None;
    let mut source: Option<Box<dyn Sound>> = None;
    let mut opened = Instant::now();
    let mut pause = Duration::ZERO;
    let (mut complained, mut loud) = (false, false);
    loop {
        // Without a source there is nothing to do but wait for the next try.
        let wait = match (&source, on) {
            // Somebody may plug in headphones or take them off.
            (_, false) if silence.is_some() => AWHILE,
            (_, false) => Duration::from_secs(3600),
            (None, true) => pause,
            (Some(_), true) => Duration::ZERO,
        };
        let mut fresh = false;
        match switch.recv_timeout(wait) {
            Ok(wanted) => {
                on = wanted.on;
                if silence.is_some() != wanted.quiet {
                    silence = wanted.quiet.then(|| desk.quiet());
                    fresh = true;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if !on {
            source = None;
        }
        // A source that works says so when the PC plays on another device.
        if let Some(Err(error)) = silence.as_ref().filter(|_| fresh || source.is_none()).map(|silence| silence.look()) {
            if !std::mem::replace(&mut loud, true) {
                log.say(&error);
            }
        }
        if !on {
            continue;
        }
        let playing = match source.take() {
            Some(playing) => Ok(playing),
            None => {
                opened = Instant::now();
                desk.sound().inspect(|new| {
                    out.blocking_send(Noise::Format(new.format())).ok();
                })
            }
        };
        let packet = playing.and_then(|mut playing| {
            let packet = playing.next(Duration::from_millis(100))?;
            source = Some(playing);
            Ok(packet)
        });
        match packet {
            Ok(Some(packet)) => {
                if out.blocking_send(Noise::Packet(packet)).is_err() {
                    return;
                }
            }
            Ok(None) => {}
            Err(error) => {
                // The sound went to another loudspeaker, for example. Where there is none, asking often is useless.
                pause = if opened.elapsed() > AWHILE { Duration::ZERO } else { AWHILE };
                if !std::mem::replace(&mut complained, true) {
                    log.say(&format!("Sound stopped: {error}"));
                }
            }
        }
    }
}
