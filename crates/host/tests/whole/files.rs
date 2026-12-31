//! Files from PC to PC without a screen, everything together: the real host, the real account, real connections and the
//! real disk. The parts are put together as in `post.rs` and `remote.rs` of `apps/desktop/src-tauri/src`.

use super::*;
use iroh::endpoint::presets;
use iroh::{Endpoint, SecretKey};
use nodedesk_files::{Files, Now, Outcome, Past, Place, Root, Stage as At, Thing, Wait};
use nodedesk_wire::post::{self, Offer, Post};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use tokio::time::Instant as Tick;

#[path = "sides.rs"]
mod sides;

const MIB: u64 = 1 << 20;
/// Longer than anything here takes, also on a slow PC with a full disk.
const LATE: Duration = Duration::from_secs(300);
/// Who sends much takes turns. Otherwise a slow PC has no time left for the tests beside these.
static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// What this PC does for the files.
struct Shelf {
    host: Host,
    downloads: PathBuf,
    /// What was said about staying awake, and when.
    busy: Mutex<Vec<(bool, Tick)>>,
    /// What Windows would show a message about, and when.
    over: Mutex<Vec<(Past, Tick)>>,
    /// Where others can begin to look into the folders, and the folder that nobody may see.
    roots: Mutex<Vec<Root>>,
    own: Mutex<Option<PathBuf>>,
    marked: Mutex<Vec<PathBuf>>,
}

impl Place for Shelf {
    fn downloads(&self) -> Option<PathBuf> {
        Some(self.downloads.clone())
    }

    fn free(&self, _: &Path) -> Option<u64> {
        Some(1 << 40)
    }

    fn hide(&self, _: &Path) {}

    fn busy(&self, on: bool) {
        self.host.busy(on);
        self.busy.lock().unwrap().push((on, Tick::now()));
    }

    fn alone(&self) -> bool {
        self.host.status().connected.is_empty()
    }

    fn changed(&self) {}

    fn over(&self, past: &Past) {
        self.over.lock().unwrap().push((past.clone(), Tick::now()));
    }

    fn roots(&self) -> Vec<Root> {
        self.roots.lock().unwrap().clone()
    }

    fn marked(&self) -> Vec<PathBuf> {
        self.marked.lock().unwrap().clone()
    }

    fn locked(&self) -> bool {
        self.host.locked()
    }

    fn own(&self) -> Option<PathBuf> {
        self.own.lock().unwrap().clone()
    }
}

/// Hears from the list of devices who can be reached now. Files that wait for one of them go on then.
struct Reach(Files, Mutex<HashSet<String>>);

impl Stage for Reach {
    fn event(&self, json: String) {
        let event: Value = serde_json::from_str(&json).unwrap();
        let Some(devices) = event["devices"].as_array() else { return };
        let there = devices.iter().filter(|device| device["here"] == "yes");
        let there: HashSet<_> = there.map(|device| device["id"].as_str().unwrap().to_string()).collect();
        let before = std::mem::replace(&mut *self.1.lock().unwrap(), there.clone());
        there.difference(&before).for_each(|device| self.0.there(Some(device)));
    }

    fn restart(&self) {}

    fn picture(&self, _: Picture) {}

    fn sound_format(&self, _: SoundFormat) {}

    fn sound(&self, _: SoundPacket) {}

