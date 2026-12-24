//! The few facts about an H.264 stream that NodeDesk needs, and one repair.
//!
//! Many phone decoders hold back pictures until they are sure that no later
//! picture must be shown first. A host never reorders pictures, but few
//! encoders say so. [`show_at_once`] adds that promise to the stream header, so
//! the phone shows each picture as soon as it has been decoded.

const SPS: u8 = 7;
const PPS: u8 = 8;
const KEY: u8 = 5;

/// The units of an Annex B picture, without start codes.
pub fn units(data: &[u8]) -> Vec<&[u8]> {
    let mut starts = vec![];
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i..i + 3] == [0, 0, 1] {
            starts.push(i);
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut out = Vec::with_capacity(starts.len());
    for (n, start) in starts.iter().enumerate() {
        let end = starts.get(n + 1).copied().unwrap_or(data.len());
        let mut unit = &data[start + 3..end];
        // A unit never ends in zero. Trailing zeros belong to the next start code.
        while let [rest @ .., 0] = unit {
            unit = rest;
        }
        if !unit.is_empty() {
            out.push(unit);
        }
    }
    out
}

fn kind(unit: &[u8]) -> u8 {
    unit.first().map_or(0, |b| b & 0x1f)
}

/// True if a decoder can start with this picture, given its headers.
pub fn is_key(data: &[u8]) -> bool {
    units(data).iter().any(|u| kind(u) == KEY)
}

/// The two stream headers in Annex B form, if this picture carries them.
pub fn headers(data: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let units = units(data);
    let find = |wanted| units.iter().find(|u| kind(u) == wanted).map(|u| [&[0, 0, 0, 1], *u].concat());
    Some((find(SPS)?, find(PPS)?))
}

/// Rewrites every stream header in a picture so that decoders show each
/// picture at once. Pictures without a header, and headers this code does not
/// understand, come back unchanged.
pub fn show_at_once(data: Vec<u8>) -> Vec<u8> {
    let parts = units(&data);
    if !parts.iter().any(|u| kind(u) == SPS) {
        return data;
    }
    let mut out = Vec::with_capacity(data.len() + 32);
    for unit in parts {
        out.extend_from_slice(&[0, 0, 0, 1]);
        match (kind(unit) == SPS).then(|| promise_order(unit)).flatten() {
            Some(better) => out.extend_from_slice(&better),
            None => out.extend_from_slice(unit),
        }
    }
    out
}

/// What the stream header says, for checks and tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Facts {
    pub profile: u8,
    pub level: u8,
    /// Earlier pictures a decoder must keep.
    pub references: u32,
    /// Pictures that may arrive before one that is shown earlier. Unset means unknown.
    pub reordered: Option<u32>,
}

/// `unit` is a stream header without its start code.
pub fn facts(unit: &[u8]) -> Option<Facts> {
    read(&unescape(unit)).map(|h| h.facts)
}

struct Header {
    facts: Facts,
    /// Position of the flag that says whether optional information follows.
    optional: usize,
    /// Position of the promise inside that information, if it is there.
    promise: Option<usize>,
}

