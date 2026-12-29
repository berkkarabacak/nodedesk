//! Keeps the loudspeakers of this PC silent while somebody at another device hears what it plays.
//!
//! The programs here go on playing, and Windows still lets NodeDesk listen, because it does so before the switch that
//! makes a device silent. The volume stays as it is. What was switched is in a file until it is switched back.

use crate::keeper::{Keeper, LOUDSPEAKERS};
use crate::voice::{name, Joined};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use windows::core::{Result as Answer, HSTRING};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

/// What is silent at the moment. There is one for all who want silence.
static NOW: Mutex<Option<Now>> = Mutex::new(None);

struct Now {
    /// So many want it.
    users: usize,
    file: PathBuf,
    /// The devices that NodeDesk has switched. If one of them is loud all the same, the person here wants to hear it.
    ours: Vec<String>,
    /// Is there as soon as something was switched.
    keeper: Option<Keeper>,
}

/// As long as one of these exists, the PC is silent.
pub struct Quiet(());

impl Quiet {
    /// What has to be undone goes to `file`. The program must call [`crate::keeper::keeper`] first of all.
    pub fn begin(file: &Path) -> Self {
        let mut now = hold();
        match now.as_mut() {
            Some(now) => now.users += 1,
            None => {
                undo(file);
                *now = Some(Now { users: 1, file: file.into(), ours: read(file), keeper: None });
            }
        }
        Self(())
    }

    /// Makes the device silent that the PC plays on now. Has to be called at first and whenever that may be another one.
    pub fn look(&self) -> Result<(), String> {
        let mut now = hold();
        let Some(now) = now.as_mut() else { return Ok(()) };
        let windows = Windows::start().map_err(say)?;
        let (name, switch) = windows.usual().map_err(say)?;
        if silent(&switch) || now.ours.contains(&name) {
            return Ok(());
        }
        now.ours.push(name);
        // Without this nobody could undo it after a crash.
        if let Err(error) = write(&now.file, &now.ours) {
            now.ours.pop();
            return Err(format!("What was silent cannot be remembered: {:?}", error.kind()));
        }
        if now.keeper.is_none() {
            now.keeper = Some(Keeper::start(LOUDSPEAKERS, &now.file));
        }
        // SAFETY: a plain call without memory of ours.
        unsafe { switch.SetMute(true, std::ptr::null()) }.map_err(say)
    }
}

impl Drop for Quiet {
    fn drop(&mut self) {
        let mut now = hold();
        if let Some(some) = now.as_mut() {
            some.users -= 1;
            if some.users == 0 {
                undo(&some.file);
                *now = None;
            }
        }
    }
}

/// Undoes what is still in `file`, unless the PC has to be silent at the moment.
pub fn mend(file: &Path) {
    let now = hold();
    if now.is_none() && file.exists() {
        undo(file);
    }
}

/// A device that is not there now, such as a headset, stays in the file until it is.
fn undo(file: &Path) {
    let mut ours = read(file);
    if ours.is_empty() {
        return;
    }
    if let Ok(windows) = Windows::start() {
        ours.retain(|name| {
            // SAFETY: a plain call without memory of ours.
            let back = windows.switch(name).and_then(|switch| unsafe { switch.SetMute(false, std::ptr::null()) });
            back.is_err()
        });
    }
    if ours.is_empty() {
        std::fs::remove_file(file).ok();
    } else {
        write(file, &ours).ok();
    }
}

fn read(file: &Path) -> Vec<String> {
    std::fs::read_to_string(file).unwrap_or_default().lines().filter(|line| !line.is_empty()).map(Into::into).collect()
}

/// The old file stays whole until the new one is.
fn write(file: &Path, ours: &[String]) -> std::io::Result<()> {
    let new = file.with_extension("new");
    std::fs::write(&new, ours.join("\n"))?;
    std::fs::rename(new, file)
}

