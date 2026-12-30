//! Lets the programs on this PC hear the person at the viewer in place of the PC's own microphone.
//!
//! In Windows only a driver can be a microphone. Where there is a virtual cable already, what is played into
//! one end of it comes out of a microphone at the other end. While a [`Voice`] exists, that microphone is the
//! usual one of Windows. Programs that listen to another one lose that until the end, and then they use the usual
//! one too. What was changed is in a file until it is undone, so that a crash does not leave the PC without its own
//! microphone, see [`crate::keeper`].

use crate::keeper::{Keeper, MICROPHONE};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use windows::core::{Error, Interface, Result as Answer, GUID, HRESULT, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{E_FAIL, PROPERTYKEY};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

/// Sound waits this long before it is played, so that packets may come unevenly. In milliseconds.
const EARLY: usize = 60;
/// What comes later than this is left out.
const LATE: usize = 200;
/// How often to look for other programs that play into the cable.
const LOOK: Duration = Duration::from_secs(1);

pub(crate) const ROLES: [ERole; 3] = [eConsole, eMultimedia, eCommunications];

/// How the driver of a device came to Windows, what it calls itself, and which one it is.
const ORIGIN: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 24 };
const DRIVER: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xb3f8fa53_0004_438e_9003_51a46e139bfc), pid: 6 };
const DEVICE: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xb3f8fa53_0004_438e_9003_51a46e139bfc), pid: 2 };

/// The part of Windows behind the choice of a microphone in its settings. Microsoft does not describe it, but
/// it has been the same since Windows 7.
const CHOICE: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

#[windows_core::interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IChoice: windows_core::IUnknown {
    // Only the last two are used. The others are there because their number matters.
    unsafe fn mix_format(&self) -> HRESULT;
    unsafe fn device_format(&self) -> HRESULT;
    unsafe fn reset_device_format(&self) -> HRESULT;
    unsafe fn set_device_format(&self) -> HRESULT;
    unsafe fn period(&self) -> HRESULT;
    unsafe fn set_period(&self) -> HRESULT;
    unsafe fn share_mode(&self) -> HRESULT;
    unsafe fn set_share_mode(&self) -> HRESULT;
    unsafe fn property(&self) -> HRESULT;
    unsafe fn set_property(&self) -> HRESULT;
    unsafe fn set_default(&self, device: PCWSTR, role: ERole) -> HRESULT;
    unsafe fn show(&self, device: PCWSTR, yes: i32) -> HRESULT;
}

/// Held by whoever changes microphones. There is only one usual microphone.
pub(crate) static TURN: Mutex<()> = Mutex::new(());

/// This PC has a microphone that NodeDesk can speak into.
pub fn available() -> bool {
    Windows::start().and_then(|windows| Cable::find(&windows.devices)).is_ok_and(|cable| cable.is_some())
}

/// Undoes what is still in `file`, unless somebody speaks at the moment.
pub fn mend(file: &Path) {
    if let Ok(_turn) = TURN.try_lock() {
        if file.exists() {
            Windows::start().map(|windows| undo(&windows, file)).ok();
        }
    }
}

/// Stays on the thread that opened it. The PC has its own microphone back when this is dropped.
pub struct Voice {
    line: Line,
    buffer: Buffer,
    cable: Cable,
    looked: Instant,
    file: PathBuf,
    kept: Kept,
    moved: bool,
    // In this order after `drop`: nobody else may change microphones before all is back.
    _keeper: Keeper,
    windows: Windows,
    _turn: MutexGuard<'static, ()>,
}

impl Voice {
    /// `rate` is the number of samples per second. What has to be undone goes to `file`.
    pub fn open(rate: u32, file: &Path) -> Result<Self, String> {
        let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let windows = Windows::start().map_err(say)?;
        undo(&windows, file);
        let cable = Cable::find(&windows.devices).map_err(say)?.ok_or("This PC has no virtual microphone.")?;
        let line = Line::open(&cable.end, rate).map_err(say)?;
        let mut kept = Kept::read(file);
        kept.cable = cable.microphone.clone();
        for (role, before) in ROLES.into_iter().zip(&mut kept.before) {
            // If it is the cable, that is what the person wants, or an earlier try to undo it has failed.
            if let Some(now) = windows.usual(eCapture, role).filter(|now| *now != cable.microphone) {
                *before = Some(now);
            }
        }
        // Without this nobody could undo it after a crash.
        kept.write(file).map_err(|error| format!("The own microphone cannot be remembered: {:?}", error.kind()))?;
        let buffer = Buffer::new(rate);
        let keeper = Keeper::start(MICROPHONE, file);
        let mut voice = Self {
            line, buffer, cable, looked: Instant::now(), file: file.into(), kept, moved: false, _keeper: keeper, windows, _turn: turn,
        };
        voice.hush();
        for role in ROLES {
            if voice.windows.usual(eCapture, role).as_ref() != Some(&voice.cable.microphone) {
                voice.windows.choose(&voice.cable.microphone, role).map_err(say)?;
            }
        }
        Ok(voice)
    }