fn read(bytes: &[u8]) -> Option<Header> {
    if kind(bytes) != SPS {
        return None;
    }
    let mut r = Reader { bytes, at: 8 };
    let profile = r.bits(8)? as u8;
    r.bits(8)?;
    let level = r.bits(8)? as u8;
    r.ue()?;
    if matches!(profile, 100 | 110 | 122 | 244 | 44 | 83 | 86 | 118 | 128 | 138 | 139 | 134 | 135) {
        let chroma = r.ue()?;
        if chroma == 3 {
            r.bits(1)?;
        }
        r.ue()?;
        r.ue()?;
        r.bits(1)?;
        if r.bits(1)? == 1 {
            for list in 0..if chroma == 3 { 12 } else { 8 } {
                if r.bits(1)? == 1 {
                    let (mut last, mut next) = (8i32, 8i32);
                    for _ in 0..if list < 6 { 16 } else { 64 } {
                        if next != 0 {
                            next = (last + r.se()? + 256).rem_euclid(256);
                        }
                        if next != 0 {
                            last = next;
                        }
                    }
                }
            }
        }
    }
    r.ue()?;
    match r.ue()? {
        0 => {
            r.ue()?;
        }
        1 => {
            r.bits(1)?;
            r.se()?;
            r.se()?;
            for _ in 0..r.ue()?.min(255) {
                r.se()?;
            }
        }
        _ => {}
    }
    let references = r.ue()?;
    r.bits(1)?;
    r.ue()?;
    r.ue()?;
    if r.bits(1)? == 0 {
        r.bits(1)?;
    }
    r.bits(1)?;
    if r.bits(1)? == 1 {
        for _ in 0..4 {
            r.ue()?;
        }
    }
    let optional = r.at;
    let mut header = Header {
        facts: Facts { profile, level, references, reordered: None },
        optional,
        promise: None,
    };
    if r.bits(1)? == 0 {
        return Some(header);
    }
    if r.bits(1)? == 1 && r.bits(8)? == 255 {
        r.bits(32)?;
    }
    if r.bits(1)? == 1 {
        r.bits(1)?;
    }
    if r.bits(1)? == 1 {
        r.bits(4)?;
        if r.bits(1)? == 1 {
            r.bits(24)?;
        }
    }
    if r.bits(1)? == 1 {
        r.ue()?;
        r.ue()?;
    }
    if r.bits(1)? == 1 {
        r.bits(32)?;
        r.bits(32)?;
        r.bits(1)?;
    }
    let mut buffered = false;
    for _ in 0..2 {
        if r.bits(1)? == 1 {
            buffered = true;
            let count = r.ue()?.min(31);
            r.bits(8)?;
            for _ in 0..=count {
                r.ue()?;
                r.ue()?;
                r.bits(1)?;
            }
            r.bits(20)?;
        }
    }
    if buffered {
        r.bits(1)?;
    }
    r.bits(1)?;
    header.promise = Some(r.at);
    if r.bits(1)? == 1 {
        r.bits(1)?;
        for _ in 0..4 {
            r.ue()?;
        }
        header.facts.reordered = Some(r.ue()?);
        r.ue()?;
    }
    Some(header)
}

/// The same stream header with "no picture is ever reordered" written into it.
fn promise_order(unit: &[u8]) -> Option<Vec<u8>> {
    let bytes = unescape(unit);
    let header = read(&bytes)?;
    if header.facts.reordered == Some(0) {
        return None;
    }
    let mut source = Reader { bytes: &bytes, at: 0 };
    let mut w = Writer::default();
    for _ in 0..header.promise.unwrap_or(header.optional) {
        w.bits(source.bits(1)?, 1);
    }
    if header.promise.is_none() {
        // Optional information follows, and none of its first eight parts is present.
        w.bits(1, 1);
        w.bits(0, 8);
    }
    w.bits(1, 1);
    w.bits(1, 1);
    for value in [2, 1, 16, 16, 0, header.facts.references.max(1)] {
        w.ue(value);
    }
    w.bits(1, 1);
    Some(escape(&w.bytes))
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn bits(&mut self, count: usize) -> Option<u32> {
        let mut value = 0u32;
        for _ in 0..count {
            let byte = *self.bytes.get(self.at / 8)?;
            value = value << 1 | u32::from(byte >> (7 - self.at % 8) & 1);
            self.at += 1;
        }
        Some(value)
    }

    fn ue(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while self.bits(1)? == 0 {
            zeros += 1;
            if zeros > 31 {
                return None;
            }
        }
        Some((1u32 << zeros) - 1 + self.bits(zeros)?)
    }

    fn se(&mut self) -> Option<i32> {
        let value = self.ue()?;
        let half = value.div_ceil(2) as i32;
        Some(if value % 2 == 1 { half } else { -half })
    }
}

#[derive(Default)]
struct Writer {
    bytes: Vec<u8>,
    at: usize,
}

impl Writer {
    fn bits(&mut self, value: u32, count: usize) {
        for i in (0..count).rev() {
            if self.at.is_multiple_of(8) {
                self.bytes.push(0);
            }
            let bit = (value >> i & 1) as u8;
            self.bytes[self.at / 8] |= bit << (7 - self.at % 8);
            self.at += 1;
        }
    }

    fn ue(&mut self, value: u32) {
        let length = 32 - (value + 1).leading_zeros() as usize;
        self.bits(0, length - 1);
        self.bits(value + 1, length);
    }
}

/// Removes the bytes that keep a start code from appearing by accident.
fn unescape(unit: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(unit.len());
    let mut zeros = 0;
    for &byte in unit {
        if zeros >= 2 && byte == 3 {
            zeros = 0;
            continue;
        }
        zeros = if byte == 0 { zeros + 1 } else { 0 };
        out.push(byte);
    }
    out
}

