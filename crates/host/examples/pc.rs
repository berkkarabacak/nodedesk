//! A PC for trying out viewers, without the NodeDesk window.
//!
//!     cargo run --example pc -- <folder> --google <address> --person <e-mail address> [--real] [--apart] [--speech <folder>] [--port 5599]
//!         [--helper <address>] [--name <name>]
//!
//! It signs in as this person at the pretended Google at this address, which is
//! `crates/account/examples/google.rs`. A viewer of the same person finds it there.
//! It pretends to have two screens that play test videos with a 10 by 10 grid,
//! a pointer that goes where the viewer puts it, and a beeping sound. The videos
//! are made with ffmpeg when they are first needed. With `--real` it shows and
//! controls this very PC instead, and `--apart` keeps its clipboard out of that. `--helper` turns the helper on with the
//! pretended AI service at this address, which is `crates/helper/examples/service.rs`. `--name` tells several of them
//! apart.
//!
//! `folder` keeps the PC's key, its settings and the last list of devices, so
//! that it is the same PC after a restart. Commands go to a local port, for
//! example `curl 127.0.0.1:5599/status`:
//!
//! - `id`, `status`, and `log`: everything that happened since the last `log`
//! - `off`, `on`, `end`, `quit`, and `out`: signs out. After a restart it signs in again
//! - `browsers`: lets browsers in
//! - only when pretending: `inputs` (what the viewer did since the last call),
//!   `lock`, `unlock`, `still`, `busy`, `unplug`, `plug`, `copy/<text>`, `hide`,
//!   `show` (the pointer), `slow/<milliseconds>` (each picture takes this long),
//!   `files/<path>|<path>` (somebody copies these files), `picture/<path>` (or this PNG), `press` (a key there), `dark` (whether its screens are black)
//!
//! Files from a viewer go to `<folder>/downloads`, never to the real Downloads folder, and a copied picture to
//! `<folder>/pasted.png`. What the person at the viewer
//! says goes to `<folder>/voice.wav`, a new file each time, or with `--real` to the programs of this PC. `--speech` names
//! the folder with `nodedesk-speech.exe` and its models, and then the pretended PC turns speech into text too.

mod shared;

use nodedesk_host::desk::{only_waits, Check, Dark, Desk, Hands, Scribe, Screen, Sound, ThisPc, Voice};
use nodedesk_controls::speech;
use nodedesk_host::helper::{Service, MODELS};
use nodedesk_host::{Host, Log};
use nodedesk_screen::{Encoded, Part, ScreenError, Still};
use nodedesk_wire::files::{Landing, Target};
use nodedesk_wire::{fit, h264, Display, Input, SoundDevice, SoundFormat, SoundKind, SoundPacket, ToViewer};
use shared::{enter, take, Fallible};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct PretendDark(Shared);

impl Dark for PretendDark {
    fn holds(&self) -> bool {
        self.0.lock().unwrap().dark
    }
}

impl Drop for PretendDark {
    fn drop(&mut self) {
        self.0.lock().unwrap().dark = false;
    }
}

#[derive(Default)]
struct Pretend {
    folder: PathBuf,
    locked: bool,
    still: bool,
    unplugged: bool,
    /// The chosen loudspeaker (`true`) and microphone.
    used: HashMap<bool, String>,
    hidden: bool,
    slow: u64,
    inputs: Vec<String>,
    copied: Option<String>,
    files: Option<Vec<PathBuf>>,
    picture: Option<Vec<u8>>,
    dark: bool,
    /// Here is what turns speech into text.
    speech: Option<PathBuf>,
}

type Shared = Arc<Mutex<Pretend>>;

struct PretendDesk(Shared);

fn tool(args: &[&str], out: &Path) -> Fallible<Vec<u8>> {
    if !out.exists() {
        let part = out.with_extension("part");
        let done = Command::new("ffmpeg").args(["-v", "error", "-y"]).args(args).arg(&part).status()?;
        if !done.success() {
            return Err("ffmpeg could not make a test file".into());
        }
        std::fs::rename(part, out)?;
    }
    Ok(std::fs::read(out)?)
}