    /// Takes the next samples. Must also be called without any every few milliseconds. After an error, for
    /// example when the cable is gone, nothing more can be played.
    pub fn play(&mut self, samples: &[i16]) -> Result<(), String> {
        if self.looked.elapsed() > LOOK {
            self.looked = Instant::now();
            self.hush();
            self.gather();
        }
        self.buffer.add(samples);
        let playing = self.line.playing().map_err(say)?;
        self.line.write(self.buffer.next(playing)).map_err(say)
    }

    /// Since the last call a program that listened to another microphone has lost that one.
    pub fn moved(&mut self) -> bool {
        std::mem::take(&mut self.moved)
    }

    /// Everybody who listens hears the person, also a program that was told to use a certain microphone. If that one is
    /// gone, programs take the usual one. Most follow by themselves when that changes, and have a moment for it.
    fn gather(&mut self) {
        let into: Vec<_> = self.cable.ends.iter().flat_map(|end| users(end).unwrap_or_default()).collect();
        for microphone in all(&self.windows.devices, eCapture).unwrap_or_default() {
            let Ok(id) = name(&microphone.device) else { continue };
            // If one came back meanwhile, the person at the PC wants it.
            if id == self.cable.microphone || self.kept.hidden.contains(&id) || !elsewhere(&users(&microphone.device).unwrap_or_default(), &into) {
                continue;
            }
            // It comes back first, whatever happens now.
            self.kept.hidden.push(id.clone());
            if self.kept.write(&self.file).is_ok() && self.windows.show(&id, false).is_ok() {
                self.moved = true;
            }
        }
    }

    /// Nobody else may be heard in the cable. Some programs play the sound of the room into it all the time.
    fn hush(&mut self) {
        for end in &self.cable.ends {
            for (name, volume) in others(end).unwrap_or_default() {
                // SAFETY: plain calls without memory of ours.
                if unsafe { volume.GetMute() }.is_ok_and(|mute| !mute.as_bool()) {
                    if !self.kept.muted.contains(&name) {
                        self.kept.muted.push(name);
                        if self.kept.write(&self.file).is_err() {
                            // It would stay silent after a crash.
                            self.kept.muted.pop();
                            continue;
                        }
                    }
                    // SAFETY: as above.
                    unsafe { volume.SetMute(true, std::ptr::null()) }.ok();
                }
            }
        }
    }
}

impl Drop for Voice {
    fn drop(&mut self) {
        undo(&self.windows, &self.file);
    }
}

/// What cannot be undone at the moment stays in the file.
fn undo(windows: &Windows, file: &Path) {
    let mut kept = Kept::read(file);
    let now = ROLES.map(|role| windows.usual(eCapture, role));
    // The usual one may be among them. One that Windows does not know any more is not missed.
    let some = !kept.hidden.is_empty();
    kept.hidden.retain(|id| windows.show(id, true).is_err() && windows.device(id).is_ok());
    for ((role, before), now) in ROLES.into_iter().zip(&mut kept.before).zip(now) {
        // The person may have chosen another one meanwhile.
        let own = before.as_ref().filter(|_| now.as_ref() == Some(&kept.cable));
        if own.is_none() {
            *before = None;
            // Windows likes to take a microphone that has just come back, so the choice is made once more.
            if let Some(now) = now.filter(|_| some) {
                windows.choose(&now, role).ok();
            }
        } else if own.is_some_and(|own| windows.works(own) && windows.choose(own, role).is_ok()) {
            *before = None;
        }
    }
    if !kept.muted.is_empty() {
        let ends = Cable::find(&windows.devices).ok().flatten().map_or(vec![], |cable| cable.ends);
        // Several of one program can have the same name.
        let mut back = vec![];
        for (name, volume) in ends.iter().flat_map(|end| others(end).unwrap_or_default()) {
            // SAFETY: a plain call without memory of ours.
            if kept.muted.contains(&name) && unsafe { volume.SetMute(false, std::ptr::null()) }.is_ok() {
                back.push(name);
            }
        }
        kept.muted.retain(|name| !back.contains(name));
    }
    if kept.is_empty() {
        std::fs::remove_file(file).ok();
    } else {
        kept.write(file).ok();
    }
}