    fn save(&self, _: &str, _: u64) -> std::io::Result<Box<dyn Target>> {
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

/// A PC with everything that the app puts together. Its window is open, so it asks whether the others are there.
struct App {
    key: [u8; 32],
    pc: Pc,
    files: Files,
    shelf: Arc<Shelf>,
    viewer: Viewer,
}

impl World {
    async fn app(&self, name: &str, key: &[u8; 32]) -> App {
        let link = Link::open(key, self.net.clone()).await.unwrap();
        let account = self.account(&link, name, "windows", ANN).await;
        let data = self.folder.join(link.id());
        let pc = self.start(link, account);
        let downloads = data.join("downloads");
        fs::create_dir_all(&downloads).unwrap();
        let (host, said) = (pc.host.clone(), pc.said.clone());
        let shelf = Arc::new(Shelf { host, downloads, busy: Mutex::default(), over: Mutex::default(), roots: Mutex::default(), own: Mutex::default(), marked: Mutex::default() });
        let files = Files::start(pc.link.clone(), pc.account.clone(), &data, shelf.clone(), move |line| {
            println!("PC: {line}");
            said.lock().unwrap().push(line.into());
        });
        let taker = files.clone();
        pc.host.files_go_to(move |session, out, inn| {
            let device = session.id();
            taker.came(session, out, inn);
            taker.there(Some(&device));
        });
        let shower = files.clone();
        pc.host.folders_go_to(move |session, out, inn| shower.looks(session, out, inn));
        let reach = Arc::new(Reach(files.clone(), Mutex::default()));
        let viewer = Viewer::open(pc.link.clone(), pc.account.clone(), Memory::open(&data), reach);
        viewer.watched(true);
        App { key: *key, pc, files, shelf, viewer }
    }

    /// Two PCs that know each other.
    async fn apps(&self) -> (App, App) {
        let (a, b) = (self.app("Giver", &new_key()).await, self.app("Taker", &new_key()).await);
        a.knows(&b.id()).await;
        b.knows(&a.id()).await;
        (a, b)
    }

    /// A file on the disk of the person. Every piece of it is different.
    fn film(&self, name: &str, size: u64) -> PathBuf {
        let path = self.folder.join("chosen").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut file = File::create(&path).unwrap();
        for (seed, length) in pieces(size) {
            file.write_all(&content(seed, length)).unwrap();
        }
        path
    }
}

/// The pieces of a film. All of it at once would need too much memory.
fn pieces(size: u64) -> impl Iterator<Item = (u32, usize)> {
    (0..size.div_ceil(MIB)).map(move |n| (n as u32 + 1, (size - n * MIB).min(MIB) as usize))
}

/// Whether all of it is there, and nothing else.
fn is_film(path: &Path, size: u64) -> bool {
    let Ok(mut file) = File::open(path) else { return false };
    let mut piece = vec![0; MIB as usize];
    file.metadata().unwrap().len() == size
        && pieces(size).all(|(seed, length)| {
            file.read_exact(&mut piece[..length]).is_ok() && piece[..length] == content(seed, length)
        })
}

/// Like [`until`], for what takes longer.
async fn later<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
    let begun = Instant::now();
    loop {
        if let Some(found) = check() {
            return found;
        }
        assert!(begun.elapsed() < LATE, "never: {what}");
        sleep(Duration::from_millis(5)).await;
    }
}

impl App {
    fn id(&self) -> String {
        self.pc.link.id()
    }

    async fn knows(&self, device: &str) {
        self.pc.account.refresh();
        later("the device is in the list", || self.pc.account.knows(device).then_some(())).await;
    }

    fn send(&self, to: &str, paths: &[&Path]) -> String {
        self.files.send(to, paths.iter().map(|path| Thing::At(path.to_path_buf())).collect()).unwrap()
    }

    fn job(&self, id: &str) -> Option<nodedesk_files::Job> {
        self.files.now().jobs.into_iter().find(|job| job.id == id)
    }

    /// Waits until so many bytes of it are there. It must not be over by then.
    async fn has(&self, id: &str, bytes: u64) {
        later("a part of the file", || {
            assert!(!self.files.now().past.iter().any(|past| past.id == id), "it was too fast for this test");
            self.job(id).filter(|job| job.state == At::Moving && job.bytes >= bytes)
        })
        .await;
    }

    /// Waits until it is over, and returns how and when.
    async fn over(&self, id: &str) -> (Past, Tick) {
        later("it is over", || self.shelf.over.lock().unwrap().iter().find(|(past, _)| past.id == id).cloned()).await
    }

    /// Everything arrived.
    async fn done(&self, id: &str) -> Past {
        let (past, _) = self.over(id).await;
        assert_eq!((past.state, past.failed, past.why), (Outcome::Done, 0, None));
        past
    }

    fn at(&self, name: &str) -> PathBuf {
        self.shelf.downloads.join(name)
    }

