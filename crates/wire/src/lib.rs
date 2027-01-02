//! What a NodeDesk viewer (phone or PC) and a NodeDesk host (PC) say to each
//! other, and small things both need. No network and no screen, so everything
//! here is tested on any computer.
//!
//! One connection carries:
//! - one two-way stream of [`ToHost`] and [`ToViewer`] messages, each written
//!   by [`frame`]: a 32-bit big-endian length, then JSON;
//! - a one-way stream of [`Picture`]s, host to viewer. Its first byte is
//!   [`PICTURES`];
//! - a one-way stream of [`SoundPacket`]s, host to viewer. Its first byte is
//!   [`SOUND`] and its first record a [`SoundFormat`] written by [`frame`]. A
//!   new format starts a new stream;
//! - one-way streams of files in both directions, if both sides can do that.
//!   The first byte is [`FILES`] and the first record a [`FileHead`] written by
//!   [`frame`]. After it come the bytes of the file and nothing else;
//! - a one-way stream with what the person at the viewer says, viewer to host, as
//!   long as their microphone is on and only if the PC has said that it can use
//!   that. The first byte is [`VOICE`] and the first record a [`SoundFormat`]
//!   with one channel and without a config. Then come [`SoundPacket`]s of plain
//!   samples, signed, with 16 bits, the low byte first. There may be holes of
//!   any length between them;
//! - a one-way stream with speech that the PC turns into text, viewer to host, if
//!   the PC knows the language. The first byte is [`SPEECH`] and the first record a
//!   [`SpeechHead`]. Then come [`SoundPacket`]s as for the voice, but without holes.
//!   The end of the stream is the end of the speech. The answers are
//!   [`ToViewer::Speech`];
//! - one-way streams that hold nothing but their first byte, [`MARK`]. The
//!   viewer sees from them whether its voice gets through. Every version reads
//!   past kinds of streams that it does not know.
//!
//! Files can also have a connection of their own, without a screen. [`post`] has
//! what is said there.

pub mod files;
pub mod ground;
pub mod h264;
pub mod look;
pub mod mend;
pub mod pacer;
pub mod post;
pub mod store;
pub mod window;

use serde::{de::DeserializeOwned, Deserialize, Deserializer, Serialize};
use std::time::Duration;

/// Raise this only when an old and a new version can no longer talk.
pub const VERSION: u32 = 1;
/// The largest control message. Clipboard text has at most [`MAX_CLIPBOARD`]
/// bytes, and JSON may need six for one of them.
pub const MAX_MESSAGE: usize = 2 << 20;
/// The largest single picture. A 4K key picture stays far below this.
pub const MAX_PICTURE: usize = 8 << 20;
pub const MAX_CLIPBOARD: usize = 256 << 10;
/// First byte of the one-way picture stream.
pub const PICTURES: u8 = 1;
/// First byte of the one-way sound stream.
pub const SOUND: u8 = 2;
/// First byte of the one-way stream of a file.
pub const FILES: u8 = 3;
/// First byte of the one-way stream with the voice of the person at the viewer.
pub const VOICE: u8 = 4;
/// The only byte of a one-way stream that goes behind more urgent ones, to see when they have arrived.
pub const MARK: u8 = 5;
/// First byte of the one-way stream of a picture that somebody copied. It goes like a file, in either direction.
pub const COPIED: u8 = 6;
/// First byte of the one-way stream of a file that somebody pastes, in either direction, see [`Paste`].
pub const PASTED: u8 = 7;
/// First byte of the one-way stream with speech that the PC turns into text, see [`SpeechHead`].
pub const SPEECH: u8 = 8;
/// So many files and folders can be pasted at once. For more there is the other way, see [`post`].
pub const MAX_PASTED: usize = 2000;
/// The largest copied picture, in bytes of PNG.
pub const MAX_COPIED: usize = 24 << 20;
/// The largest copied picture, in pixels. Unpacked it needs four bytes for each.
pub const MAX_COPIED_PIXELS: u32 = 40_000_000;
/// Whoever sends a copied picture gives it a number from here on. The numbers of files never get this far.
pub const FIRST_COPIED: u32 = 1 << 31;
/// So many files are offered or sent at a time.
pub const MAX_FILES: usize = 500;
/// The largest text for the helper and from it, in bytes.
pub const MAX_LINE: usize = 16 << 10;