/// What has to be undone.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Kept {
    cable: String,
    /// The microphones of before, in the order of [`ROLES`]. `None` if there is nothing to undo.
    before: [Option<String>; 3],
    /// Programs that were made silent.
    muted: Vec<String>,
    /// Microphones that no program can use meanwhile.
    hidden: Vec<String>,
}

impl Kept {
    fn is_empty(&self) -> bool {
        self.muted.is_empty() && self.hidden.is_empty() && self.before.iter().all(Option::is_none)
    }

    fn read(file: &Path) -> Self {
        Self::parse(&std::fs::read_to_string(file).unwrap_or_default())
    }

    fn parse(text: &str) -> Self {
        let mut kept = Self::default();
        for (what, name) in text.lines().filter_map(|line| line.split_once(' ')) {
            match what {
                "cable" => kept.cable = name.into(),
                "muted" => kept.muted.push(name.into()),
                "hidden" => kept.hidden.push(name.into()),
                role => {
                    let place = role.parse::<usize>().ok().and_then(|role| kept.before.get_mut(role));
                    if let Some(place) = place {
                        *place = Some(name.into());
                    }
                }
            }
        }
        kept
    }

    fn text(&self) -> String {
        let before = self.before.iter().enumerate().filter_map(|(role, name)| Some((role.to_string(), name.as_ref()?)));
        let muted = self.muted.iter().map(|name| ("muted".to_string(), name));
        let hidden = self.hidden.iter().map(|name| ("hidden".to_string(), name));
        let lines = std::iter::once(("cable".to_string(), &self.cable)).chain(before).chain(muted).chain(hidden);
        lines.map(|(what, name)| format!("{what} {name}\n")).collect()
    }

    /// The old file stays whole until the new one is.
    fn write(&self, file: &Path) -> std::io::Result<()> {
        let new = file.with_extension("new");
        std::fs::write(&new, self.text())?;
        std::fs::rename(new, file)
    }
}

/// Everything here needs these two parts of Windows, on this thread.
pub(crate) struct Windows {
    pub(crate) devices: IMMDeviceEnumerator,
    _joined: Joined,
}

/// This thread may use the parts of Windows until this is dropped.
pub(crate) struct Joined(bool);

impl Joined {
    pub(crate) fn now() -> Self {
        // SAFETY: `drop` undoes it. If the thread was set up in another way before, that is fine too.
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Joined {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: `now` ran on this thread.
            unsafe { CoUninitialize() };
        }
    }
}

impl Windows {
    pub(crate) fn start() -> Answer<Self> {
        let joined = Joined::now();
        // SAFETY: this thread may use it now.
        Ok(Self { devices: unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? }, _joined: joined })
    }

    /// The loudspeaker or microphone that programs use for this if they have none of their own.
    pub(crate) fn usual(&self, flow: EDataFlow, role: ERole) -> Option<String> {
        // SAFETY: a plain call.
        unsafe { self.devices.GetDefaultAudioEndpoint(flow, role) }.and_then(|device| name(&device)).ok()
    }

    /// It is there and can be used.
    fn works(&self, device: &str) -> bool {
        // SAFETY: the name lives longer than the call.
        let state = unsafe { self.device(device).and_then(|device| device.GetState()) };
        state.is_ok_and(|state| state == DEVICE_STATE_ACTIVE)
    }

    pub(crate) fn device(&self, id: &str) -> Answer<IMMDevice> {
        // SAFETY: the name lives longer than the call.
        unsafe { self.devices.GetDevice(&HSTRING::from(id)) }
    }

    /// It works, and it is one of these.
    pub(crate) fn has(&self, flow: EDataFlow, id: &str) -> bool {
        let kind = |device: IMMDevice| device.cast::<IMMEndpoint>();
        // SAFETY: a plain call.
        let same = self.device(id).and_then(kind).and_then(|end| unsafe { end.GetDataFlow() }).is_ok_and(|its| its == flow);
        same && self.works(id)
    }

    pub(crate) fn choose(&self, device: &str, role: ERole) -> Answer<()> {
        // SAFETY: the name lives longer than the call.
        unsafe {
            let choice: IChoice = CoCreateInstance(&CHOICE, None, CLSCTX_ALL)?;
            choice.set_default(PCWSTR(HSTRING::from(device).as_ptr()), role).ok()
        }
    }

    /// Whether programs can use this device. The person can do the same in the settings of Windows.
    fn show(&self, device: &str, yes: bool) -> Answer<()> {
        // SAFETY: the name lives longer than the call.
        unsafe {
            let choice: IChoice = CoCreateInstance(&CHOICE, None, CLSCTX_ALL)?;
            choice.show(PCWSTR(HSTRING::from(device).as_ptr()), yes.into()).ok()
        }
    }
}

