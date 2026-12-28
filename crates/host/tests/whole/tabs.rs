//! One device with several PCs open at the same time.

use super::*;

impl Phone {
    /// Opens another PC beside the ones that are open.
    fn beside(&self, pc: &Pc) -> Self {
        let (tell, seen) = unbounded_channel();
        let viewer = self.viewer.another(Arc::new(Collect(tell, self.downloads.clone())));
        viewer.connect(&pc.link.id(), WANT);
        Self { viewer, link: self.link.clone(), account: self.account.clone(), seen, downloads: self.downloads.clone(), answer: true }
    }

    /// Which PCs are there, as the list says.
    fn there(&self) -> Vec<String> {
        let devices = self.viewer.overview().devices.into_iter();
        let mut there: Vec<_> = devices.filter(|other| other.here == Some(Here::Yes)).map(|other| other.device.id).collect();
        there.sort();
        there
    }
}

fn ids<const N: usize>(pcs: [&Pc; N]) -> Vec<String> {
    let mut ids: Vec<_> = pcs.iter().map(|pc| pc.link.id()).collect();
    ids.sort();
    ids
}

#[tokio::test(flavor = "multi_thread")]
async fn two_pcs_are_open_and_the_one_behind_costs_nothing() {
    let world = World::new().await;
    let (one, mut first) = world.both().await;
    let two = world.pc(&new_key()).await;
    first.account.refresh();
    until("the second PC in the list", || first.account.knows(&two.link.id()).then_some(())).await;
    for pc in [&one, &two] {
        pc.pretend.busy.store(true, SeqCst);
    }
    first.connect(&one);
    first.picture().await;
    first.viewer.send(ToHost::Pause { on: true });
    let mut second = first.beside(&two);
    second.picture().await;
    for pc in [&one, &two] {
        assert_eq!(pc.host.status().connected, Some(first.link.id()), "both stay connected");
    }
    assert_eq!(first.there(), ids([&one, &two]));

    first.listen(Duration::from_millis(600)).await;
    let quiet = first.listen(Duration::from_secs(1)).await;
    assert!(!quiet.iter().any(|seen| matches!(seen, Seen::Picture(_) | Seen::Sound)), "{quiet:?}");
    second.picture().await;
    let busy = second.listen(Duration::from_millis(500)).await;
    assert!(!busy.iter().any(|seen| account(seen).is_some()), "only the first one hears about the devices");

    // What somebody does goes to the PC in front, and to no other.
    one.pretend.applied.lock().unwrap().clear();
    second.viewer.send(input(Input::Text { text: "only here".into() }));
    let text = vec![Input::Text { text: "only here".into() }];
    until("the text", || (*two.pretend.applied.lock().unwrap() == text).then_some(())).await;
    assert!(one.pretend.applied.lock().unwrap().is_empty());

    // The other way round, without a new connection.
    second.viewer.send(ToHost::Pause { on: true });
    first.viewer.send(ToHost::Pause { on: false });
    let mut again = false;
    let back = first.wait("a picture", |seen| match seen {
        Seen::Picture(picture) => Some(picture.clone()),
        Seen::Event(event) => { again |= event["e"] == "link"; None }
        _ => None,
    });
    assert!(back.await.key && !again);

    // Closing one does not touch the other.
    first.viewer.disconnect();
    assert_eq!(first.link("ended").await.as_deref(), Some("closed"));
    until("nobody at the first PC", || one.host.status().connected.is_none().then_some(())).await;
    second.viewer.send(ToHost::Pause { on: false });
    second.picture().await;
    assert!(!first.viewer.connected_or_trying() && first.viewer.any_connected_or_trying());
    assert!(first.there().contains(&two.link.id()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pc_that_breaks_off_does_not_disturb_the_other_one() {
    let world = World::new().await;
    let (one, mut first) = world.both().await;
    let two = world.pc(&new_key()).await;
    first.account.refresh();
    until("the second PC in the list", || first.account.knows(&two.link.id()).then_some(())).await;
    first.connect(&one);
    first.picture().await;
    let mut second = first.beside(&two);
    second.picture().await;
    one.link.close().await;
    first.link("reconnecting").await;
    second.listen(Duration::from_millis(100)).await;
    two.pretend.busy.store(true, SeqCst);
    second.picture().await;
    assert!(first.there().contains(&two.link.id()));
    let seen = second.listen(Duration::from_millis(500)).await;
    assert!(!seen.iter().any(|seen| matches!(seen, Seen::Event(event) if event["e"] == "link")), "{seen:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_signs_out_leaves_every_pc() {
    let world = World::new().await;
    let (one, mut first) = world.both().await;
    let two = world.pc(&new_key()).await;
    first.account.refresh();
    until("the second PC in the list", || first.account.knows(&two.link.id()).then_some(())).await;
    first.connect(&one);
    first.link("connected").await;
    let mut second = first.beside(&two);
    second.link("connected").await;
    first.account.sign_out();
    first.link("ended").await;
    second.link("ended").await;
    until("nobody", || (!first.viewer.any_connected_or_trying()).then_some(())).await;
}