    /// What is in Downloads. The hidden folder may stay for a while, but only empty.
    fn landed(&self) -> Vec<String> {
        let mut names = vec![];
        for entry in fs::read_dir(&self.shelf.downloads).unwrap().flatten() {
            let name = entry.file_name().into_string().unwrap();
            // It can go away while this looks.
            let holds_some = || fs::read_dir(entry.path()).is_ok_and(|mut inside| inside.next().is_some());
            if name != "NodeDesk unfinished" || holds_some() {
                names.push(name);
            }
        }
        names.sort();
        names
    }

    /// The names of the notes about files.
    fn notes(&self) -> Vec<String> {
        let notes = fs::read_dir(self.shelf.downloads.with_file_name("files")).into_iter().flatten().flatten();
        notes.map(|entry| entry.file_name().into_string().unwrap()).collect()
    }

    fn says(&self, part: &str) -> usize {
        self.pc.said.lock().unwrap().iter().filter(|line| line.contains(part)).count()
    }
}

/// T-E6. Nothing in the log says what was sent, from where, by whom and to whom.
fn tells_nothing(world: &World, apps: &[&App]) {
    let mut names = vec!["Giver".to_string(), "Taker".into(), "Phone".into(), "example.com".into()];
    let mut folders = vec![world.folder.join("chosen")];
    folders.extend(apps.iter().map(|app| app.shelf.downloads.clone()));
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            names.push(entry.file_name().into_string().unwrap());
            folders.extend(entry.path().is_dir().then(|| entry.path()));
        }
    }
    assert!(names.len() > 4);
    for app in apps {
        let said = app.pc.said.lock().unwrap();
        assert!(said.iter().any(|line| line.starts_with("Files: ")), "{said:?}");
        for line in said.iter() {
            for name in &names {
                assert!(!line.contains(name.as_str()), "{name}: {line}");
            }
            assert!(!line.contains(['\\', '@']) && !line.contains("downloads"), "{line}");
            // Ids of devices and batches are long numbers like this.
            let number = line.split(|c: char| !c.is_ascii_hexdigit()).map(str::len).max();
            assert!(number < Some(16), "{line}");
        }
    }
}

/// T-E1
#[tokio::test(flavor = "multi_thread")]
async fn files_go_from_pc_to_pc_while_a_phone_watches_the_screen() {
    let _turn = TURN.lock().await;
    let world = World::new().await;
    let (a, b) = world.apps().await;
    let mut phone = world.phone("Phone").await;
    b.knows(&phone.link.id()).await;
    b.pc.pretend.busy.store(true, SeqCst);
    phone.connect(&b.pc);
    assert_eq!(phone.message("welcome").await["door"], true);
    phone.picture().await;

    let (film, report) = (world.film("film.mp4", 48 * MIB), world.film("report.pdf", MIB + 1));
    for (name, size) in [("Photos/beach.jpg", 3 * MIB), ("Photos/2025/snow.jpg", 70_000), ("Photos/2025/none.jpg", 0)] {
        world.film(name, size);
    }
    fs::create_dir(world.folder.join("chosen/Photos/Nothing")).unwrap();
    let out = a.send(&b.id(), &[&world.folder.join("chosen/Photos"), &film]);
    // The other PC sends something at the same time.
    let back = b.send(&a.id(), &[&report]);
    let (mut seen, mut beside) = (vec![], 0);
    let begun = Instant::now();
    while b.shelf.over.lock().unwrap().len() < 2 {
        assert!(begun.elapsed() < LATE, "never over");
        let new = phone.listen(Duration::from_millis(50)).await;
        if b.job(&out).is_some_and(|job| job.state == At::Moving && job.bytes > 0) {
            beside += pictures(&new).len();
        }
        seen.extend(new);
    }
    println!("{beside} pictures while the files came");
    assert!(beside > 0);
    let left = seen.iter().find(|seen| matches!(seen, Seen::Event(e) if e["e"] == "link"));
    assert!(left.is_none(), "the phone stays connected: {left:?}");
    assert_eq!(b.pc.host.status().connected, [phone.link.id()]);
    phone.picture().await;

    let (sent, got) = (a.done(&out).await, b.done(&out).await);
    assert_eq!((sent.files, sent.size), (4, 51 * MIB + 70_000));
    assert_eq!((got.files, got.size, got.name, got.with.name.as_str()), (4, sent.size, None, "Giver"));
    assert!(got.open && !sent.open);
    assert_eq!(b.landed(), ["Photos", "film.mp4"]);
    assert!(is_film(&b.at("film.mp4"), 48 * MIB) && is_film(&b.at("Photos/beach.jpg"), 3 * MIB));
    assert!(is_film(&b.at("Photos/2025/snow.jpg"), 70_000) && is_film(&b.at("Photos/2025/none.jpg"), 0));
    assert!(b.at("Photos/Nothing").is_dir());
    assert_eq!(b.files.arrived(&out).len(), 2);
    b.done(&back).await;
    assert_eq!(a.done(&back).await.name.as_deref(), Some("report.pdf"));
    assert_eq!(a.landed(), ["report.pdf"]);
    assert!(is_film(&a.at("report.pdf"), MIB + 1));
    // Windows asks before it opens a file from another computer.
    #[cfg(windows)]
    for name in ["film.mp4", "Photos/beach.jpg"] {
        assert!(fs::read_to_string(b.at(&format!("{name}:Zone.Identifier"))).unwrap().contains("ZoneId=3"), "{name}");
    }
    for app in [&a, &b] {
        assert_eq!(app.shelf.over.lock().unwrap().len(), 2, "one message for each");
        assert!(app.pc.pretend.arrived.lock().unwrap().is_empty(), "and none for the way through the screen");
        assert!(app.files.now().jobs.is_empty());
    }
    tells_nothing(&world, &[&a, &b]);
}