/// Windows allocates the text and leaves it to us.
fn text(text: PWSTR) -> String {
    // SAFETY: it ends with a zero, and nobody uses it afterwards.
    unsafe {
        let copy = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0 as *const _));
        copy
    }
}

pub(crate) fn name(device: &IMMDevice) -> Answer<String> {
    // SAFETY: a plain call.
    unsafe { device.GetId() }.map(text)
}

/// A virtual cable.
struct Cable {
    /// Where to play into it.
    end: IMMDevice,
    /// All ways into it, also this one.
    ends: Vec<IMMDevice>,
    /// The microphone where it comes out.
    microphone: String,
}

/// Both ends of every virtual cable.
pub(crate) fn cables(devices: &IMMDeviceEnumerator) -> Vec<String> {
    let all = [eRender, eCapture].into_iter().flat_map(|flow| all(devices, flow).unwrap_or_default());
    all.filter(|one| is_cable(&one.origin, &one.driver)).filter_map(|one| name(&one.device).ok()).collect()
}

/// What Windows knows about one device.
struct About<T> {
    device: T,
    origin: String,
    driver: String,
    number: String,
    channels: u16,
}

impl Cable {
    fn find(devices: &IMMDeviceEnumerator) -> Answer<Option<Self>> {
        let (ends, microphones) = (all(devices, eRender)?, all(devices, eCapture)?);
        let Some((end, ends, microphone)) = pair(ends, microphones) else { return Ok(None) };
        Ok(Some(Self { end, ends, microphone: name(&microphone)? }))
    }
}

fn all(devices: &IMMDeviceEnumerator, flow: EDataFlow) -> Answer<Vec<About<IMMDevice>>> {
    // SAFETY: plain calls. Windows allocates the format and leaves it to us.
    unsafe {
        let list = devices.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        let mut all = vec![];
        for n in 0..list.GetCount()? {
            let device = list.Item(n)?;
            let Ok(about) = device.OpenPropertyStore(STGM_READ) else { continue };
            let read = |key| about.GetValue(key).map(|value| value.to_string()).unwrap_or_default();
            let (origin, driver, number) = (read(&ORIGIN), read(&DRIVER), read(&DEVICE));
            let mut channels = 0;
            // Asking for this wakes the driver up, so only one that may be a cable is asked.
            if is_cable(&origin, &driver) {
                if let Ok(format) = device.Activate::<IAudioClient>(CLSCTX_ALL, None).and_then(|client| client.GetMixFormat()) {
                    channels = (*format).nChannels;
                    CoTaskMemFree(Some(format as *const _));
                }
            }
            all.push(About { device, origin, driver, number, channels });
        }
        Ok(all)
    }
}

/// Never true for real hardware, which would play the voice aloud.
fn is_cable(origin: &str, driver: &str) -> bool {
    origin.eq_ignore_ascii_case("ROOT") && driver.to_lowercase().contains("cable")
}

/// The two ends of the first cable: where to play, all ways into it, and the microphone.
fn pair<T: Clone>(ends: Vec<About<T>>, microphones: Vec<About<T>>) -> Option<(T, Vec<T>, T)> {
    microphones.into_iter().filter(|out| is_cable(&out.origin, &out.driver)).find_map(|out| {
        let ways: Vec<_> = ends.iter().filter(|way| is_cable(&way.origin, &way.driver) && way.number == out.number).collect();
        // One with many channels is for something else.
        let best = ways.iter().min_by_key(|way| way.channels.abs_diff(out.channels))?;
        Some((best.device.clone(), ways.iter().map(|way| way.device.clone()).collect(), out.device))
    })
}

