//! Completes the stream header. Few encoders say which colours their numbers
//! stand for, and a decoder that has to guess shows wrong ones in small pictures.

use nodedesk_wire::h264;

/// The highest level that common phones decode, times ten.
const HIGHEST_LEVEL: u8 = 51;

/// Takes a picture that went through [`h264::show_at_once`], so that the
/// header has its optional part. Everything but the header stays as it is.
pub fn complete(data: Vec<u8>) -> Vec<u8> {
    let units = h264::units(&data);
    if !units.iter().any(|u| is_header(u)) {
        return data;
    }
    let mut out = Vec::with_capacity(data.len() + 16);
    for unit in units {
        out.extend_from_slice(&[0, 0, 0, 1]);
        match is_header(unit).then(|| with_colours(unit)).flatten() {
            Some(better) => out.extend_from_slice(&better),
            None => out.extend_from_slice(unit),
        }
    }
    out
}

fn is_header(unit: &[u8]) -> bool {
    unit.first().is_some_and(|b| b & 0x1f == 7)
}

/// Writes "BT.709, limited range" into a header.
fn with_colours(unit: &[u8]) -> Option<Vec<u8>> {
    let mut bits = unpack(unit);
    let mut r = Reader { bits: &bits, at: 8 };
    let profile = r.take(8)?;
    r.take(8)?;
    let level = r.at;
    let highest = r.take(8)?.min(u32::from(HIGHEST_LEVEL));
    r.number()?;
    if profile == 100 {
        // Only ordinary 4:2:0 pictures with 8 bits are expected here.
        let format = [r.number()?, r.number()?, r.number()?, r.take(2)?];
        if format != [1, 0, 0, 0] {
            return None;
        }
    }
    r.number()?;
    match r.number()? {
        0 => drop(r.number()?),
        2 => {}
        _ => return None,
    }
    r.number()?;
    r.take(1)?;
    r.number()?;
    r.number()?;
    if r.take(1)? == 0 {
        r.take(1)?;
    }
    r.take(1)?;
    if r.take(1)? == 1 {
        for _ in 0..4 {
            r.number()?;
        }
    }
    if r.take(1)? == 0 {
        return None;
    }
    if r.take(1)? == 1 && r.take(8)? == 255 {
        r.take(32)?;
    }
    if r.take(1)? == 1 {
        r.take(1)?;
    }
    let from = r.at;
    if r.take(1)? == 1 {
        r.take(4)?;
        if r.take(1)? == 1 {
            r.take(24)?;
        }
    }
    let to = r.at;
    let mut colours = vec![];
    // Present, no special video format, limited range, colours follow: 709 in all three respects.
    for (value, count) in [(1, 1), (5, 3), (0, 1), (1, 1), (1, 8), (1, 8), (1, 8)] {
        colours.extend(to_bits(value, count));
    }
    bits.splice(from..to, colours);
    bits.splice(level..level + 8, to_bits(highest, 8));
    Some(pack(bits))
}

struct Reader<'a> {
    bits: &'a [bool],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, count: usize) -> Option<u32> {
        let bits = self.bits.get(self.at..self.at + count)?;
        self.at += count;
        Some(bits.iter().fold(0, |value, bit| value << 1 | u32::from(*bit)))
    }

    /// A number of variable length. The signed ones are skipped the same way.
    fn number(&mut self) -> Option<u32> {
        let zeros = self.bits.get(self.at..)?.iter().take(32).position(|bit| *bit)?;
        self.at += zeros;
        Some(self.take(zeros + 1)?.wrapping_sub(1))
    }
}

fn to_bits(value: u32, count: usize) -> impl Iterator<Item = bool> {
    (0..count).rev().map(move |i| value >> i & 1 == 1)
}

