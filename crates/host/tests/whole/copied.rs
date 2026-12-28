//! Pictures in the shared clipboard, and turning it off.

use super::*;
use nodedesk_wire::{COPIED, MAX_COPIED};

/// Nobody on the way looks inside, so any bytes do.
fn picture(size: usize, seed: u8) -> Vec<u8> {
    (0..size).map(|n| (n as u8).wrapping_mul(31) ^ (n >> 8) as u8 ^ seed).collect()
}

impl Phone {
    fn copies(&self, png: &[u8]) {
        self.viewer.copied(Some(png.into()));
    }

    /// Whether the PC can paste what was copied last.
    async fn pasteable(&mut self) -> bool {
        self.wait("an answer about the picture", |seen| match seen {
            Seen::Event(e) if e["e"] == "copied" => e["there"].as_bool(),
            _ => None,
        })
        .await
    }

    async fn pasted(&mut self) -> Vec<u8> {
        self.wait("a copied picture", |seen| match seen { Seen::Copied(png) => Some(png.clone()), _ => None }).await
    }
}

fn arrived(pc: &Pc) -> Vec<Vec<u8>> {
    std::mem::take(&mut pc.pretend.pictures.lock().unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copied_picture_goes_in_both_directions() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    phone.picture().await;
    for (size, seed) in [(5_000_000, 1), (1, 2), (300_000, 3)] {
        let png = picture(size, seed);
        phone.copies(&png);
        assert!(phone.pasteable().await);
        assert!(arrived(&pc) == [&png[..]], "it is there before the phone hears so");
        *pc.pretend.picture.lock().unwrap() = Some(png.clone());
        assert!(phone.pasted().await == png);
    }
    // A file beside it does not mind.
    let file = files(&world, "phone", &[("a.bin", &picture(3_000_000, 4))]);
    phone.viewer.give(sources(&file));
    phone.copies(&picture(2_000_000, 5));
    assert!(phone.pasteable().await);
    pc.pretend.downloads.becomes(&["a.bin"]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn only_what_was_copied_last_arrives() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    phone.connect(&pc);
    phone.picture().await;
    let (large, small) = (picture(MAX_COPIED, 1), picture(1000, 2));
    phone.copies(&large);
    phone.copies(&small);
    assert!(phone.pasteable().await);
    assert!(arrived(&pc) == [&small[..]]);

    // Text counts, too.
    phone.copies(&large);
    phone.viewer.copied(None);
    phone.copies(&small);
    assert!(phone.pasteable().await);
    assert!(arrived(&pc) == [&small[..]]);

    // One that is too large, or that the PC cannot use.
    phone.copies(&picture(MAX_COPIED + 1, 3));
    assert!(!phone.pasteable().await);
    assert!(arrived(&pc).is_empty());
    phone.copies(&[]);
    assert!(!phone.pasteable().await);
    phone.viewer.disconnect();
    phone.link("ended").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_goes_over_while_the_pc_does_not_share() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    pc.pretend.apart.store(true, SeqCst);
    phone.connect(&pc);
    assert_eq!(phone.message("share").await["on"], false);
    let offered = files(&world, "pc", &[("a.txt", b"a")]);
    *pc.pretend.copied.lock().unwrap() = Some("secret".into());
    *pc.pretend.files.lock().unwrap() = Some(offered.clone());
    phone.viewer.send(ToHost::Clipboard { text: "from the phone".into() });
    phone.copies(b"picture");
    assert!(!phone.pasteable().await);
    until("the PC looked at both", || pc.pretend.files.lock().unwrap().is_none().then_some(())).await;
    *pc.pretend.picture.lock().unwrap() = Some(b"secret".into());
    let seen = phone.listen(Duration::from_millis(500)).await;
    let quiet = |s: &Seen| match s {
        Seen::Copied(_) => false,
        Seen::Event(e) => !["clipboard", "files"].contains(&e["message"]["t"].as_str().unwrap_or_default()),
        _ => true,
    };
    assert!(seen.iter().all(quiet), "{seen:?}");
    assert!(arrived(&pc).is_empty() && pc.pretend.pasted.lock().unwrap().is_empty());

    // On again. What was copied before stays where it is.
    pc.pretend.apart.store(false, SeqCst);
    assert_eq!(phone.message("share").await["on"], true);
    *pc.pretend.files.lock().unwrap() = Some(offered);
    assert_eq!(phone.message("files").await["files"][0]["name"], "a.txt");
    phone.copies(b"picture");
    assert!(phone.pasteable().await);

    // Turning it off takes the offer back.
    pc.pretend.apart.store(true, SeqCst);
    assert_eq!(phone.message("files").await["files"], serde_json::json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_older_phone_gets_no_pictures() {
    let world = World::new().await;
    let (pc, phone) = world.both().await;
    let mut old = phone.greet(&pc, false).await;
    assert!(old.welcomed().await);
    *pc.pretend.picture.lock().unwrap() = Some(picture(1000, 1));
    let look = async {
        loop {
            let (kind, _) = old.session.next_stream().await.unwrap();
            assert_ne!(kind, COPIED);
        }
    };
    assert!(timeout(Duration::from_secs(1), look).await.is_err());
    // Without a connection, the person hears at once that nothing arrives.
    let mut alone = world.phone("Alone").await;
    alone.viewer.connect(&"0".repeat(64), WANT);
    alone.copies(b"picture");
    assert!(!alone.pasteable().await);
}