/// Everything that other programs play there, with a name that stays the same when they start again.
fn others(end: &IMMDevice) -> Answer<Vec<(String, ISimpleAudioVolume)>> {
    // SAFETY: plain calls.
    unsafe {
        let list = end.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)?.GetSessionEnumerator()?;
        let mut others = vec![];
        for n in 0..list.GetCount()? {
            let Ok(session) = list.GetSession(n).and_then(|session| session.cast::<IAudioSessionControl2>()) else { continue };
            // This also fails for a session that belongs to several programs.
            if session.GetProcessId().is_ok_and(|id| id == std::process::id()) {
                continue;
            }
            if let (Ok(name), Ok(volume)) = (session.GetSessionIdentifier(), session.cast()) {
                others.push((text(name), volume));
            }
        }
        Ok(others)
    }
}

/// The programs that use this device at the moment.
fn users(device: &IMMDevice) -> Answer<Vec<u32>> {
    // SAFETY: plain calls.
    unsafe {
        let list = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)?.GetSessionEnumerator()?;
        let mut users = vec![];
        for n in 0..list.GetCount()? {
            let Ok(session) = list.GetSession(n).and_then(|session| session.cast::<IAudioSessionControl2>()) else { continue };
            if session.GetState().is_ok_and(|state| state == AudioSessionStateActive) {
                // Windows itself has the number 0.
                users.extend(session.GetProcessId().ok().filter(|id| *id != 0));
            }
        }
        Ok(users)
    }
}

/// Somebody listens to a microphone who should hear the person, and it can go. Not if NodeDesk is the only one. And not
/// if a program passes on to the cable what it hears there: nobody knows whether it would find its microphone again.
fn elsewhere(listen: &[u32], into: &[u32]) -> bool {
    listen.iter().any(|id| *id != std::process::id()) && !listen.iter().any(|id| into.contains(id))
}

/// Plays into the cable.
pub(crate) struct Line {
    client: IAudioClient,
    out: IAudioRenderClient,
    room: u32,
}

impl Line {
    pub(crate) fn open(end: &IMMDevice, rate: u32) -> Answer<Self> {
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 1,
            nSamplesPerSec: rate,
            nAvgBytesPerSec: rate.saturating_mul(2),
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let how = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY | AUDCLNT_STREAMFLAGS_NOPERSIST;
        // SAFETY: the format lives longer than the call.
        unsafe {
            let client: IAudioClient = end.Activate(CLSCTX_ALL, None)?;
            // Windows counts in steps of 100 nanoseconds here.
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, how, LATE as i64 * 2 * 10_000, 0, &format, None)?;
            let (out, room) = (client.GetService()?, client.GetBufferSize()?);
            client.Start()?;
            Ok(Self { client, out, room })
        }
    }

    /// So many samples are there and not played yet. Without any, Windows plays silence.
    fn playing(&self) -> Answer<usize> {
        // SAFETY: a plain call.
        unsafe { self.client.GetCurrentPadding() }.map(|count| count as usize)
    }

    pub(crate) fn write(&self, samples: Vec<i16>) -> Answer<()> {
        let count = samples.len().min((self.room as usize).saturating_sub(self.playing()?));
        if count == 0 {
            return Ok(());
        }
        // SAFETY: Windows gives room for exactly so many samples.
        unsafe {
            let place = self.out.GetBuffer(count as u32)?;
            if place.is_null() {
                return Err(Error::from_hresult(E_FAIL));
            }
            place.cast::<i16>().copy_from_nonoverlapping(samples.as_ptr(), count);
            self.out.ReleaseBuffer(count as u32, 0)
        }
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        // SAFETY: started by `open`.
        unsafe { self.client.Stop() }.ok();
    }
}

/// Evens out how the packets come in.
struct Buffer {
    waiting: Vec<i16>,
    early: usize,
    late: usize,
}

impl Buffer {
    fn new(rate: u32) -> Self {
        let samples = |time: usize| rate as usize * time / 1000;
        Self { waiting: vec![], early: samples(EARLY), late: samples(LATE) }
    }

    fn add(&mut self, samples: &[i16]) {
        self.waiting.extend_from_slice(samples);
    }

    /// What to play now, while `playing` samples are not played yet.
    fn next(&mut self, playing: usize) -> Vec<i16> {
        if playing == 0 && self.waiting.len() < self.early {
            return vec![];
        }
        let mut next = std::mem::take(&mut self.waiting);
        // After a hole in the network everything comes at once. Half of the way back leaves room for the next one.
        if playing + next.len() > self.late {
            let old = (playing + next.len() - self.late / 2).min(next.len());
            next.drain(..old);
        }
        next
    }
}

