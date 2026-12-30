//! Two devices on one computer send files to each other, over real connections and without the internet.

use iroh::address_lookup::memory::MemoryLookup;
use nodedesk_account::pretend::Server;
use nodedesk_account::{Account, Me, State};
use nodedesk_files::{Files, Job, Outcome, Over, Past, Place, Reason, Refused, Stage, Thing, Wait};
use nodedesk_link::{new_key, Link, Net, PostError, Reader, Session, Writer};
use nodedesk_wire::post::{piece, Head, Offer, Part, Post, Start, Tail, Why, BLOCK, VERSION};
use nodedesk_wire::{frame, parse, End, FILES};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tokio::time::{sleep, timeout, Instant};

const ANN: &str = "ann@example.com";
/// Long enough for a computer that is ten times slower.
const SOON: Duration = Duration::from_secs(120);
const BATCH: &str = "0123456789abcdef0123456789abcdef";
const MIB: usize = 1 << 20;

struct World {
    net: Net,
    google: Server,
    folder: PathBuf,
}

impl Drop for World {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.folder).ok();
    }
}

/// What the app does for the files.
struct Shelf {
    downloads: PathBuf,
    free: AtomicU64,
    /// How often the disk was asked for its room.
    asked: AtomicU32,
    /// Whether nobody hears where files land, or how much room there is.
    lost: AtomicBool,
    stuck: AtomicBool,
    busy: Mutex<Vec<bool>>,
    over: Mutex<Vec<Past>>,
}

impl Shelf {
    fn at(downloads: &Path) -> Self {
        Self {
            downloads: downloads.into(), free: AtomicU64::new(1 << 40), asked: AtomicU32::new(0), lost: AtomicBool::new(false),
            stuck: AtomicBool::new(false), busy: Mutex::default(), over: Mutex::default(),
        }
    }
}

impl Place for Shelf {
    fn downloads(&self) -> Option<PathBuf> {
        wait(&self.lost);
        Some(self.downloads.clone())
    }
    fn free(&self, _: &Path) -> Option<u64> {
        self.asked.fetch_add(1, SeqCst);
        wait(&self.stuck);
        Some(self.free.load(SeqCst))
    }
    fn hide(&self, _: &Path) {}
    fn busy(&self, on: bool) {
        self.busy.lock().unwrap().push(on);
    }
    fn alone(&self) -> bool {
        true
    }
    fn changed(&self) {}
    fn over(&self, past: &Past) {
        self.over.lock().unwrap().push(past.clone());
    }
}

/// A folder on a network drive can keep whoever asks for a long time.
fn wait(stuck: &AtomicBool) {
    while stuck.load(SeqCst) {
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// It is so until this is dropped. Otherwise a test that fails would never end.
struct Until<'a>(&'a AtomicBool);

impl<'a> Until<'a> {
    fn now(flag: &'a AtomicBool) -> Self {
        flag.store(true, SeqCst);
        Self(flag)
    }
}

impl Drop for Until<'_> {
    fn drop(&mut self) {
        self.0.store(false, SeqCst);
    }
}

struct Pc {
    name: &'static str,
    key: [u8; 32],
    home: PathBuf,
    link: Link,
    account: Account,
    files: Files,
    shelf: Arc<Shelf>,
    said: Arc<Mutex<Vec<String>>>,
    /// Everybody who was let in.
    came: Arc<Mutex<Vec<Session>>>,
    open: Arc<AtomicBool>,
}

async fn until<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let begun = Instant::now();
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(begun.elapsed() < SOON, "never: {what}");
        sleep(Duration::from_millis(5)).await;
    }
}

impl World {
    async fn new() -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let name = format!("nodedesk-talk-{}-{}", std::process::id(), NUMBER.fetch_add(1, SeqCst));
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(&folder).unwrap();
        Self { net: Net::Only(MemoryLookup::new()), folder, google: Server::start(0).await.unwrap() }
    }

    fn me(name: &str, id: String, platform: &str) -> Me {
        Me { id, name: name.into(), platform: platform.into(), version: "2".into(), machine: Me::machine(name) }
    }

    async fn pc(&self, name: &'static str) -> Pc {
        self.start(name, new_key()).await
    }

    async fn start(&self, name: &'static str, key: [u8; 32]) -> Pc {
        let home = self.folder.join(name);
        let (data, downloads) = (home.join("data"), home.join("Downloads"));
        fs::create_dir_all(&data).unwrap();
        fs::create_dir_all(&downloads).unwrap();
        let link = Link::open(&key, self.net.clone()).await.unwrap();
        let account = self.google.sign_in(&data, Self::me(name, link.id(), "windows"), ANN).await;
        let shelf = Arc::new(Shelf::at(&downloads));
        let said: Arc<Mutex<Vec<String>>> = Arc::default();
        let log = said.clone();
        let files = Files::start(link.clone(), account.clone(), &data, shelf.clone(), move |line| {
            log.lock().unwrap().push(line.into());
        });
        let (came, open) = (Arc::<Mutex<Vec<Session>>>::default(), Arc::new(AtomicBool::new(true)));
        let (door, knows, there, is_open, all) = (link.clone(), account.clone(), files.clone(), open.clone(), came.clone());
        tokio::spawn(async move {
            while let Some(arrival) = door.accept().await {
                let Some(knock) = arrival.knock().await else { continue };
                if !knock.brings_files() || !(knows.knows(&knock.id()) || knows.finds(&knock.id()).await) {
                    knock.end(End::Removed);
                } else if !is_open.load(SeqCst) {
                    knock.end(End::Off);
                } else if let Ok((session, out, inn)) = knock.welcome().await {
                    all.lock().unwrap().push(session.clone());
                    there.came(session, out, inn);
                }
            }
        });
        Pc { name, key, home, link, account, files, shelf, said, came, open }
    }

    /// Two PCs that know each other.
    async fn both(&self) -> (Pc, Pc) {
        let (a, b) = (self.pc("giver").await, self.pc("taker").await);
        for (one, other) in [(&a, &b), (&b, &a)] {
            one.account.refresh();
            until("the devices know each other", || one.account.knows(&other.link.id()).then_some(())).await;
        }
        (a, b)
    }

    fn file(&self, name: &str, data: &[u8]) -> PathBuf {
        let path = self.folder.join("chosen").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, data).unwrap();
        path
    }

    async fn restart(&self, pc: Pc) -> Pc {
        pc.files.stop().await;
        pc.link.close().await;
        self.start(pc.name, pc.key).await
    }

    /// Goes on with what was on the disk in this moment, as after a power cut.
    async fn crash(&self, pc: Pc) -> Pc {
        let copy = self.folder.join(format!("{}-copy", pc.name));
        copy_all(&pc.home, &copy);
        pc.files.stop().await;
        pc.link.close().await;
        until("the old folder is free", || fs::remove_dir_all(&pc.home).is_ok().then_some(())).await;
        fs::rename(&copy, &pc.home).unwrap();
        self.start(pc.name, pc.key).await
    }
}

fn copy_all(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let there = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_all(&entry.path(), &there);
        } else {
            // It may be deleted in this moment.
            fs::copy(entry.path(), there).ok();
        }
    }
}

impl Pc {
    fn send(&self, to: &Pc, paths: &[&Path]) -> String {
        let things = paths.iter().map(|path| Thing::At(path.to_path_buf())).collect();
        self.files.send(&to.link.id(), things).unwrap()
    }

    fn job(&self, id: &str) -> Option<Job> {
        self.files.now().jobs.into_iter().find(|job| job.id == id)
    }

    fn past(&self, id: &str) -> Option<Past> {
        self.files.now().past.into_iter().find(|past| past.id == id)
    }

    async fn over(&self, id: &str) -> Past {
        until("the batch is over", || self.past(id)).await
    }

    /// Waits until so many bytes of it have arrived, or it is over.
    async fn has(&self, id: &str, bytes: u64) -> u64 {
        until(&format!("{bytes} bytes"), || {
            if self.past(id).is_some() {
                return Some(u64::MAX);
            }
            self.job(id).map(|job| job.bytes).filter(|have| *have >= bytes)
        })
        .await
    }

    /// Ends every connection that somebody opened to this PC.
    fn cut(&self) {
        self.came.lock().unwrap().iter().for_each(|session| session.end(End::Closing));
    }

    /// What is in Downloads now, with "/" at the end of folders.
    fn landed(&self) -> BTreeMap<String, Vec<u8>> {
        let mut found = BTreeMap::new();
        look(&self.shelf.downloads, "", &mut found);
        // The hidden folder goes when somebody looks for old files. What is in it counts.
        found.remove("NodeDesk unfinished/");
        found
    }

    fn names(&self) -> Vec<String> {
        self.landed().into_keys().collect()
    }

    /// Nothing unfinished is left, neither a file nor notes about one.
    fn is_tidy(&self) -> bool {
        !self.names().iter().any(|name| name.contains("unfinished"))
    }