/// T-E2
#[tokio::test(flavor = "multi_thread")]
async fn a_large_film_arrives_whole_and_soon() {
    const SIZE: u64 = 256 * MIB;
    let _turn = TURN.lock().await;
    let world = World::new().await;
    let (a, b) = world.apps().await;
    let begun = Instant::now();
    let film = world.film("film.mp4", SIZE);
    let made = begun.elapsed();
    let begun = Instant::now();
    let id = a.send(&b.id(), &[&film]);
    a.done(&id).await;
    let took = begun.elapsed();
    println!("256 MiB took {took:?}, {:.1} MB/s. Making the film took {made:?}", SIZE as f64 / 1e6 / took.as_secs_f64());
    assert!(is_film(&b.at("film.mp4"), SIZE));
    // A slow PC needs longer for everything.
    assert!(took < Duration::from_secs(60).max(made * 10), "{took:?}, and {made:?} to make the film");
    tells_nothing(&world, &[&a, &b]);
}

/// NodeDesk of before on a PC of Ann. It has a door for the screen and one for the question whether it is there.
async fn older(world: &World, key: &[u8; 32]) -> Endpoint {
    let link = Link::open(key, world.net.clone()).await.unwrap();
    world.account(&link, "Taker", "windows", ANN).await;
    link.close().await;
    let Net::Only(list) = &world.net else { panic!("all devices are in a list") };
    let here = b"nodedesk/here/1";
    let doors = vec![b"nodedesk/session/1".to_vec(), here.to_vec()];
    let old = Endpoint::builder(presets::Minimal).secret_key(SecretKey::from_bytes(key)).alpns(doors).bind().await.unwrap();
    list.set_endpoint_info(old.addr());
    let door = old.clone();
    tokio::spawn(async move {
        while let Some(arrival) = door.accept().await {
            tokio::spawn(async move {
                let Ok(connection) = arrival.await else { return };
                if connection.alpn() == here {
                    connection.close(End::Closed.code().into(), b"answer");
                }
                connection.closed().await;
            });
        }
    });
    old
}

