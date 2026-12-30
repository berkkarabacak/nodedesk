//! Two or three devices on one computer, without the internet.

use iroh::address_lookup::memory::MemoryLookup;
use iroh::endpoint::presets;
use iroh::{Endpoint, EndpointAddr, SecretKey};
use nodedesk_link::{new_key, ConnectError, Gone, Knock, Link, Net, PostError};
use nodedesk_wire::{frame, parse, End, Picture, ToHost, ToViewer, PICTURES};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};
use tokio::time::{sleep, timeout};

const SOON: Duration = Duration::from_secs(20);

struct World(Net);

impl World {
    fn new() -> Self {
        Self(Net::Only(MemoryLookup::new()))
    }

    async fn device(&self) -> Link {
        Link::open(&new_key(), self.0.clone()).await.unwrap()
    }

    /// A device that does this with everybody at its door.
    async fn answering(&self, answer: impl Fn(Knock) + Send + 'static) -> Link {
        let device = self.device().await;
        let door = device.clone();
        tokio::spawn(async move {
            while let Some(arrival) = door.accept().await {
                if let Some(knock) = arrival.knock().await {
                    answer(knock);
                }
            }
        });
        device
    }
}

async fn soon<T>(future: impl std::future::Future<Output = T>) -> T {
    timeout(SOON, future).await.expect("took too long")
}

