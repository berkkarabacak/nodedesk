//! The questions, the answers, and how they are written.
//!
//! Each is a length of four bytes, then JSON. A picture follows an answer in the same way.

use nodedesk_screen::{Encoded, ScreenError};
use nodedesk_wire::{Display, Input, ToViewer};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::io::{self, ErrorKind, Read, Write};
use std::path::PathBuf;

/// The guard stays on a PC when NodeDesk gets a new version. This changes only if both would misunderstand each other.
pub const VERSION: u32 = 1;
/// The longest question or answer, which has a text that somebody types or the picture of a pointer.
const LONGEST: usize = 4 << 20;
/// The virtual screen is no larger than this in any direction.
pub const LARGEST_SCREEN: u32 = 7680;
/// The largest picture.
const LARGEST: usize = 64 << 20;

/// The first thing that NodeDesk says after it came in. It decides what the connection is for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Hello {
    /// To see and use the lock screen. An [`Ask`] comes next.
    Eye,
    /// What the guard needs while nobody is signed in to Windows. NodeDesk says it at each start and when something of
    /// it has changed. The guard answers [`Answer::Done`] as soon as it has that and is not online itself any more.
    Keep(Box<Keep>),
    /// No screen of this PC is lit, so Windows needs one that is not really there, in this size. It answers
    /// [`Answer::Done`] when it is there. A single byte ends it at once. If the connection just ends, the guard waits
    /// for NodeDesk a while before it takes the screen away.
    Screen { width: u32, height: u32 },
}

/// What the guard needs to be this PC while nobody is signed in to Windows.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Keep {
    /// The permanent key of this PC.
    pub key: [u8; 32],
    /// What keeps this PC in the account. `None`: it is signed out or takes no connections, and the guard has to
    /// forget everything.
    pub sign_in: Option<String>,
    /// What NodeDesk is registered with at Google.
    pub client: (String, String),
    pub name: String,
    pub version: String,
    pub machine: String,
    /// The list of devices as this PC saw it last, in the words of `crates/account`.
    pub list: Option<String>,
}

/// Says nothing about what is in it, so that it never gets into a log.
impl std::fmt::Debug for Keep {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.sign_in.is_some() { "Keep(signed in)" } else { "Keep(signed out)" })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Ask {
    Displays,
    Open { display: u32, limit: (u32, u32), fps: u32, bitrate: u32 },
    /// The size that the pictures would have with this limit.
    Within((u32, u32)),
    /// The next picture, after so many milliseconds at the latest.
    Next(u64),
    Refresh(bool),
    Push,
    Bitrate(u32),
    Fps(u32),
    /// Positions refer to this screen from now on.
    Show(u32),
    Input(Input),
    Write(String),
    /// What changed about the pointer.
    Look,
    Release,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Answer {
    Done,
    Displays(Vec<Display>),
    /// Steps and description are for the log.
    Opened { size: (u32, u32), steps: String, about: String },
    Size((u32, u32)),
    /// The picture itself comes right after this.
    Picture { key: bool, new: bool, at: u64 },
    /// Nothing changed in that time.
    Same,
    News(Vec<ToViewer>),
    /// Somebody has unlocked the PC, or a permission question is there.
    Shut,
    Off,
    Changed,
    Failed(String),
}

impl From<ScreenError> for Answer {
    fn from(error: ScreenError) -> Self {
        match error {
            ScreenError::Locked => Self::Shut,
            ScreenError::Off => Self::Off,
            ScreenError::Changed => Self::Changed,
            ScreenError::Failed(why) => Self::Failed(why),
        }
    }
}

impl Answer {
    /// The reason in it. What does not belong here is a reason too.
    pub fn error(self) -> ScreenError {
        match self {
            // The usual screen is there again, or soon.
            Self::Shut | Self::Changed => ScreenError::Changed,
            Self::Off => ScreenError::Off,
            Self::Failed(why) => ScreenError::Failed(why),
            _ => ScreenError::Failed("the guard gave a strange answer".into()),
        }
    }
}

/// The name of the door. `who` keeps the doors of tests apart.
pub fn door(who: &str) -> PathBuf {
    PathBuf::from(format!(r"\\.\pipe\NodeDesk.Guard{who}"))
}

fn write(to: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    // In one piece, because the other side may be gone after the first.
    to.write_all(&[&(bytes.len() as u32).to_le_bytes(), bytes].concat())
}

fn read(from: &mut impl Read, most: usize) -> io::Result<Vec<u8>> {
    let mut length = [0; 4];
    from.read_exact(&mut length)?;
    let length = u32::from_le_bytes(length) as usize;
    if length > most {
        return Err(ErrorKind::InvalidData.into());
    }
    let mut bytes = vec![0; length];
    from.read_exact(&mut bytes)?;
    Ok(bytes)
}

pub fn say(to: &mut impl Write, what: &impl Serialize) -> io::Result<()> {
    write(to, &serde_json::to_vec(what)?)
}

pub fn hear<T: DeserializeOwned>(from: &mut impl Read) -> io::Result<T> {
    Ok(serde_json::from_slice(&read(from, LONGEST)?)?)
}

pub fn say_picture(to: &mut impl Write, picture: &Encoded) -> io::Result<()> {
    say(to, &Answer::Picture { key: picture.key, new: picture.new, at: picture.at })?;
    write(to, &picture.data)
}

pub fn hear_picture(from: &mut impl Read) -> io::Result<Vec<u8>> {
    read(from, LARGEST)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn everything_arrives_as_it_was() {
        let mut way = Cursor::new(vec![]);
        let asks = [
            Ask::Open { display: 2, limit: (1920, 1080), fps: 30, bitrate: 6_000_000 },
            Ask::Input(Input::Move { x: 7, y: 65_535 }),
            Ask::Write("ä😀".into()),
            Ask::Release,
        ];
        let picture = Encoded { key: true, new: false, at: 1 << 60, data: vec![1, 2, 3] };
        for ask in &asks {
            say(&mut way, ask).unwrap();
        }
        say_picture(&mut way, &picture).unwrap();
        way.set_position(0);
        for ask in asks {
            assert_eq!(hear::<Ask>(&mut way).unwrap(), ask);
        }
        assert_eq!(hear::<Answer>(&mut way).unwrap(), Answer::Picture { key: true, new: false, at: 1 << 60 });
        assert_eq!(hear_picture(&mut way).unwrap(), picture.data);
        assert_eq!(hear::<Ask>(&mut way).unwrap_err().kind(), ErrorKind::UnexpectedEof);
    }

    #[test]
    fn nonsense_is_an_error_and_takes_no_memory() {
        let too_long = [&u32::MAX.to_le_bytes()[..], b"x"].concat();
        assert_eq!(hear::<Ask>(&mut &too_long[..]).unwrap_err().kind(), ErrorKind::InvalidData);
        assert!(hear::<Ask>(&mut &[3, 0, 0, 0, b'n', b'o', b'!'][..]).is_err());
    }

    #[test]
    fn what_the_guard_keeps_is_never_written_to_a_log() {
        let keep = Keep {
            key: [7; 32], sign_in: Some("secret".into()), client: ("id".into(), "secret".into()), name: "PC".into(),
            version: "1".into(), machine: "m".into(), list: None,
        };
        assert_eq!(format!("{keep:?}"), "Keep(signed in)");
    }
}