/// Viewer to host.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ToHost {
    /// Always first. The size is the largest picture this viewer can use. A
    /// phone gives its longer edge twice, so that zooming in stays sharp.
    Hello {
        version: u32,
        name: String,
        platform: String,
        width: u32,
        height: u32,
        fps: u32,
        sound: bool,
        /// The viewer comes back by itself after a lost connection. Nobody asked for it just now.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        again: bool,
        /// The viewer can send and save files.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        files: bool,
        /// These three say from the start what [`ToHost::Quality`], [`ToHost::Display`] and [`ToHost::Pause`] say
        /// later, so that the PC opens the right screen at once. An older PC does not know them, so a viewer sends
        /// those messages too. What a newer viewer means by an unknown value is not worth refusing it.
        #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Quality::is_auto")]
        quality: Quality,
        #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
        display: Option<u32>,
        #[serde(default, deserialize_with = "lenient", skip_serializing_if = "std::ops::Not::not")]
        paused: bool,
        /// The viewer takes pictures that were copied on the PC, see [`COPIED`].
        #[serde(default, deserialize_with = "lenient", skip_serializing_if = "std::ops::Not::not")]
        copied: bool,
        /// Files that were copied on the PC can be pasted here, see [`Paste`].
        #[serde(default, deserialize_with = "lenient", skip_serializing_if = "std::ops::Not::not")]
        pastes: bool,
        /// The viewer knows patches for lost packets, see [`mend`].
        #[serde(default, deserialize_with = "lenient", skip_serializing_if = "std::ops::Not::not")]
        mends: bool,
        /// What [`ToHost::Fit`] says later, so that the first picture has the right shape at once. A PC that knows this
        /// also knows `unseen`.
        #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
        fit: Option<Room>,
    },
    /// This picture and every earlier one has been shown or dropped. The host
    /// waits for this, so a viewer answers every picture it receives. It also
    /// repeats its last answer once a second, see [`ToViewer::Alive`]. `bytes`
    /// and `micros` are the [`Pace`] of the pictures since the answer before.
    Ack {
        id: u32,
        #[serde(default, skip_serializing_if = "is_zero")]
        bytes: u32,
        #[serde(default, skip_serializing_if = "is_zero")]
        micros: u32,
    },
    /// The viewer cannot continue without a key picture. It no longer answers
    /// the pictures from before.
    NeedKey,
    Size { width: u32, height: u32 },
    /// Show another screen of the host. The ids come from [`ToViewer::Welcome`].
    Display { id: u32 },
    /// The app is in the background: keep the connection, stop the pictures.
    Pause { on: bool },
    Sound { on: bool },
    /// The loudspeakers of the PC stay silent as long as this viewer is connected. It hears the sound all the same.
    Quiet { on: bool },
    /// The person wants to see which loudspeakers and microphones the PC has and how loud they are. Until `on` is false,
    /// the PC answers with [`ToViewer::Devices`] and [`ToViewer::Levels`]. Its microphone is open that long, but nothing
    /// of what it hears goes over.
    Check { on: bool },
    /// All programs on the PC use this one of [`ToViewer::Devices`] from now on.
    Choose { kind: SoundKind, id: String },
    /// The PC plays two short tones, so that the person hears whether its sound arrives.
    Chime,
    /// The screens of the PC are black while this viewer is connected, and it sees the picture as always. The PC answers
    /// with [`ToViewer::Dark`].
    Dark { on: bool },
    /// The screen of the PC takes the shape of this viewer for as long as it is connected. The PC answers with
    /// [`ToViewer::Fit`], and puts everything back afterwards. Sent again when the viewer is turned or folded.
    Fit {
        on: bool,
        /// The room that the viewer has for the picture, in its own pixels, and how many of them there are in an inch.
        #[serde(default, skip_serializing_if = "is_zero")]
        width: u32,
        #[serde(default, skip_serializing_if = "is_zero")]
        height: u32,
        #[serde(default, skip_serializing_if = "is_zero")]
        dots: u32,
        /// One of [`ToViewer::Fit`]'s `sizes` and `scales`, if the person chose it. Without them the PC chooses.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        size: Option<(u32, u32)>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scale: Option<u32>,
        /// Only while the screen is the virtual one, so that nobody at the PC sees it change. The PC keeps the wish and
        /// follows when that begins or ends.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        unseen: bool,
    },
    Quality { level: Quality },
    Input {
        event: Input,
        /// When it happened, in milliseconds on the viewer's clock. The PC drops clicks that come much too
        /// late. The viewer library fills this in.
        #[serde(default, skip_serializing_if = "is_zero")]
        at: u32,
    },
    Clipboard { text: String },
    /// Send this file of [`ToViewer::Files`]. `id` is the number that it gets on its way.
    Fetch { offer: u32, file: u32, id: u32 },
    /// About a file that the PC sends.
    File { id: u32, news: News },
    /// For the helper on the PC, see [`ToViewer::Helper`].
    Helper { order: Order },
    /// The viewer wants to hear about fields for text, see [`ToViewer::Field`]. Off until it says so.
    Fields { on: bool },
    /// About files that were copied on one side and are pasted on the other.
    Paste { what: Paste },
    /// The network that the viewer is in, soon after the beginning and when it changes.
    Ground { ground: ground::Ground },
    /// The PC gets a virtual microphone, if it has said that it can. It answers with [`ToViewer::Cable`].
    Cable,
    /// A browser offers the connection that browsers have for video calls. The PC answers with [`ToViewer::Film`].
    Film { offer: String },
    /// That connection works, and the browser says everything after this over it. The PC answers with
    /// [`ToViewer::Direct`]. Long messages still come this way.
    Direct,
    /// Sent by a newer version. Ignore it.
    #[serde(other)]
    Unknown,
}