/// Ten seconds of video, one entry per picture. A key picture every second.
fn video(folder: &Path, id: u32, (w, h): (u32, u32)) -> Fallible<Vec<Vec<u8>>> {
    let pattern = if id == 1 { "testsrc2" } else { "smptehdbars" };
    let source = format!("{pattern}=size={w}x{h}:rate=30,drawgrid=w=iw/10:h=ih/10:t=2:c=white");
    let out = folder.join(format!("screen{id}-{w}x{h}.h264"));
    let args = [
        "-f", "lavfi", "-i", &source, "-t", "10", "-c:v", "libx264", "-preset", "veryfast", "-tune", "zerolatency",
        "-pix_fmt", "yuv420p", "-g", "30", "-b:v", "8M", "-colorspace", "bt709", "-color_primaries", "bt709",
        "-color_trc", "bt709", "-color_range", "tv", "-x264-params", "aud=1:slices=1:repeat-headers=1", "-f", "h264",
    ];
    let mut pictures: Vec<Vec<u8>> = vec![];
    for unit in h264::units(&tool(&args, &out)?) {
        if unit[0] & 0x1f == 9 {
            pictures.push(vec![]);
        } else if let Some(last) = pictures.last_mut() {
            last.extend_from_slice(&[0, 0, 0, 1]);
            last.extend_from_slice(unit);
        }
    }
    Ok(pictures.into_iter().map(h264::show_at_once).collect())
}

impl Desk for PretendDesk {
    fn displays(&self) -> Vec<Display> {
        let one = |id, name: &str, width, height| Display { id, name: name.into(), width, height, primary: id == 1 };
        let mut all = vec![one(1, "Built-in screen", 2880, 1800)];
        if !self.0.lock().unwrap().unplugged {
            all.push(one(2, "Second screen", 1920, 1080));
        }
        all
    }

    fn screen(&self, id: u32, limit: (u32, u32), fps: u32, bitrate: u32) -> Result<Box<dyn Screen>, ScreenError> {
        let shown = self.displays().into_iter().find(|d| d.id == id).ok_or(ScreenError::Off)?;
        let whole = (shown.width, shown.height);
        let size = fit(whole, limit);
        let folder = self.0.lock().unwrap().folder.clone();
        let pictures = video(&folder, id, size).map_err(|e| ScreenError::Failed(e.to_string()))?;
        println!("screen {id} at {size:?}, {fps} per second, {bitrate} bits per second");
        Ok(Box::new(PretendScreen {
            pc: self.0.clone(), whole, size, pictures, at: 0, last: Instant::now(), key: true, again: true,
        }))
    }

    fn still(&self, id: u32, part: Option<Part>) -> Result<Still, ScreenError> {
        println!("still picture of screen {id}, {part:?}");
        // The first bytes of a JPEG file. The pretended AI service does not look any further.
        Ok(Still { size: (1920, 1080), jpeg: vec![0xff, 0xd8, 0xff, 0xe0] })
    }

    fn hands(&self, _: u32) -> Box<dyn Hands> {
        Box::new(PretendHands { pc: self.0.clone(), place: (32768, 32768), told: None, shaped: false })
    }

    fn sound(&self) -> Result<Box<dyn Sound>, String> {
        let folder = self.0.lock().unwrap().folder.clone();
        let args = [
            "-f", "lavfi", "-i", "sine=frequency=440:beep_factor=4:sample_rate=48000", "-t", "10", "-ac", "2",
            "-c:a", "aac", "-b:a", "128k", "-f", "adts",
        ];
        let bytes = tool(&args, &folder.join("sound.aac")).map_err(|e| e.to_string())?;
        let mut frames = vec![];
        let mut rest = &bytes[..];
        while rest.len() > 7 {
            let len = (usize::from(rest[3] & 3) << 11) | (usize::from(rest[4]) << 3) | usize::from(rest[5] >> 5);
            let (frame, after) = rest.split_at_checked(len.max(7)).ok_or("the test sound is damaged")?;
            frames.push(frame[7..].to_vec());
            rest = after;
        }
        Ok(Box::new(PretendSound { frames, sent: 0, begun: Instant::now() }))
    }

