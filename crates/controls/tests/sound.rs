//! Listens to what this PC plays. The check plays a very quiet tone itself, and only when somebody asks for it:
//!
//!     cargo test --test sound -- --ignored --nocapture

#![cfg(windows)]

use nodedesk_controls::sound::Sound;
use std::path::Path;
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};

/// Microseconds on the clock that the packets use.
fn now() -> u64 {
    let (mut ticks, mut per_second) = (0, 0);
    unsafe {
        QueryPerformanceCounter(&mut ticks).unwrap();
        QueryPerformanceFrequency(&mut per_second).unwrap();
    }
    (ticks as i128 * 1_000_000 / per_second as i128) as u64
}

/// Plays a tone of 1000 Hz at one five-hundredth of the full level. Returns when it began.
fn play(length: Duration) -> u64 {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
        let device = all.GetDefaultAudioEndpoint(eRender, eConsole).unwrap();
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None).unwrap();
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 2,
            nSamplesPerSec: 48_000,
            nAvgBytesPerSec: 192_000,
            nBlockAlign: 4,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let how = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, how, 1_000_000, 0, &format, None).unwrap();
        let room = client.GetBufferSize().unwrap();
        let render: IAudioRenderClient = client.GetService().unwrap();
        let total = (length.as_secs_f64() * 48_000.0) as u32;
        let mut done = 0;
        let mut begun = 0;
        while done < total {
            let count = (room - client.GetCurrentPadding().unwrap()).min(total - done);
            let start = render.GetBuffer(count).unwrap().cast::<i16>();
            for n in 0..count {
                let wave = (f64::from(done + n) * 1000.0 / 48_000.0 * std::f64::consts::TAU).sin();
                *start.add(n as usize * 2) = (wave * 65.0) as i16;
                *start.add(n as usize * 2 + 1) = (wave * 65.0) as i16;
            }
            render.ReleaseBuffer(count, 0).unwrap();
            if done == 0 {
                begun = now();
                client.Start().unwrap();
            }
            done += count;
            std::thread::sleep(Duration::from_millis(10));
        }
        while client.GetCurrentPadding().unwrap() > 0 {
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(50));
        client.Stop().unwrap();
        begun
    }
}

/// The header that makes a packet playable on its own: AAC, 48 kHz, two channels.
fn header(length: usize) -> [u8; 7] {
    let length = length + 7;
    [0xff, 0xf1, 0x4c, 0x80 | (length >> 11) as u8, (length >> 3) as u8, (length << 5) as u8 | 0x1f, 0xfc]
}

#[test]
#[ignore = "plays a very quiet tone"]
fn a_quiet_tone_arrives_and_silence_does_not() {
    let mut sound = Sound::open().unwrap();
    let format = sound.format();
    assert_eq!((format.rate, format.channels, format.config.as_str()), (48_000, 2, "EZA="));
    // Nothing plays, so nothing comes. If somebody listens to music right now, this check cannot work.
    let begun = Instant::now();
    while begun.elapsed() < Duration::from_secs(2) {
        assert!(sound.next(Duration::from_millis(100)).unwrap().is_none(), "something else is playing on this PC");
    }
    for round in 1..=2 {
        let tone = std::thread::spawn(|| play(Duration::from_secs(2)));
        let (mut file, mut times, mut sent, mut last) = (vec![], vec![], vec![], Instant::now());
        while last.elapsed() < Duration::from_millis(1500) || !tone.is_finished() {
            if let Some(packet) = sound.next(Duration::from_millis(100)).unwrap() {
                sent.push(now());
                times.push(packet.at);
                file.extend(header(packet.data.len()));
                file.extend(packet.data);
                last = Instant::now();
            }
        }
        let started = tone.join().unwrap();
        println!("round {round}: {} packets, {} bytes", times.len(), file.len());
        println!("the first one left {} ms after the tone was started", (sent[0] as i64 - started as i64) / 1000);
        // Behind the tone Windows falls silent and says so by saying nothing. That takes a little longer.
        let late: Vec<_> = sent.iter().zip(&times).map(|(sent, at)| (sent - at) / 1000).collect();
        let (tone, tail) = late.split_at(90);
        println!("sent after the first sample was played: {:?} ms, then {tail:?}", span(tone));
        let steps: Vec<_> = times.windows(2).map(|t| t[1] as i64 - t[0] as i64).collect();
        println!("from packet to packet: {:?} µs", span(&steps));
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("tone{round}.aac"));
        std::fs::write(&path, file).unwrap();
        println!("saved as {}", path.display());
        // Two seconds of tone and about half a second of silence behind it.
        assert!((110..=125).contains(&times.len()));
        assert!(steps.iter().all(|step| (15_000..30_000).contains(step)), "{steps:?}");
    }
}

/// The smallest, the middle and the largest.
fn span<T: Copy + Ord>(values: &[T]) -> (T, T, T) {
    let mut values = values.to_vec();
    values.sort();
    (values[0], values[values.len() / 2], values[values.len() - 1])
}

#[test]
#[ignore = "listens to what this PC plays"]
fn opening_again_and_again_leaves_nothing_behind() {
    let handles = || {
        let mut count = 0;
        unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count).unwrap() };
        count
    };
    let mut counts = vec![];
    let begun = Instant::now();
    for _ in 0..60 {
        let mut sound = Sound::open().unwrap();
        sound.next(Duration::from_millis(10)).unwrap();
        drop(sound);
        counts.push(handles());
    }
    println!("one opening takes {:?}; handles {counts:?}", begun.elapsed() / 60);
    assert!(counts[59] <= counts[19] + 5, "{counts:?}");
}