    fn said(&self, part: &str) -> usize {
        self.said.lock().unwrap().iter().filter(|line| line.contains(part)).count()
    }

    /// So many MB of the file did not have to be sent again, for each time that it went on.
    fn went_on(&self) -> Vec<u64> {
        let said = self.said.lock().unwrap();
        let lines = said.iter().filter_map(|line| line.strip_prefix("Files: go on with item 1, "));
        lines.map(|line| line.split(' ').next().unwrap().parse().unwrap()).collect()
    }

    /// Knocks at the door of another PC without the help of [`Files`].
    async fn bare(&self, to: &Pc) -> Bare {
        let mut bare = Bare::call(&self.link, &to.link.id()).await;
        bare.say(&Post::Hello { version: VERSION, folders: true, reads: false }).await;
        assert_eq!(bare.hear().await, Post::Welcome { version: VERSION, folders: true, waiting: 0 });
        bare
    }
}

fn look(folder: &Path, before: &str, found: &mut BTreeMap<String, Vec<u8>>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = format!("{before}{}", entry.file_name().to_string_lossy());
        if entry.path().is_dir() {
            look(&entry.path(), &format!("{name}/"), found);
            found.insert(format!("{name}/"), vec![]);
        } else {
            found.insert(name, fs::read(entry.path()).unwrap_or_default());
        }
    }
}

/// One side of a connection that says whatever a test wants.
struct Bare {
    session: Session,
    out: Writer,
    inn: Reader,
}

impl Bare {
    async fn call(link: &Link, to: &str) -> Self {
        let (session, out, inn) = timeout(SOON, link.post(to)).await.unwrap().unwrap();
        Self { session, out, inn }
    }

    async fn say(&mut self, post: &Post) {
        self.out.send(&frame(post)).await.unwrap();
    }

    async fn hear(&mut self) -> Post {
        parse(&timeout(SOON, self.inn.next()).await.unwrap().unwrap()).unwrap()
    }

    /// The next message that is no `got`.
    async fn answer(&mut self) -> Post {
        loop {
            match self.hear().await {
                Post::Got { .. } => {}
                other => return other,
            }
        }
    }

    async fn offer(&mut self, batch: &str, files: u32, folders: u32, bytes: u64) -> Post {
        self.say(&Post::Offer(Offer { batch: batch.into(), files, folders, bytes, after: None })).await;
        self.answer().await
    }

    /// A stream with these records.
    async fn pour(&self, batch: &str, records: &[Vec<u8>]) -> Writer {
        let mut stream = self.session.open(FILES).await.unwrap();
        stream.send(&frame(&Start { batch: batch.into() })).await.unwrap();
        for record in records {
            // The other side may have heard enough.
            stream.send(record).await.ok();
        }
        stream
    }
}

fn head(n: u32, path: &[&str], size: u64) -> Head {
    Head { n, path: path.iter().map(|part| part.to_string()).collect(), size, ..Head::default() }
}

fn check(data: &[u8]) -> String {
    let mut check = nodedesk_files::check::Check::new();
    check.add(data);
    check.end()
}

fn tail(data: &[u8]) -> Vec<u8> {
    [piece(&[]), frame(&Tail { check: Some(check(data)), why: None })].concat()
}

/// Something that no two places in it have in common.
fn noise(size: usize) -> Vec<u8> {
    let mut state = 0x2545_f491_4f6c_dd1d_u64 ^ size as u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state.to_le_bytes()
    };
    (0..size.div_ceil(8)).flat_map(|_| next()).take(size).collect()
}

fn seconds(path: &Path) -> u64 {
    fs::metadata(path).unwrap().modified().unwrap().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs()
}

fn item(why: Why) -> Option<Reason> {
    Some(Reason::Item(why))
}

/// T-T1
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_arrives_as_it_is() {
    let world = World::new().await;
    let (a, b) = world.both().await;
    let mut files = vec![];
    for (name, data) in [
        ("Photos/a.txt", &b"abc"[..]), ("Photos/empty.txt", b""), ("Photos/2025/b.bin", &noise(300_000)),
        ("Photos/2025/June/c.bin", &noise(5 * MIB)),
    ] {
        let path = world.file(name, data);
        File::options().write(true).open(&path).unwrap().set_modified(SystemTime::now() - Duration::from_secs(1_000_000)).unwrap();
        files.push((name, data.to_vec(), seconds(&path)));
    }
    let photos = world.folder.join("chosen/Photos");
    fs::create_dir_all(photos.join("Nothing")).unwrap();
    fs::create_dir_all(photos.join("2025/None")).unwrap();

    let id = a.send(&b, &[&photos]);
    let sent = a.over(&id).await;
    let got = b.over(&id).await;
    let mut there = b.landed();
    for (name, data, time) in &files {
        assert!(there.remove(*name).unwrap() == *data, "{name}");
        assert_eq!(seconds(&b.shelf.downloads.join(name)), *time, "{name}");
    }
    let folders: Vec<_> = there.into_keys().collect();
    assert_eq!(folders, ["Photos/", "Photos/2025/", "Photos/2025/June/", "Photos/2025/None/", "Photos/Nothing/"]);

    let size = 300_003 + 5 * MIB as u64;
    for past in [&sent, &got] {
        assert_eq!((past.state, past.why, past.name.as_deref()), (Outcome::Done, None, Some("Photos")));
        assert_eq!((past.files, past.size, past.failed, past.again), (4, size, 0, false));
    }
    assert_eq!((sent.out, sent.open, sent.with.name.as_str()), (true, false, "taker"));
    assert_eq!((got.out, got.open, got.with.name.as_str()), (false, true, "giver"));
    assert_eq!(b.files.arrived(&id), [b.shelf.downloads.join("Photos")]);
    assert!(a.files.arrived(&id).is_empty());
    assert!(a.files.now().jobs.is_empty() && b.files.now().jobs.is_empty());
    for pc in [&a, &b] {
        assert_eq!(*pc.shelf.busy.lock().unwrap(), [true]);
        assert!(pc.files.moving());
        assert_eq!(pc.shelf.over.lock().unwrap().len(), 1);
        // Nothing in the log says what it was, or whose.
        let said = pc.said.lock().unwrap().join("\n");
        for secret in ["Photos", "a.txt", "giver", "taker", &id, &a.link.id(), &b.link.id(), "example", "\\"] {
            assert!(!said.contains(secret), "{secret}: {said}");
        }
    }
    a.files.clear();
    b.files.clear();
    assert!(a.files.now().past.is_empty() && b.files.arrived(&id).is_empty());
    assert_eq!(b.names().len(), 9, "the files stay");
}

/// T-T2
#[tokio::test(flavor = "multi_thread")]
async fn a_broken_connection_costs_little() {
    let world = World::new().await;
    let (a, b) = world.both().await;
    let data = noise(64 * MIB);
    let id = a.send(&b, &[&world.file("film.bin", &data)]);
    let mut had = vec![];
    for n in 0..10 {
        // Anywhere, also in the middle of a block.
        let at = (n * 6 + 1) * MIB as u64 + n * 77_777;
        let have = b.has(&id, at).await;
        b.cut();
        assert!(have != u64::MAX, "it was over before cut {n}");
        // It may go on in the same moment, so only the log is sure to show the break.
        until("the connection broke", || (b.said("the connection broke") > had.len()).then_some(())).await;
        had.push(have);
        a.files.there(Some(&b.link.id()));
    }
    assert_eq!(a.over(&id).await.state, Outcome::Done);
    b.over(&id).await;
    assert!(b.landed().remove("film.bin").unwrap() == data);
    let went_on = a.went_on();
    println!("arrived: {had:?}, went on at {went_on:?} MB");
    // The first cut can come before the first block is full.
    for (had, on) in had.iter().rev().zip(went_on.iter().rev()) {
        assert!(had.saturating_sub(on * MIB as u64) <= 8 * MIB as u64, "{had} {on}");
    }
    assert!(went_on.len() >= 9);
    assert!(b.is_tidy());
}