/// Host to viewer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ToViewer {
    /// The answer to [`ToHost::Hello`]. `display` is the one being shown.
    Welcome {
        version: u32,
        name: String,
        displays: Vec<Display>,
        display: u32,
        /// The PC can send and save files.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        files: bool,
        /// Programs on the PC can hear the microphone of the viewer, see [`VOICE`].
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        microphone: bool,
        /// The PC also takes files through a connection of their own, see [`post`].
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        door: bool,
        /// The PC takes pictures that were copied at the viewer, see [`COPIED`].
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        copied: bool,
        /// The PC knows [`ToHost::Quiet`].
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        quiet: bool,
        /// The PC knows [`ToHost::Dark`].
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        dark: bool,
        /// The PC knows [`ToHost::Check`], [`ToHost::Choose`] and [`ToHost::Chime`].
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        check: bool,
        /// The PC knows patches for lost packets, see [`mend`].
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        mends: bool,
        /// The network cards that can wake the PC when it sleeps, twelve hexadecimal digits each. The viewer keeps them.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        wake: Vec<String>,
        /// The PC has no virtual microphone yet and knows [`ToHost::Cable`].
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        cable: bool,
        /// The languages that the PC can turn into text, with two letters each, see [`SPEECH`].
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        speech: Vec<String>,
        /// The PC knows [`look::Look::Marked`].
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        marked: bool,
        /// The PC knows [`ToHost::Fit`].
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        fit: bool,
        /// The PC knows `unseen` in [`ToHost::Fit`].
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        unseen: bool,
        /// The PC knows [`ToHost::Film`].
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        film: bool,
    },
    /// The size of every picture after this one, in pixels.
    Picture { width: u32, height: u32 },
    Displays { displays: Vec<Display>, display: u32 },
    Screen { state: ScreenState },
    /// The person clicked or typed, but there is a program that runs as administrator, and Windows keeps input away
    /// from those. Said at most once every few seconds.
    Admin {
        /// It is in front, and that keeps input away from the whole PC.
        #[serde(default)]
        all: bool,
    },
    /// The pointer on the shown screen, 0 to 65535 in both directions.
    Cursor { x: u16, y: u16, shown: bool },
    /// The pointer's look: `width * height * 4` bytes of straight RGBA in base64.
    CursorShape { width: u32, height: u32, hot_x: u32, hot_y: u32, rgba: String },
    Clipboard { text: String },
    /// Whether the PC has the same clipboard as its viewers. Said at the beginning if it does not, and after every
    /// change. Then nothing that is copied goes over, in neither direction.
    Share { on: bool },
    /// Somebody copied files on the PC. Takes the place of every earlier offer. Empty when something else was
    /// copied since.
    Files {
        offer: u32,
        files: Vec<FileInfo>,
        /// Folders were copied too. They do not work yet.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        folders: bool,
        /// There were more than [`MAX_FILES`].
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        more: bool,
    },
    /// About a file that the viewer sends.
    File { id: u32, news: News },
    /// About files that were copied on one side and are pasted on the other. Only for a viewer that said so.
    Paste { what: Paste },
    /// The PC has a helper: an AI that uses the mouse and the keyboard there, as the person asks it to. Said at the
    /// beginning and after every change. The app is too old on a PC that never says this.
    Helper { state: HelperState },
    /// The next line of the conversation with the helper. At the beginning all lines so far come again.
    HelperLine {
        /// Nothing before this line counts any more.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        first: bool,
        who: Who,
        text: String,
    },
    /// The programs on the PC hear the microphone of the viewer now. Or they do not although the viewer did not
    /// turn it off, because something went wrong. Then the viewer turns it off too.
    Microphone { on: bool },
    /// How far the virtual microphone is that [`ToHost::Cable`] wants. After `ready` the viewer may speak.
    Cable { state: Cable },
    /// What the PC understands of a [`SPEECH`] stream. The first one, without anything, says that it listens.
    Speech {
        /// The number from [`SpeechHead`].
        turn: u32,
        /// It takes the place of the text before that was not sure.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        text: String,
        /// The text will not change any more. The next one goes behind it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        sure: bool,
        /// There will be no more. If the viewer is still speaking, something has gone wrong.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        end: bool,
    },
    /// The loudspeakers and microphones of the PC, at the beginning of [`ToHost::Check`] and after every change.
    Devices {
        #[serde(default)]
        speakers: Vec<SoundDevice>,
        #[serde(default)]
        microphones: Vec<SoundDevice>,
    },
    /// How loud the used ones are at the moment, from 0 to 100. About ten times a second during [`ToHost::Check`].
    Levels { speaker: u8, microphone: u8 },
    /// The screens of the PC are black now, as this viewer wanted. Or they are not, or not any more, although it did not
    /// take its wish back: somebody pressed a key at the PC, or Windows shows its lock or permission screen. Then the wish
    /// is over.
    Dark { on: bool },
    /// The answer to [`ToHost::Fit`]. Without `on` the screen is as always.
    Fit {
        on: bool,
        /// Another device has the screen of the PC in its own shape at the moment.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        taken: bool,
        /// What the screen has now, and how large text and icons are in percent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        size: Option<(u32, u32)>,
        #[serde(default, skip_serializing_if = "is_zero")]
        scale: u32,
        /// What can be chosen, turned the way the viewer is held.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        sizes: Vec<(u32, u32)>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        scales: Vec<u32>,
    },
    /// The last click of the person went into a field for text. Nothing is said about any other click, and never
    /// what the field is called or what is written in it.
    Field {
        /// The `at` of the [`ToHost::Input`] that pressed the left button. If the person has clicked again since,
        /// the viewer library drops this.
        at: u32,
        /// Where the field is, if that is known.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        area: Option<Area>,
    },
    /// Said once a second as long as something comes in from the viewer. When
    /// the viewer hears nothing at all for a few seconds, one of the two
    /// directions is blocked and a new connection is the quickest way out.
    Alive,
    /// The network that the PC is in, soon after the beginning and when it changes.
    Ground { ground: ground::Ground },
    /// The answer to [`ToHost::Film`].
    Film { answer: String },
    /// The PC says everything after this over the other connection, and the pictures come over it as a film.
    Direct,
    #[serde(other)]
    Unknown,
}

