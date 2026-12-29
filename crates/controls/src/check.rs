//! Which loudspeakers and microphones this PC has, which of them it uses, and how loud they are at the moment.
//! Nothing of what a microphone hears is kept or handed on here, only how loud it is.

use crate::voice::{cables, name, Joined, Windows, ROLES, TURN};
use nodedesk_wire::{SoundDevice, SoundKind};
use windows::core::Result as Answer;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

/// Stays on the thread that opened it. The microphone of the PC is open as long as this exists.
pub struct Check {
    speaker: Option<Meter>,
    microphone: Option<Meter>,
    windows: Windows,
}

impl Check {
    pub fn begin() -> Result<Self, String> {
        let windows = Windows::start().map_err(|error| format!("Windows does not say what it plays on ({:#010x}).", error.code().0))?;
        Ok(Self { speaker: None, microphone: None, windows })
    }

    /// All loudspeakers and all microphones. From now on the levels are those of the ones that are used. Takes some
    /// 20 ms.
    pub fn devices(&mut self) -> (Vec<SoundDevice>, Vec<SoundDevice>) {
        let cables = cables(&self.windows.devices);
        let list = |flow| self.list(flow, &cables).unwrap_or_default();
        let (speakers, microphones) = (list(eRender), list(eCapture));
        let turn = |meter: &mut Option<Meter>, flow| {
            let used = self.windows.usual(flow, eConsole);
            if meter.as_ref().map(|meter| &meter.id) != used.as_ref() {
                *meter = used.and_then(|id| Meter::open(&self.windows, id, flow).ok());
            }
        };
        turn(&mut self.speaker, eRender);
        turn(&mut self.microphone, eCapture);
        (speakers, microphones)
    }

    /// The ends of a virtual cable are only for NodeDesk, so they are left out unless one of them is used.
    fn list(&self, flow: EDataFlow, cables: &[String]) -> Answer<Vec<SoundDevice>> {
        let used = self.windows.usual(flow, eConsole);
        let mut all = vec![];
        // SAFETY: plain calls.
        unsafe {
            let list = self.windows.devices.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
            for n in 0..list.GetCount()? {
                let device = list.Item(n)?;
                let Ok(id) = name(&device) else { continue };
                let used = used.as_ref() == Some(&id);
                if used || !cables.contains(&id) {
                    let about = device.OpenPropertyStore(STGM_READ).and_then(|about| about.GetValue(&PKEY_Device_FriendlyName));
                    all.push(SoundDevice { id, name: about.map(|name| name.to_string()).unwrap_or_default(), used });
                }
            }
        }
        Ok(all)
    }

    /// Of the loudspeaker and of the microphone, from 0 to 100.
    pub fn levels(&mut self) -> (u8, u8) {
        let level = |meter: &mut Option<Meter>| match meter.as_ref().map(Meter::level) {
            Some(Ok(level)) => level,
            // It was unplugged. The next look at the devices finds another one.
            Some(Err(_)) => {
                *meter = None;
                0
            }
            None => 0,
        };
        (level(&mut self.speaker), level(&mut self.microphone))
    }
}

struct Meter {
    id: String,
    meter: IAudioMeterInformation,
    /// Windows measures a microphone only while somebody listens to it.
    listening: Option<(IAudioClient, IAudioCaptureClient)>,
}

impl Meter {
    fn open(windows: &Windows, id: String, flow: EDataFlow) -> Answer<Self> {
        // SAFETY: the format is ours until it is given back, and everything else lives longer than the calls.
        unsafe {
            let device = windows.device(&id)?;
            let meter = device.Activate(CLSCTX_ALL, None)?;
            let listening = if flow == eCapture {
                let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
                let format = client.GetMixFormat()?;
                // Windows counts in steps of 100 nanoseconds here.
                let opened = client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_NOPERSIST, 5_000_000, 0, format, None);
                CoTaskMemFree(Some(format as *const _));
                opened?;
                let capture = client.GetService()?;
                client.Start()?;
                Some((client, capture))
            } else {
                None
            };
            Ok(Self { id, meter, listening })
        }
    }

    fn level(&self) -> Answer<u8> {
        // SAFETY: what was heard is given back at once, and nobody looks at it.
        unsafe {
            if let Some((_, capture)) = &self.listening {
                while capture.GetNextPacketSize()? > 0 {
                    let (mut start, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                    capture.GetBuffer(&mut start, &mut frames, &mut flags, None, None)?;
                    capture.ReleaseBuffer(frames)?;
                }
            }
            self.meter.GetPeakValue().map(percent)
        }
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        if let Some((client, _)) = &self.listening {
            // SAFETY: started by `open`.
            unsafe { client.Stop() }.ok();
        }
    }
}