/// T-T3
#[tokio::test(flavor = "multi_thread")]
async fn it_goes_on_after_a_restart_and_after_a_crash() {
    let world = World::new().await;
    let (mut a, mut b) = world.both().await;
    let data = noise(128 * MIB);
    let id = a.send(&b, &[&world.file("film.bin", &data)]);
    for n in 0..10u64 {
        let begun = Instant::now();
        let have = b.has(&id, (n * 11 + 6) * MIB as u64).await;
        assert!(have != u64::MAX, "it was over before end {n}");
        let was = b.job(&id).map_or(have, |job| job.bytes);
        // What came in the last three seconds may be lost in a crash.
        let recent = if begun.elapsed() < Duration::from_secs(3) { was } else { 0 };
        let crash = n % 2 == 1;
        // Each time the other one.
        match (crash, n % 4 < 2) {
            (false, true) => a = world.restart(a).await,
            (false, false) => b = world.restart(b).await,
            (true, true) => a = world.crash(a).await,
            (true, false) => b = world.crash(b).await,
        }
        a.files.there(None);
        let on = until("it goes on", || a.went_on().last().copied().or(a.past(&id).map(|_| u64::MAX))).await;
        a.said.lock().unwrap().clear();
        println!("{n}: {was} bytes were there, it went on at {on} MB");
        let lost = was.saturating_sub(on.saturating_mul(MIB as u64));
        // The last look at the bytes was a moment before the end.
        if !crash || n % 4 < 2 {
            assert!(lost <= 8 * MIB as u64, "{n}: {lost}");
        } else {
            assert!(lost <= recent + 8 * MIB as u64, "{n}: {lost}");
        }
    }
    assert_eq!(a.over(&id).await.state, Outcome::Done);
    b.over(&id).await;
    assert!(b.landed().remove("film.bin").unwrap() == data);
    assert_eq!(b.names(), ["film.bin"]);
    // The list is still there after one more restart.
    b = world.restart(b).await;
    a = world.restart(a).await;
    for pc in [&a, &b] {
        assert_eq!(pc.over(&id).await.state, Outcome::Done);
    }
    assert_eq!(b.files.arrived(&id).len(), 1);
}

/// T-T4, the first half
#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_changes_during_a_break_starts_anew() {
    let world = World::new().await;
    let (a, b) = world.both().await;
    let path = world.file("film.bin", &noise(48 * MIB));
    let id = a.send(&b, &[&path]);
    b.has(&id, 9 * MIB as u64).await;
    b.open.store(false, SeqCst);
    b.cut();
    until("it waits", || a.job(&id).filter(|job| job.why == Some(Wait::Off))).await;
    let new = noise(20 * MIB + 5);
    fs::write(&path, &new).unwrap();
    b.open.store(true, SeqCst);
    a.files.there(None);
    let past = a.over(&id).await;
    assert_eq!((past.state, past.failed), (Outcome::Done, 0));
    b.over(&id).await;
    assert!(b.landed().remove("film.bin").unwrap() == new);
    assert!(b.is_tidy());
}

/// T-T4, the second half. The giver is made up, because nobody can change a file at the right moment.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_may_come_anew_once() {
    let world = World::new().await;
    let (a, b) = world.both().await;
    let mut bare = a.bare(&b).await;
    assert_eq!(bare.offer(BATCH, 3, 0, 9).await, Post::Take { batch: BATCH.into(), next: 0, part: None });
    let anew = [piece(&[]), frame(&Tail { check: None, why: Some(Why::Anew) })].concat();
    let one = |n, name: &str, data: &[u8]| [frame(&head(n, &[name], data.len() as u64)), piece(data)].concat();
    let mut stream = bare.pour(BATCH, &[
        one(0, "once.txt", b"old"), anew.clone(), one(0, "once.txt", b"newer"), tail(b"newer"),
        one(1, "twice.txt", b"old"), anew.clone(), one(1, "twice.txt", b"new"), anew,
        one(2, "next.txt", b"abc"), tail(b"abc"),
    ]).await;
    stream.finish();
    let Post::Over { done, failed, .. } = bare.answer().await else { panic!() };
    assert_eq!((done, failed.len(), failed[0].n, failed[0].why), (2, 1, 1, Why::Changed));
    assert_eq!(b.landed(), [("next.txt".into(), b"abc".to_vec()), ("once.txt".into(), b"newer".to_vec())].into());
    let past = b.over(BATCH).await;
    assert_eq!((past.failed, past.first.unwrap().name.as_str()), (1, "twice.txt"));
}

/// A file that grows and grows while it is sent.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_never_rests_fails_and_the_next_one_arrives() {
    let world = World::new().await;
    let (a, b) = world.both().await;
    let path = world.file("log.txt", &noise(20 * MIB));
    let stop = Arc::new(AtomicBool::new(false));
    let (done, busy) = (stop.clone(), path.clone());
    let writing = std::thread::spawn(move || {
        let mut file = File::options().append(true).open(busy).unwrap();
        while !done.load(SeqCst) {
            std::io::Write::write_all(&mut file, b"more").unwrap();
            std::thread::sleep(Duration::from_millis(1));
        }
    });
    let id = a.send(&b, &[&path, &world.file("next.txt", b"abc")]);
    let past = a.over(&id).await;
    stop.store(true, SeqCst);
    writing.join().unwrap();
    assert_eq!((past.state, past.failed, past.again), (Outcome::Done, 1, true));
    assert_eq!(past.first.map(|first| (first.name, first.why)), Some(("log.txt".into(), Why::Changed)));
    b.over(&id).await;
    assert_eq!(b.names(), ["next.txt"]);
    // Now it rests.
    a.files.again(&id);
    until("both are there", || (b.names().len() == 2).then_some(())).await;
}

/// T-T5
#[tokio::test(flavor = "multi_thread")]
async fn a_lost_last_word_brings_nothing_twice() {
    let world = World::new().await;
    let (a, b) = world.both().await;
    let records = [frame(&head(0, &["a.txt"], 3)), piece(b"abc"), tail(b"abc")];
    let mut bare = a.bare(&b).await;
    assert!(matches!(bare.offer(BATCH, 1, 0, 3).await, Post::Take { next: 0, .. }));
    // Everything is here, but the stream breaks off before its end.
    let mut stream = bare.pour(BATCH, &records).await;
    until("the file is there", || (b.names() == ["a.txt"]).then_some(())).await;
    stream.break_off();
    bare.session.end(End::Closed);
    let mut bare = a.bare(&b).await;
    assert_eq!(bare.offer(BATCH, 1, 0, 3).await, Post::Take { batch: BATCH.into(), next: 1, part: None });
    bare.pour(BATCH, &[]).await.finish();
    let over = Post::Over { batch: BATCH.into(), done: 1, failed: vec![], same: 0 };
    assert_eq!(bare.answer().await, over);
    // Nobody heard that either.
    bare.session.end(End::Closed);
    let mut bare = a.bare(&b).await;
    assert_eq!(bare.offer(BATCH, 1, 0, 3).await, over);
    assert_eq!(b.names(), ["a.txt"]);
    assert_eq!(b.files.now().past.len(), 1);
    // Another device cannot find out anything about this batch.
    let c = world.pc("other").await;
    let mut bare = c.bare(&b).await;
    assert!(matches!(bare.offer(BATCH, 1, 0, 3).await, Post::Take { next: 0, .. }));
}

/// T-T6, the first half
#[tokio::test(flavor = "multi_thread")]
async fn what_failed_can_be_sent_again() {
    let world = World::new().await;
    let (a, b) = world.both().await;
    let paths: Vec<_> = (0..20).map(|n| world.file(&format!("Work/{n:02}.txt"), format!("file {n}").as_bytes())).collect();
    // Nobody else may read these while they are open here.
    let held: Vec<_> = paths[5..10].iter().map(|path| hold(path)).collect();
    let id = a.send(&b, &[&world.folder.join("chosen/Work")]);
    let past = a.over(&id).await;
    assert_eq!((past.state, past.failed, past.again), (Outcome::Done, 5, true));
    assert_eq!(past.first.map(|first| (first.name, first.why)), Some(("05.txt".into(), Why::InUse)));
    b.over(&id).await;
    assert_eq!(b.names().len(), 16);
    drop(held);
    a.files.again(&id);
    until("the rest arrives", || (b.names().len() == 21).then_some(())).await;
    let there = b.landed();
    for n in 0..20 {
        assert_eq!(there[&format!("Work/{n:02}.txt")], format!("file {n}").as_bytes());
    }
    until("it is over", || (a.files.now().past.len() == 2).then_some(())).await;
    let now = a.files.now();
    assert_eq!((now.past[0].files, now.past[0].state, now.past[1].again), (5, Outcome::Done, false));
    // There is nothing left to do.
    a.files.again(&id);
    assert!(a.files.now().jobs.is_empty());
}

#[cfg(windows)]
fn hold(path: &Path) -> File {
    use std::os::windows::fs::OpenOptionsExt;
    File::options().read(true).share_mode(0).open(path).unwrap()
}