/// The bits of a unit without the bytes that keep a start code from appearing by accident.
fn unpack(unit: &[u8]) -> Vec<bool> {
    let mut zeros = 0;
    let mut bits = Vec::with_capacity(unit.len() * 8);
    for &byte in unit {
        if zeros >= 2 && byte == 3 {
            zeros = 0;
            continue;
        }
        zeros = if byte == 0 { zeros + 1 } else { 0 };
        bits.extend(to_bits(u32::from(byte), 8));
    }
    bits
}

fn pack(mut bits: Vec<bool>) -> Vec<u8> {
    // The end is marked by a one that is followed by zeros up to the next whole byte.
    while bits.last() == Some(&false) {
        bits.pop();
    }
    let mut out = vec![];
    let mut zeros = 0;
    for eight in bits.chunks(8) {
        let byte = eight.iter().enumerate().fold(0, |byte, (i, bit)| byte | u8::from(*bit) << (7 - i));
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

    /// Real headers of encoders, for 1920 x 1200 unless noted.
    const SEEN: [(&str, &str); 7] = [
        ("hardware", "27640032ac2b403c012f60281000000300100000078e840016e300005b8d9bdef83b438654"),
        ("hardware, quality only", "27640032ac2b603c012f6022000003000200000300793b43865c"),
        ("other hardware", "67640032ac2b403c012f602d4040405000003e80001d4c00f1c2aa"),
        ("Windows", "67640032ac2b403c012f6022000003000200000300f01b41108d40"),
        ("Windows, baseline", "6742c03295a01e0097a10000030001000003003c0da08846a0"),
        ("no optional part", "674d40329590078025ec04400000fa00003a9838000005b8d80001e8482ef2e0a0"),
        ("software", "67640032acd94078025ec044000003000400000300f03c60c658"),
    ];

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
    }

    fn as_sent(header: &[u8]) -> Vec<u8> {
        let picture = [&[0, 0, 0, 1], header, &[0, 0, 0, 1, 0x68, 0xce, 0x0f], &[0, 0, 1, 0x65, 0x88, 0x80]].concat();
        complete(h264::show_at_once(picture))
    }

    #[test]
    fn every_header_names_the_colours_and_keeps_the_rest() {
        for (name, header) in SEEN {
            let before = h264::facts(&hex(header)).unwrap();
            let data = as_sent(&hex(header));
            let units = h264::units(&data);
            assert_eq!(units.len(), 3, "{name}");
            assert_eq!(units[1..], [&[0x68, 0xce, 0x0f][..], &[0x65, 0x88, 0x80]], "{name}");
            let after = h264::facts(units[0]).unwrap();
            assert_eq!(after, h264::Facts { reordered: Some(0), ..before }, "{name}");
            let text: String = unpack(units[0]).iter().map(|b| if *b { '1' } else { '0' }).collect();
            assert!(text.contains(&["110101", "00000001", "00000001", "00000001"].concat()), "{name}: {text}");
            assert_eq!(complete(data.clone()), data, "{name}: twice changes nothing");
        }
    }

    #[test]
    fn the_level_stays_within_what_phones_decode() {
        let mut header = hex(SEEN[0].1);
        for (level, expected) in [(40, 40), (51, 51), (52, 51), (62, 51)] {
            header[3] = level;
            assert_eq!(h264::facts(h264::units(&as_sent(&header))[0]).unwrap().level, expected);
        }
    }

    #[test]
    fn other_data_is_passed_on() {
        let picture = vec![0, 0, 0, 1, 0x41, 0x9a, 0x02, 0, 0, 3, 1];
        assert_eq!(complete(picture.clone()), picture);
        assert_eq!(complete(vec![]), Vec::<u8>::new());
        for broken in [&[0x67][..], &[0x67, 0x64], &[0x67, 0x64, 0, 0x32, 0, 0, 0, 0x80]] {
            let picture = [&[0, 0, 0, 1], broken].concat();
            assert_eq!(h264::units(&complete(picture.clone())), h264::units(&picture));
        }
    }
}