/// T-E3
#[tokio::test(flavor = "multi_thread")]
async fn a_film_for_an_older_pc_arrives_by_itself_after_its_update() {
    let world = World::new().await;
    let key = new_key();
    let old = older(&world, &key).await;
    let a = world.app("Giver", &new_key()).await;
    let b = old.id().to_string();
    a.knows(&b).await;
    let here = |wanted: Here| {
        a.viewer.overview().devices.into_iter().any(|other| other.device.id == b && other.here == Some(wanted)).then_some(())
    };
    later("the older PC is there", || here(Here::Yes)).await;
    let id = a.send(&b, &[&world.film("film.mp4", 3 * MIB)]);
    later("it waits for the update", || a.job(&id).filter(|job| job.why == Some(Wait::Older))).await;
    assert_eq!(a.files.now().older.first(), Some(&b));
    assert_eq!(a.says("waiting: Older"), 1);

    old.close().await;
    // This PC would look by itself, but only every 30 seconds. Files do not hear of this.
    a.viewer.refresh();
    later("the PC is away", || here(Here::No)).await;
    let b = world.app("Taker", &key).await;
    let begun = Instant::now();
    a.done(&id).await;
    println!("arrived {:?} after the start of the new version", begun.elapsed());
    assert!(is_film(&b.at("film.mp4"), 3 * MIB));
    assert!(a.files.now().older.is_empty());
    tells_nothing(&world, &[&a, &b]);
}

/// T-E4
#[tokio::test(flavor = "multi_thread")]
async fn a_film_goes_on_when_connections_are_on_again() {
    const SIZE: u64 = 80 * MIB;
    let _turn = TURN.lock().await;
    let world = World::new().await;
    let (a, b) = world.apps().await;
    let id = a.send(&b.id(), &[&world.film("film.mp4", SIZE)]);
    b.has(&id, 12 * MIB).await;
    b.pc.host.allow(false);
    later("it waits", || a.job(&id).filter(|job| job.why == Some(Wait::Off))).await;
    let waits = later("it waits there too", || b.job(&id).filter(|job| job.state == At::Waiting)).await;
    assert!(!b.landed().contains(&"film.mp4".into()), "only complete files get their name");
    sleep(Duration::from_secs(2)).await;
    assert_eq!(b.job(&id).map(|job| job.bytes), Some(waits.bytes), "nothing comes in while it is off");

    b.pc.host.allow(true);
    let begun = Instant::now();
    later("it goes on", || (a.says("go on with item 1, ") > 0).then_some(())).await;
    let after = begun.elapsed();
    println!("went on {after:?} after connections were on again");
    assert!(after < Duration::from_secs(35), "{after:?}");
    a.done(&id).await;
    b.done(&id).await;
    assert!(is_film(&b.at("film.mp4"), SIZE));
    assert_eq!(b.landed(), ["film.mp4"]);
    // What was there did not have to come again.
    let said = a.pc.said.lock().unwrap().clone();
    let there = said.iter().find_map(|line| line.strip_prefix("Files: go on with item 1, ")?.split(' ').next()?.parse::<u64>().ok());
    assert!(there >= Some(4), "{said:?}");
    assert_eq!(a.says("waiting: Off"), 1, "once for each reason");
    tells_nothing(&world, &[&a, &b]);
}

/// Closes the app in the middle and starts it again, first where the film arrives and then where it comes from.
#[tokio::test(flavor = "multi_thread")]
async fn a_film_goes_on_after_the_app_was_closed_on_either_side() {
    const SIZE: u64 = 80 * MIB;
    let _turn = TURN.lock().await;
    let world = World::new().await;
    let (mut a, mut b) = world.apps().await;
    let (to, film) = (b.id(), world.film("film.mp4", SIZE));
    let id = a.send(&to, &[&film]);
    for (app, name, part) in [(&mut b, "Taker", 12 * MIB), (&mut a, "Giver", 30 * MIB)] {
        app.has(&id, part).await;
        tokio::join!(app.pc.host.stop(), app.files.stop());
        app.pc.link.close().await;
        // Whoever gets files has nothing to say before they end.
        later("it says that they ended", || (app.says("Files: ") > 0).then_some(())).await;
        tells_nothing(&world, &[app]);
        *app = world.app(name, &app.key).await;
    }
    a.done(&id).await;
    b.done(&id).await;
    assert!(is_film(&b.at("film.mp4"), SIZE));
    assert_eq!(b.landed(), ["film.mp4"]);
    assert!(a.says("go on with item 1, ") > 0, "not from the beginning");
    tells_nothing(&world, &[&a, &b]);
}