/// T-T6, the second half
#[tokio::test(flavor = "multi_thread")]
async fn a_full_disk_stops_the_batch_and_it_goes_on_later() {
    let world = World::new().await;
    let (a, b) = world.both().await;
    let paths: Vec<_> = (0..20).map(|n| world.file(&format!("{n:02}.bin"), &noise(MIB + n))).collect();
    let paths: Vec<_> = paths.iter().map(PathBuf::as_path).collect();
    let mut bare = a.bare(&b).await;
    drop(bare.offer(BATCH, 1, 0, 1 << 41).await);
    assert_eq!(b.past(BATCH).unwrap().why, item(Why::Full));
    bare.session.end(End::Closed);

    // The disk gets full in the middle.
    let id = a.send(&b, &paths);
    until("some are there", || (b.names().iter().filter(|name| name.ends_with(".bin")).count() >= 9).then(|| {
        b.shelf.free.store(1, SeqCst);
    })).await;
    let past = a.over(&id).await;
    assert_eq!((past.state, past.why, past.again, past.failed), (Outcome::Failed, item(Why::Full), true, 0));
    assert_eq!(b.over(&id).await.why, item(Why::Full));
    let there = b.names().len();
    assert!((9..20).contains(&there) && b.is_tidy(), "{:?}", b.names());
    // Still full, and then there is room.
    a.files.again(&id);
    until("it is over again", || a.past(&id)).await;
    assert_eq!(b.names().len(), there);
    b.shelf.free.store(1 << 40, SeqCst);
    // Also after a restart.
    let a = world.restart(a).await;
    until("the list is read", || a.past(&id)).await;
    a.files.again(&id);
    until("all are there", || a.past(&id).filter(|past| past.state == Outcome::Done)).await;
    let landed = b.landed();
    assert_eq!(landed.len(), 20);
    for n in 0..20 {
        assert!(landed[&format!("{n:02}.bin")] == noise(MIB + n), "{n}");
    }
}

/// T-T7
#[tokio::test(flavor = "multi_thread")]
async fn cancelling_leaves_nothing_unfinished() {
    let world = World::new().await;
    let (a, b) = world.both().await;
    let path = world.file("film.bin", &noise(64 * MIB));
    for (here, connected) in [(true, true), (false, true), (true, false), (false, false)] {
        let id = a.send(&b, &[&world.file("small.txt", b"abc"), &path]);
        b.has(&id, 6 * MIB as u64).await;
        if !connected {
            b.open.store(false, SeqCst);
            b.cut();
            until("it waits", || a.job(&id).filter(|job| job.why == Some(Wait::Off))).await;
            until("it waits there too", || b.job(&id).filter(|job| job.state == Stage::Waiting)).await;
            assert!(!b.is_tidy());
        }
        let (one, other) = if here { (&a, &b) } else { (&b, &a) };
        one.files.cancel(&id);
        let past = one.past(&id).unwrap();
        assert_eq!((past.state, past.why), (Outcome::Cancelled, None), "at once");
        assert!(one.job(&id).is_none());
        b.open.store(true, SeqCst);
        a.files.there(None);
        let past = other.over(&id).await;
        assert_eq!((past.state, past.why), (Outcome::Cancelled, item(Why::Cancelled)), "{here} {connected}");
        until("nothing is left", || b.is_tidy().then_some(())).await;
        // What was complete stays.
        assert!(b.names().iter().all(|name| name.starts_with("small")) && !b.names().is_empty(), "{:?}", b.names());
        assert!(!past.again);
        assert!(a.files.now().jobs.is_empty() && b.files.now().jobs.is_empty());
    }
    let lists = || fs::read_dir(a.home.join("data/files")).unwrap().flatten();
    until("no plan is left", || (!lists().any(|file| file.path().extension().is_some_and(|kind| kind == "list"))).then_some(())).await;
}

/// T-T8
#[tokio::test(flavor = "multi_thread")]
async fn ten_thousand_small_files_do_not_take_long() {
    let world = World::new().await;
    let (a, b) = world.both().await;
    for n in 0..10_000 {
        world.file(&format!("Many/{}/{n}.txt", n / 500), &noise(2_000 + n % 100));
    }
    let begun = Instant::now();
    let id = a.send(&b, &[&world.folder.join("chosen/Many")]);
    let past = loop {
        if let Some(past) = a.past(&id) {
            break past;
        }
        assert!(begun.elapsed() < Duration::from_secs(1200));
        sleep(Duration::from_millis(50)).await;
    };
    let took = begun.elapsed();
    println!("10,000 files took {took:?}");
    assert_eq!((past.state, past.files, past.failed), (Outcome::Done, 10_000, 0));
    let landed = b.landed();
    assert_eq!(landed.len(), 10_000 + 21);
    assert!(landed["Many/19/9999.txt"] == noise(2_099));
}

/// T-T9, the giver
#[tokio::test(flavor = "multi_thread")]
async fn a_giver_that_breaks_a_rule_ends_the_batch() {
    let world = World::new().await;
    let (a, b) = world.both().await;
    let mut bare = a.bare(&b).await;
    let raw = |length: usize| [&(length as u32).to_be_bytes()[..], &vec![b'x'; length]].concat();
    let dir = |n, path: &[&str]| frame(&Head { folder: true, ..head(n, path, 0) });
    let long = "x".repeat(1_100);
    let deep = vec!["d"; 65];
    let cases: Vec<(&str, Vec<Vec<u8>>)> = vec![
        ("a jump in the numbers", vec![frame(&head(1, &["a"], 1))]),
        ("more than was offered", vec![dir(0, &["a"]), dir(1, &["b"]), dir(2, &["c"])]),
        ("it goes on where nothing is", vec![frame(&Head { from: BLOCK, ..head(0, &["a"], 3 * BLOCK) })]),
        ("it goes on behind the end", vec![frame(&Head { from: BLOCK, ..head(0, &["a"], 5) })]),
        ("a folder that never came", vec![frame(&head(0, &["x", "a"], 1))]),
        ("no name at all", vec![frame(&head(0, &[], 1))]),
        ("a name that is too long", vec![frame(&head(0, &[&long], 1))]),
        ("too many folders", vec![frame(&head(0, &deep, 1))]),
        ("a size that nobody can count", vec![frame(&head(0, &["a"], u64::MAX))]),
        ("a head of 70 KB", vec![raw(70 << 10)]),
        ("a head without text", vec![piece(&[])]),
        ("a head that says nothing", vec![raw(100)]),
        ("a piece of 200 KB", vec![frame(&head(0, &["a"], 300 << 10)), raw(200 << 10)]),
        ("a tail of 70 KB", vec![frame(&head(0, &["a"], 1)), piece(b"a"), piece(&[]), raw(70 << 10)]),
        ("a tail that says nothing", vec![frame(&head(0, &["a"], 1)), piece(b"a"), piece(&[]), raw(9)]),
    ];
    for (n, (what, records)) in cases.iter().enumerate() {
        let batch = format!("{n:032x}");
        assert!(matches!(bare.offer(&batch, 1, 1, 10).await, Post::Take { next: 0, .. }), "{what}");
        let _stream = bare.pour(&batch, records).await;
        assert_eq!(bare.answer().await, Post::Stop { batch, why: Why::Failed }, "{what}");
        assert!(b.is_tidy(), "{what}: {:?}", b.names());
    }
    // Offers that cannot be right.
    for offer in [
        Offer { batch: "../..".into(), files: 1, folders: 0, bytes: 1, after: None },
        Offer { batch: BATCH.into(), files: u32::MAX, folders: 1, bytes: 1, after: None },
        Offer { batch: BATCH.into(), files: 1, folders: 0, bytes: u64::MAX, after: None },
        Offer { batch: BATCH.into(), files: 1, folders: 0, bytes: 1, after: Some("..".into()) },
    ] {
        let batch = offer.batch.clone();
        bare.say(&Post::Offer(offer)).await;
        assert_eq!(bare.answer().await, Post::Stop { batch, why: Why::Failed });
    }
    // These end only the file: more than it said, less than it said, and another content.
    assert!(matches!(bare.offer(BATCH, 4, 0, 10).await, Post::Take { .. }));
    let mut stream = bare.pour(BATCH, &[
        frame(&head(0, &["more"], 2)), piece(b"abc"), tail(b"abc"), frame(&head(1, &["less"], 4)), piece(b"abc"), tail(b"abc"),
        frame(&head(2, &["other"], 3)), piece(b"abc"), tail(b"abd"), frame(&head(3, &["..", "good"][1..], 3)), piece(b"abc"), tail(b"abc"),
    ]).await;
    stream.finish();
    let Post::Over { done: 1, failed, .. } = bare.answer().await else { panic!() };
    assert!(failed.iter().all(|miss| miss.why == Why::Changed) && failed.len() == 3);
    let landed = b.landed();
    assert_eq!(landed.keys().filter(|name| !name.ends_with('/')).collect::<Vec<_>>(), ["good"]);
    let mut home: Vec<_> = fs::read_dir(&b.home).unwrap().flatten().map(|entry| entry.file_name()).collect();
    home.sort();
    assert_eq!(home, ["Downloads", "data"]);
}