    fn dark(&self) -> Option<Box<dyn Dark>> {
        self.0.lock().unwrap().dark = true;
        Some(Box::new(PretendDark(self.0.clone())))
    }

    fn check(&self) -> Result<Box<dyn Check>, String> {
        println!("somebody looks at the sound");
        Ok(Box::new(PretendCheck(self.0.clone())))
    }

    fn choose(&self, kind: SoundKind, id: &str) -> Result<(), String> {
        println!("{kind:?} {id} is chosen");
        self.0.lock().unwrap().used.insert(kind == SoundKind::Speaker, id.into());
        Ok(())
    }

    fn chime(&self) {
        println!("two tones");
    }

    fn microphone(&self) -> bool {
        true
    }

    fn voice(&self, rate: u32) -> Result<Box<dyn Voice>, String> {
        println!("the microphone is on, {rate} samples per second");
        let file = self.0.lock().unwrap().folder.join("voice.wav");
        Ok(Box::new(PretendVoice { file, rate, samples: vec![] }))
    }

    fn languages(&self) -> Vec<String> {
        self.0.lock().unwrap().speech.as_ref().map(|folder| speech::languages(folder)).unwrap_or_default()
    }

    fn scribe(&self, language: &str, heard: Box<dyn Fn(speech::Heard) + Send>) -> Result<Box<dyn Scribe>, String> {
        let folder = self.0.lock().unwrap().speech.clone().ok_or("no --speech")?;
        Ok(Box::new(speech::Speech::begin(&folder, language, heard)?))
    }

    fn locked(&self) -> bool {
        self.0.lock().unwrap().locked
    }

    fn awake(&self, wanted: bool, session: bool) {
        println!("stay awake: wanted {wanted}, connected {session}");
    }

    fn save(&self, name: &str, size: u64) -> std::io::Result<Box<dyn Target>> {
        let folder = self.0.lock().unwrap().folder.join("downloads");
        Ok(Box::new(Landing::begin(&folder, name, size)?))
    }

    fn arrived(&self, device: &str, names: &[String]) {
        println!("notice about files from {device}: {names:?}");
    }
}

struct PretendCheck(Shared);

impl Check for PretendCheck {
    fn devices(&mut self) -> (Vec<SoundDevice>, Vec<SoundDevice>) {
        let pc = self.0.lock().unwrap();
        let list = |speaker: bool, names: [&str; 2]| {
            let used = pc.used.get(&speaker).map_or(names[0], String::as_str);
            names.map(|name| SoundDevice { id: name.into(), name: name.into(), used: name == used }).into()
        };
        (list(true, ["Speakers", "Headphones"]), list(false, ["Webcam", "Headset"]))
    }

    fn levels(&mut self) -> (u8, u8) {
        (35, 65)
    }
}

struct PretendScreen {
    pc: Shared,
    whole: (u32, u32),
    size: (u32, u32),
    pictures: Vec<Vec<u8>>,
    at: usize,
    last: Instant,
    key: bool,
    again: bool,
}

impl Screen for PretendScreen {
    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn size_within(&self, limit: (u32, u32)) -> (u32, u32) {
        fit(self.whole, limit)
    }

