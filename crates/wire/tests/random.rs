//! Nonsense from the other side of a connection. Release builds stop at a panic, so nothing that reads it may have
//! one. The nonsense is the same in every run, and a failure prints the seed that made it.

use nodedesk_wire::{cut, files, fit, frame, h264, look::Look, parse, post::Post, Picture, SoundPacket, ToHost, ToViewer};
use serde_json::Value;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};

/// Random enough for this, and it needs no library (xorshift).
struct Dice(u64);

impl Dice {
    fn new(seed: u64) -> Self {
        // Similar seeds would begin with similar numbers, and zero would stay zero.
        Self((seed + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15))
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, end: usize) -> usize {
        (self.next() >> 16) as usize % end.max(1)
    }

    fn one_of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())]
    }

    fn bytes(&mut self, most: usize) -> Vec<u8> {
        (0..self.below(most + 1)).map(|_| self.next() as u8).collect()
    }
}

/// Runs `check` with many seeds.
fn many(count: u64, check: impl Fn(&mut Dice)) {
    for seed in 0..count {
        let done = catch_unwind(AssertUnwindSafe(|| check(&mut Dice::new(seed))));
        if let Err(panic) = done {
            eprintln!("It was the seed {seed}. To look at it alone: check(&mut Dice::new({seed}))");
            resume_unwind(panic);
        }
    }
}

fn read_all(body: &[u8]) {
    if let Some(message) = parse::<ToHost>(body) {
        assert_eq!(parse::<ToHost>(&frame(&message)[4..]), Some(message));
    }
    if let Some(message) = parse::<ToViewer>(body) {
        assert_eq!(parse::<ToViewer>(&frame(&message)[4..]), Some(message));
    }
    if let Some(message) = parse::<Post>(body) {
        assert_eq!(parse::<Post>(&frame(&message)[4..]), Some(message));
    }
    if let Some(message) = parse::<Look>(body) {
        assert_eq!(parse::<Look>(&frame(&message)[4..]), Some(message));
    }
}

/// Changes, drops or replaces something somewhere inside.
fn spoil(value: &mut Value, dice: &mut Dice) {
    match value {
        Value::Object(fields) if !fields.is_empty() && dice.below(4) > 0 => {
            let name = fields.keys().nth(dice.below(fields.len())).cloned().unwrap();
            if dice.below(5) == 0 {
                fields.remove(&name);
            } else {
                spoil(&mut fields[&name], dice);
            }
        }
        Value::Array(all) if !all.is_empty() && dice.below(4) > 0 => {
            let at = dice.below(all.len());
            spoil(&mut all[at], dice);
        }
        _ => {
            *value = match dice.below(9) {
                0 => Value::Null,
                1 => (dice.next() as i64).into(),
                2 => dice.next().into(),
                3 => (dice.next() as f64 / 7.0).into(),
                4 => dice.one_of(&[0i64, -1, 65_536, 4_294_967_296]).into(),
                5 => Value::Array(vec![]),
                6 => serde_json::json!({ "k": "text", "n": "got", "t": "hello" }),
                7 => String::from_utf8_lossy(&dice.bytes(20)).into_owned().into(),
                _ => (dice.below(2) == 0).into(),
            }
        }
    }
}

#[test]
fn messages_from_a_damaged_or_wicked_sender() {
    let examples: Vec<Value> = serde_json::from_str(include_str!("messages.json")).unwrap();
    many(60_000, |dice| {
        let mut json = examples[dice.below(examples.len())]["json"].clone();
        (0..=dice.below(3)).for_each(|_| spoil(&mut json, dice));
        let mut body = json.to_string().into_bytes();
        read_all(&body);
        // And no longer JSON at all.
        for _ in 0..=dice.below(4) {
            let at = dice.below(body.len());
            body[at] = dice.next() as u8;
        }
        body.truncate(dice.below(body.len() * 2));
        read_all(&body);
    });
}