fn say(error: Error) -> String {
    format!("Windows could not play into the virtual microphone ({:#010x}).", error.code().0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn about(device: u32, origin: &str, driver: &str, number: &str, channels: u16) -> About<u32> {
        About { device, origin: origin.into(), driver: driver.into(), number: number.into(), channels }
    }

    #[test]
    fn only_a_virtual_cable_is_used() {
        let speaker = || about(1, "INTELAUDIO", "Realtek(R) Audio", "a", 2);
        let headset = |device| about(device, "USB", "Cable Free Headset", "b", 1);
        let streaming = |device| about(device, "ROOT", "Streaming Microphone", "c", 2);
        let cable = |device, channels| about(device, "ROOT", "Some Virtual Cable", "d", channels);
        assert_eq!(pair(vec![speaker(), headset(2), streaming(3)], vec![headset(4), streaming(5)]), None);
        let found = pair(vec![speaker(), headset(2), cable(6, 16), cable(7, 2)], vec![headset(4), cable(8, 2)]);
        assert_eq!(found, Some((7, vec![6, 7], 8)));
        // Two ends of different ones.
        let other = about(9, "ROOT", "Another Cable", "e", 2);
        assert_eq!(pair(vec![cable(7, 2)], vec![other]), None);
        assert_eq!(pair(vec![], vec![cable(8, 2)]), None);
    }

    #[test]
    fn what_has_to_be_undone_survives_a_restart() {
        let kept = Kept {
            cable: "{0.0.1}.{c}".into(),
            before: [Some("{0.0.1}.{a}".into()), None, Some("{0.0.1}.{b}".into())],
            muted: vec!["{0}|\\Device\\Program Files\\Ünï code.exe%b{0}".into(), "x".into()],
            hidden: vec!["{0.0.1}.{d}".into()],
        };
        assert_eq!(Kept::parse(&kept.text()), kept);
        assert!(!kept.is_empty());
        assert!(Kept { cable: "c".into(), ..Kept::default() }.is_empty());
        assert!(!Kept { hidden: kept.hidden.clone(), ..Kept::default() }.is_empty());
        assert_eq!(Kept::parse("damaged\n7 x\n-1 y\n\n"), Kept::default());
        let folder = std::env::temp_dir().join(format!("nodedesk-voice-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("microphone");
        for _ in 0..2 {
            kept.write(&file).unwrap();
            assert_eq!(Kept::read(&file), kept);
        }
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        std::fs::remove_dir_all(folder).unwrap();
        assert_eq!(Kept::read(&file), Kept::default());
    }

    #[test]
    fn only_who_listens_elsewhere_loses_a_microphone() {
        let own = std::process::id();
        let (meeting, filter) = (own + 1, own + 2);
        assert!(!elsewhere(&[], &[]));
        assert!(!elsewhere(&[own], &[]));
        assert!(!elsewhere(&[filter], &[filter]), "it passes on what it hears");
        assert!(elsewhere(&[meeting], &[filter]));
        assert!(elsewhere(&[own, meeting], &[]));
        assert!(!elsewhere(&[own, filter, meeting], &[filter]), "it needs this microphone afterwards");
    }

    #[test]
    fn packets_may_come_unevenly() {
        // One sample per millisecond.
        let mut buffer = Buffer::new(1000);
        for _ in 0..2 {
            buffer.add(&[1; 20]);
            assert!(buffer.next(0).is_empty());
        }
        buffer.add(&[1; 20]);
        assert_eq!(buffer.next(0).len(), 60);
        // While something plays, all that comes is played after it.
        buffer.add(&[1; 20]);
        assert_eq!(buffer.next(40).len(), 20);
        assert!(buffer.next(40).is_empty());
        // After a hole it waits again.
        buffer.add(&[1; 20]);
        assert!(buffer.next(0).is_empty());
        // Even a very long one. A word brings a tenth of a second from before, and all of it is played at once.
        for _ in 0..500 {
            assert!(buffer.next(0).is_empty());
        }
        buffer.add(&[1; 120]);
        assert_eq!(buffer.next(0).len(), 140);
        // Two seconds at once: only the newest are played.
        let samples: Vec<i16> = (0..2000).collect();
        buffer.add(&samples);
        let next = buffer.next(0);
        assert_eq!((next.len(), next.last()), (100, Some(&1999)));
        // Too much is there already, so nothing is added.
        buffer.add(&[1; 20]);
        assert!(buffer.next(190).is_empty());
    }
}