/// Signs out, and in again at once with the same account.
async fn signs_in_again(app: &App) {
    app.pc.account.sign_out();
    app.pc.account.sign_in(async { Ok(()) });
    later("signed in again", || (app.pc.account.status().state == State::In).then_some(())).await;
}

/// T-E5
#[tokio::test(flavor = "multi_thread")]
async fn whoever_signs_in_again_begins_with_nothing() {
    let _turn = TURN.lock().await;
    let world = World::new().await;
    let (a, b) = world.apps().await;
    let small = world.film("done.txt", 1000);
    let (there, back) = (a.send(&b.id(), &[&small]), b.send(&a.id(), &[&small]));
    a.done(&there).await;
    b.done(&back).await;
    // Something is half finished in both directions.
    let half = [(&a, &b, world.film("film.mp4", 64 * MIB)), (&b, &a, world.film("holiday.mp4", 65 * MIB))];
    for (from, to, film) in &half {
        let id = from.send(&to.id(), &[film]);
        to.has(&id, 10 * MIB).await;
        to.pc.host.allow(false);
        later("it waits", || from.job(&id).filter(|job| job.why == Some(Wait::Off))).await;
        later("it waits there too", || to.job(&id).filter(|job| job.state == At::Waiting)).await;
        assert_eq!(to.landed(), ["NodeDesk unfinished", "done.txt"]);
    }
    for app in [&a, &b] {
        later("the plan", || app.notes().iter().any(|name| name.ends_with(".list")).then_some(())).await;
        assert_eq!((app.files.now().jobs.len(), app.files.now().past.len()), (2, 2));
    }
    tokio::join!(signs_in_again(&a), signs_in_again(&b));
    for app in [&a, &b] {
        later("nothing is left", || (app.files.now() == Now::default() && app.landed() == ["done.txt"]).then_some(())).await;
        later("no plan is left", || (!app.notes().iter().any(|name| name.ends_with(".list"))).then_some(())).await;
    }
    // Nothing of before comes back, and new files arrive.
    a.pc.host.allow(true);
    b.pc.host.allow(true);
    a.knows(&b.id()).await;
    b.knows(&a.id()).await;
    let new = world.film("new.txt", 2000);
    for (from, to) in [(&a, &b), (&b, &a)] {
        let id = from.send(&to.id(), &[&new]);
        from.done(&id).await;
        to.done(&id).await;
        assert_eq!(to.landed(), ["done.txt", "new.txt"]);
        assert_eq!(from.files.now().jobs, []);
    }
    tells_nothing(&world, &[&a, &b]);
}

/// T-E7
#[tokio::test]
async fn both_pcs_stay_awake_until_a_minute_after_the_last_byte() {
    let _turn = TURN.lock().await;
    let world = World::new().await;
    let (a, b) = world.apps().await;
    let film = world.film("film.mp4", 32 * MIB);
    let sent = Tick::now();
    let id = a.send(&b.id(), &[&film]);
    b.has(&id, 1).await;
    for app in [&a, &b] {
        later("it must not fall asleep", || (*app.pc.pretend.files_move.lock().unwrap() == [true]).then_some(())).await;
        println!("awake {:?} after the start", app.shelf.busy.lock().unwrap()[0].1 - sent);
    }
    assert!(a.job(&id).is_some(), "long before the end");
    let ends = [a.over(&id).await.1, b.over(&id).await.1];
    // From here on, the clock of this test runs ahead whenever nothing happens.
    tokio::time::pause();
    for (app, end) in [&a, &b].into_iter().zip(ends) {
        later("it may fall asleep", || (app.shelf.busy.lock().unwrap().len() > 1).then_some(())).await;
        let busy = app.shelf.busy.lock().unwrap().clone();
        assert_eq!(busy.iter().map(|(on, _)| *on).collect::<Vec<_>>(), [true, false]);
        println!("it may fall asleep {:?} after the end", busy[1].1 - end);
        assert!(busy[1].1 - sent >= Duration::from_secs(60) && busy[1].1 - end <= Duration::from_secs(65));
        assert_eq!(*app.pc.pretend.files_move.lock().unwrap(), [true, false], "the desk hears of it");
    }
    tells_nothing(&world, &[&a, &b]);
}