/// Somebody at the door of a PC that is not NodeDesk.
async fn made_up(world: &World, a: &Pc) -> (Link, Account, tokio::sync::mpsc::UnboundedReceiver<Bare>) {
    let link = Link::open(&new_key(), world.net.clone()).await.unwrap();
    let data = world.folder.join("made-up");
    fs::create_dir_all(&data).unwrap();
    let account = world.google.sign_in(&data, World::me("made up", link.id(), "windows"), ANN).await;
    a.account.refresh();
    until("it is known", || a.account.knows(&link.id()).then_some(())).await;
    let (tell, came) = tokio::sync::mpsc::unbounded_channel();
    let door = link.clone();
    tokio::spawn(async move {
        while let Some(arrival) = door.accept().await {
            let (session, out, inn) = arrival.knock().await.unwrap().welcome().await.unwrap();
            let mut bare = Bare { session, out, inn };
            assert_eq!(bare.hear().await, Post::Hello { version: VERSION, folders: true, reads: true });
            tell.send(bare).ok();
        }
    });
    (link, account, came)
}

/// T-T9, the taker, and T-T10
#[tokio::test(flavor = "multi_thread")]
async fn a_taker_that_breaks_a_rule_ends_the_batch() {
    let world = World::new().await;
    let a = world.pc("giver").await;
    let (link, _account, mut came) = made_up(&world, &a).await;
    let path = world.file("film.bin", &noise(12 * MIB));
    let send = || a.files.send(&link.id(), vec![Thing::At(path.clone())]).unwrap();
    let mut id = send();
    let mut bare = timeout(SOON, came.recv()).await.unwrap().unwrap();
    // Before the answer, this one wants to push something.
    let welcome = Post::Welcome { version: VERSION, folders: false, waiting: 3 };
    bare.say(&welcome).await;
    let pushed = Offer { batch: BATCH.into(), files: 1, folders: 0, bytes: 3, after: None };
    bare.say(&Post::Offer(pushed)).await;
    let mut said = vec![bare.hear().await, bare.hear().await];
    said.sort_by_key(|post| matches!(post, Post::Stop { .. }));
    let offer = |id: &str| Post::Offer(Offer { batch: id.into(), files: 1, folders: 0, bytes: 12 * MIB as u64, after: None });
    assert_eq!(said, [offer(&id), Post::Stop { batch: BATCH.into(), why: Why::Failed }]);
    assert!(a.names().is_empty());

    let part = |bytes| Some(Part { bytes, check: "0".repeat(64) });
    let mut first = true;
    for (next, part, got) in [
        (2, None, None), (1, part(BLOCK), None), (0, part(5), None), (0, part(0), None),
        (0, None, Some((u64::MAX, 0))), (0, None, Some((1, 9))), (0, None, Some((1, u32::MAX))),
    ] {
        if !std::mem::take(&mut first) {
            id = send();
            assert_eq!(bare.answer().await, offer(&id));
        }
        bare.say(&Post::Take { batch: id.clone(), next, part }).await;
        let mut _stream = None;
        if let Some((bytes, next)) = got {
            _stream = Some(timeout(SOON, bare.session.next_stream()).await.unwrap().unwrap());
            bare.say(&Post::Got { batch: id.clone(), bytes, held: 0, next, alone: false }).await;
        }
        assert_eq!(bare.answer().await, Post::Stop { batch: id.clone(), why: Why::Failed }, "{got:?}");
        let past = a.over(&id).await;
        assert_eq!((past.state, past.why, past.again), (Outcome::Failed, item(Why::Failed), true));
    }
    // It says that everything is there before it can be.
    id = send();
    bare.answer().await;
    bare.say(&Post::Take { batch: id.clone(), next: 0, part: None }).await;
    let stream = timeout(SOON, bare.session.next_stream()).await.unwrap().unwrap();
    bare.say(&Post::Over { batch: id.clone(), done: 1, failed: vec![], same: 0 }).await;
    assert_eq!(bare.answer().await, Post::Stop { batch: id.clone(), why: Why::Failed });
    drop(stream);
    // The checksum of another file: that is no crime, but everything has to come again.
    id = send();
    bare.answer().await;
    bare.say(&Post::Take { batch: id.clone(), next: 0, part: part(BLOCK) }).await;
    let (_, mut stream) = timeout(SOON, bare.session.next_stream()).await.unwrap().unwrap();
    // The taker cannot use it. The giver ends this file early.
    bare.say(&Post::Failed { batch: id.clone(), n: 0, why: Why::Long }).await;
    let (mut all, mut buffer) = (vec![], vec![0; 64 << 10]);
    while let Some(count) = timeout(SOON, stream.raw(&mut buffer)).await.unwrap().unwrap() {
        all.extend_from_slice(&buffer[..count]);
        bare.say(&Post::Got { batch: id.clone(), bytes: all.len() as u64, held: 0, next: 1, alone: false }).await;
    }
    assert!(all.len() < 12 * MIB, "{}", all.len());
    let (mut records, mut rest) = (vec![], &all[..]);
    while let Some((length, more)) = rest.split_first_chunk::<4>() {
        let (record, more) = more.split_at(u32::from_be_bytes(*length) as usize);
        records.push(record);
        rest = more;
    }
    let head: Head = parse(records[1]).unwrap();
    assert_eq!((head.size, head.from), (12 * MIB as u64, 0));
    assert!(parse::<Tail>(records[records.len() - 1]).unwrap().check().is_err());
}

/// The numbers of the contract from the side of the giver.
#[tokio::test(flavor = "multi_thread")]
async fn the_stream_is_the_one_of_the_contract() {
    let world = World::new().await;
    let a = world.pc("giver").await;
    let (link, _account, mut came) = made_up(&world, &a).await;
    world.file("Photos/a.txt", b"abc");
    fs::create_dir_all(world.folder.join("chosen/Photos/Empty")).unwrap();
    let id = a.files.send(&link.id(), vec![Thing::At(world.folder.join("chosen/Photos"))]).unwrap();
    let mut bare = timeout(SOON, came.recv()).await.unwrap().unwrap();
    bare.say(&Post::Welcome { version: VERSION, folders: true, waiting: 0 }).await;
    assert_eq!(bare.hear().await, Post::Offer(Offer { batch: id.clone(), files: 1, folders: 2, bytes: 3, after: None }));
    bare.say(&Post::Take { batch: id.clone(), next: 0, part: None }).await;
    let (kind, mut stream) = timeout(SOON, bare.session.next_stream()).await.unwrap().unwrap();
    assert_eq!(kind, FILES);
    let mut records = vec![];
    while let Ok(record) = stream.next().await {
        records.push(record);
    }
    assert_eq!(records.len(), 7);
    assert_eq!(parse::<Start>(&records[0]).unwrap().batch, id);
    let heads: Vec<Head> = [1, 2, 6].iter().map(|n| parse(&records[*n]).unwrap()).collect();
    assert_eq!((&heads[0].path[..], heads[0].folder), (&["Photos".to_string()][..], true));
    assert_eq!((heads[1].path.join("/"), heads[1].size), ("Photos/a.txt".into(), 3));
    assert_eq!((heads[2].path.join("/"), heads[2].n), ("Photos/Empty".into(), 2));
    assert_eq!((&records[3][..], records[4].len()), (&b"abc"[..], 0));
    assert_eq!(parse::<Tail>(&records[5]).unwrap().check().unwrap(), check(b"abc"));
    bare.say(&Post::Over { batch: id.clone(), done: 1, failed: vec![], same: 0 }).await;
    assert_eq!(a.over(&id).await.state, Outcome::Done);
    // After a while with nothing to do, the caller leaves.
    assert_eq!(timeout(SOON, bare.session.ended()).await.unwrap(), Some(End::Closed));
}

/// The example of the contract, byte for byte, without the first one that says which kind of stream it is.
#[tokio::test(flavor = "multi_thread")]
async fn the_example_of_the_contract_arrives() {
    let example = "0000002c7b226261746368223a223031323334353637383961626364656630313233343536373839616263646566227d0000\
         00277b226e223a302c2270617468223a5b2250686f746f73225d2c22666f6c646572223a747275657d0000003f7b226e223a\
         312c2270617468223a5b2250686f746f73222c22612e747874225d2c2273697a65223a332c2274696d65223a313736363838\
         303030303030307d00000003616263000000000000004c7b22636865636b223a223466386234326332326464333732396235\
         3139626136663638643264613763633562326436303664303564616564356164353132386363303365366336333538227d00\
         00002e7b226e223a322c2270617468223a5b2250686f746f73222c22622e747874225d2c22776879223a22676f6e65227d00\
         00002f7b226e223a332c2270617468223a5b2250686f746f73222c22456d707479225d2c22666f6c646572223a747275657d";
    let nibbles: Vec<_> = example.chars().map(|letter| letter.to_digit(16).unwrap() as u8).collect();
    let bytes: Vec<_> = nibbles.chunks(2).map(|pair| pair[0] << 4 | pair[1]).collect();
    let world = World::new().await;
    let (a, b) = world.both().await;
    let mut bare = a.bare(&b).await;
    assert!(matches!(bare.offer(BATCH, 2, 2, 3).await, Post::Take { next: 0, .. }));
    let mut stream = bare.session.open(FILES).await.unwrap();
    // One after the other, so that every length and every text is cut somewhere.
    for byte in &bytes {
        stream.send(&[*byte]).await.unwrap();
    }
    stream.finish();
    let mut got = 0;
    let over = loop {
        match bare.hear().await {
            Post::Got { bytes, .. } => got = bytes,
            other => break other,
        }
    };
    assert_eq!(got, 350);
    let Post::Over { done: 1, failed, .. } = over else { panic!("{over:?}") };
    assert_eq!((failed.len(), failed[0].n, failed[0].why), (1, 2, Why::Gone));
    assert_eq!(b.names(), ["Photos/", "Photos/Empty/", "Photos/a.txt"]);
}

