//! A viewer without a window, for checking a PC.
//!
//!     cargo run --example look -- <folder> --google <address> --person <e-mail address> watch <seconds> <video file> [message …]
//!
//! It signs in as this person at the pretended Google at this address, which is
//! `crates/account/examples/google.rs`, and connects to the PC of this person that
//! was used last. It saves the pictures as an H.264 file and the sound next to it
//! as `.aac`, and prints everything else it hears, also which PCs are there. Each
//! message is JSON as in `nodedesk-wire`, for example
//! `{"t":"input","event":{"k":"text","text":"hi"}}`. They are sent half a second
//! apart. `{"send":"<path>"}` sends a file, and `{"save":<number>}` saves what the PC offers
//! in `<folder>/downloads`. `{"speak":"<path>"}` turns the microphone on and says what is in this WAV file, with
//! one channel and 16 bits, and `{"wait":<seconds>}` waits. `folder` keeps the key, so that it is the same device after a restart.
//! `--name <name>` is what the others call this device. With `--blind` it is connected but wants neither pictures nor
//! sound, so the PC does not read its screen. Good for trying several devices on a PC with a real screen.

mod shared;

use nodedesk_viewer::{Memory, Stage, Viewer, Want};
use nodedesk_wire::files::{Landing, Source, Target};
use nodedesk_wire::{Picture, SoundFormat, SoundPacket, ToHost};
use shared::{enter, take, Fallible};
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::time::{sleep, timeout};

#[derive(Default)]
struct Keep {
    folder: PathBuf,
    viewer: OnceLock<Viewer>,
    begun: OnceLock<Instant>,
    files: Mutex<Option<(File, File)>>,
    pictures: Mutex<Vec<(Instant, bool, usize)>>,
}

impl Keep {
    fn say(&self, line: &str) {
        let time = self.begun.get().map_or(0.0, |b| b.elapsed().as_secs_f32());
        println!("{time:7.3} {line}");
    }
}

impl Stage for Keep {
    fn event(&self, json: String) {
        let long = json.char_indices().nth(1000).map_or(json.len(), |(n, _)| n);
        self.say(&json[..long]);
    }

    fn restart(&self) {
        self.say("pictures start again");
    }

    fn picture(&self, picture: Picture) {
        if let Some((video, _)) = &mut *self.files.lock().unwrap() {
            video.write_all(&picture.data).ok();
        }
        let first = {
            let mut pictures = self.pictures.lock().unwrap();
            pictures.push((Instant::now(), picture.key, picture.data.len()));
            pictures.len() == 1
        };
        if first || picture.key {
            self.say(&format!("picture {} key {} {} bytes", picture.id, picture.key, picture.data.len()));
        }
        if let Some(viewer) = self.viewer.get() {
            viewer.shown(picture.id);
        }
    }

    fn sound_format(&self, format: SoundFormat) {
        self.say(&format!("sound {format:?}"));
    }

    fn sound(&self, packet: SoundPacket) {
        if let Some((_, sound)) = &mut *self.files.lock().unwrap() {
            // A short header per packet makes a file that every player reads. AAC-LC, 48 kHz, stereo.
            let len = packet.data.len() + 7;
            let head = [0xff, 0xf1, 0x4c, 0x80 | (len >> 11) as u8, (len >> 3) as u8, (len << 5) as u8 | 0x1f, 0xfc];
            sound.write_all(&head).and_then(|()| sound.write_all(&packet.data)).ok();
        }
    }

    fn save(&self, name: &str, size: u64) -> std::io::Result<Box<dyn Target>> {
        Ok(Box::new(Landing::begin(&self.folder.join("downloads"), name, size)?))
    }
}

