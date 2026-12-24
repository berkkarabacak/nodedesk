//! Reads the size of the picture from the header of an H.264 stream. A decoder
//! must be told the size before its first picture.

/// Reads single bits. Every method returns `None` at the end of the data.
struct Bits {
    data: Vec<u8>,
    at: usize,
}

impl Bits {
    /// `unit` still has the extra byte 3 that keeps start codes out of the data.
    fn new(unit: &[u8]) -> Self {
        let mut data = Vec::with_capacity(unit.len());
        for byte in unit {
            if !(*byte == 3 && data.ends_with(&[0, 0])) {
                data.push(*byte);
            }
        }
        Self { data, at: 0 }
    }

    fn take(&mut self, count: u32) -> Option<u32> {
        let mut value = 0;
        for _ in 0..count {
            let byte = self.data.get(self.at / 8)?;
            value = value << 1 | u32::from(byte >> (7 - self.at % 8) & 1);
            self.at += 1;
        }
        Some(value)
    }

    fn flag(&mut self) -> Option<bool> {
        self.take(1).map(|bit| bit == 1)
    }

    /// A number with as many leading zeros as it has further digits.
    fn number(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while !self.flag()? {
            zeros += 1;
        }
        let start = 1u32.checked_shl(zeros)? - 1;
        start.checked_add(self.take(zeros)?)
    }

    fn signed(&mut self) -> Option<i64> {
        let number = i64::from(self.number()?);
        Some(if number % 2 == 1 { number / 2 + 1 } else { -(number / 2) })
    }

    fn skip_scaling_list(&mut self, length: u32) -> Option<()> {
        let (mut last, mut next) = (8, 8);
        for _ in 0..length {
            if next != 0 {
                next = (last + self.signed()?).rem_euclid(256);
            }
            if next != 0 {
                last = next;
            }
        }
        Some(())
    }
}

/// `header` is the SPS with its start code, as [`nodedesk_wire::h264::headers`] returns it.
pub fn size(header: &[u8]) -> Option<(u32, u32)> {
    let mut bits = Bits::new(header.strip_prefix(&[0, 0, 0, 1])?.get(1..)?);
    let profile = bits.take(8)?;
    bits.take(16)?; // limits and level
    bits.number()?; // id
    let mut colour = 1;
    if [100, 110, 122, 244, 44, 83, 86, 118, 128, 138, 139, 134, 135].contains(&profile) {
        colour = bits.number()?;
        if colour == 3 {
            bits.flag()?;
        }
        bits.number()?; // depth of brightness
        bits.number()?; // depth of colour
        bits.flag()?;
        if bits.flag()? {
            for list in 0..if colour == 3 { 12 } else { 8 } {
                if bits.flag()? {
                    bits.skip_scaling_list(if list < 6 { 16 } else { 64 })?;
                }
            }
        }
    }
    bits.number()?; // length of picture numbers
    match bits.number()? {
        0 => drop(bits.number()?),
        1 => {
            bits.flag()?;
            bits.signed()?;
            bits.signed()?;
            for _ in 0..bits.number()? {
                bits.signed()?;
            }
        }
        _ => {}
    }
    bits.number()?; // remembered pictures
    bits.flag()?;
    let columns = bits.number()?.checked_add(1)?;
    let rows = bits.number()?.checked_add(1)?;
    let fields = if bits.flag()? { 1 } else { 2 };
    if fields == 2 {
        bits.flag()?;
    }
    bits.flag()?;
    let mut cut = [0; 4];
    if bits.flag()? {
        for side in &mut cut {
            *side = bits.number()?;
        }
    }
    let (x, y) = match colour {
        1 => (2, 2),
        2 => (2, 1),
        _ => (1, 1),
    };
    let edge = |blocks: u32, unit: u32, cut: [u32; 2]| {
        blocks.checked_mul(16)?.checked_sub(cut[0].checked_add(cut[1])?.checked_mul(unit)?)
    };
    let width = edge(columns, x, [cut[0], cut[1]])?;
    let height = edge(rows.checked_mul(fields)?, y * fields, [cut[2], cut[3]])?;
    let sane = 16..=8192;
    (sane.contains(&width) && sane.contains(&height)).then_some((width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(hex: &str) -> Vec<u8> {
        let digits = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap());
        [0, 0, 0, 1].into_iter().chain(digits).collect()
    }

    #[test]
    fn real_headers_give_their_size() {
        // From five different encoders, all 1920x1200.
        for hex in [
            "6742c032da01e0097b0110000003001000000303c8f1832a",
            "67640032acd94078025ec044000003000400000300f03c60c658",
            "674d40329590078025ec04400000fa00003a9838000005b8d80001e8482ef2e0a0",
            "27640032ac2b603c012f6022000003000200000300793b43865c",
            "6742c03295a01e0097a10000030001000003003c0da08846a0",
        ] {
            assert_eq!(size(&header(hex)), Some((1920, 1200)), "{hex}");
        }
    }

    #[test]
    fn damaged_headers_are_refused() {
        let good = header("67640032acd94078025ec044000003000400000300f03c60c658");
        assert_eq!(size(&good[4..]), None, "no start code");
        for length in 0..14 {
            assert_eq!(size(&good[..length]), None, "cut to {length}");
        }
        // Whatever the bytes are, there is an answer and no crash.
        for place in 5..good.len() {
            for value in 0..=255 {
                let mut bad = good.clone();
                bad[place] = value;
                size(&bad);
            }
        }
        assert_eq!(size(&[&good[..8], &[0; 64]].concat()), None);
    }
}
