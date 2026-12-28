//! The checksum of a file. It is made of blocks, so that nobody has to read a whole film again after a break: the
//! SHA-256 of the SHA-256 values of all blocks, one after the other.

use nodedesk_wire::post::BLOCK;
use ring::digest::{digest, Context, SHA256};

/// The SHA-256 of one block.
pub type Value = [u8; 32];

/// Works out the checksum while the bytes come by.
#[derive(Clone)]
pub struct Check {
    blocks: Vec<Value>,
    /// The block that is not full yet, and how much of it there is.
    open: Context,
    filled: usize,
}

impl Check {
    pub fn new() -> Self {
        Self::after(vec![])
    }

    /// Goes on behind these full blocks.
    pub fn after(blocks: Vec<Value>) -> Self {
        Self { blocks, open: Context::new(&SHA256), filled: 0 }
    }

    pub fn add(&mut self, mut data: &[u8]) {
        while !data.is_empty() {
            let room = (BLOCK as usize).saturating_sub(self.filled);
            let (now, later) = data.split_at(room.min(data.len()));
            self.open.update(now);
            self.filled += now.len();
            if self.filled == BLOCK as usize {
                self.close();
            }
            data = later;
        }
    }

    /// The values of all full blocks so far.
    pub fn blocks(&self) -> &[Value] {
        &self.blocks
    }

    /// The file ends here.
    pub fn end(mut self) -> String {
        if self.filled > 0 {
            self.close();
        }
        of(&self.blocks)
    }

    fn close(&mut self) {
        let full = std::mem::replace(&mut self.open, Context::new(&SHA256)).finish();
        let mut value = Value::default();
        value.copy_from_slice(full.as_ref());
        self.blocks.push(value);
        self.filled = 0;
    }
}

impl Default for Check {
    fn default() -> Self {
        Self::new()
    }
}

/// The checksum of a file, or of the part of it with these blocks.
pub fn of(blocks: &[Value]) -> String {
    hex(digest(&SHA256, blocks.as_flattened()).as_ref())
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A value from the notes.
pub(crate) fn from_hex(text: &str) -> Option<Value> {
    let mut value = Value::default();
    if text.len() != 2 * value.len() || !text.is_ascii() {
        return None;
    }
    for (at, byte) in value.iter_mut().enumerate() {
        *byte = u8::from_str_radix(text.get(2 * at..2 * at + 2)?, 16).ok()?;
    }
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: usize = 1 << 20;

    /// Worked out by a small script that does not know this crate.
    #[test]
    fn the_values_are_those_of_the_contract() {
        let zeros = vec![0; 10 * MIB];
        for (data, value) in [
            (&b""[..], "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
            (b"abc", "4f8b42c22dd3729b519ba6f68d2da7cc5b2d606d05daed5ad5128cc03e6c6358"),
            (&zeros[..4 * MIB], "c7e946d101855255d919ef0c70718633adf77d3dfb3adeeecf5d0cb4e951be58"),
            (&zeros[..4 * MIB + 1], "14a4d47f23a30177885d9820122f17d2d3a55fe63f7f5c27b95f689e0b2accd6"),
            (&zeros[..8 * MIB], "03ae066c707c588592d9e27aa2444ca98423e0999024f1ceaa11a153790b37de"),
            (&zeros, "cfbbdae2c77066b55ee0bca512cfca2299904017a44f1dc362f4cc4e3924925d"),
        ] {
            let mut check = Check::new();
            check.add(data);
            assert_eq!(check.end(), value, "{} bytes", data.len());
        }
    }

    #[test]
    fn it_does_not_matter_in_which_pieces_the_bytes_come_or_where_it_went_on() {
        let data: Vec<u8> = (0..9 * MIB + 7).map(|n| (n % 251) as u8).collect();
        let mut whole = Check::new();
        whole.add(&data);
        let mut pieces = Check::new();
        data.chunks(99_991).for_each(|piece| pieces.add(piece));
        assert_eq!(pieces.blocks(), whole.blocks());
        assert_eq!(whole.blocks().len(), 2);
        // The part that is here already has a checksum of its own, and the end is the same.
        let mut later = Check::after(whole.blocks().to_vec());
        let mut part = Check::new();
        part.add(&data[..8 * MIB]);
        assert_eq!(of(later.blocks()), part.end());
        later.add(&data[8 * MIB..]);
        let end = whole.end();
        assert_eq!((later.end(), pieces.end()), (end.clone(), end));
    }
}