    fn next(&mut self, wait: Duration) -> Result<Option<Encoded>, ScreenError> {
        let (locked, still, slow) = {
            let pc = self.pc.lock().unwrap();
            (pc.locked, pc.still, pc.slow)
        };
        if locked {
            return Err(ScreenError::Locked);
        }
        let due = (self.last + Duration::from_millis(slow.max(33))).saturating_duration_since(Instant::now());
        if !self.again && (still || due > wait) {
            std::thread::sleep(wait);
            return Ok(None);
        }
        if !self.again {
            std::thread::sleep(due);
        }
        (self.last, self.again) = (Instant::now(), false);
        let count = self.pictures.len().max(1);
        self.at = (self.at + 1) % count;
        if std::mem::take(&mut self.key) {
            while !self.pictures.get(self.at).is_none_or(|p| h264::is_key(p)) {
                self.at = (self.at + 1) % count;
            }
        }
        let data = self.pictures.get(self.at).cloned().unwrap_or_default();
        Ok(Some(Encoded { key: h264::is_key(&data), new: true, at: nodedesk_screen::now(), data }))
    }

    fn refresh(&mut self, key: bool) {
        self.again = true;
        self.key |= key;
    }

    /// The film has no picture that changes nothing.
    fn push(&mut self) {}

    fn set_bitrate(&mut self, bits_per_second: u32) {
        println!("bitrate {bits_per_second}");
    }

    fn set_fps(&mut self, fps: u32) {
        println!("{fps} per second");
    }

    fn steps(&self) -> String {
        "nothing measured".into()
    }

    fn describe(&self) -> String {
        format!("pretended, {}x{}", self.size.0, self.size.1)
    }
}

struct PretendHands {
    pc: Shared,
    place: (u16, u16),
    told: Option<(u16, u16, bool)>,
    shaped: bool,
}

/// A white arrow with a black edge, 24 by 24.
fn arrow() -> Vec<u8> {
    let mut rgba = vec![];
    for y in 0..24i32 {
        for x in 0..24i32 {
            let inside = |x: i32, y: i32| x >= 0 && y >= 0 && x <= y && (y <= 16 && x + y <= 24);
            let edge = [(-1, 0), (1, 0), (0, -1), (0, 1)].iter().any(|(dx, dy)| !inside(x + dx, y + dy));
            rgba.extend_from_slice(match (inside(x, y), edge) {
                (false, _) => &[0, 0, 0, 0],
                (true, true) => &[0, 0, 0, 255],
                (true, false) => &[255, 255, 255, 255],
            });
        }
    }
    rgba
}

fn base64(data: &[u8]) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for part in data.chunks(3) {
        let n = part.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - part.len()));
        for i in 0..4 {
            let letter = LETTERS[(n >> (18 - 6 * i)) as usize & 63] as char;
            out.push(if i <= part.len() { letter } else { '=' });
        }
    }
    out
}

impl Hands for PretendHands {
    fn person_acts(&mut self, _: bool) {}

    fn show(&mut self, display: u32) {
        self.pc.lock().unwrap().inputs.push(format!("now on screen {display}"));
        self.told = None;
    }

    fn apply(&mut self, input: &Input) {
        match input {
            Input::Move { x, y } => self.place = (*x, *y),
            Input::Nudge { dx, dy } => {
                let step = |at: u16, by: i32, size: i32| (i32::from(at) + by * 65535 / size).clamp(0, 65535) as u16;
                self.place = (step(self.place.0, *dx, 2880), step(self.place.1, *dy, 1800));
            }
            _ => {}
        }
        let line = serde_json::to_string(input).unwrap_or_default();
        self.pc.lock().unwrap().inputs.push(line);
    }

    fn write(&mut self, text: &str, _: &dyn Fn() -> bool) {
        self.apply(&Input::Text { text: text.into() });
    }

    fn paste(&mut self, text: &str) {
        self.pc.lock().unwrap().inputs.push(format!("pasted {text:?}"));
    }