#[tokio::test(flavor = "multi_thread")]
async fn messages_and_pictures_flow_both_ways() {
    let world = World::new();
    let (pc, phone) = (world.device().await, world.device().await);
    let (pc_id, phone_id) = (pc.id(), phone.id());
    let host = tokio::spawn(async move {
        let knock = pc.accept().await.unwrap().knock().await.unwrap();
        assert_eq!(knock.id(), phone_id);
        let (session, mut out, mut inn) = knock.welcome().await.unwrap();
        assert_eq!(parse::<ToHost>(&inn.next().await.unwrap()), Some(ToHost::NeedKey));
        out.send(&frame(&ToViewer::Picture { width: 4, height: 2 })).await.unwrap();
        let mut pictures = session.open(PICTURES).await.unwrap();
        for id in 1..=20 {
            let picture = Picture { id, key: id == 1, at: 0, data: vec![id as u8; 100_000] };
            pictures.send(&picture.to_bytes()).await.unwrap();
        }
        assert_eq!(parse::<ToHost>(&inn.next().await.unwrap()), Some(ToHost::Ack { id: 20, bytes: 0, micros: 0 }));
        session.end(End::EndedThere);
        // What comes later does not count.
        session.end(End::Closed);
        assert_eq!(session.fate(), "ended here, EndedThere");
        pc.close().await;
    });
    let (session, mut out, mut inn) = soon(phone.connect(&pc_id)).await.unwrap();
    out.send(&frame(&ToHost::NeedKey)).await.unwrap();
    let answer = soon(inn.next()).await.unwrap();
    assert_eq!(parse::<ToViewer>(&answer), Some(ToViewer::Picture { width: 4, height: 2 }));
    let (kind, mut pictures) = soon(session.next_stream()).await.unwrap();
    assert_eq!(kind, PICTURES);
    let mut id = 0;
    while id < 20 {
        // Dropping a half finished read must not lose anything.
        if let Ok(record) = timeout(Duration::from_micros(200), pictures.next()).await {
            let picture = Picture::from_body(&record.unwrap()).unwrap();
            id += 1;
            assert_eq!((picture.id, picture.key, picture.data.len()), (id, id == 1, 100_000));
            assert!(picture.data.iter().all(|b| *b == id as u8));
        }
    }
    assert!(session.way().direct);
    out.send(&frame(&ToHost::Ack { id: 20, bytes: 0, micros: 0 })).await.unwrap();
    assert_eq!(soon(session.ended()).await, Some(End::EndedThere));
    session.end(End::Closed);
    assert_eq!(session.fate(), "the other device ended it");
    assert_eq!(inn.next().await, Err(Gone));
    soon(host).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_device_learns_why() {
    let world = World::new();
    let pc = world
        .answering(|knock| {
            assert!(!knock.only_asks());
            knock.end(End::Removed);
        })
        .await;
    let phone = world.device().await;
    for _ in 0..20 {
        let why = match soon(phone.connect(&pc.id())).await {
            Ok((session, mut out, mut inn)) => {
                out.send(&frame(&ToHost::NeedKey)).await.ok();
                assert_eq!(soon(inn.next()).await, Err(Gone));
                soon(session.ended()).await
            }
            // The PC was faster than the last step here.
            Err(ConnectError::Refused(why)) => Some(why),
            Err(other) => panic!("{other:?}"),
        };
        assert_eq!(why, Some(End::Removed));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pc_says_whether_it_can_be_controlled() {
    let world = World::new();
    let phone = world.device().await;
    let id = phone.id();
    for answer in [End::Closed, End::Off, End::Removed] {
        let id = id.clone();
        let pc = world
            .answering(move |knock| {
                assert!(knock.only_asks() && knock.id() == id);
                knock.end(answer);
            })
            .await;
        let begun = Instant::now();
        assert_eq!(phone.here(&pc.id()).await, Some(answer));
        assert!(begun.elapsed() < Duration::from_secs(3), "{:?}", begun.elapsed());
    }
}

/// The PC runs a version from before the door for files. "Older" decides what people read, so it must be certain.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_pc_without_the_door_for_files_is_older() {
    let list = MemoryLookup::new();
    let world = World(Net::Only(list.clone()));
    let phone = world.device().await;
    let old = Endpoint::builder(presets::Minimal)
        .alpns(vec![b"nodedesk/session/1".to_vec(), b"nodedesk/here/1".to_vec()])
        .bind()
        .await
        .unwrap();
    list.set_endpoint_info(old.addr());
    let door = old.clone();
    tokio::spawn(async move {
        while let Some(arrival) = door.accept().await {
            tokio::spawn(async move {
                if let Ok(connection) = arrival.await {
                    connection.closed().await;
                }
            });
        }
    });
    let id = old.id().to_string();
    let mut slowest = Duration::ZERO;
    for _ in 0..10 {
        let begun = Instant::now();
        assert_eq!(soon(phone.post(&id)).await.err(), Some(PostError::Older));
        slowest = slowest.max(begun.elapsed());
    }
    println!("older: known after {slowest:?} at most");
    assert!(slowest < Duration::from_secs(3), "{slowest:?}");
    // Its first door still opens.
    soon(phone.connect(&id)).await.unwrap().0.end(End::Closed);

    // That is how a phone up to 2.4.0 sends everybody away.
    let shut = world.device().await;
    let door = shut.clone();
    tokio::spawn(async move { while door.accept().await.is_some() {} });
    assert_eq!(soon(phone.post(&shut.id())).await.err(), Some(PostError::Shut));

    let off = world.device().await;
    off.close().await;
    for id in [off.id().as_str(), "not an id", ""] {
        let why = soon(phone.post(id)).await.err();
        assert_eq!(why, Some(PostError::Other(ConnectError::Unreachable)), "{id}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn screen_files_and_a_question_at_the_same_time() {
    let world = World::new();
    let (met, mut visitors) = tokio::sync::mpsc::unbounded_channel();
    let pc = world
        .answering(move |knock| {
            if knock.only_asks() {
                assert!(!knock.brings_files());
                return knock.end(End::Closed);
            }
            let (met, files) = (met.clone(), knock.brings_files());
            tokio::spawn(async move { met.send((files, knock.welcome().await.unwrap())).ok() });
        })
        .await;
    let (phone, id) = (world.device().await, pc.id());
    let (screen, files) = tokio::join!(soon(phone.connect(&id)), soon(phone.post(&id)));
    let (mut screen, mut files) = (screen.unwrap(), files.unwrap());
    screen.1.send(&frame(&ToHost::NeedKey)).await.unwrap();
    files.1.send(&frame(&ToHost::NeedKey)).await.unwrap();
    assert_eq!(phone.here(&id).await, Some(End::Closed));
    let mut there = [soon(visitors.recv()).await.unwrap(), soon(visitors.recv()).await.unwrap()];
    there.sort_by_key(|(files, _)| *files);
    let [(false, mut at_screen), (true, mut at_files)] = there else { panic!("not one of each") };
    for (mine, theirs) in [(&mut screen, &mut at_screen), (&mut files, &mut at_files)] {
        assert_eq!(parse::<ToHost>(&soon(theirs.2.next()).await.unwrap()), Some(ToHost::NeedKey));
        theirs.1.send(&frame(&ToViewer::Alive)).await.unwrap();
        assert_eq!(parse::<ToViewer>(&soon(mine.2.next()).await.unwrap()), Some(ToViewer::Alive));
    }
    // The end of one is not the end of the other.
    at_files.0.end(End::Off);
    assert_eq!(soon(files.0.ended()).await, Some(End::Off));
    assert!(!screen.0.over());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pc_that_has_no_time_is_asked_again() {
    let world = World::new();
    let count = AtomicU32::new(0);
    let pc = world
        .answering(move |knock| match count.fetch_add(1, Relaxed) {
            // Forgetting to answer does not mean yes.
            0 => drop(knock),
            1 => knock.end(End::Closing),
            _ => knock.end(End::Off),
        })
        .await;
    assert_eq!(world.device().await.here(&pc.id()).await, Some(End::Off));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pc_that_is_off_or_silent_is_not_there() {
    let world = World::new();
    let phone = world.device().await;
    let off = world.device().await;
    off.close().await;
    let (waiting, _room) = std::sync::mpsc::channel();
    let silent = world.answering(move |knock| drop(waiting.send(knock))).await.id();
    let off = off.id();
    for id in [off.as_str(), "not an id", ""] {
        let result = soon(phone.connect(id)).await;
        assert_eq!(result.err(), Some(ConnectError::Unreachable), "{id}");
    }
    let begun = Instant::now();
    assert_eq!(tokio::join!(phone.here(&off), phone.here(&silent), phone.here("not an id")), (None, None, None));
    let took = begun.elapsed().as_secs_f32();
    assert!((5.9..7.0).contains(&took), "{took} s");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_fresh_start_ends_what_runs_and_everything_works_again() {
    let world = World::new();
    let (met, mut visitors) = tokio::sync::mpsc::unbounded_channel();
    let device = world.answering(move |knock| drop(met.send(knock))).await;
    let other = world.device().await;
    let id = device.id();
    let (at_other, _out, _inn) = soon(other.connect(&id)).await.unwrap();
    let mut before = soon(visitors.recv()).await.unwrap();
    assert_eq!(before.id(), other.id());
    // Two at the same time and one more right after them, as a phone reports it on the way out of the house.
    tokio::join!(device.renew(), device.renew());
    device.renew().await;
    let begun = Instant::now();
    assert_eq!(soon(at_other.ended()).await, Some(End::Closed));
    assert!(begun.elapsed() < Duration::from_secs(3), "{:?}", begun.elapsed());
    before.end(End::Closing);
    assert_eq!(device.id(), id);
    // It still opens the door, although it was waiting there during the change.
    let (_session, _out, _inn) = soon(other.connect(&id)).await.unwrap();
    before = soon(visitors.recv()).await.unwrap();
    assert_eq!(before.id(), other.id());
    // And it reaches others.
    let pc = world.answering(|knock| knock.end(End::Closed)).await;
    assert_eq!(device.here(&pc.id()).await, Some(End::Closed));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_connection_that_is_being_made_goes_on_after_a_fresh_start() {
    let list = MemoryLookup::new();
    let world = World(Net::Only(list.clone()));
    let phone = world.device().await;
    // The way that the phone knows leads nowhere, as after a change of the network.
    let key = new_key();
    let id = SecretKey::from_bytes(&key).public();
    let nobody = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    list.add_endpoint_info(EndpointAddr::new(id).with_ip_addr(nobody.local_addr().unwrap()));
    let (caller, address) = (phone.clone(), id.to_string());
    let call = tokio::spawn(async move { caller.connect(&address).await.map(|(session, ..)| session.id()) });
    sleep(Duration::from_secs(1)).await;
    assert!(!call.is_finished());
    let pc = Link::open(&key, world.0.clone()).await.unwrap();
    phone.renew().await;
    let arrival = timeout(Duration::from_secs(5), pc.accept()).await.expect("goes on at once").unwrap();
    assert_eq!(soon(arrival.knock()).await.unwrap().id(), phone.id());
    assert_eq!(soon(call).await.unwrap(), Ok(id.to_string()));
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_opens_a_closed_link_again() {
    let world = World::new();
    let (device, other) = (world.device().await, world.device().await);
    let door = device.clone();
    let waiting = tokio::spawn(async move { door.accept().await.is_none() });
    device.close().await;
    assert!(soon(waiting).await.unwrap());
    device.renew().await;
    assert!(soon(device.accept()).await.is_none());
    assert_eq!(soon(device.connect(&other.id())).await.err(), Some(ConnectError::Unreachable));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "uses the internet"]
async fn two_devices_find_each_other_over_the_internet() {
    let started = Instant::now();
    let say = |what: &str| println!("{:>6.2} s  {what}", started.elapsed().as_secs_f32());
    let online = |link: Link| async move {
        while !link.has_internet() {
            sleep(Duration::from_millis(50)).await;
        }
    };
    let world = World(Net::Public);
    let (pc, phone) = (world.device().await, world.device().await);
    online(pc.clone()).await;
    say("the PC is online");
    let host = pc.clone();
    tokio::spawn(async move {
        while let Some(arrival) = host.accept().await {
            tokio::spawn(async move {
                let knock = arrival.knock().await.unwrap();
                if knock.only_asks() {
                    return knock.end(End::Closed);
                }
                let (_session, mut out, mut inn) = knock.welcome().await.unwrap();
                while let Ok(message) = inn.next().await {
                    out.send(&[&(message.len() as u32).to_be_bytes()[..], &message].concat()).await.unwrap();
                }
            });
        }
    });
    let mut last = None;
    for round in 1..=3 {
        assert_eq!(phone.here(&pc.id()).await, Some(End::Closed));
        say(&format!("round {round}: the PC is there"));
        let (session, mut out, mut inn) = phone.connect(&pc.id()).await.unwrap();
        out.send(&frame(&ToHost::NeedKey)).await.unwrap();
        inn.next().await.unwrap();
        say("connected and answered");
        for _ in 0..20 {
            if session.way().direct {
                break;
            }
            sleep(Duration::from_millis(100)).await;
        }
        say(&format!("{:?}", session.way()));
        phone.renew().await;
        assert_eq!(session.ended().await, Some(End::Closed));
        say("started afresh, the connection is over");
        last = Some(session);
    }
    drop(last);
    online(phone.clone()).await;
    say("the phone is online again");
}