/// Takes every file and throws it away, so that the disk has nothing to do with the times.
fn throw_away(pc: &Pc) {
    pc.host.files_go_to(|session, mut out, mut inn| {
        tokio::spawn(async move {
            while let Ok(record) = inn.next().await {
                let answer = match parse(&record) {
                    Some(Post::Hello { .. }) => Post::Welcome { version: post::VERSION, folders: true, waiting: 0 },
                    Some(Post::Offer(Offer { batch, files, .. })) => {
                        out.send(&frame(&Post::Take { batch: batch.clone(), next: 0, part: None })).await.ok();
                        let Ok((FILES, mut stream)) = session.next_stream().await else { return };
                        let (mut piece, mut bytes, mut told) = (vec![0; 64 << 10], 0, 0);
                        let mut due = Instant::now();
                        loop {
                            // As often as the real one says it.
                            if bytes > told && Instant::now() >= due {
                                (told, due) = (bytes, Instant::now() + Duration::from_millis(10));
                                out.send(&frame(&Post::Got { batch: batch.clone(), bytes, held: 0, next: 0, alone: false })).await.ok();
                            }
                            let wait = if bytes > told { due - Instant::now().min(due) } else { SOON };
                            match timeout(wait, stream.raw(&mut piece)).await {
                                Ok(Ok(Some(count))) => bytes += count as u64,
                                Ok(_) => break,
                                Err(_) => {}
                            }
                        }
                        Post::Over { batch, done: files, failed: vec![], same: 0 }
                    }
                    _ => continue,
                };
                if out.send(&frame(&answer)).await.is_err() {
                    return;
                }
            }
        });
    });
}

/// What a person sees who clicks once a second while a film runs on the screen.
#[derive(Debug)]
struct Smooth {
    /// From a click until a picture shows it.
    middle: Duration,
    slowest: Duration,
    pictures: usize,
}

async fn smooth(pc: &Pc, phone: &mut Phone) -> Smooth {
    let (mut took, mut count) = (vec![], 0);
    let begun = Instant::now();
    for n in 1..=20 {
        let (shows, clicked) = (pc.pretend.reactions.load(SeqCst) as u8 + 1, Instant::now());
        click(phone);
        phone.wait("the click", |seen| {
            let Seen::Picture(picture) = seen else { return None };
            count += 1;
            (picture.data.last() == Some(&shows)).then_some(())
        })
        .await;
        took.push(clicked.elapsed());
        // Not always at the same moment of a picture.
        let next = begun + Duration::from_millis(n * 1000 + n * 7 % 17);
        count += pictures(&phone.listen(next.saturating_duration_since(Instant::now())).await).len();
    }
    took.sort_unstable();
    Smooth { middle: took[took.len() / 2], slowest: took[took.len() - 1], pictures: count }
}

/// A phone that shows everything, but throws files away.
struct Careless(Collect);

impl Stage for Careless {
    fn event(&self, json: String) {
        self.0.event(json);
    }

    fn restart(&self) {
        self.0.restart();
    }

    fn picture(&self, picture: Picture) {
        self.0.picture(picture);
    }

    fn sound_format(&self, format: SoundFormat) {
        self.0.sound_format(format);
    }

    fn sound(&self, packet: SoundPacket) {
        self.0.sound(packet);
    }

    fn save(&self, _: &str, _: u64) -> std::io::Result<Box<dyn Target>> {
        Ok(Box::new(Nowhere))
    }
}

struct Nowhere;

impl Target for Nowhere {
    fn write(&mut self, _: &[u8]) -> std::io::Result<()> {
        Ok(())
    }

    fn finish(self: Box<Self>) -> std::io::Result<String> {
        Ok("nowhere".into())
    }
}