    fn look(&mut self) -> Vec<ToViewer> {
        let mut news = vec![];
        let (copied, hidden) = {
            let mut pc = self.pc.lock().unwrap();
            (pc.copied.take(), pc.hidden)
        };
        if !std::mem::replace(&mut self.shaped, true) {
            let rgba = base64(&arrow());
            news.push(ToViewer::CursorShape { width: 24, height: 24, hot_x: 0, hot_y: 0, rgba });
        }
        let now = (self.place.0, self.place.1, !hidden);
        if self.told.replace(now) != Some(now) {
            news.push(ToViewer::Cursor { x: now.0, y: now.1, shown: now.2 });
        }
        news.extend(copied.map(|text| ToViewer::Clipboard { text }));
        news
    }

    fn copied(&mut self) -> Option<Vec<PathBuf>> {
        let mut pc = self.pc.lock().unwrap();
        let picture = pc.picture.is_some().then(Vec::new);
        pc.files.take().or(picture)
    }

    fn picture(&mut self) -> Option<Vec<u8>> {
        self.pc.lock().unwrap().picture.take()
    }

    fn paste_picture(&mut self, png: Vec<u8>, done: Box<dyn FnOnce(bool) + Send>) {
        let mut pc = self.pc.lock().unwrap();
        let good = std::fs::write(pc.folder.join("pasted.png"), &png).is_ok();
        pc.inputs.push(format!("pasted a picture of {} bytes", png.len()));
        done(good);
    }

    fn lines(&mut self) -> Vec<&'static str> {
        vec![]
    }

    fn release(&mut self) {
        self.pc.lock().unwrap().inputs.push("everything released".into());
    }
}

/// Keeps everything, to be listened to later.
struct PretendVoice {
    file: PathBuf,
    rate: u32,
    samples: Vec<i16>,
}

impl Voice for PretendVoice {
    fn play(&mut self, samples: &[i16]) -> Result<(), String> {
        self.samples.extend_from_slice(samples);
        Ok(())
    }
}

impl Drop for PretendVoice {
    fn drop(&mut self) {
        let loudest = self.samples.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
        println!("the microphone is off after {} samples, the loudest is {loudest}", self.samples.len());
        let size = self.samples.len() as u32 * 2;
        let mut wav = b"RIFF".to_vec();
        wav.extend((size + 36).to_le_bytes());
        wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        wav.extend(self.rate.to_le_bytes());
        wav.extend((self.rate * 2).to_le_bytes());
        wav.extend(b"\x02\0\x10\0data");
        wav.extend(size.to_le_bytes());
        wav.extend(self.samples.iter().flat_map(|s| s.to_le_bytes()));
        std::fs::write(&self.file, wav).ok();
    }
}

struct PretendSound {
    frames: Vec<Vec<u8>>,
    sent: usize,
    begun: Instant,
}

impl Sound for PretendSound {
    fn format(&self) -> SoundFormat {
        // AAC-LC, 48 kHz, stereo.
        SoundFormat { rate: 48_000, channels: 2, config: base64(&[0x11, 0x90]) }
    }

    fn next(&mut self, wait: Duration) -> Result<Option<SoundPacket>, String> {
        let due = self.begun + Duration::from_micros(self.sent as u64 * 21_333);
        let time = due.saturating_duration_since(Instant::now());
        std::thread::sleep(time.min(wait));
        if time > wait || self.frames.is_empty() {
            return Ok(None);
        }
        self.sent += 1;
        let data = self.frames[self.sent % self.frames.len()].clone();
        Ok(Some(SoundPacket { at: nodedesk_screen::now(), data }))
    }
}