/// The loudness as people hear it: 0 is a thousandth of the loudest, 100 is the loudest.
fn percent(peak: f32) -> u8 {
    // What is no number becomes 0.
    ((20.0 * peak.max(0.0).log10() + 60.0) / 60.0 * 100.0).round().clamp(0.0, 100.0) as u8
}

/// All programs use this one from now on, unless they have one of their own. The settings of Windows do the same.
/// Refused for a microphone while the programs hear a device.
pub fn choose(kind: SoundKind, id: &str) -> Result<(), String> {
    let flow = if kind == SoundKind::Speaker { eRender } else { eCapture };
    let _turn = match kind {
        SoundKind::Microphone => Some(TURN.try_lock().map_err(|_| "The programs hear a device at the moment.")?),
        SoundKind::Speaker => None,
    };
    let failed = |error: windows::core::Error| format!("Windows did not take another device for sound ({:#010x}).", error.code().0);
    let windows = Windows::start().map_err(failed)?;
    if !windows.has(flow, id) {
        return Err("The chosen device for sound is not there any more.".into());
    }
    ROLES.into_iter().try_for_each(|role| windows.choose(id, role)).map_err(failed)
}

const RATE: u32 = 22_050;

/// Plays two short tones. Returns at once.
pub fn chime() {
    let play = || {
        let _joined = Joined::now();
        let tones = tones();
        // SAFETY: the sound lives until it is over, because this call waits for that.
        let _ = unsafe { PlaySoundW(windows::core::PCWSTR(tones.as_ptr().cast()), None, SND_MEMORY | SND_NODEFAULT | SND_SYNC) };
    };
    std::thread::Builder::new().name("nodedesk-chime".into()).spawn(play).ok();
}

/// As the content of a WAV file.
fn tones() -> Vec<u8> {
    let long = RATE as usize / 3;
    let samples = [660.0f32, 880.0].into_iter().flat_map(|tone| {
        (0..long).map(move |n| {
            // Without a soft beginning and end it would click.
            let edge = (n.min(long - n) as f32 / (RATE as f32 / 50.0)).min(1.0);
            ((n as f32 * tone * std::f32::consts::TAU / RATE as f32).sin() * edge * 8_000.0) as i16
        })
    });
    let data: Vec<u8> = samples.flat_map(i16::to_le_bytes).collect();
    let size = data.len() as u32;
    let mut file = vec![];
    file.extend(b"RIFF");
    file.extend((36 + size).to_le_bytes());
    file.extend(b"WAVEfmt ");
    for number in [16, 0x0001_0001, RATE, RATE * 2, 0x0010_0002] {
        file.extend(u32::to_le_bytes(number));
    }
    file.extend(b"data");
    file.extend(size.to_le_bytes());
    file.extend(data);
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_is_what_people_hear() {
        assert_eq!([0.0, 0.0005, 0.001, 0.0316, 1.0, 2.0].map(percent), [0, 0, 0, 50, 100, 100]);
        assert_eq!([f32::NAN, -1.0].map(percent), [0, 0]);
    }

    #[test]
    fn the_tones_are_a_whole_file() {
        let file = tones();
        let number = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!((number(4) + 8, number(40) + 44), (file.len(), file.len()));
        assert_eq!((&file[8..12], &file[36..40], number(24)), (&b"WAVE"[..], &b"data"[..], 22_050));
        let samples: Vec<_> = file[44..].as_chunks::<2>().0.iter().map(|two| i16::from_le_bytes(*two)).collect();
        assert!(samples[0] == 0 && samples.last().unwrap().abs() < 500);
        let loudest = samples.iter().max().unwrap();
        assert!((7_900..=8_000).contains(loudest), "{loudest}");
    }

    /// Opens no microphone.
    #[test]
    fn the_devices_of_this_pc_have_names_and_one_of_them_is_used() {
        let check = Check::begin().unwrap();
        let cables = cables(&check.windows.devices);
        for flow in [eRender, eCapture] {
            let all = check.list(flow, &cables).unwrap();
            println!("{all:?}");
            assert!(all.iter().all(|one| !one.id.is_empty() && !one.name.is_empty()));
            assert_eq!(all.iter().filter(|one| one.used).count(), usize::from(check.windows.usual(flow, eConsole).is_some()));
            assert!(all.iter().all(|one| check.windows.has(flow, &one.id)));
            assert!(!all.iter().any(|one| check.windows.has(if flow == eRender { eCapture } else { eRender }, &one.id)));
        }
        if let Some(id) = check.windows.usual(eRender, eConsole) {
            let level = Meter::open(&check.windows, id, eRender).unwrap().level().unwrap();
            println!("{level}");
            assert!(level <= 100);
        }
    }

    #[test]
    fn a_device_that_is_not_there_is_not_chosen() {
        // Without the check Windows would take any name.
        for kind in [SoundKind::Speaker, SoundKind::Microphone] {
            assert!(choose(kind, "{0.0.0.00000000}.{nobody}").is_err());
        }
    }
}