/// Puts those bytes back.
fn escape(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() + 4);
    let mut zeros = 0;
    for &byte in bytes {
        if zeros == 2 && byte <= 3 {
            out.push(3);
            zeros = 0;
        }
        zeros = if byte == 0 { zeros + 1 } else { 0 };
        out.push(byte);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Real headers for 1920 x 1200 from the encoders NodeDesk may meet.
    const SEEN: [(&str, &str, Option<u32>); 5] = [
        ("software", "6742c032da01e0097b0110000003001000000303c8f1832a", Some(0)),
        ("software with reordering", "67640032acd94078025ec044000003000400000300f03c60c658", Some(2)),
        ("NVIDIA", "674d40329590078025ec04400000fa00003a9838000005b8d80001e8482ef2e0a0", None),
        ("Intel", "27640032ac2b603c012f6022000003000200000300793b43865c", Some(0)),
        ("Windows", "6742c03295a01e0097a10000030001000003003c0da08846a0", Some(0)),
    ];

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
    }

    #[test]
    fn every_header_ends_up_promising_the_order() {
        for (name, header, before) in SEEN {
            let unit = hex(header);
            let old = facts(&unit).unwrap_or_else(|| panic!("{name}: not understood"));
            assert_eq!(old.level, 0x32, "{name}");
            assert_eq!(old.reordered, before, "{name}");
            let stream = [&[0, 0, 0, 1][..], &unit, &[0, 0, 0, 1, 0x68, 0xce, 0x0f, 0x13, 0x20, 0, 0, 1, 0x65, 0x88, 0x80]].concat();
            let better = show_at_once(stream);
            let parts = units(&better);
            assert_eq!(parts.len(), 3, "{name}: every unit must still be there");
            assert_eq!(parts[1], [0x68, 0xce, 0x0f, 0x13, 0x20], "{name}");
            assert_eq!(facts(parts[0]), Some(Facts { reordered: Some(0), ..old }), "{name}");
            assert!(is_key(&better), "{name}");
            // Doing it twice changes nothing.
            assert_eq!(show_at_once(better.clone()), better, "{name}");
        }
    }

    #[test]
    fn pictures_without_a_header_are_untouched() {
        let picture = vec![0, 0, 0, 1, 0x41, 0x9a, 0x02, 0, 0, 3, 1];
        assert_eq!(show_at_once(picture.clone()), picture);
        assert!(!is_key(&picture));
        assert_eq!(headers(&picture), None);
        assert_eq!(show_at_once(vec![]), Vec::<u8>::new());
    }

    #[test]
    fn a_broken_header_is_passed_on_instead_of_crashing() {
        for unit in [&[0x67][..], &[0x67, 0x64], &[0x67, 0x64, 0, 0x32, 0, 0, 0, 0x80]] {
            let stream = [&[0, 0, 0, 1], unit].concat();
            assert_eq!(units(&show_at_once(stream)).first().copied(), units(&[&[0, 0, 0, 1], unit].concat()).first().copied());
            assert_eq!(facts(unit), None);
        }
    }

    #[test]
    fn units_are_found_with_short_and_long_start_codes() {
        let data = [0, 0, 1, 9, 16, 0, 0, 0, 1, 0x67, 1, 2, 0, 0, 1, 0x68, 3, 0, 0, 1];
        assert_eq!(units(&data), [&[9, 16][..], &[0x67, 1, 2], &[0x68, 3]]);
        let (sps, pps) = headers(&data).unwrap();
        assert_eq!((sps, pps), (vec![0, 0, 0, 1, 0x67, 1, 2], vec![0, 0, 0, 1, 0x68, 3]));
        assert!(units(&[]).is_empty());
    }

    #[test]
    fn escaping_round_trips() {
        for raw in [vec![0, 0, 0, 0, 0, 1], vec![0, 0, 3, 0, 0, 3], vec![1, 0, 0, 2, 9, 0, 0]] {
            let safe = escape(&raw);
            assert!(!safe.windows(3).any(|w| w[0] == 0 && w[1] == 0 && w[2] < 3), "{safe:?}");
            assert_eq!(unescape(&safe), raw);
        }
    }

    #[test]
    fn numbers_round_trip() {
        let mut w = Writer::default();
        for v in [0, 1, 2, 7, 8, 254, 65535] {
            w.ue(v);
        }
        let mut r = Reader { bytes: &w.bytes, at: 0 };
        for v in [0, 1, 2, 7, 8, 254, 65535] {
            assert_eq!(r.ue(), Some(v));
        }
    }
}