async fn speak(viewer: &Viewer, wav: &[u8]) -> Fallible<()> {
    let rate = wav.get(24..28).ok_or("this is no WAV file")?;
    let rate = u32::from_le_bytes(rate.try_into()?);
    let begin = wav.windows(4).position(|four| four == b"data").ok_or("this WAV file is empty")? + 8;
    let samples: Vec<i16> = wav[begin..].as_chunks().0.iter().map(|two| i16::from_le_bytes(*two)).collect();
    let voice = viewer.speak(rate);
    let mut clock = tokio::time::interval(Duration::from_millis(20));
    for part in samples.chunks(rate as usize / 50) {
        clock.tick().await;
        if !voice.say(part) {
            return Err("the PC does not listen".into());
        }
    }
    // The last words are still on their way.
    sleep(Duration::from_millis(500)).await;
    Ok(())
}

#[tokio::main]
async fn main() -> Fallible<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let folder = PathBuf::from(args.first().ok_or("give a folder")?);
    let name = take(&mut args, "--name").unwrap_or("Console".into());
    let blind = args.iter().position(|arg| arg == "--blind").map(|at| args.remove(at)).is_some();
    let (link, account) = enter(&mut args, &folder, &name, "android").await?;
    let [_, watch, seconds, video, messages @ ..] = &args[..] else { return Err("give a time and a file".into()) };
    if watch != "watch" {
        return Err("say watch".into());
    }
    let (seconds, video) = (seconds.parse::<f32>()?, PathBuf::from(video));
    let keep = Arc::new(Keep { folder: folder.clone(), ..Keep::default() });
    let begun = *keep.begun.get_or_init(Instant::now);
    let mut changes = account.changes();
    let viewer = Viewer::open(link.clone(), account, Memory::open(&folder), keep.clone());
    keep.viewer.set(viewer.clone()).ok();
    viewer.watched(true);
    *keep.files.lock().unwrap() = Some((File::create(&video)?, File::create(video.with_extension("aac"))?));
    let pc = loop {
        let mut devices = viewer.overview().devices.into_iter();
        if let Some(pc) = devices.find(|other| other.device.platform == "windows") {
            break pc.device.id;
        }
        // It may have signed in since the last time.
        timeout(Duration::from_secs(5), changes.changed()).await.map_err(|_| "this person has no PC")??;
    };
    viewer.connect(&pc, Want { width: 2712, height: 2712, fps: 60, sound: !blind });
    if blind {
        // Known before the first greeting, because it takes longer to find the PC.
        viewer.send(ToHost::Pause { on: true });
    }
    while !blind && keep.pictures.lock().unwrap().is_empty() && begun.elapsed().as_secs_f32() < seconds {
        sleep(Duration::from_millis(20)).await;
    }
    for message in messages {
        keep.say(&format!("sending {message}"));
        let value: serde_json::Value = serde_json::from_str(message)?;
        if let Some(path) = value["send"].as_str() {
            viewer.give(vec![Source::at(path.as_ref())?]);
        } else if let Some(offer) = value["save"].as_u64() {
            viewer.save(offer as u32);
        } else if let Some(time) = value["wait"].as_f64() {
            sleep(Duration::from_secs_f64(time)).await;
        } else if let Some(path) = value["speak"].as_str() {
            speak(&viewer, &std::fs::read(path)?).await?;
            keep.say("all was said");
        } else {
            viewer.send(serde_json::from_value(value)?);
        }
        sleep(Duration::from_millis(500)).await;
    }
    sleep(Duration::from_secs_f32(seconds).saturating_sub(begun.elapsed())).await;
    viewer.disconnect();
    sleep(Duration::from_millis(500)).await;
    let pictures = std::mem::take(&mut *keep.pictures.lock().unwrap());
    let gaps: Vec<_> = pictures.windows(2).map(|w| (w[1].0 - w[0].0).as_millis()).collect();
    println!(
        "{} pictures, {} of them keys, {} kB, longest gap {} ms",
        pictures.len(),
        pictures.iter().filter(|p| p.1).count(),
        pictures.iter().map(|p| p.2).sum::<usize>() / 1000,
        gaps.iter().max().unwrap_or(&0)
    );
    link.close().await;
    Ok(())
}