fn hold() -> MutexGuard<'static, Option<Now>> {
    NOW.lock().unwrap_or_else(PoisonError::into_inner)
}

fn say(error: windows::core::Error) -> String {
    format!("Windows could not make the loudspeakers silent ({:#010x}).", error.code().0)
}

fn silent(switch: &IAudioEndpointVolume) -> bool {
    // SAFETY: a plain call.
    unsafe { switch.GetMute() }.is_ok_and(|mute| mute.as_bool())
}

struct Windows {
    devices: IMMDeviceEnumerator,
    _joined: Joined,
}

impl Windows {
    fn start() -> Answer<Self> {
        let joined = Joined::now();
        // SAFETY: this thread may use it now.
        Ok(Self { devices: unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? }, _joined: joined })
    }

    /// The device that this PC plays on, the same that [`crate::sound::Sound`] listens to.
    fn usual(&self) -> Answer<(String, IAudioEndpointVolume)> {
        // SAFETY: a plain call.
        let device = unsafe { self.devices.GetDefaultAudioEndpoint(eRender, eConsole)? };
        Ok((name(&device)?, volume(&device)?))
    }

    fn switch(&self, name: &str) -> Answer<IAudioEndpointVolume> {
        // SAFETY: the name lives longer than the call.
        volume(&unsafe { self.devices.GetDevice(&HSTRING::from(name))? })
    }
}

fn volume(device: &IMMDevice) -> Answer<IAudioEndpointVolume> {
    // SAFETY: a plain call.
    unsafe { device.Activate(CLSCTX_ALL, None) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sound::Sound;
    use crate::voice::Line;
    use std::time::Duration;

    /// Nobody hears it. It does nothing where somebody listens to something, and where there is no sound output.
    #[test]
    #[ignore = "makes the loudspeakers of this PC silent for two seconds"]
    fn a_silent_pc_is_still_heard_at_the_viewer() {
        let file = std::env::temp_dir().join(format!("nodedesk-quiet-{}", std::process::id()));
        let Ok(windows) = Windows::start() else { return };
        let Ok((name, switch)) = windows.usual() else { return println!("no sound output") };
        let before = silent(&switch);
        let mut sound = Sound::open().unwrap();
        if sound.next(Duration::from_millis(500)).unwrap().is_some() {
            return println!("something plays already");
        }
        let first = Quiet::begin(&file);
        first.look().unwrap();
        let second = Quiet::begin(&file);
        second.look().unwrap();
        assert!(silent(&switch));
        assert_eq!(read(&file), if before { vec![] } else { vec![name.clone()] });
        // SAFETY: a plain call.
        let device = unsafe { windows.devices.GetDevice(&HSTRING::from(name.as_str())) }.unwrap();
        let line = Line::open(&device, 48_000).unwrap();
        let tone: Vec<i16> = (0..9_600).map(|n| if n / 50 % 2 == 0 { 2_000 } else { -2_000 }).collect();
        line.write(tone).unwrap();
        let heard = sound.next(Duration::from_secs(1)).unwrap();
        drop(second);
        let still = silent(&switch);
        drop(first);
        assert!(heard.is_some(), "the viewer hears nothing");
        assert!(still, "one of the two still wants silence");
        assert_eq!((silent(&switch), file.exists()), (before, false));
    }

    #[test]
    fn what_is_silent_is_remembered() {
        let file = std::env::temp_dir().join(format!("nodedesk-quiet-file-{}", std::process::id()));
        assert!(read(&file).is_empty());
        write(&file, &["{0.0.0}.{a}".into(), "{0.0.0}.{b}".into()]).unwrap();
        assert_eq!(read(&file), ["{0.0.0}.{a}", "{0.0.0}.{b}"]);
        // These devices do not exist, so they wait in the file.
        mend(&file);
        assert_eq!(read(&file).len(), 2);
        std::fs::remove_file(&file).unwrap();
    }
}