#[test]
fn records_come_back_as_they_were() {
    many(40_000, |dice| {
        let bytes = dice.bytes(60);
        if let Some(picture) = Picture::from_body(&bytes) {
            assert_eq!(Picture::from_body(&picture.to_bytes()[4..]), Some(picture));
        }
        if let Some(packet) = SoundPacket::from_body(&bytes) {
            assert_eq!(SoundPacket::from_body(&packet.to_bytes()[4..]), Some(packet));
        }
        let samples: Vec<i16> = bytes.iter().map(|b| i16::from(*b) << 8 | 7).collect();
        assert_eq!(SoundPacket::plain(1, &samples).samples(), samples);
        SoundPacket { at: 0, data: bytes }.samples();
    });
}

#[test]
fn pictures_that_no_encoder_would_make() {
    // Real headers, so that the reading gets further than the first byte.
    let whole: [&[u8]; 3] = [
        &[0x67, 0x42, 0xc0, 0x28, 0xda, 0x01, 0xe0, 0x08, 0x9f, 0x97, 0x01, 0x10],
        &[0x68, 0xce, 0x3c, 0x80],
        &[0x65, 0x88, 0x84, 0x00, 0x10],
    ];
    many(60_000, |dice| {
        let mut data = vec![];
        for _ in 0..dice.below(5) {
            data.extend_from_slice(dice.one_of(&[&[0, 0, 0, 1][..], &[0, 0, 1], &[0, 0], &[]]));
            let mut unit = dice.one_of(&whole).to_vec();
            for _ in 0..dice.below(4) {
                let at = dice.below(unit.len());
                unit[at] = dice.one_of(&[0, 1, 3, 0xff, 0x67, 0x80]) ^ dice.one_of(&[0, 0, 0x55]);
            }
            unit.truncate(dice.below(unit.len() + 6).max(1));
            data.extend(unit);
            data.extend(dice.bytes(12));
        }
        for unit in h264::units(&data) {
            h264::facts(unit);
        }
        h264::facts(&data);
        h264::is_key(&data);
        h264::headers(&data);
        let units = h264::units(&data).len();
        assert_eq!(h264::units(&h264::show_at_once(data)).len(), units);
    });
}

#[test]
fn no_name_of_a_file_leaves_the_folder() {
    const PIECES: [&str; 30] = [
        "/", "\\", "..", ".", ":", " ", "\0", "\n", "CON", "con", "nul", "COM1", "lpt9", "aux.", ".txt", ".exe", "*?<>|\"",
        "\u{202e}", "\u{feff}", "é", "👋", "desktop.ini", "C:", "\\\\server", "a", "Ünal", "\u{a0}", "\u{3000}", "CONIN$",
        "longer than all the others, so that many of them reach the limit",
    ];
    many(40_000, |dice| {
        let name: String = (0..dice.below(12)).map(|_| dice.one_of(&PIECES)).collect();
        let clean = files::clean(&name);
        let what = format!("{name:?} became {clean:?}");
        assert!(!clean.is_empty() && clean.len() <= 181, "{what}");
        assert!(!clean.contains(['/', '\\', ':', '*', '?', '<', '>', '|', '"', '\u{202e}', '\u{feff}']), "{what}");
        assert!(!clean.contains(|c: char| c.is_control()) && !clean.ends_with(['.', ' ']), "{what}");
        let stem = clean.split('.').next().unwrap().trim_end().to_uppercase();
        assert!(!["CON", "NUL", "AUX", "PRN", "COM1", "LPT9", "CONIN$"].contains(&stem.as_str()), "{what}");
        // The longest may lose a letter to the mark in front of it.
        if clean.len() <= 180 {
            assert_eq!(files::clean(&clean), clean, "a clean name stays the same");
        }
        let cut = cut(&name, dice.below(40));
        assert!(name.starts_with(cut));
    });
}

#[test]
fn a_picture_fits_whatever_the_sizes_are() {
    many(40_000, |dice| {
        let mut size = |most: usize| (dice.below(most) as u32, dice.below(most) as u32);
        let (screen, limit) = (size(9000), size(5000));
        let (w, h) = fit(screen, limit);
        assert!(w >= 2 && h >= 2 && w % 2 == 0 && h % 2 == 0, "{screen:?} in {limit:?} is {w} x {h}");
        // Even numbers may be one more.
        assert!(w <= limit.0.max(2) + 1 && h <= limit.1.max(2) + 1, "{screen:?} in {limit:?} is {w} x {h}");
        fit((dice.next() as u32, dice.next() as u32), (dice.next() as u32, dice.next() as u32));
    });
}