/// The same as in [`ToHost::Fit`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Room {
    pub width: u32,
    pub height: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub dots: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<(u32, u32)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unseen: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Display {
    pub id: u32,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
}

/// A part of the shown screen, 0 to 65535 in both directions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Area {
    pub left: u16,
    pub top: u16,
    pub right: u16,
    pub bottom: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    pub name: String,
    pub size: u64,
}

/// Comes before the bytes of a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileHead {
    /// The viewer chooses it, for both directions.
    pub id: u32,
    pub name: String,
    pub size: u64,
}

/// Files that were copied on one side and are pasted on the other. Both sides say the same things. Only names go over
/// before somebody pastes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "p", rename_all = "camelCase")]
pub enum Paste {
    /// This was copied here. Takes the place of the offer before, and is empty if something else was copied since.
    Offer { offer: u32, files: Vec<Entry> },
    /// Send this file of an offer. `id` is the number that it gets on its way.
    Fetch { offer: u32, file: u32, id: u32 },
    /// About a file that the other side sends.
    File { id: u32, news: News },
    /// A file that the other side wants does not come, or not all of it.
    Not { id: u32, why: Trouble },
    /// Sent by a newer version. Ignore it.
    #[serde(other)]
    Unknown,
}

/// One file or folder of a [`Paste::Offer`]. A folder comes before what is in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// With the folders that were copied with it, and `/` between them.
    pub name: String,
    #[serde(default, skip_serializing_if = "none")]
    pub size: u64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub folder: bool,
}

fn none(size: &u64) -> bool {
    *size == 0
}

/// What the two sides say about a file on its way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "n", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum News {
    /// So many bytes are written over there. The sender waits for this.
    /// `held` is how many milliseconds this answer waited at the receiver, which says nothing about the network.
    Got {
        bytes: u64,
        #[serde(default)]
        held: u32,
    },
    /// The whole file is there.
    Done,
    /// It ends here, on either side.
    Failed { why: Trouble },
    #[serde(other)]
    Unknown,
}

/// Why a file did not arrive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Trouble {
    /// The person did not want it any more.
    Cancelled,
    /// The disk is full where it should go.
    Full,
    /// It is not there any more, or not offered any more.
    Gone,
    /// It has another size than announced.
    Changed,
    /// The connection ended.
    Lost,
    #[serde(other)]
    Failed,
}

/// What the person wants from the helper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "k", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Order {
    /// Do this, or the answer to a question. It also listens while it works.
    Say { text: String },
    /// Go on after a pause.
    Go,
    /// Stop at once.
    Stop,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HelperState {
    /// Nobody has turned it on at the PC.
    Off,
    /// It waits for something to do, or for an answer.
    Ready,
    Working,
    /// It has stopped in the middle because the person used the PC themselves, or was away for too long.
    /// [`Order::Go`] lets it go on.
    Paused,
    #[serde(other)]
    Unknown,
}

/// Whose line it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Who {
    Person,
    Helper,
    /// What the helper does at the moment, such as a click.
    Step,
    /// Why it cannot go on.
    Problem,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Quality {
    /// Follow the link.
    #[default]
    Auto,
    /// Little data, for mobile networks.
    Saver,
    /// The sharpest picture the link carries.
    Sharp,
}

