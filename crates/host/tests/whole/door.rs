//! The door for files and its guard. Nobody takes real files here, so the tests take the connections themselves.

use super::*;
use nodedesk_account::pretend::Person;
use nodedesk_link::PostError;
use nodedesk_wire::post::{self, Post};
use nodedesk_wire::window::MOST_ALONE;
use std::sync::atomic::AtomicU64;

/// Whoever takes care of files on the PC. Reads everything and answers nothing.
#[derive(Clone, Default)]
struct Taker {
    /// Everybody who was let in.
    came: Arc<Mutex<Vec<Session>>>,
    /// The bytes of all files.
    bytes: Arc<AtomicU64>,
}

impl Taker {
    fn on(pc: &Pc) -> Self {
        let taker = Self::default();
        let there = taker.clone();
        pc.host.files_go_to(move |session, out, mut inn| {
            there.came.lock().unwrap().push(session.clone());
            let bytes = there.bytes.clone();
            tokio::spawn(async move {
                let _out = out;
                while inn.next().await.is_ok() {}
            });
            tokio::spawn(async move {
                let mut piece = vec![0; 64 << 10];
                while let Ok((FILES, mut stream)) = session.next_stream().await {
                    while let Ok(Some(count)) = stream.raw(&mut piece).await {
                        bytes.fetch_add(count as u64, SeqCst);
                    }
                }
            });
        });
        taker
    }

    fn count(&self) -> usize {
        self.came.lock().unwrap().len()
    }

    /// Waits until so many were let in, and returns the last one.
    async fn has(&self, count: usize) -> Session {
        until(&format!("{count} connections for files"), || (self.count() >= count).then_some(())).await;
        self.came.lock().unwrap()[count - 1].clone()
    }

    async fn moves(&self) {
        let before = self.bytes.load(SeqCst);
        until("more of the file", || (self.bytes.load(SeqCst) > before + 1_000_000).then_some(())).await;
    }
}

/// Knocks at the door for files and says hello.
async fn knock(link: &Link, pc: &Pc) -> Result<Bare, Option<End>> {
    match timeout(SOON, link.post(&pc.link.id())).await.unwrap() {
        Ok((session, mut out, inn)) => {
            out.send(&frame(&Post::Hello { version: post::VERSION, folders: true, reads: false })).await.ok();
            Ok(Bare { session, out, inn })
        }
        Err(PostError::Other(ConnectError::Refused(why))) => Err(Some(why)),
        Err(other) => panic!("{other:?}"),
    }
}

/// Why the PC sends this device away.
async fn turned_away(link: &Link, pc: &Pc) -> Option<End> {
    match knock(link, pc).await {
        Ok(bare) => bare.refused().await,
        Err(why) => why,
    }
}

