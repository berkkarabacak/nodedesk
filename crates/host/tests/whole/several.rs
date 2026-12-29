//! Several devices see and control one PC at the same time.

use super::*;

/// How many devices may see the screen at the same time.
const GUESTS: usize = 8;

/// Who is connected, as the window of the PC shows it.
async fn here(pc: &Pc, devices: &[&Phone]) {
    let ids: Vec<_> = devices.iter().map(|device| device.link.id()).collect();
    until("the right ones are connected", || {
        let shown = pc.latest.lock().unwrap().as_ref().is_some_and(|status| status.connected == ids);
        (shown && pc.host.status().connected == ids).then_some(())
    })
    .await;
}

fn text(text: &str) -> Input {
    Input::Text { text: text.into() }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_device_comes_and_the_first_one_stays() {
    let world = World::new().await;
    let mut tablet = world.phone("Tablet").await;
    let (pc, mut phone) = world.both().await;
    pc.pretend.busy.store(true, SeqCst);
    phone.connect(&pc);
    phone.picture().await;
    here(&pc, &[&phone]).await;
    tablet.connect(&pc);
    tablet.picture().await;
    here(&pc, &[&phone, &tablet]).await;

    // Each of them has a picture of its own, on a screen of its own.
    tablet.viewer.send(ToHost::Display { id: 2 });
    let other = |s: &Seen| matches!(s, Seen::Picture(p) if p.data[0] == 2);
    tablet.all("the second screen", &[&other]).await;
    let seen = phone.listen(Duration::from_millis(500)).await;
    let shown = pictures(&seen);
    assert!(shown.len() > 5 && shown.iter().all(|picture| picture.data[0] == 1), "{} pictures", shown.len());
    assert!(!seen.iter().any(|s| matches!(s, Seen::Event(e) if e["e"] == "link")), "the first one did not notice");
    assert_eq!(pc.pretend.open.load(SeqCst), 2);

    // Both of them control it.
    pc.pretend.applied.lock().unwrap().clear();
    phone.viewer.send(input(text("phone")));
    until("the first one", || (*pc.pretend.applied.lock().unwrap() == [text("phone")]).then_some(())).await;
    tablet.viewer.send(input(text("tablet")));
    until("the second one", || (pc.pretend.applied.lock().unwrap().last() == Some(&text("tablet"))).then_some(())).await;

    // One leaves and lets go of its keys. The other one goes on, and the PC stays awake for it.
    assert_eq!(pc.pretend.released.load(SeqCst), 0);
    phone.viewer.disconnect();
    here(&pc, &[&tablet]).await;
    assert_eq!(pc.pretend.released.load(SeqCst), 1);
    until("one screen", || (pc.pretend.open.load(SeqCst) == 1).then_some(())).await;
    assert_eq!(pc.pretend.awake.lock().unwrap().last(), Some(&(true, true)));
    tablet.listen(Duration::from_millis(300)).await;
    tablet.picture().await;
    tablet.viewer.disconnect();
    here(&pc, &[]).await;
    assert_eq!(pc.pretend.awake.lock().unwrap().last(), Some(&(true, false)));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slow_device_does_not_slow_down_the_other_one() {
    let world = World::new().await;
    let mut tablet = world.phone("Tablet").await;
    let (pc, mut phone) = world.both().await;
    pc.pretend.busy.store(true, SeqCst);
    phone.connect(&pc);
    phone.picture().await;
    // It does not say any more that it has shown a picture, as if its line were full.
    phone.answer = false;
    phone.listen(Duration::from_millis(700)).await;
    tablet.connect(&pc);
    tablet.picture().await;
    let ids: Vec<_> = pictures(&tablet.listen(Duration::from_secs(2)).await).iter().map(|picture| picture.id).collect();
    assert!(ids.len() > 40, "only {} pictures in 2 seconds", ids.len());
    assert!(ids.windows(2).all(|w| w[1] == w[0] + 1), "pictures got lost");
    assert!(pictures(&phone.listen(Duration::from_millis(300)).await).is_empty());
    here(&pc, &[&phone, &tablet]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_pc_sends_away_one_or_all() {
    let world = World::new().await;
    let (mut tablet, mut watch) = (world.phone("Tablet").await, world.phone("Watch").await);
    let (pc, mut phone) = world.both().await;
    for device in [&mut phone, &mut tablet, &mut watch] {
        device.connect(&pc);
        device.picture().await;
    }
    here(&pc, &[&phone, &tablet, &watch]).await;
    pc.host.end_session(Some(&tablet.link.id())).await;
    assert_eq!(tablet.link("ended").await.as_deref(), Some("endedThere"));
    here(&pc, &[&phone, &watch]).await;
    // It does not come back by itself, and nobody else is meant.
    assert_eq!(tablet.greet(&pc, true).await.refused().await, Some(End::EndedThere));
    pc.host.end_session(Some("nobody")).await;
    here(&pc, &[&phone, &watch]).await;

    // Removed from the account: only this one.
    pc.account.remove(&watch.link.id()).await.unwrap();
    assert_eq!(watch.link("ended").await.as_deref(), Some("removed"));
    here(&pc, &[&phone]).await;
    tablet.connect(&pc);
    tablet.picture().await;
    here(&pc, &[&phone, &tablet]).await;
    pc.host.end_session(None).await;
    for device in [&mut phone, &mut tablet] {
        assert_eq!(device.link("ended").await.as_deref(), Some("endedThere"));
        assert_eq!(device.greet(&pc, true).await.refused().await, Some(End::EndedThere));
    }
    here(&pc, &[]).await;

    for device in [&mut phone, &mut tablet] {
        device.connect(&pc);
        device.picture().await;
    }
    pc.host.allow(false);
    for device in [&mut phone, &mut tablet] {
        assert_eq!(device.link("ended").await.as_deref(), Some("off"));
    }
    here(&pc, &[]).await;
}

/// The newest one gets in, and the one that is here for the longest time has to leave.
#[tokio::test(flavor = "multi_thread")]
async fn there_is_room_for_eight() {
    let world = World::new().await;
    let mut devices = vec![];
    for n in 0..=GUESTS {
        devices.push(world.phone(&format!("Phone {n}")).await);
    }
    let pc = world.pc(&new_key()).await;
    let mut last = devices.pop().unwrap();
    for device in &mut devices {
        device.connect(&pc);
        device.picture().await;
    }
    here(&pc, &devices.iter().collect::<Vec<_>>()).await;
    // One that comes back by itself takes the place of nobody.
    assert_eq!(last.greet(&pc, true).await.refused().await, Some(End::Replaced));
    here(&pc, &devices.iter().collect::<Vec<_>>()).await;
    // One that is here already needs no other place.
    devices[3].connect(&pc);
    devices[3].picture().await;
    let mut back = devices.remove(3);
    devices.push(back);
    here(&pc, &devices.iter().collect::<Vec<_>>()).await;
    last.connect(&pc);
    last.picture().await;
    assert_eq!(devices[0].link("ended").await.as_deref(), Some("replaced"));
    back = devices.remove(0);
    devices.push(last);
    here(&pc, &devices.iter().collect::<Vec<_>>()).await;
    assert_eq!(back.greet(&pc, true).await.refused().await, Some(End::Replaced));
}

/// The programs hear this device, and the window of the PC says so.
async fn hears(pc: &Pc, device: Option<&Phone>) {
    let id = device.map(|device| device.link.id());
    until("the right one is heard", || {
        let shown = pc.latest.lock().unwrap().as_ref().is_some_and(|status| status.microphone == id);
        let voices = pc.pretend.voices.load(SeqCst);
        (shown && pc.host.status().microphone == id && voices == u32::from(id.is_some())).then_some(())
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_programs_hear_the_microphone_that_was_turned_on_last() {
    let world = World::new().await;
    let mut tablet = world.phone("Tablet").await;
    let (pc, mut phone) = world.both().await;
    for device in [&mut phone, &mut tablet] {
        device.connect(&pc);
        device.picture().await;
    }
    let first = phone.viewer.speak(16_000);
    assert_eq!(phone.message("microphone").await["on"], true);
    hears(&pc, Some(&phone)).await;
    let second = tablet.viewer.speak(48_000);
    assert_eq!(tablet.message("microphone").await["on"], true);
    assert_eq!(phone.message("microphone").await["on"], false, "it hears that it lost its place");
    hears(&pc, Some(&tablet)).await;
    until("the first one is over", || (!first.say(&[1])).then_some(())).await;

    // A phone tries it again by itself. That must not go on for ever between two of them.
    let again = phone.viewer.speak(16_000);
    assert_eq!(phone.message("microphone").await["on"], false);
    until("it is not heard", || (!again.say(&[1])).then_some(())).await;
    assert!(second.say(&[7, 8]));
    until("the second one goes on", || (pc.pretend.heard.lock().unwrap().last() == Some(&(48_000, vec![7, 8]))).then_some(())).await;
    assert_eq!(pc.pretend.heard.lock().unwrap().len(), 2, "nothing was opened again");
    hears(&pc, Some(&tablet)).await;

    // As soon as the place is free it gets it.
    drop(second);
    hears(&pc, None).await;
    let again = phone.viewer.speak(16_000);
    assert_eq!(phone.message("microphone").await["on"], true);
    hears(&pc, Some(&phone)).await;
    // The end of the other one changes nothing about it.
    tablet.viewer.disconnect();
    here(&pc, &[&phone]).await;
    hears(&pc, Some(&phone)).await;
    assert!(again.is_heard());
    phone.viewer.disconnect();
    hears(&pc, None).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_pc_is_silent_as_long_as_one_of_them_wants_that() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    let mut laptop = world.phone("Laptop").await;
    let silent = |count| until("the right number of wishes for silence", { let pc = pc.pretend.clone(); move || (pc.silent.load(SeqCst) == count).then_some(()) });
    phone.connect(&pc);
    phone.picture().await;
    laptop.connect(&pc);
    laptop.picture().await;
    assert_eq!(pc.pretend.silent.load(SeqCst), 0, "nobody wanted that");
    phone.viewer.send(ToHost::Quiet { on: true });
    laptop.viewer.send(ToHost::Quiet { on: true });
    silent(2).await;
    assert!(phone.listen(Duration::from_millis(500)).await.iter().any(|s| matches!(s, Seen::Sound)), "it is heard all the same");
    // Whoever hears nothing for a while does not want everybody in the room to hear it.
    phone.viewer.send(ToHost::Sound { on: false });
    phone.viewer.send(ToHost::Pause { on: true });
    sleep(Duration::from_millis(300)).await;
    silent(2).await;
    laptop.viewer.send(ToHost::Quiet { on: false });
    silent(1).await;
    // The wish stays when the connection comes back.
    laptop.viewer.disconnect();
    phone.viewer.send(ToHost::Pause { on: false });
    phone.picture().await;
    pc.pretend.crash.store(true, SeqCst);
    phone.link("reconnecting").await;
    phone.link("connected").await;
    silent(1).await;
    phone.viewer.disconnect();
    silent(0).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_screen_is_black_until_somebody_at_the_pc_presses_a_key() {
    let world = World::new().await;
    let (pc, mut phone) = world.both().await;
    let mut laptop = world.phone("Laptop").await;
    let dark = |count| until("the right number of wishes for a black screen", { let pc = pc.pretend.clone(); move || (pc.dark.load(SeqCst) == count).then_some(()) });
    phone.connect(&pc);
    assert_eq!(phone.message("welcome").await["dark"], true);
    phone.picture().await;
    laptop.connect(&pc);
    laptop.picture().await;
    phone.viewer.send(ToHost::Dark { on: true });
    laptop.viewer.send(ToHost::Dark { on: true });
    assert_eq!(phone.message("dark").await["on"], true);
    assert_eq!(laptop.message("dark").await["on"], true);
    dark(2).await;
    phone.picture().await;
    laptop.viewer.send(ToHost::Dark { on: false });
    assert_eq!(laptop.message("dark").await["on"], false);
    dark(1).await;
    laptop.viewer.disconnect();
    here(&pc, &[&phone]).await;
    // The wish stays when the connection comes back, but in between everybody there can see the screen.
    pc.pretend.crash.store(true, SeqCst);
    phone.link("reconnecting").await;
    phone.link("connected").await;
    assert_eq!(phone.message("dark").await["on"], true);
    dark(1).await;
    // Whoever is at the PC has the last word, also after a break.
    pc.pretend.pressed.store(true, SeqCst);
    assert_eq!(phone.message("dark").await["on"], false);
    dark(0).await;
    phone.viewer.send(ToHost::Dark { on: true });
    assert_eq!(phone.message("dark").await["on"], false, "it cannot be black now");
    pc.pretend.pressed.store(false, SeqCst);
    pc.pretend.crash.store(true, SeqCst);
    phone.link("reconnecting").await;
    phone.link("connected").await;
    phone.picture().await;
    sleep(Duration::from_millis(300)).await;
    assert_eq!(pc.pretend.dark.load(SeqCst), 0, "that wish is over");
    phone.viewer.send(ToHost::Dark { on: true });
    assert_eq!(phone.message("dark").await["on"], true);
    phone.viewer.disconnect();
    dark(0).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pc_that_sleeps_is_called_by_this_device_and_by_the_other_pcs() {
    let world = World::new().await;
    let mut phone = world.phone("Phone").await;
    let (key, card) = (new_key(), [2, 3, 4, 5, 6, 7]);
    let (sleeper, neighbour) = (world.pc(&key).await, world.pc(&new_key()).await);
    sleeper.pretend.cards.lock().unwrap().push("020304050607".into());
    for pc in [&sleeper, &neighbour] {
        assert!(phone.account.finds(&pc.link.id()).await);
    }
    phone.connect(&sleeper);
    assert_eq!(phone.message("welcome").await.get("wake"), None, "the app has no use for it");
    phone.picture().await;
    phone.viewer.disconnect();
    phone.link("ended").await;
    let account = sleeper.account.clone();
    sleeper.host.stop().await;
    sleeper.link.close().await;
    assert!(phone.link.woken().is_empty() && neighbour.link.woken().is_empty());

    phone.connect(&sleeper);
    phone.wait("that it is asleep", |seen| matches!(seen, Seen::Event(e) if e["e"] == "waking").then_some(())).await;
    let called = |link: &Link| { let link = link.clone(); move || link.woken().contains(&card).then_some(()) };
    until("a call from the phone", called(&phone.link)).await;
    until("a call from the other PC", called(&neighbour.link)).await;
    let awake = world.start(Link::open(&key, world.net.clone()).await.unwrap(), account);
    phone.link("connected").await;
    phone.picture().await;
    // It did not say anything about cards this time.
    phone.viewer.disconnect();
    phone.link("ended").await;
    awake.link.close().await;

    // Whoever has turned connections off is not at the service of others either, and neither is a stranger.
    let cards = ["0a0b0c0d0e0f".to_string()];
    let calls = |link: &Link| link.woken().contains(&[10, 11, 12, 13, 14, 15]);
    neighbour.host.allow(false);
    assert!(!phone.link.ask_to_wake(&neighbour.link.id(), &cards).await);
    neighbour.host.allow(true);
    let bob = world.phone_of(BOB, "Phone of Bob").await;
    assert!(!bob.link.ask_to_wake(&neighbour.link.id(), &cards).await);
    assert!(!calls(&neighbour.link));
    assert!(phone.link.ask_to_wake(&neighbour.link.id(), &cards).await);
    assert!(calls(&neighbour.link));
}