impl Quality {
    fn is_auto(&self) -> bool {
        *self == Self::Auto
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScreenState {
    Shown,
    /// Windows shows its lock or permission screen, which only Windows may draw.
    Locked,
    /// There is no screen to show at the moment.
    Off,
}

/// How data travels between two devices at the moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Way {
    /// No forwarding server in between.
    pub direct: bool,
    /// The time to the other side and back.
    pub trip: Duration,
}

/// How fast pictures came in at the viewer: this many bytes within this time.
/// The longest pause is left out, because a network that stops for a moment is
/// not a slow one. All zero if it cannot be told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Pace {
    pub bytes: u32,
    pub time: Duration,
}

impl Pace {
    pub fn and(self, other: Self) -> Self {
        Self { bytes: self.bytes.saturating_add(other.bytes), time: self.time + other.time }
    }
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// Whatever cannot be understood counts as not said.
fn lenient<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(from: D) -> Result<T, D::Error> {
    let value = serde_json::Value::deserialize(from)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// Why a connection ended or never began. The number travels as its close code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum End {
    /// The person holding the viewer left. For a viewer that only asks whether the PC is there it means yes.
    Closed = 0,
    /// The PC does not know this device: it is not signed in to the same account, or it was removed.
    Removed = 1,
    /// One side is too old for the other.
    OldVersion = 2,
    /// Connections are turned off on the PC.
    Off = 3,
    /// Another device took over.
    Replaced = 4,
    /// Someone at the PC ended it.
    EndedThere = 5,
    /// The PC has no time: NodeDesk is closing there, or too many others wait. That may be over in a moment.
    Closing = 6,
}

impl End {
    const ALL: [Self; 7] = [
        Self::Closed, Self::Removed, Self::OldVersion, Self::Off, Self::Replaced, Self::EndedThere, Self::Closing,
    ];

    pub fn code(self) -> u32 {
        self as u32
    }

    pub fn from_code(code: u64) -> Option<Self> {
        Self::ALL.into_iter().find(|end| u64::from(end.code()) == code)
    }
}

/// One action of the person holding the viewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "k", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Input {
    /// Pointer position on the shown screen, 0 to 65535 in both directions.
    Move { x: u16, y: u16 },
    /// Pointer movement in host pixels, for using the phone as a touch pad.
    Nudge { dx: i32, dy: i32 },
    Button { button: Button, down: bool },
    /// 120 is one notch. Positive `dy` scrolls up, positive `dx` scrolls right.
    Wheel { dx: i32, dy: i32 },
    /// A Windows virtual-key code.
    Key { vk: u16, down: bool },
    /// Text exactly as typed, whatever keyboard layout the PC uses.
    Text { text: String },
    /// Let go of every key and button.
    Release,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Button {
    Left,
    Middle,
    Right,
}

/// One H.264 picture in Annex B form. A key picture starts with its SPS and PPS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// Counts up by one from 1 within a session.
    pub id: u32,
    pub key: bool,
    /// Host clock in microseconds when the screen was read.
    pub at: u64,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SoundKind {
    Speaker,
    Microphone,
}

/// A loudspeaker or a microphone of the PC. Headphones are both.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoundDevice {
    pub id: String,
    /// As Windows shows it.
    pub name: String,
    /// The programs use this one, unless they have one of their own.
    pub used: bool,
}

/// How to decode the [`SoundPacket`]s that follow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundFormat {
    pub rate: u32,
    pub channels: u32,
    /// The AAC AudioSpecificConfig in base64. Empty for plain samples.
    pub config: String,
}

/// The first record of a stream of the kind [`SPEECH`]. Its samples have one channel and 16 000 a second.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeechHead {
    /// The viewer counts, so that it knows what an answer is about.
    pub turn: u32,
    /// One of those in [`ToViewer::Welcome`].
    pub language: String,
}

/// How many samples a second a stream of the kind [`SPEECH`] has.
pub const SPEECH_RATE: u32 = 16_000;

/// How far a virtual microphone is, see [`ToHost::Cable`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Cable {
    /// Windows sets it up, or asks the person at the PC first.
    Working,
    /// Programs can hear the viewer from now on.
    Ready,
    /// It is there after the PC was restarted.
    Restart,
    /// Nobody at the PC has said yes.
    Refused,
    /// It did not work. A newer version may know more reasons.
    #[serde(other)]
    Failed,
}

/// One AAC frame without any header, or some plain samples.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundPacket {
    pub at: u64,
    pub data: Vec<u8>,
}

const PICTURE_HEAD: usize = 13;
const SOUND_HEAD: usize = 8;

fn record(head: &[u8], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + head.len() + data.len());
    out.extend_from_slice(&((head.len() + data.len()) as u32).to_be_bytes());
    out.extend_from_slice(head);
    out.extend_from_slice(data);
    out
}