#[tokio::main]
async fn main() -> Fallible<()> {
    if only_waits() {
        return Ok(());
    }
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let folder = PathBuf::from(args.first().ok_or("give a folder")?);
    let (real, apart) = (args.iter().any(|a| a == "--real"), args.iter().any(|a| a == "--apart"));
    let port = take(&mut args, "--port").map_or(Ok(5599), |port| port.parse())?;
    let service = take(&mut args, "--helper");
    let name = take(&mut args, "--name").unwrap_or_else(|| if real { "This PC" } else { "Test PC" }.into());
    let (link, account) = enter(&mut args, &folder, &name, "windows").await?;
    let shared = Shared::default();
    shared.lock().unwrap().folder = folder.clone();
    shared.lock().unwrap().speech = take(&mut args, "--speech").map(PathBuf::from);
    let desk: Arc<dyn Desk> = if real {
        let downloads = folder.join("downloads");
        Arc::new(ThisPc::new(&folder, move || downloads.clone(), move || !apart, |device, names| println!("notice about files from {device}: {names:?}")))
    } else {
        Arc::new(PretendDesk(shared.clone()))
    };
    let lines = Arc::new(Mutex::new(vec![]));
    let begun = Instant::now();
    let log = Log::new({
        let lines = lines.clone();
        move |line| {
            println!("{line}");
            lines.lock().unwrap().push(format!("{:.1} {line}", begun.elapsed().as_secs_f32()));
        }
    });
    let host = Host::start(link.clone(), &folder, account.clone(), desk, log, |_| {});
    let model = MODELS[0].id.into();
    host.help(service.map(|address| Service { key: "pretended".into(), model, address: Some(address) }));
    let port = TcpListener::bind(("127.0.0.1", port))?;
    println!("ready, id {}", link.id());
    let (ask, mut asked) = tokio::sync::mpsc::unbounded_channel();
    std::thread::spawn(move || {
        for stream in port.incoming().flatten() {
            let mut line = String::new();
            if BufReader::new(&stream).read_line(&mut line).is_ok() {
                let path = line.split(' ').nth(1).unwrap_or("/").trim_start_matches('/').to_string();
                ask.send((path, stream)).ok();
            }
        }
    });
    while let Some((path, mut stream)) = asked.recv().await {
        let (command, text) = path.split_once('/').unwrap_or((&path, ""));
        let mut answer = String::from("done");
        match command {
            "id" => answer = link.id(),
            "status" => {
                let mut status = serde_json::to_value(host.status())?;
                status["account"] = serde_json::to_value(account.status())?;
                status["devices"] = serde_json::to_value(account.devices())?;
                answer = serde_json::to_string_pretty(&status)?;
            }
            "log" => answer = std::mem::take(&mut *lines.lock().unwrap()).join("\n"),
            "off" => host.allow(false),
            "on" => host.allow(true),
            "browsers" => host.allow_browsers(true),
            "end" => host.end_session(None).await,
            "out" => account.sign_out(),
            "quit" => {
                host.stop().await;
                link.close().await;
            }
            "inputs" => answer = std::mem::take(&mut shared.lock().unwrap().inputs).join("\n"),
            "lock" => shared.lock().unwrap().locked = true,
            "unlock" => shared.lock().unwrap().locked = false,
            "still" => shared.lock().unwrap().still = true,
            "busy" => shared.lock().unwrap().still = false,
            "unplug" => shared.lock().unwrap().unplugged = true,
            "plug" => shared.lock().unwrap().unplugged = false,
            "hide" => shared.lock().unwrap().hidden = true,
            "show" => shared.lock().unwrap().hidden = false,
            "slow" => shared.lock().unwrap().slow = text.parse().unwrap_or(0),
            "press" => shared.lock().unwrap().dark = false,
            "dark" => answer = shared.lock().unwrap().dark.to_string(),
            "copy" => shared.lock().unwrap().copied = Some(text.replace("%20", " ")),
            "picture" => match std::fs::read(text.replace("%20", " ")) {
                Ok(png) => shared.lock().unwrap().picture = Some(png),
                Err(problem) => answer = problem.to_string(),
            },
            "files" => {
                let paths = text.replace("%20", " ");
                let paths = paths.split('|').filter(|path| !path.is_empty()).map(PathBuf::from).collect();
                shared.lock().unwrap().files = Some(paths);
            }
            _ => answer = "unknown command".into(),
        }
        let head = format!("HTTP/1.0 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\n\r\n", answer.len() + 1);
        writeln!(stream, "{head}{answer}").ok();
        if command == "quit" {
            break;
        }
    }
    Ok(())
}