/// Sends a file that has no end.
fn pour(session: &Session) -> tokio::task::JoinHandle<()> {
    let session = session.clone();
    tokio::spawn(async move {
        let mut out = session.open(FILES).await.unwrap();
        let piece = vec![7; 128 << 10];
        while out.send(&piece).await.is_ok() {}
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn the_door_for_files_opens_only_for_devices_that_may_come() {
    let world = World::new().await;
    let stranger = world.phone_of(BOB, "Stranger").await;
    let (pc, phone) = world.both().await;
    // Nobody takes files yet, and the one who sees the screen is not told about a door.
    assert_eq!(turned_away(&phone.link, &pc).await, Some(End::Closing));
    let mut screen = phone.greet(&pc, false).await;
    assert!(matches!(screen.hear().await, ToViewer::Welcome { door: false, .. }));
    let taker = Taker::on(&pc);
    let mut screen = phone.greet(&pc, false).await;
    assert!(matches!(screen.hear().await, ToViewer::Welcome { door: true, .. }));

    assert_eq!(turned_away(&stranger.link, &pc).await, Some(End::Removed));
    pc.host.allow(false);
    assert_eq!(turned_away(&phone.link, &pc).await, Some(End::Off));
    assert_eq!(turned_away(&stranger.link, &pc).await, Some(End::Removed));
    assert_eq!(taker.count(), 0, "nobody was handed over");
    pc.host.allow(true);
    let there = { let _files = knock(&phone.link, &pc).await.unwrap(); taker.has(1).await };
    assert_eq!(there.id(), phone.link.id());

    let said = pc.said.lock().unwrap().clone();
    for line in ["Files: refused a device: Removed", "Files: refused a device: Off"] {
        assert!(said.iter().any(|l| l == line), "{line}: {said:?}");
    }
    assert!(!said.iter().any(|l| l.contains(&phone.link.id()) || l.contains(&stranger.link.id())), "{said:?}");
}

/// What happens on the PC while a file comes in, and how it has to end.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Change {
    Remove,
    Off,
    SignOut,
    Stop,
}

/// Another device sees the screen, and its connection takes seconds to end.
async fn ends_a_running_file(change: Change, why: End, limit: f32) {
    let world = World::new().await;
    let tablet = world.phone("Tablet").await;
    let (pc, phone) = world.both().await;
    let taker = Taker::on(&pc);
    let mut screen = tablet.greet(&pc, false).await;
    assert!(screen.welcomed().await);
    // Windows does not come back from this one for a while.
    pc.pretend.slow.store(6000, SeqCst);
    screen.out.send(&frame(&input(Input::Move { x: 1, y: 1 }))).await.unwrap();
    let files = knock(&phone.link, &pc).await.unwrap();
    let there = taker.has(1).await;
    let pouring = pour(&files.session);
    taker.moves().await;

    if change == Change::Remove {
        // The PC is still busy with the end of this one when the other one goes.
        pc.account.remove(&tablet.link.id()).await.unwrap();
        assert_eq!(screen.refused().await, Some(End::Removed));
        assert!(!files.session.over());
    }
    let begun = Instant::now();
    let (host, account, id) = (pc.host.clone(), pc.account.clone(), phone.link.id());
    let doing = tokio::spawn(async move {
        match change {
            Change::Remove => account.remove(&id).await.unwrap(),
            Change::Off => host.allow(false),
            Change::SignOut => account.sign_out(),
            Change::Stop => host.stop().await,
        }
        begun.elapsed()
    });
    assert_eq!(files.refused().await, Some(why), "{change:?}");
    let took = begun.elapsed().as_secs_f32();
    assert!(there.over());
    timeout(SOON, pouring).await.unwrap().unwrap();
    let whole = timeout(SOON, doing).await.unwrap().unwrap();
    println!("{change:?}: the file ended after {took} s, all of it was over after {whole:?}");
    assert!(took < limit, "{change:?}: {took} s");
    // Only whoever closes NodeDesk waits until all is over.
    if change == Change::Stop {
        assert!(whole > Duration::from_secs(2), "the screen should have been slow: {whole:?}");
    }
    // What had arrived before may still be in the memory of the PC, and a slow one needs a moment to read that.
    let end = taker.bytes.load(SeqCst);
    let mut came = end;
    let rest = async {
        loop {
            sleep(Duration::from_millis(300)).await;
            match taker.bytes.load(SeqCst) {
                now if now == came => break,
                now => came = now,
            }
        }
    };
    timeout(SOON, rest).await.expect("it goes on coming in");
    assert!(came - end <= MOST_ALONE.into(), "{} bytes came in after the end", came - end);
    // Coming back does not help.
    assert_eq!(turned_away(&phone.link, &pc).await, Some(why));
    assert_eq!(taker.count(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removed_device_does_not_go_on_sending() {
    ends_a_running_file(Change::Remove, End::Removed, 2.0).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn files_end_when_connections_are_turned_off() {
    ends_a_running_file(Change::Off, End::Off, 1.0).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn files_end_when_the_pc_signs_out() {
    ends_a_running_file(Change::SignOut, End::Removed, 1.0).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn files_end_when_nodedesk_closes() {
    ends_a_running_file(Change::Stop, End::Closing, 1.5).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_that_is_removed_while_it_comes_in_never_stays() {
    let world = World::new().await;
    let mut phones = vec![];
    for n in 0..100 {
        phones.push(world.phone(&format!("Phone {n}")).await);
    }
    let pc = world.pc(&new_key()).await;
    let taker = Taker::on(&pc);
    let mut waiting = tokio::task::JoinSet::new();
    let mut let_in = 0;
    // So many milliseconds the device knocks before it is removed, or after that. Whoever was first begins a little
    // later the next time. So both are first again and again, on a slow PC as on a fast one.
    let mut ahead = 0_i64;
    for (n, phone) in phones.iter().enumerate() {
        let id = phone.link.id();
        assert!(pc.account.knows(&id));
        let [knocks, goes] = [-ahead, ahead].map(|wait| Duration::from_millis(wait.max(0) as u64));
        let (files, removed) = tokio::join!(
            async { sleep(knocks).await; knock(&phone.link, &pc).await },
            async { sleep(goes).await; pc.account.remove(&id).await },
        );
        removed.unwrap();
        let gone = Instant::now();
        sleep(Duration::from_millis(50)).await;
        let there = taker.came.lock().unwrap().iter().find(|session| session.id() == id).cloned();
        ahead += if there.is_some() { -1 } else { 1 };
        if let Some(there) = there {
            let_in += 1;
            timeout(Duration::from_secs(1), there.ended()).await.expect("it is still connected");
            if let Ok(bare) = &files {
                let why = timeout(Duration::from_secs(1), bare.session.ended()).await.expect("it is still connected");
                assert_eq!(why, Some(End::Removed), "{n}");
            }
            assert!(gone.elapsed() < Duration::from_secs(1), "{:?}", gone.elapsed());
        } else {
            // It was a stranger already when it knocked. Those wait at the door until Google was asked again.
            waiting.spawn(async move {
                match files {
                    Ok(bare) => bare.refused().await,
                    Err(why) => why,
                }
            });
        }
    }
    let outside = waiting.len();
    while let Some(why) = timeout(SOON, waiting.join_next()).await.unwrap() {
        let why = why.unwrap();
        assert!(matches!(why, Some(End::Removed | End::Closing)), "{why:?}");
    }
    println!("{let_in} were in already, {outside} did not get in");
    assert!(let_in > 10 && outside > 10, "one was always first");
    assert_eq!(taker.count(), let_in);
    assert!(taker.came.lock().unwrap().iter().all(Session::over));
}

/// The PC found nothing wrong at the door, but the device spoke only after everything had changed.
#[tokio::test(flavor = "multi_thread")]
async fn the_pc_looks_again_before_it_lets_a_device_in() {
    let world = World::new().await;
    let tablet = world.phone("Tablet").await;
    let (pc, phone) = world.both().await;
    let taker = Taker::on(&pc);
    let mut removed = tablet.link.post(&pc.link.id()).await.unwrap();
    let mut off = phone.link.post(&pc.link.id()).await.unwrap();
    // By now the PC waits for the first word of both.
    sleep(Duration::from_millis(500)).await;
    pc.account.remove(&tablet.link.id()).await.unwrap();
    pc.host.allow(false);
    for ((session, out, _), why) in [(&mut removed, End::Removed), (&mut off, End::Off)] {
        assert!(!session.over());
        out.send(&frame(&Post::Hello { version: post::VERSION, folders: true, reads: false })).await.unwrap();
        assert_eq!(timeout(Duration::from_secs(1), session.ended()).await.unwrap(), Some(why));
    }
    assert_eq!(taker.count(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_sees_the_screen_does_not_notice_files() {
    let world = World::new().await;
    let tablet = world.phone("Tablet").await;
    let (pc, mut phone) = world.both().await;
    let taker = Taker::on(&pc);
    pc.pretend.busy.store(true, SeqCst);
    phone.connect(&pc);
    let mut last = phone.picture().await.id;
    let (visits, id) = (pc.pretend.awake.lock().unwrap().len(), phone.link.id());
    let mut kept = vec![];
    // One from another device, one from the same, and one that ends.
    for (n, link) in [tablet.link.clone(), phone.link.clone(), tablet.link.clone()].into_iter().enumerate() {
        kept.push(knock(&link, &pc).await.unwrap());
        taker.has(n + 1).await;
        let seen = phone.listen(Duration::from_millis(700)).await;
        assert!(!seen.iter().any(|s| matches!(s, Seen::Restart) || matches!(s, Seen::Event(e) if e["e"] == "link")));
        let pictures = pictures(&seen);
        assert!(pictures.len() > 5, "{} pictures", pictures.len());
        for picture in pictures {
            assert_eq!(picture.id, last + 1, "one is missing");
            last = picture.id;
        }
        assert_eq!(pc.host.status().connected, std::slice::from_ref(&id));
    }
    assert_eq!(kept[0].refused().await, Some(End::Replaced));
    // To Windows and to the start page it is still the same one visit.
    assert_eq!(pc.pretend.awake.lock().unwrap().len(), visits);

    let pouring = pour(&kept[1].session);
    pc.host.end_session(None).await;
    assert_eq!(phone.link("ended").await.as_deref(), Some("endedThere"));
    taker.moves().await;
    assert!(!kept[1].session.over() && !kept[2].session.over());
    kept[1].session.end(End::Closed);
    timeout(SOON, pouring).await.unwrap().unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn eight_devices_bring_files_at_the_same_time() {
    let world = World::new().await;
    let mut phones = vec![];
    for n in 0..9 {
        phones.push(world.phone(&format!("Phone {n}")).await);
    }
    let pc = world.pc(&new_key()).await;
    let taker = Taker::on(&pc);
    let mut open = vec![];
    for (n, phone) in phones[..8].iter().enumerate() {
        open.push(knock(&phone.link, &pc).await.unwrap());
        taker.has(n + 1).await;
    }
    assert_eq!(turned_away(&phones[8].link, &pc).await, Some(End::Closing));
    // One of the eight comes back, for example on another network. It needs no ninth place.
    let again = knock(&phones[0].link, &pc).await.unwrap();
    taker.has(9).await;
    assert_eq!(open[0].refused().await, Some(End::Replaced));
    assert!(!again.session.over() && open[1..].iter().all(|bare| !bare.session.over()));
    assert_eq!(turned_away(&phones[8].link, &pc).await, Some(End::Closing));

    // Those that are gone take no place.
    for bare in open.iter().chain([&again]) {
        bare.session.end(End::Closed);
    }
    for n in 0..20 {
        let there = taker.has(9 + n).await;
        until("its end", || there.over().then_some(())).await;
        let files = knock(&phones[n % 9].link, &pc).await.unwrap();
        taker.has(10 + n).await;
        files.session.end(End::Closed);
    }
    let last = knock(&phones[8].link, &pc).await.unwrap();
    taker.has(30).await;
    assert!(!last.session.over());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_that_says_nothing_takes_no_place() {
    let world = World::new().await;
    let quiet = world.phone("Quiet").await;
    let (pc, phone) = world.both().await;
    let taker = Taker::on(&pc);
    let begun = Instant::now();
    let mut silent = vec![];
    for _ in 0..20 {
        silent.push(quiet.link.post(&pc.link.id()).await.unwrap());
    }
    let _files = knock(&phone.link, &pc).await.unwrap();
    assert_eq!(taker.has(1).await.id(), phone.link.id());
    assert!(begun.elapsed() < Duration::from_secs(5), "{:?}", begun.elapsed());
    for (session, ..) in &silent {
        timeout(SOON, session.ended()).await.expect("it may not stay");
    }
    let took = begun.elapsed().as_secs_f32();
    assert!((9.0..14.0).contains(&took), "{took} s");
    assert_eq!(taker.count(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn files_keep_the_pc_awake() {
    let world = World::new().await;
    let pc = world.pc(&new_key()).await;
    pc.host.busy(true);
    pc.host.busy(false);
    assert_eq!(*pc.pretend.files_move.lock().unwrap(), [true, false]);
    assert!(pc.pretend.awake.lock().unwrap().is_empty(), "nobody is connected");
}

/// Another program holds a file of the PC at the start. A folder with the same name cannot be read either.
fn held(file: &Path) {
    std::fs::remove_file(file).ok();
    std::fs::create_dir_all(file).unwrap();
}

fn let_go(file: &Path, content: &[u8]) {
    std::fs::remove_dir(file).unwrap();
    std::fs::write(file, content).unwrap();
}

/// Without the settings, connections seem to be on.
#[tokio::test(flavor = "multi_thread")]
async fn no_files_come_in_before_the_pc_knows_whether_connections_are_on() {
    let world = World::new().await;
    let phone = world.phone("Phone").await;
    let link = world.device().await;
    let account = world.account(&link, "Laptop", "windows", ANN).await;
    let settings = world.folder.join(link.id()).join("devices.json");
    held(&settings);
    let pc = world.start(link, account);
    let taker = Taker::on(&pc);
    assert_eq!(turned_away(&phone.link, &pc).await, Some(End::Closing));
    let_go(&settings, br#"{"access":false,"awake":true}"#);
    until("the settings", || (!pc.host.status().access).then_some(())).await;
    assert_eq!(turned_away(&phone.link, &pc).await, Some(End::Off));
    assert_eq!(taker.count(), 0);
}

/// The same at the door for the screen. The other side has to come again by itself, and may not hear "yes" either.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_sees_the_screen_before_the_pc_knows_whether_connections_are_on() {
    for on in [false, true] {
        let world = World::new().await;
        let mut phone = world.phone("Phone").await;
        let link = world.device().await;
        let account = world.account(&link, "Laptop", "windows", ANN).await;
        let settings = world.folder.join(link.id()).join("devices.json");
        held(&settings);
        let pc = world.start(link, account);
        assert_eq!(refused(&phone.link, &pc.link.id()).await, Some(End::Closing));
        assert_eq!(phone.link.here(&pc.link.id()).await, None, "that is no answer");
        phone.connect(&pc);
        phone.link("connecting").await;
        let_go(&settings, format!(r#"{{"access":{on},"awake":true}}"#).as_bytes());
        if on {
            phone.link("connected").await;
        } else {
            assert_eq!(phone.link("ended").await.as_deref(), Some("off"));
            assert_eq!(refused(&phone.link, &pc.link.id()).await, Some(End::Off));
        }
        assert_eq!(pc.said.lock().unwrap().iter().any(|line| line.starts_with("Connected")), on);
    }
}

/// Without its list the PC seems to be signed out. "Removed" would end the whole job on the other side for good.
#[tokio::test(flavor = "multi_thread")]
async fn a_known_device_is_not_called_removed_before_the_pc_has_read_its_list() {
    let world = World::new().await;
    let phone = world.phone("Phone").await;
    let link = world.device().await;
    drop(world.account(&link, "Laptop", "windows", ANN).await);
    let folder = world.folder.join(link.id());
    let list = folder.join("account.json");
    let content = std::fs::read(&list).unwrap();
    held(&list);
    let me = Me {
        id: link.id(), name: "Laptop".into(), platform: "windows".into(), version: "2.0.0".into(), machine: link.id(),
    };
    let account = Account::open(&folder, me, world.google.google(), Arc::new(Person(ANN.into())), |_| ());
    assert!(!account.is_read());
    let pc = world.start(link, account);
    let taker = Taker::on(&pc);
    assert_eq!(turned_away(&phone.link, &pc).await, Some(End::Closing));
    assert_eq!(taker.count(), 0);
    let_go(&list, &content);
    until("the list", || pc.account.knows(&phone.link.id()).then_some(())).await;
    let _files = knock(&phone.link, &pc).await.unwrap();
    taker.has(1).await;
}