impl Picture {
    /// The record as it goes on the stream, length included.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut head = [0; PICTURE_HEAD];
        head[..4].copy_from_slice(&self.id.to_be_bytes());
        head[4] = u8::from(self.key);
        head[5..].copy_from_slice(&self.at.to_be_bytes());
        record(&head, &self.data)
    }

    /// `body` is a record without its length.
    pub fn from_body(body: &[u8]) -> Option<Self> {
        let (head, data) = body.split_at_checked(PICTURE_HEAD)?;
        Some(Self {
            id: u32::from_be_bytes(head[..4].try_into().ok()?),
            key: head[4] & 1 == 1,
            at: u64::from_be_bytes(head[5..].try_into().ok()?),
            data: data.to_vec(),
        })
    }
}

impl SoundPacket {
    /// Plain samples, as in a stream of the kind [`VOICE`].
    pub fn plain(at: u64, samples: &[i16]) -> Self {
        Self { at, data: samples.iter().flat_map(|sample| sample.to_le_bytes()).collect() }
    }

    /// The samples of [`Self::plain`].
    pub fn samples(&self) -> Vec<i16> {
        self.data.as_chunks().0.iter().map(|sample| i16::from_le_bytes(*sample)).collect()
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        record(&self.at.to_be_bytes(), &self.data)
    }

    pub fn from_body(body: &[u8]) -> Option<Self> {
        let (head, data) = body.split_at_checked(SOUND_HEAD)?;
        Some(Self { at: u64::from_be_bytes(head.try_into().ok()?), data: data.to_vec() })
    }
}

/// How loud people hear a sound whose highest point is `peak`, from 0 to 1: 0 is a thousandth of the loudest, 100 is the
/// loudest.
pub fn loudness(peak: f32) -> u8 {
    // What is no number becomes 0.
    ((20.0 * peak.max(0.0).log10() + 60.0) / 60.0 * 100.0).round().clamp(0.0, 100.0) as u8
}

/// The [`loudness`] of plain samples.
pub fn loudest(samples: &[i16]) -> u8 {
    let peak = samples.iter().map(|sample| sample.unsigned_abs()).max().unwrap_or_default();
    loudness(f32::from(peak) / 32_768.0)
}

/// A control message as it goes on the stream, length included.
pub fn frame<T: Serialize>(message: &T) -> Vec<u8> {
    // These types hold only strings, numbers and lists, which always serialize.
    let body = serde_json::to_vec(message).unwrap_or_default();
    record(&[], &body)
}

/// `body` is a control message without its length.
pub fn parse<T: DeserializeOwned>(body: &[u8]) -> Option<T> {
    serde_json::from_slice(body).ok()
}

