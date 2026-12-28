//! The proof that a file is a certain version of NodeDesk.
//!
//! It is a signature of minisign, which is how the updater of Tauri signs. There are two in it. The first one is
//! about the checksum of the file. The second one is about the first and a line that names the file, so nobody can
//! pass off an old version as a new one, or the app of a phone as one of a PC.

use crate::Offer;
use blake2::{Blake2b512, Digest};
use data_encoding::BASE64;
use ring::signature::{UnparsedPublicKey, ED25519};
use semver::Version;
use std::fs::File;
use std::io::Read;
use std::path::Path;

/// Proves without the file that the signature is about `NodeDesk-<version><kind>`. `kind` is ".apk" for a phone.
pub fn named(offer: &Offer, kind: &str, key: &str) -> bool {
    proof(&offer.version, kind, &offer.signature, key).is_some()
}

/// The same, and that the file is this one. Reads all of it, so it needs a thread that may wait.
pub fn check(file: &Path, version: &Version, kind: &str, signature: &str, key: &str) -> Option<()> {
    let (key, signature) = proof(version, kind, signature, key)?;
    let (mut file, mut hash, mut some) = (File::open(file).ok()?, Blake2b512::new(), vec![0; 1 << 20]);
    loop {
        match file.read(&mut some).ok()? {
            0 => break,
            size => hash.update(some.get(..size)?),
        }
    }
    key.verify(&hash.finalize(), &signature).ok()
}

type Key = UnparsedPublicKey<Vec<u8>>;

/// The key and the signature of the file, if the line with the name is signed and right.
fn proof(version: &Version, kind: &str, signature: &str, key: &str) -> Option<(Key, [u8; 64])> {
    let text = |packed: &str| String::from_utf8(BASE64.decode(packed.trim().as_bytes()).ok()?).ok();
    let line = |text: &str, number: usize| BASE64.decode(text.lines().nth(number)?.trim().as_bytes()).ok();
    let (key, packed) = (line(&text(key)?, 1)?, text(signature)?);
    let (signature, whole) = (line(&packed, 1)?, line(&packed, 3)?);
    let comment = packed.lines().nth(2)?.strip_prefix("trusted comment: ")?;

    // Two letters for the method, eight bytes that name the key, then the key or the signature itself.
    let (b"Ed", key) = key.split_at_checked(2)? else { return None };
    let (b"ED", signature) = signature.split_at_checked(2)? else { return None };
    let (name, key) = key.split_at_checked(8)?;
    let (of, signature) = signature.split_at_checked(8)?;
    // The second signature is about both, one after the other. A longer or shorter one would move the line.
    let signature: [u8; 64] = signature.try_into().ok()?;
    let named = format!("file:NodeDesk-{version}{kind}");
    if of != name || !comment.split('\t').any(|part| part == named) {
        return None;
    }
    let key = UnparsedPublicKey::new(&ED25519, key.to_vec());
    key.verify(&[&signature, comment.as_bytes()].concat(), &whole).ok()?;
    Some((key, signature))
}