/// T-E9. The PC on whose screen the film runs also sends the files. At the end the same files go through the screen
/// connection, as before, but that is only printed.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "measures how smooth pictures are, so nothing else may run on this PC"]
async fn pictures_stay_smooth_beside_a_file() {
    const MANY: usize = 40;
    let world = World::new().await;
    let (a, b) = world.apps().await;
    throw_away(&b.pc);
    let link = world.device().await;
    let account = world.account(&link, "Phone", "android", ANN).await;
    let (tell, seen) = unbounded_channel();
    let stage = Arc::new(Careless(Collect(tell, Disk::default())));
    let viewer = Viewer::open(link.clone(), account.clone(), Memory::open(&world.folder.join(link.id())), stage);
    let mut phone = Phone { viewer, link, account, seen, downloads: Disk::default(), answer: true };
    a.knows(&phone.link.id()).await;
    let film = world.film("film.mp4", 256 * MIB);
    a.pc.pretend.busy.store(true, SeqCst);
    a.pc.pretend.reacts.store(true, SeqCst);
    phone.viewer.connect(&a.id(), Want { sound: false, ..WANT });
    phone.picture().await;
    phone.listen(Duration::from_secs(2)).await;

    let alone = smooth(&a.pc, &mut phone).await;
    println!("alone:                  {alone:?}");
    // One after the other, for longer than this takes.
    let ids: Vec<_> = (0..MANY).map(|_| a.send(&b.id(), &[&film])).collect();
    a.has(&ids[0], 1).await;
    let sent = || {
        let Now { jobs, past, .. } = a.files.now();
        past.iter().map(|past| past.size).chain(jobs.iter().map(|job| job.bytes)).sum::<u64>()
    };
    let (before, begun) = (sent(), Instant::now());
    let beside = smooth(&a.pc, &mut phone).await;
    let speed = (sent() - before) as f64 / 1e6 / begun.elapsed().as_secs_f64();
    println!("beside a file:          {beside:?}, {speed:.1} MB/s");
    assert!(a.files.now().jobs.iter().any(|job| job.state == At::Moving), "there was always a file");
    ids.iter().for_each(|id| a.files.cancel(id));

    let offer = phone.offered(&a.pc, &vec![film; MANY]).await;
    phone.save(&offer);
    let (first, begun) = (phone.files("save", "moving").await, Instant::now());
    let before = smooth(&a.pc, &mut phone).await;
    let last = phone.files("save", "moving").await;
    let bytes = [&first, &last].map(|event| event["bytes"].as_f64().unwrap());
    let speed = (bytes[1] - bytes[0]) / 1e6 / begun.elapsed().as_secs_f64();
    println!("beside one as before:   {before:?}, {speed:.1} MB/s");
    assert!(beside.middle <= alone.middle + Duration::from_millis(10), "{alone:?} {beside:?}");
    assert!(beside.slowest <= alone.slowest + Duration::from_millis(50), "{alone:?} {beside:?}");
    assert!(beside.pictures * 10 >= alone.pictures * 8, "{alone:?} {beside:?}");
}

/// Beside it one can look at how much memory this program needs.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "takes long and only prints how fast it was"]
async fn a_gigabyte_in_the_new_and_in_the_old_way() {
    const SIZE: u64 = 1_000_000_000;
    let world = World::new().await;
    let (a, b) = world.apps().await;
    let mut phone = world.phone("Phone").await;
    b.knows(&phone.link.id()).await;
    let film = world.film("film.mp4", SIZE);
    let speed = |begun: Instant| SIZE as f64 / 1e6 / begun.elapsed().as_secs_f64();
    println!("the new way begins");
    let begun = Instant::now();
    let id = a.send(&b.id(), &[&film]);
    a.done(&id).await;
    println!("the new way: {:.1} MB/s", speed(begun));
    assert!(is_film(&b.at("film.mp4"), SIZE));
    fs::remove_file(b.at("film.mp4")).unwrap();

    phone.connect(&b.pc);
    phone.picture().await;
    println!("the old way begins");
    let begun = Instant::now();
    phone.viewer.give(sources(&[film]));
    let done = |seen: &Seen| matches!(seen, Seen::Event(e) if e["e"] == "files" && e["state"] == "done");
    while !phone.listen(Duration::from_millis(20)).await.iter().any(done) {
        assert!(begun.elapsed() < LATE, "never over");
    }
    println!("the old way: {:.1} MB/s", speed(begun));
    assert!(is_film(&b.at("film.mp4"), SIZE));
}