/// Cuts text to `max` bytes without splitting a character.
pub fn cut(text: &str, max: usize) -> &str {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// The automatic quality sends a screen with no more pixels than this as it is. A larger one is made smaller, which
/// blurs small text.
pub const PLAIN: u32 = 1920 * 1200;

/// The largest even size inside `limit` with the shape of `screen`. Never larger than the screen.
pub fn fit(screen: (u32, u32), limit: (u32, u32)) -> (u32, u32) {
    let (w, h) = (screen.0.max(2) as f64, screen.1.max(2) as f64);
    let scale = (limit.0.max(2) as f64 / w).min(limit.1.max(2) as f64 / h).min(1.0);
    let even = |v: f64| ((v * scale / 2.0).round() as u32 * 2).max(2);
    (even(w), even(h))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(bytes: &[u8]) -> &[u8] {
        let len = u32::from_be_bytes(bytes[..4].try_into().unwrap()) as usize;
        assert_eq!(len + 4, bytes.len(), "the length must match the body");
        &bytes[4..]
    }

    #[test]
    fn a_level_is_what_people_hear() {
        assert_eq!([0.0, 0.0005, 0.001, 0.0316, 1.0, 2.0].map(loudness), [0, 0, 0, 50, 100, 100]);
        assert_eq!([f32::NAN, -1.0].map(loudness), [0, 0]);
        assert_eq!([&[][..], &[0, 3], &[5, -1036], &[i16::MIN]].map(loudest), [0, 0, 50, 100]);
    }

    #[test]
    fn control_messages_survive_the_trip() {
        let sent = [
            ToHost::Hello {
                version: VERSION, name: "Phone".into(), platform: "android".into(),
                width: 2712, height: 1220, fps: 60, sound: true, again: true, files: true,
                quality: Quality::Sharp, display: Some(2), paused: true, copied: true, pastes: true, mends: true,
                fit: Some(Room { width: 2712, height: 1220, dots: 446, size: None, scale: Some(150), unseen: true }),
            },
            ToHost::Fetch { offer: 3, file: 0, id: 9 },
            ToHost::File { id: 9, news: News::Got { bytes: 5_000_000_000, held: 12 } },
            ToHost::File { id: 9, news: News::Failed { why: Trouble::Full } },
            ToHost::Ack { id: 8, bytes: 70_000, micros: 1_200_000 },
            ToHost::Input { event: Input::Text { text: "Çağrı 👋\n".into() }, at: 0 },
            ToHost::Input { event: Input::Button { button: Button::Right, down: true }, at: 1234 },
            ToHost::NeedKey,
            ToHost::Helper { order: Order::Say { text: "Open the “Mail”\nplease".into() } },
        ];
        for message in sent {
            assert_eq!(parse::<ToHost>(body(&frame(&message))), Some(message));
        }
        let shown = ToViewer::Screen { state: ScreenState::Locked };
        assert_eq!(parse::<ToViewer>(body(&frame(&shown))), Some(shown));
        let admin = ToViewer::Admin { all: true };
        assert_eq!(body(&frame(&admin)), br#"{"t":"admin","all":true}"#);
        assert_eq!(parse::<ToViewer>(body(&frame(&admin))), Some(admin));
    }

    #[test]
    fn the_written_form_stays_the_same() {
        // Phones and PCs are updated at different times, so these exact names matter.
        let text = |m: &ToHost| String::from_utf8(frame(m)[4..].to_vec()).unwrap();
        assert_eq!(text(&ToHost::Ack { id: 7, bytes: 0, micros: 0 }), r#"{"t":"ack","id":7}"#);
        assert_eq!(text(&ToHost::Ack { id: 7, bytes: 9, micros: 5 }), r#"{"t":"ack","id":7,"bytes":9,"micros":5}"#);
        assert_eq!(text(&ToHost::NeedKey), r#"{"t":"needKey"}"#);
        assert_eq!(
            text(&ToHost::Input { event: Input::Wheel { dx: 0, dy: -120 }, at: 0 }),
            r#"{"t":"input","event":{"k":"wheel","dx":0,"dy":-120}}"#
        );
        let shape = ToViewer::CursorShape { width: 1, height: 1, hot_x: 0, hot_y: 0, rgba: "AAAAAA==".into() };
        assert!(String::from_utf8(frame(&shape)).unwrap().contains(r#""hotX":0"#));
        let failed = ToHost::File { id: 4, news: News::Failed { why: Trouble::Cancelled } };
        assert_eq!(text(&failed), r#"{"t":"file","id":4,"news":{"n":"failed","why":"cancelled"}}"#);
        let files = vec![FileInfo { name: "a.txt".into(), size: 3 }];
        let offer = ToViewer::Files { offer: 1, files, folders: true, more: false };
        let offer = String::from_utf8(frame(&offer)[4..].to_vec()).unwrap();
        assert_eq!(offer, r#"{"t":"files","offer":1,"files":[{"name":"a.txt","size":3}],"folders":true}"#);
        assert_eq!(
            text(&ToHost::Helper { order: Order::Say { text: "Hi".into() } }),
            r#"{"t":"helper","order":{"k":"say","text":"Hi"}}"#
        );
        assert_eq!(text(&ToHost::Helper { order: Order::Stop }), r#"{"t":"helper","order":{"k":"stop"}}"#);
        let text = |m: &ToViewer| String::from_utf8(frame(m)[4..].to_vec()).unwrap();
        assert_eq!(text(&ToViewer::Helper { state: HelperState::Paused }), r#"{"t":"helper","state":"paused"}"#);
        let line = ToViewer::HelperLine { first: true, who: Who::Step, text: "Clicks".into() };
        assert_eq!(text(&line), r#"{"t":"helperLine","first":true,"who":"step","text":"Clicks"}"#);
    }

    #[test]
    fn the_words_about_fields_stay_the_same() {
        let text = String::from_utf8(frame(&ToHost::Fields { on: true })[4..].to_vec()).unwrap();
        assert_eq!(text, r#"{"t":"fields","on":true}"#);
        assert_eq!(parse(br#"{"t":"fields","on":false}"#), Some(ToHost::Fields { on: false }));
        let area = Area { left: 100, top: 200, right: 300, bottom: 65_535 };
        let whole = r#"{"t":"field","at":1234,"area":{"left":100,"top":200,"right":300,"bottom":65535}}"#;
        for (area, wanted) in [(Some(area), whole), (None, r#"{"t":"field","at":1234}"#)] {
            let field = ToViewer::Field { at: 1234, area };
            assert_eq!(String::from_utf8(frame(&field)[4..].to_vec()).unwrap(), wanted);
            assert_eq!(parse(wanted.as_bytes()), Some(field));
        }
        // A place outside of every screen, and an answer to no click in particular.
        let outside = br#"{"t":"field","at":1,"area":{"left":-1,"top":0,"right":70000,"bottom":0}}"#;
        assert_eq!(parse::<ToViewer>(outside), None);
        assert_eq!(parse::<ToViewer>(br#"{"t":"field"}"#), None);
    }

    #[test]
    fn a_version_that_knows_nothing_about_files_says_so_by_silence() {
        let old = br#"{"t":"hello","version":1,"name":"P","platform":"android","width":9,"height":9,"fps":60,"sound":true}"#;
        assert!(matches!(parse(old), Some(ToHost::Hello { files: false, copied: false, .. })));
        let old = br#"{"t":"welcome","version":1,"name":"PC","displays":[],"display":1}"#;
        assert!(matches!(parse(old), Some(ToViewer::Welcome { files: false, microphone: false, door: false, copied: false, quiet: false, .. })));
        // A newer one may know more reasons and more to say.
        assert_eq!(parse(br#"{"n":"failed","why":"rain"}"#), Some(News::Failed { why: Trouble::Failed }));
        assert_eq!(parse(br#"{"n":"halfway"}"#), Some(News::Unknown));
    }

    #[test]
    fn an_unknown_wish_in_the_greeting_does_not_keep_a_viewer_out() {
        let wishes = |more: &str| {
            let hello = r#"{"t":"hello","version":1,"name":"P","platform":"android","width":9,"height":9,"fps":60,"sound":true"#;
            match parse(format!("{hello}{more}}}").as_bytes()) {
                Some(ToHost::Hello { quality, display, paused, .. }) => (quality, display, paused),
                other => panic!("{more}: {other:?}"),
            }
        };
        assert_eq!(wishes(""), (Quality::Auto, None, false));
        assert_eq!(wishes(r#","quality":"sharp","display":2,"paused":true"#), (Quality::Sharp, Some(2), true));
        assert_eq!(wishes(r#","quality":"cinema","display":2"#), (Quality::Auto, Some(2), false));
        assert_eq!(wishes(r#","quality":{"k":"saver"},"display":"left","paused":3"#), (Quality::Auto, None, false));
        assert_eq!(wishes(r#","quality":null,"display":-1,"paused":null"#), (Quality::Auto, None, false));
    }

    #[test]
    fn messages_from_a_newer_version_are_ignored_not_fatal() {
        assert_eq!(parse::<ToHost>(br#"{"t":"teleport","where":"moon"}"#), Some(ToHost::Unknown));
        assert_eq!(parse::<ToViewer>(br#"{"t":"smell","of":"coffee"}"#), Some(ToViewer::Unknown));
        assert_eq!(
            parse::<ToHost>(br#"{"t":"input","event":{"k":"blink"}}"#),
            Some(ToHost::Input { event: Input::Unknown, at: 0 })
        );
        assert_eq!(
            parse::<ToHost>(br#"{"t":"helper","order":{"k":"sing"}}"#),
            Some(ToHost::Helper { order: Order::Unknown })
        );
        assert_eq!(
            parse::<ToViewer>(br#"{"t":"helper","state":"asleep"}"#),
            Some(ToViewer::Helper { state: HelperState::Unknown })
        );
        assert_eq!(
            parse::<ToViewer>(br#"{"t":"helperLine","who":"cat","text":"Meow"}"#),
            Some(ToViewer::HelperLine { first: false, who: Who::Unknown, text: "Meow".into() })
        );
        // A known message with an extra field still counts.
        assert_eq!(parse::<ToHost>(br#"{"t":"ack","id":3,"extra":1}"#), Some(ToHost::Ack { id: 3, bytes: 0, micros: 0 }));
        assert_eq!(parse::<ToHost>(b"not json"), None);
    }

    #[test]
    fn every_end_has_its_own_code() {
        for (n, end) in End::ALL.into_iter().enumerate() {
            assert_eq!(end.code() as usize, n);
            assert_eq!(End::from_code(n as u64), Some(end));
        }
        assert_eq!(End::from_code(99), None);
    }

    #[test]
    fn pictures_and_sound_survive_the_trip() {
        let picture = Picture { id: 9, key: true, at: 1_234_567_890_123, data: vec![0, 0, 0, 1, 0x67] };
        assert_eq!(Picture::from_body(body(&picture.to_bytes())), Some(picture));
        let sound = SoundPacket { at: 5, data: vec![1, 2, 3] };
        assert_eq!(SoundPacket::from_body(body(&sound.to_bytes())), Some(sound));
        let voice = SoundPacket::plain(7, &[0, -2, i16::MAX, i16::MIN]);
        assert_eq!(voice.data, [0, 0, 0xfe, 0xff, 0xff, 0x7f, 0, 0x80]);
        assert_eq!(voice.samples(), [0, -2, i16::MAX, i16::MIN]);
        assert_eq!(Picture::from_body(&[1, 2, 3]), None);
        assert_eq!(SoundPacket::from_body(&[]), None);
    }

    #[test]
    fn pictures_keep_the_shape_of_the_screen() {
        assert_eq!(fit((2880, 1800), (1920, 1920)), (1920, 1200));
        assert_eq!(fit((1366, 768), (4000, 4000)), (1366, 768));
        assert_eq!(fit((1920, 1080), (1000, 5000)), (1000, 562));
        assert_eq!(fit((0, 0), (0, 0)), (2, 2));
    }

    #[test]
    fn cutting_text_keeps_whole_characters() {
        assert_eq!(cut("héllo", 2), "h");
        assert_eq!(cut("héllo", 3), "hé");
        assert_eq!(cut("abc", 10), "abc");
    }
}