/// T-T11
#[tokio::test(flavor = "multi_thread")]
async fn a_wish_for_files_gets_no_answer_and_does_no_harm() {
    let world = World::new().await;
    let (a, b) = world.both().await;
    let mut bare = a.bare(&b).await;
    bare.say(&Post::Fetch { stay: true }).await;
    bare.say(&Post::Fetch { stay: false }).await;
    bare.out.send(&frame(&serde_json::json!({"t": "weather", "sun": true}))).await.unwrap();
    // The next answer belongs to the offer.
    assert_eq!(bare.offer(BATCH, 0, 0, 0).await, Post::Take { batch: BATCH.into(), next: 0, part: None });
    bare.pour(BATCH, &[]).await.finish();
    assert_eq!(bare.answer().await, Post::Over { batch: BATCH.into(), done: 0, failed: vec![], same: 0 });
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_says_nothing_or_the_wrong_thing_has_to_leave() {
    let world = World::new().await;
    let (a, b) = world.both().await;
    let mut old = Bare::call(&a.link, &b.link.id()).await;
    old.say(&Post::Hello { version: VERSION + 1, folders: true, reads: false }).await;
    assert_eq!(timeout(SOON, old.session.ended()).await.unwrap(), Some(End::OldVersion));
    let mut rude = Bare::call(&a.link, &b.link.id()).await;
    rude.say(&Post::Fetch { stay: true }).await;
    assert_eq!(timeout(SOON, rude.session.ended()).await.unwrap(), Some(End::Closed));
    // It begins to say something and never ends.
    let mut silent = Bare::call(&a.link, &b.link.id()).await;
    silent.out.send(&[0, 0]).await.unwrap();
    assert_eq!(timeout(SOON, silent.session.ended()).await.unwrap(), Some(End::Closed));
}

#[tokio::test(flavor = "multi_thread")]
async fn it_waits_and_says_why() {
    let world = World::new().await;
    let (a, b) = world.both().await;
    b.open.store(false, SeqCst);
    let first = a.send(&b, &[&world.file("one.txt", b"1")]);
    let second = a.send(&b, &[&world.file("two.txt", b"2"), &world.file("three.txt", b"3")]);
    until("it is off", || a.job(&first).filter(|job| job.why == Some(Wait::Off))).await;
    let jobs = until("both were looked through", || {
        let jobs = a.files.now().jobs;
        jobs.iter().all(|job| job.state == Stage::Waiting).then_some(jobs)
    })
    .await;
    assert_eq!((jobs[0].name.as_deref(), jobs[0].files, jobs[0].size), (Some("one.txt"), 1, 1));
    assert_eq!((&jobs[1].id, jobs[1].why, jobs[1].name.as_deref(), jobs[1].files), (&second, None, None, 2));
    // It comes back by itself, also after a restart.
    let a = world.restart(a).await;
    until("the list is read", || (a.files.now().jobs.len() == 2).then_some(())).await;
    b.open.store(true, SeqCst);
    a.over(&first).await;
    a.over(&second).await;
    assert_eq!(b.names(), ["one.txt", "three.txt", "two.txt"]);
    assert!(a.said("waiting: Off") <= 1);

    // Nobody is there.
    b.link.close().await;
    let third = a.send(&b, &[&world.file("four.txt", b"4")]);
    until("it is away", || a.job(&third).filter(|job| job.why == Some(Wait::Away))).await;
    // The device is removed. That ends it for good.
    a.account.remove(&b.link.id()).await.unwrap();
    let past = a.over(&third).await;
    assert_eq!((past.state, past.why, past.again), (Outcome::Failed, Some(Reason::Batch(Over::Removed)), true));
    assert_eq!(a.files.send(&b.link.id(), vec![]), Err(Refused::Unknown));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_paused_batch_waits_and_goes_on_where_it_was() {
    let world = World::new().await;
    let (a, b) = world.both().await;
    let data = noise(64 * MIB);
    let film = a.send(&b, &[&world.file("film.bin", &data)]);
    let small = a.send(&b, &[&world.file("small.txt", b"small")]);
    b.has(&film, 10 * MIB as u64).await;
    a.files.pause(&film, true);
    // The next one has its turn.
    assert_eq!(a.over(&small).await.state, Outcome::Done);
    let job = a.job(&film).expect("it was over before the pause");
    assert_eq!((job.state, job.why), (Stage::Waiting, Some(Wait::Paused)));
    until("it waits there too", || b.job(&film).filter(|job| job.state == Stage::Waiting)).await;
    let a = world.restart(a).await;
    let job = until("the list is read", || a.job(&film)).await;
    assert!(job.bytes >= 9 * MIB as u64, "it still knows how much is there: {}", job.bytes);
    // Nothing else may wake it.
    a.files.there(None);
    sleep(Duration::from_secs(2)).await;
    assert_eq!(a.job(&film).unwrap().why, Some(Wait::Paused));
    assert!(a.went_on().is_empty());
    a.files.pause(&film, false);
    let past = a.over(&film).await;
    assert_eq!((past.state, past.same), (Outcome::Done, 1));
    assert!(a.went_on().iter().any(|mb| *mb >= 4), "{:?}", a.went_on());
    assert_eq!(b.over(&film).await.same, 1);
    assert!(b.landed().remove("film.bin").unwrap() == data && b.is_tidy());
    // It can be cancelled while it waits.
    let third = a.send(&b, &[&world.file("third.bin", &data)]);
    b.has(&third, 1).await;
    a.files.pause(&third, true);
    if a.job(&third).is_some() {
        a.files.cancel(&third);
        assert_eq!(a.over(&third).await.state, Outcome::Cancelled);
        until("it hears of it", || b.past(&third)).await;
    }
}

/// The only test in which every way looks like a detour.
#[tokio::test(flavor = "multi_thread")]
async fn a_very_large_batch_takes_no_detour_by_itself() {
    let world = World::new().await;
    let (a, b) = world.both().await;
    a.files.far_from(MIB as u64);
    let _detour = Until::now(&nodedesk_link::DETOUR);
    // Little goes any way.
    let small = a.send(&b, &[&world.file("small.bin", &noise(MIB))]);
    assert_eq!(a.over(&small).await.state, Outcome::Done);
    let first = a.send(&b, &[&world.file("first.bin", &noise(2 * MIB))]);
    until("it says why", || a.job(&first).filter(|job| job.why == Some(Wait::Far))).await;
    // It stays so while it tries again.
    let begun = Instant::now();
    while begun.elapsed() < Duration::from_secs(26) {
        assert_eq!(a.job(&first).map(|job| (job.state, job.why)), Some((Stage::Waiting, Some(Wait::Far))));
        sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(b.names(), ["small.bin"]);
    assert!(b.job(&first).is_none(), "nobody there has to know yet");
    a.files.anyway(&first);
    assert_eq!(a.over(&first).await.state, Outcome::Done);
    // The next one has to ask again. A direct way is enough.
    let second = a.send(&b, &[&world.file("second.bin", &noise(3 * MIB))]);
    until("it says why", || a.job(&second).filter(|job| job.why == Some(Wait::Far))).await;
    nodedesk_link::DETOUR.store(false, SeqCst);
    assert_eq!(a.over(&second).await.state, Outcome::Done);
    assert_eq!(b.names(), ["first.bin", "second.bin", "small.bin"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_giver_hears_while_everything_is_read_again() {
    let world = World::new().await;
    let a = world.pc("giver").await;
    let (link, _account, mut came) = made_up(&world, &a).await;
    let id = a.files.send(&link.id(), vec![Thing::At(world.file("a.txt", b"abc"))]).unwrap();
    let mut bare = timeout(SOON, came.recv()).await.unwrap().unwrap();
    bare.say(&Post::Welcome { version: VERSION, folders: true, waiting: 0 }).await;
    assert!(matches!(bare.hear().await, Post::Offer(_)));
    bare.say(&Post::Take { batch: id.clone(), next: 0, part: None }).await;
    let (_, mut stream) = timeout(SOON, bare.session.next_stream()).await.unwrap().unwrap();
    while stream.next().await.is_ok() {}
    bare.say(&Post::Reads { batch: id.clone(), bytes: 2 }).await;
    let job = until("it is read again", || a.job(&id).filter(|job| job.state == Stage::Reading)).await;
    assert_eq!((job.bytes, job.size), (2, 3));
    // More than there are files is not true.
    bare.say(&Post::Over { batch: id.clone(), done: 1, failed: vec![], same: 7 }).await;
    let past = a.over(&id).await;
    assert_eq!((past.state, past.same), (Outcome::Done, 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_taker_reads_again_only_for_a_giver_that_waits() {
    let world = World::new().await;
    let (a, b) = world.both().await;
    for (batch, reads) in [("11111111111111111111111111111111", true), ("22222222222222222222222222222222", false)] {
        let mut bare = Bare::call(&a.link, &b.link.id()).await;
        bare.say(&Post::Hello { version: VERSION, folders: true, reads }).await;
        assert!(matches!(bare.hear().await, Post::Welcome { .. }));
        assert!(matches!(bare.offer(batch, 1, 0, 3).await, Post::Take { .. }));
        let records = [frame(&head(0, &["a.txt"], 3)), piece(b"abc"), tail(b"abc")];
        let mut stream = bare.pour(batch, &records).await;
        stream.finish();
        let mut answer = bare.answer().await;
        if reads {
            assert_eq!(answer, Post::Reads { batch: batch.into(), bytes: 3 });
            answer = bare.answer().await;
        }
        let same = u32::from(reads);
        assert_eq!(answer, Post::Over { batch: batch.into(), done: 1, failed: vec![], same });
        assert_eq!(b.over(batch).await.same, same);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_older_pc_is_named() {
    let world = World::new().await;
    let a = world.pc("giver").await;
    let (link, _account, mut came) = made_up(&world, &a).await;
    let id = a.files.send(&link.id(), vec![Thing::At(world.file("a.txt", b"abc"))]).unwrap();
    let bare = timeout(SOON, came.recv()).await.unwrap().unwrap();
    bare.session.end(End::OldVersion);
    until("it is older", || a.job(&id).filter(|job| job.why == Some(Wait::Older))).await;
    assert_eq!(a.files.now().older, [link.id()]);
    // It was updated.
    a.files.there(Some(&link.id()));
    let mut bare = timeout(SOON, came.recv()).await.unwrap().unwrap();
    bare.say(&Post::Welcome { version: VERSION, folders: true, waiting: 0 }).await;
    assert!(matches!(bare.hear().await, Post::Offer(_)));
    assert!(a.files.now().older.is_empty());
}

/// Up to 2.4.0 a phone turned everybody away. Files wait there until it has a newer version.
#[tokio::test(flavor = "multi_thread")]
async fn files_wait_for_an_older_phone_until_it_was_updated() {
    let world = World::new().await;
    let a = world.pc("giver").await;
    let link = Link::open(&new_key(), world.net.clone()).await.unwrap();
    let data = world.folder.join("phone");
    fs::create_dir_all(&data).unwrap();
    let account = world.google.sign_in(&data, World::me("phone", link.id(), "android"), ANN).await;
    a.account.refresh();
    until("the phone is known", || a.account.knows(&link.id()).then_some(())).await;
    let door = link.clone();
    let shut = tokio::spawn(async move { while door.accept().await.is_some() {} });
    let id = a.files.send(&link.id(), vec![Thing::At(world.file("a.txt", b"abc"))]).unwrap();
    let job = until("it is older", || a.job(&id).filter(|job| job.why == Some(Wait::Older))).await;
    assert!(job.with.phone);
    assert_eq!(a.files.now().older, [link.id()]);
    shut.abort();
    let downloads = world.folder.join("phone downloads");
    fs::create_dir_all(&downloads).unwrap();
    let phone = Files::start(link.clone(), account, &data, Arc::new(Shelf::at(&downloads)), |_| {});
    let (door, taker) = (link.clone(), phone.clone());
    tokio::spawn(async move {
        while let Some(arrival) = door.accept().await {
            let (session, out, inn) = arrival.knock().await.unwrap().welcome().await.unwrap();
            taker.came(session, out, inn);
        }
    });
    a.files.there(Some(&link.id()));
    assert_eq!(a.over(&id).await.state, Outcome::Done);
    assert_eq!(fs::read(downloads.join("a.txt")).unwrap(), b"abc");
    assert!(a.files.now().older.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn not_everything_is_taken_into_the_list() {
    let world = World::new().await;
    let a = world.pc("giver").await;
    let glasses = Link::open(&new_key(), world.net.clone()).await.unwrap();
    let data = world.folder.join("glasses");
    fs::create_dir_all(&data).unwrap();
    let _account = world.google.sign_in(&data, World::me("glasses", glasses.id(), "glasses"), ANN).await;
    a.account.refresh();
    until("the glasses are known", || a.account.knows(&glasses.id()).then_some(())).await;
    assert_eq!(a.files.send(&glasses.id(), vec![]), Err(Refused::Unknown));
    assert_eq!(a.files.send("nobody", vec![]), Err(Refused::Unknown));
    let (link, _made_up, _came) = made_up(&world, &a).await;
    link.close().await;
    let path = world.file("a.txt", b"abc");
    let many = (0..=100_000).map(|_| Thing::At(path.clone())).collect();
    assert_eq!(a.files.send(&link.id(), many), Err(Refused::Many));
    for _ in 0..50 {
        a.files.send(&link.id(), vec![Thing::At(path.clone())]).unwrap();
    }
    assert_eq!(a.files.send(&link.id(), vec![Thing::At(path)]), Err(Refused::Busy));
    // Otherwise some lists would be written after the folder of this test was deleted.
    until("all were looked through", || a.files.now().jobs.iter().all(|job| job.state != Stage::Looking).then_some(())).await;
}

/// What Android has opened for the app is gone when the app is closed.
#[tokio::test(flavor = "multi_thread")]
async fn open_files_arrive_but_do_not_survive_a_restart() {
    let world = World::new().await;
    let (a, b) = world.both().await;
    let path = world.file("real name.bin", &noise(3 * MIB));
    let open = || vec![Thing::Open { name: "holiday.jpg".into(), size: 3 * MIB as u64, file: File::open(&path).unwrap() }];
    let id = a.files.send(&b.link.id(), open()).unwrap();
    assert_eq!(a.over(&id).await.name.as_deref(), Some("holiday.jpg"));
    b.over(&id).await;
    assert!(b.landed()["holiday.jpg"] == noise(3 * MIB));
    b.open.store(false, SeqCst);
    // Otherwise it would still go through the connection of the first one.
    b.cut();
    let id = a.files.send(&b.link.id(), open()).unwrap();
    until("it waits", || a.job(&id).filter(|job| job.state == Stage::Waiting)).await;
    let a = world.restart(a).await;
    let past = a.over(&id).await;
    assert_eq!((past.why, past.again), (Some(Reason::Batch(Over::Closed)), false));
}

/// Nothing goes from one account to another, and nothing of a removed device stays.
#[tokio::test(flavor = "multi_thread")]
async fn signing_out_and_removing_leave_nothing() {
    let world = World::new().await;
    let (a, b) = world.both().await;
    let path = world.file("film.bin", &noise(64 * MIB));
    let id = a.send(&b, &[&path]);
    b.has(&id, 6 * MIB as u64).await;
    // As the host does it.
    b.account.remove(&a.link.id()).await.unwrap();
    until("nothing of it is left", || (b.is_tidy() && b.files.now().jobs.is_empty()).then_some(())).await;

    // Another two, because the giver is out of the account now.
    let (a, c) = (world.pc("second").await, world.pc("third").await);
    for (one, other) in [(&a, &c), (&c, &a)] {
        one.account.refresh();
        until("they know each other", || one.account.knows(&other.link.id()).then_some(())).await;
    }
    let small = a.send(&c, &[&world.file("small.txt", b"abc")]);
    a.over(&small).await;
    let id = a.send(&c, &[&path]);
    c.has(&id, 6 * MIB as u64).await;
    c.account.sign_out();
    until("the taker forgot everything", || (c.is_tidy() && c.files.now() == Default::default()).then_some(())).await;
    a.account.sign_out();
    until("the giver forgot everything", || (a.files.now().jobs.is_empty() && a.files.now().past.is_empty()).then_some(())).await;
    assert_eq!(c.names(), ["small.txt"]);
    let lists = || fs::read_dir(a.home.join("data/files")).unwrap().flatten();
    until("no plan is left", || (!lists().any(|file| file.path().extension().is_some_and(|kind| kind == "list"))).then_some(())).await;
    // The same person comes back and finds an empty list.
    a.account.sign_in(async { Ok(()) });
    until("signed in", || (a.account.status().state == State::In).then_some(())).await;
    assert!(a.files.now().past.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_goodbye_is_quick() {
    let world = World::new().await;
    let (a, b) = world.both().await;
    let id = a.send(&b, &[&world.file("film.bin", &noise(64 * MIB))]);
    b.has(&id, 6 * MIB as u64).await;
    for pc in [&b, &a] {
        let begun = Instant::now();
        pc.files.stop().await;
        println!("{} left after {:?}", pc.name, begun.elapsed());
        assert!(begun.elapsed() < Duration::from_secs(10));
    }
    // Nobody is let in any more.
    match a.link.post(&b.link.id()).await {
        Ok((session, mut out, _inn)) => {
            out.send(&frame(&Post::Hello { version: VERSION, folders: true, reads: false })).await.ok();
            assert_eq!(timeout(SOON, session.ended()).await.unwrap(), Some(End::Closing));
        }
        Err(PostError::Other(_)) => {}
        Err(PostError::Older | PostError::Shut) => panic!(),
    }
}

/// The giver is back, and this PC still looks at its notes.
#[tokio::test(flavor = "multi_thread")]
async fn cancelling_counts_while_the_giver_comes_back() {
    let world = World::new().await;
    let (a, b) = world.both().await;
    let id = a.send(&b, &[&world.file("film.bin", &noise(64 * MIB))]);
    b.has(&id, 6 * MIB as u64).await;
    b.open.store(false, SeqCst);
    b.cut();
    until("it waits", || a.job(&id).filter(|job| job.why == Some(Wait::Off))).await;
    until("it waits there too", || b.job(&id).filter(|job| job.state == Stage::Waiting)).await;
    let asked = b.shelf.asked.load(SeqCst);
    let stuck = Until::now(&b.shelf.stuck);
    b.open.store(true, SeqCst);
    a.files.there(None);
    until("the notes are open", || (b.shelf.asked.load(SeqCst) > asked).then_some(())).await;
    b.files.cancel(&id);
    drop(stuck);
    let past = a.over(&id).await;
    assert_eq!((past.state, past.why), (Outcome::Cancelled, item(Why::Cancelled)));
    until("nothing is left", || b.is_tidy().then_some(())).await;
    assert!(b.names().is_empty() && b.files.now().jobs.is_empty());
    let past = b.files.now().past;
    assert_eq!((past.len(), past[0].state, past[0].why), (1, Outcome::Cancelled, None));
}

/// The person cancels in the moment in which the connection breaks.
#[tokio::test(flavor = "multi_thread")]
async fn cancelling_counts_while_the_connection_breaks() {
    let world = World::new().await;
    let (a, b) = world.both().await;
    let path = world.file("film.bin", &noise(24 * MIB));
    for n in 0..12 {
        let id = a.send(&b, &[&path]);
        b.has(&id, MIB as u64).await;
        b.cut();
        sleep(Duration::from_millis(n)).await;
        b.files.cancel(&id);
        until("it is over", || a.past(&id)).await;
        assert_eq!(a.past(&id).unwrap().state, Outcome::Cancelled, "{n}");
        assert!(b.files.now().jobs.is_empty());
        until("nothing is left", || b.is_tidy().then_some(())).await;
    }
    assert!(b.names().is_empty(), "{:?}", b.names());
}

/// The other PC may have begun with this list, so its numbers must not change.
#[tokio::test(flavor = "multi_thread")]
async fn a_list_that_was_saved_in_the_last_moment_before_a_crash_counts() {
    let world = World::new().await;
    let (a, b) = world.both().await;
    b.open.store(false, SeqCst);
    world.file("Work/1.txt", b"1");
    world.file("Work/2.txt", b"2");
    let work = world.folder.join("chosen/Work");
    let id = a.send(&b, &[&work]);
    until("it waits", || a.job(&id).filter(|job| job.why == Some(Wait::Off))).await;
    a.files.stop().await;
    a.link.close().await;
    // The app ended before it could note that the list is there.
    let file = a.home.join("data/files/out.json");
    let mut out: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(out["orders"][0]["listed"], true);
    out["orders"][0]["listed"] = false.into();
    out["orders"][0]["paths"] = serde_json::json!([work.to_str().unwrap()]);
    fs::write(&file, out.to_string()).unwrap();
    world.file("Work/0.txt", b"0");
    let a = world.start(a.name, a.key).await;
    b.open.store(true, SeqCst);
    assert_eq!(a.over(&id).await.files, 2);
    b.over(&id).await;
    assert_eq!(b.names(), ["Work/", "Work/1.txt", "Work/2.txt"]);
}

/// Otherwise nobody else gets an answer, and the screen of this PC stands still.
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_that_does_not_answer_holds_up_nobody_at_the_door() {
    let world = World::new().await;
    let (a, b) = world.both().await;
    let lost = Until::now(&b.shelf.lost);
    let mut guests = vec![];
    for n in 1..=2 {
        let mut guest = Bare::call(&a.link, &b.link.id()).await;
        guest.say(&Post::Hello { version: VERSION, folders: true, reads: false }).await;
        until("it was let in", || (b.came.lock().unwrap().len() == n).then_some(())).await;
        guests.push(guest);
    }
    drop(lost);
    for guest in &mut guests {
        assert!(matches!(guest.hear().await, Post::Welcome { .. }));
    }
}

/// Everybody has the same names, and the one who gets it all sends something back.
#[tokio::test(flavor = "multi_thread")]
async fn three_bring_the_same_names_at_the_same_time() {
    let world = World::new().await;
    let b = world.pc("taker").await;
    let givers = [world.pc("one").await, world.pc("two").await, world.pc("three").await];
    for a in &givers {
        for (one, other) in [(a, &b), (&b, a)] {
            one.account.refresh();
            until("the devices know each other", || one.account.knows(&other.link.id()).then_some(())).await;
        }
    }
    let film = |n: usize| noise(9 * MIB + n);
    let mut batches = vec![];
    for (n, a) in givers.iter().enumerate() {
        for m in 0..40 {
            world.file(&format!("{n}/Photos/{m}.txt"), format!("{n} {m}").as_bytes());
        }
        let film = world.file(&format!("{n}/film.bin"), &film(n));
        let photos = world.folder.join(format!("chosen/{n}/Photos"));
        batches.push((a, a.send(&b, &[&photos, &film])));
        batches.push((a, a.send(&b, &[&film])));
        batches.push((&b, b.send(a, &[&film])));
    }
    for (pc, id) in &batches {
        let past = pc.over(id).await;
        assert_eq!((past.state, past.failed), (Outcome::Done, 0));
    }
    until("nothing is left", || b.is_tidy().then_some(())).await;
    let landed = b.landed();
    assert_eq!(landed.len(), 6 + 3 + 3 * 40);
    let mut films: Vec<_> = landed.iter().filter(|(name, _)| name.starts_with("film")).map(|(_, data)| data.len()).collect();
    films.sort();
    assert_eq!(films, [0, 0, 1, 1, 2, 2].map(|n| 9 * MIB + n));
    assert!((landed.iter().filter(|(name, _)| name.starts_with("film"))).all(|(_, data)| *data == film(data.len() - 9 * MIB)));
    // Nobody's photos are among those of somebody else.
    let mut from = vec![];
    for folder in ["Photos", "Photos (2)", "Photos (3)"] {
        let first = String::from_utf8(landed[&format!("{folder}/0.txt")].clone()).unwrap();
        let n = first.split(' ').next().unwrap().to_string();
        for m in 0..40 {
            assert_eq!(landed[&format!("{folder}/{m}.txt")], format!("{n} {m}").as_bytes());
        }
        from.push(n);
    }
    from.sort();
    assert_eq!(from, ["0", "1", "2"]);
    for a in &givers {
        until("it came back", || (a.names() == ["film.bin"] && a.files.now().jobs.is_empty()).then_some(())).await;
    }
}

/// Nobody has to do anything, and what is here already does not come again.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn it_goes_on_by_itself_when_another_program_lets_go_of_the_notes() {
    use std::os::windows::fs::OpenOptionsExt;
    let world = World::new().await;
    let (a, b) = world.both().await;
    let film = noise(24 * MIB);
    let id = a.send(&b, &[&world.file("film.bin", &film)]);
    b.has(&id, 9 * MIB as u64).await;
    b.open.store(false, SeqCst);
    b.cut();
    until("it waits", || a.job(&id).filter(|job| job.why == Some(Wait::Off))).await;
    let notes = fs::read_dir(b.home.join("data/files")).unwrap().flatten().map(|entry| entry.path());
    let notes = notes.into_iter().find(|path| path.extension().is_some_and(|kind| kind == "log")).unwrap();
    // The other side may still write its last line.
    let held = until("we have the notes", || File::options().read(true).share_mode(0).open(&notes).ok()).await;
    b.open.store(true, SeqCst);
    a.files.there(None);
    until("it could not look", || (b.said("another program holds the notes") > 0).then_some(())).await;
    assert!(a.past(&id).is_none() && b.names().iter().all(|name| name != "film.bin"));
    drop(held);
    assert_eq!(a.over(&id).await.state, Outcome::Done);
    b.over(&id).await;
    assert_eq!(b.landed()["film.bin"], film);
    assert!(a.went_on().iter().any(|there| *there >= 4), "{:?}", a.went_on());
}
