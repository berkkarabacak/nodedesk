//! The half of the crate that works with the disk: what a giver reads, and where things land at the taker. Everything
//! happens in folders of the test. The real Downloads folder is never touched.

use nodedesk_files::basket::{Basket, Landed};
use nodedesk_files::check::Check;
use nodedesk_files::names::{place, LONGEST_FILE};
use nodedesk_files::nest::{Nest, Reply};
use nodedesk_files::read::Body;
use nodedesk_files::walk::{walk, Counts, Plan};
use nodedesk_files::{Past, Place, Thing};
use nodedesk_wire::post::{Head, Miss, Offer, Why, BLOCK, MAX_ITEMS, MAX_MISSES, MAX_PART, MAX_PARTS, MAX_PIECE};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

const MIB: u64 = 1 << 20;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const UNFINISHED: &str = "NodeDesk unfinished";

/// Two folders of its own: Downloads, and the data of NodeDesk.
struct Pc {
    folder: PathBuf,
    place: Arc<Pretended>,
}

struct Pretended {
    downloads: PathBuf,
    free: AtomicU64,
    asked: AtomicU64,
}

impl Place for Pretended {
    fn downloads(&self) -> Option<PathBuf> {
        Some(self.downloads.clone())
    }
    fn free(&self, _: &Path) -> Option<u64> {
        self.asked.fetch_add(1, SeqCst);
        Some(self.free.load(SeqCst))
    }
    fn hide(&self, folder: &Path) {
        assert!(folder.starts_with(&self.downloads));
    }
    fn busy(&self, _: bool) {}
    fn alone(&self) -> bool {
        false
    }
    fn changed(&self) {}
    fn over(&self, _: &Past) {}
}

impl Pc {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("nodedesk-disk-{}-{name}", std::process::id()));
        fs::remove_dir_all(&folder).ok();
        let downloads = folder.join("Downloads");
        fs::create_dir_all(&downloads).unwrap();
        let place = Pretended { downloads, free: AtomicU64::new(1 << 40), asked: AtomicU64::new(0) };
        Self { folder, place: Arc::new(place) }
    }

    fn nest(&self) -> Nest {
        Nest::open(&self.folder.join("data"), self.place.clone())
    }

    fn free(&self, mib: u64) {
        self.place.free.store(mib * MIB, SeqCst);
    }

    fn at(&self, path: &str) -> PathBuf {
        self.place.downloads.join(path)
    }

    /// Everything in Downloads: a folder has no content.
    fn all(&self) -> BTreeMap<String, Option<Vec<u8>>> {
        all(&self.place.downloads)
    }

    fn names(&self) -> Vec<String> {
        self.all().into_keys().collect()
    }

    fn notes(&self) -> Vec<PathBuf> {
        let files = fs::read_dir(self.folder.join("data/files")).unwrap().map(|entry| entry.unwrap().path());
        files.filter(|path| path.extension().is_some_and(|end| end == "log")).collect()
    }

    fn parts(&self) -> Vec<PathBuf> {
        let entries = fs::read_dir(self.at(UNFINISHED)).into_iter().flatten();
        entries.map(|entry| entry.unwrap().path()).collect()
    }
}

impl Drop for Pc {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.folder).ok();
    }
}

fn all(folder: &Path) -> BTreeMap<String, Option<Vec<u8>>> {
    let mut found = BTreeMap::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(next) = folders.pop() {
        for entry in fs::read_dir(next).unwrap().map(Result::unwrap) {
            let name = entry.path().strip_prefix(folder).unwrap().to_str().unwrap().replace('\\', "/");
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                folders.push(entry.path());
            }
            found.insert(name, kind.is_file().then(|| fs::read(entry.path()).unwrap()));
        }
    }
    found
}

/// The number of a batch.
fn batch(n: u32) -> String {
    format!("{n:032x}")
}

/// An item as a giver has it: a folder has no content.
type Sent = (Vec<String>, Option<Vec<u8>>);

fn folder(path: &str) -> Sent {
    (path.split('/').map(String::from).collect(), None)
}

fn file(path: &str, data: impl Into<Vec<u8>>) -> Sent {
    (path.split('/').map(String::from).collect(), Some(data.into()))
}

fn offer(n: u32, items: &[Sent]) -> Offer {
    let folders = items.iter().filter(|(_, data)| data.is_none()).count() as u32;
    let bytes = items.iter().filter_map(|(_, data)| data.as_ref()).map(|data| data.len() as u64).sum();
    Offer { batch: batch(n), files: items.len() as u32 - folders, folders, bytes, after: None }
}

fn head(n: u32, (path, data): &Sent) -> Head {
    let size = data.as_ref().map_or(0, |data| data.len() as u64);
    Head { n, path: path.clone(), folder: data.is_none(), size, ..Head::default() }
}

fn check(data: &[u8]) -> String {
    let mut check = Check::new();
    check.add(data);
    check.end()
}

/// One item, as an honest giver sends it. Goes on where the taker wants it.
fn give(basket: &mut Basket, n: u32, item: &Sent) -> Result<(), Why> {
    let mut head = head(n, item);
    let Some(data) = &item.1 else { return basket.folder(&head) };
    if let (next, Some(part)) = basket.next() {
        assert_eq!(next, n);
        assert_eq!(part.check, check(&data[..part.bytes as usize]), "the taker has something else");
        head.from = part.bytes;
    }
    let from = head.from as usize;
    basket.file(&head)?;
    for piece in data[from..].chunks(MAX_PIECE) {
        basket.write(piece)?;
    }
    basket.end(&check(data))
}

/// Everything from the next item on.
fn give_all(basket: &mut Basket, items: &[Sent]) -> Vec<Result<(), Why>> {
    let first = basket.next().0;
    (first..).zip(&items[first as usize..]).map(|(n, item)| give(basket, n, item)).collect()
}

fn deliver(nest: &Nest, n: u32, items: &[Sent]) -> Landed {
    let mut basket = nest.basket("a", &offer(n, items)).unwrap();
    for (n, result) in give_all(&mut basket, items).into_iter().enumerate() {
        assert_eq!(result, Ok(()), "item {n}");
    }
    basket.over()
}

fn junction(at: &Path, to: &Path) {
    let [at, to] = [at, to].map(|path| path.to_str().unwrap().replace('/', "\\"));
    run("cmd", &["/c", "mklink", "/J", &at, &to]);
}

fn run(program: &str, words: &[&str]) {
    let mut command = std::process::Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // no window
    let out = command.args(words).output().unwrap();
    assert!(out.status.success(), "{words:?}: {}", String::from_utf8_lossy(&out.stdout));
}

struct Random(u64);

impl Random {
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % end as u64) as usize
    }
}

/// Every line of the table in section "Names and folders" of docs/one-app.md.
const BAD: &[&str] = &[
    "..", ".", "", " ", "...", ". . .", "a/b", "a\\b", "../../x", "..\\..\\x", "/", "\\", "C:", "C:x", "D:\\x", "C:\\Windows\\x",
    "\\\\server\\share\\x", "\\\\?\\C:\\x", "\\\\.\\PhysicalDrive0", "x.txt:hidden", "x::$DATA", "x::$INDEX_ALLOCATION",
    "CON", "nul.txt", "COM1", "LPT¹", "con .txt", "CONIN$", "AUX.tar.gz", "name.", "name ", "name. .", "a\0b", "a\r\nb", "\u{7f}",
    "photo\u{202e}gpj.exe", "\u{feff}", "PROGRA~1", "NODEDE~1", "A.txt", "a.txt", "desktop.ini", "autorun.inf",
    "NodeDesk unfinished", "nodedesk UNFINISHED.", "<>:\"|?*", "%TEMP%", "~", "$RECYCLE.BIN", "👨‍👩‍👧", "漢字",
];

#[test]
fn no_name_leaves_the_folder() {
    let pc = Pc::new("bad");
    let mut items = vec![];
    for name in BAD {
        items.push((vec![name.to_string()], Some(format!("top {name}").into_bytes())));
        items.push((vec![name.to_string()], None));
        items.push((vec![name.to_string(), name.to_string()], None));
        let deep = vec![name.to_string(); 3];
        items.push((deep, Some(format!("deep {name}").into_bytes())));
    }
    let landed = deliver(&pc.nest(), 1, &items);
    assert_eq!((landed.done, landed.failed.len(), landed.paths.len()), (2 * BAD.len() as u32, 0, 2 * BAD.len()));
    // Nothing beside Downloads, and every content is there once.
    let mut beside: Vec<_> = fs::read_dir(&pc.folder).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    beside.sort();
    assert_eq!(beside, ["Downloads", "data"]);
    let mut found: Vec<_> = pc.all().into_values().flatten().collect();
    let mut sent: Vec<_> = items.iter().filter_map(|(_, data)| data.clone()).collect();
    found.sort();
    sent.sort();
    assert_eq!(found, sent);
    for path in landed.paths {
        assert!(path.exists() && path.parent() == Some(&pc.place.downloads), "{path:?}");
    }
}

#[test]
fn made_up_names_always_stay_directly_in_their_folder() {
    let pieces: Vec<&str> = BAD.iter().copied().chain(["/", "\\", ":", ".", "..", " ", "\0", "CON", "x", "\u{202e}", "ä"]).collect();
    let mut random = Random(0x5eed);
    let mut name = |most: usize| (0..random.below(most) + 1).map(|_| pieces[random.below(pieces.len())]).collect::<String>();
    let target = Path::new("C:\\Users\\x\\Downloads");
    for n in 0..100_000 {
        let name = name(6);
        for is_folder in [false, true] {
            let place = place(target, &name, n % 3, is_folder).unwrap();
            let rest: Vec<_> = place.strip_prefix(target).unwrap().components().collect();
            assert!(matches!(rest[..], [Component::Normal(_)]), "{name:?} became {place:?}");
            let rest = place.file_name().unwrap().to_str().unwrap();
            assert!(!rest.contains([':', '\0', '\u{202e}']) && !rest.ends_with(['.', ' ']), "{name:?} became {place:?}");
        }
    }
    // Some of them are really written.
    let pc = Pc::new("random");
    let mut items = vec![];
    for n in 0..500 {
        let outer = name(4);
        items.push((vec![outer.clone()], None));
        items.push((vec![outer, name(4)], Some(format!("{n}").into_bytes())));
    }
    let landed = deliver(&pc.nest(), 1, &items);
    assert_eq!((landed.done, landed.failed.len()), (500, 0));
    let real = pc.place.downloads.canonicalize().unwrap();
    let mut contents = vec![];
    for (name, data) in pc.all() {
        assert!(pc.at(&name).canonicalize().unwrap().starts_with(&real), "{name}");
        contents.extend(data);
    }
    contents.sort_by_key(|data| String::from_utf8_lossy(data).parse::<u32>().unwrap());
    assert_eq!(contents, (0..500).map(|n| format!("{n}").into_bytes()).collect::<Vec<_>>());
}

#[test]
fn two_names_that_become_equal_stay_two() {
    let pc = Pc::new("equal");
    let landed = deliver(&pc.nest(), 1, &[
        file("A.txt", "1"), file("a.txt", "2"), folder("x:y"), file("x:y/1", "in the first"), folder("x_y"),
        file("x_y/1", "in the second"), folder("x:y/z"), file("x:y/z/deep", "first"), folder("x_y/Z"), file("x_y/Z/deep", "second"),
        // As a file and as a folder.
        file("both", "file"), folder("both"), file("both/in", "it"),
    ]);
    assert_eq!(landed.failed, []);
    let expected = [
        ("A.txt", Some("1")), ("a (2).txt", Some("2")), ("both", Some("file")), ("both (2)", None), ("both (2)/in", Some("it")),
        ("x_y", None), ("x_y (2)", None), ("x_y (2)/1", Some("in the second")), ("x_y (2)/Z", None),
        ("x_y (2)/Z/deep", Some("second")), ("x_y/1", Some("in the first")), ("x_y/z", None), ("x_y/z/deep", Some("first")),
    ];
    assert_eq!(pc.all(), expected.map(|(name, data)| (name.into(), data.map(|data| data.as_bytes().to_vec()))).into());
}

#[test]
fn what_the_person_has_stays_alone() {
    let pc = Pc::new("person");
    fs::create_dir(pc.at("Photos")).unwrap();
    fs::write(pc.at("Photos/mine.txt"), "mine").unwrap();
    fs::write(pc.at("a.txt"), "mine").unwrap();
    // This one is called like ours, but it is not.
    fs::create_dir(pc.at(UNFINISHED)).unwrap();
    fs::write(pc.at(UNFINISHED).join("diary.txt"), "mine").unwrap();
    let nest = pc.nest();
    let landed = deliver(&nest, 1, &[file("a.txt", "new"), folder("Photos"), file("Photos/mine.txt", "new")]);
    assert_eq!(landed.paths, [pc.at("Photos (2)"), pc.at("a (2).txt")]);
    nest.sweep(SystemTime::now() + 30 * DAY);
    nest.forget(None);
    assert_eq!(pc.names(), [
        "NodeDesk unfinished", "NodeDesk unfinished/diary.txt", "Photos", "Photos (2)", "Photos (2)/mine.txt", "Photos/mine.txt",
        "a (2).txt", "a.txt",
    ]);
    assert_eq!(fs::read(pc.at("Photos/mine.txt")).unwrap(), b"mine");
}

#[cfg(windows)]
#[test]
fn nothing_goes_through_a_link_that_took_the_place_of_a_folder() {
    let pc = Pc::new("junction");
    let trap = pc.folder.join("trap");
    fs::create_dir_all(trap.join("b/c")).unwrap();
    let nest = pc.nest();
    let items =
        [folder("a"), folder("a/b"), folder("a/b/c"), file("a/b/c/1", "1"), file("a/b/c/2", "2"), file("a/b/c/3", "3"), folder("a/b/c/d")];
    let mut basket = nest.basket("a", &offer(1, &items)).unwrap();
    let mut step = |n: usize| assert_eq!(give(&mut basket, n as u32, &items[n]), Ok(()));
    (0..4).for_each(&mut step);
    // Directly around the file.
    fs::rename(pc.at("a/b/c"), pc.at("a/b/away")).unwrap();
    junction(&pc.at("a/b/c"), &trap.join("b/c"));
    step(4);
    // Two levels above it, and it looks the same behind the link.
    fs::rename(pc.at("a"), pc.at("away")).unwrap();
    junction(&pc.at("a"), &trap);
    step(5);
    step(6);
    assert_eq!(all(&trap).into_keys().collect::<Vec<_>>(), ["b", "b/c"]);
    assert_eq!(fs::read(pc.at("away/b/c (2)/2")).unwrap(), b"2");
    assert_eq!(fs::read(pc.at("a (2)/b/c (2)/3")).unwrap(), b"3");
    assert!(pc.at("a (2)/b/c (2)/d").is_dir());
    assert_eq!(basket.over().failed, []);

    // The link comes while the file is on its way.
    let items = [folder("e"), file("e/1", "1")];
    let mut basket = nest.basket("a", &offer(2, &items)).unwrap();
    give(&mut basket, 0, &items[0]).unwrap();
    basket.file(&head(1, &items[1])).unwrap();
    basket.write(b"1").unwrap();
    fs::remove_dir(pc.at("e")).unwrap();
    junction(&pc.at("e"), &trap);
    basket.end(&check(b"1")).unwrap();
    assert_eq!(fs::read(pc.at("e (2)/1")).unwrap(), b"1");

    // The folder for unfinished files is a link, too.
    drop(basket);
    nest.forget(None);
    junction(&pc.at(UNFINISHED), &trap);
    deliver(&nest, 3, &[file("f", "1")]);
    assert_eq!(all(&trap).into_keys().collect::<Vec<_>>(), ["b", "b/c"]);
    for link in ["a", "e", UNFINISHED, "away/b/c"] {
        // Only the link, before the folder of the test is deleted.
        fs::remove_dir(pc.at(link)).ok();
    }
}

#[test]
fn a_folder_that_was_deleted_is_made_again() {
    let pc = Pc::new("deleted");
    let items = [folder("a"), folder("a/b"), file("a/b/1", "1"), file("a/b/2", "2")];
    let nest = pc.nest();
    let mut basket = nest.basket("a", &offer(1, &items)).unwrap();
    (0..3).for_each(|n| give(&mut basket, n, &items[n as usize]).unwrap());
    fs::remove_dir_all(pc.at("a")).unwrap();
    give(&mut basket, 3, &items[3]).unwrap();
    assert_eq!(basket.over().paths, [pc.at("a")]);
    assert_eq!(pc.names(), ["a", "a/b", "a/b/2"]);
}

#[cfg(windows)]
#[test]
fn a_path_that_is_too_long_fails_alone() {
    let pc = Pc::new("long");
    let around = pc.place.downloads.to_str().unwrap().encode_utf16().count() + 1;
    let outer = "d".repeat(120);
    let room = LONGEST_FILE - around - outer.len() - 1;
    assert!((20..180).contains(&room), "the folder for trial files has a strange length: {around}");
    let fits = "f".repeat(room);
    let mut items = vec![folder(&outer), file(&format!("{outer}/{fits}"), "1"), file(&format!("{outer}/{fits}x"), "2")];
    items.push(folder(&format!("{outer}/{fits}")));
    items.push(file(&format!("{outer}/{fits}/in"), "3"));
    items.extend((0..5).map(|n| file(&format!("{outer}/{n}"), "4")));
    let nest = pc.nest();
    let mut basket = nest.basket("a", &offer(1, &items)).unwrap();
    let results = give_all(&mut basket, &items);
    let long = |n| (2..5).contains(&n);
    assert_eq!(results, (0..10).map(|n| if long(n) { Err(Why::Long) } else { Ok(()) }).collect::<Vec<_>>());
    let landed = basket.over();
    assert_eq!((landed.done, landed.first), (6, Some(format!("{fits}x"))));
    assert_eq!(landed.failed, [2, 3, 4].map(|n| Miss { n, why: Why::Long }));
    assert_eq!(fs::read(pc.at(&outer).join(fits)).unwrap(), b"1");
}

/// The notes can be shorter than what is on the disk, after a power cut at any moment.
#[test]
fn notes_that_were_cut_off_never_claim_more_than_there_is() {
    let pc = Pc::new("cut");
    let large: Vec<u8> = (0..2 * BLOCK as usize + 1000).map(|n| (n % 253) as u8).collect();
    let mut items = vec![folder("a"), file("a/1", "one"), folder("a/b"), file("a/b/2", "two"), file("large", large), file("3", "three")];
    let mut random = Random(0xc07);
    let (mut parts, mut anew) = (0, 0);
    for round in 0..200 {
        // Another content each time, so that nothing can come from the round before.
        items[4].1.as_mut().unwrap()[0] = round as u8;
        let mut basket = pc.nest().basket("a", &offer(round, &items)).unwrap();
        for n in 0..4 {
            give(&mut basket, n, &items[n as usize]).unwrap();
        }
        basket.file(&head(4, &items[4])).unwrap();
        let data = items[4].1.as_ref().unwrap();
        let (first, second) = data[..data.len() - 1].split_at(BLOCK as usize);
        first.chunks(MAX_PIECE).for_each(|piece| basket.write(piece).unwrap());
        drop(basket);
        // A second line about the same file.
        let mut basket = pc.nest().basket("a", &offer(round, &items)).unwrap();
        basket.file(&Head { from: BLOCK, ..head(4, &items[4]) }).unwrap();
        second.chunks(MAX_PIECE).for_each(|piece| basket.write(piece).unwrap());
        drop(basket);
        let log = pc.notes().pop().unwrap();
        let length = fs::metadata(&log).unwrap().len();
        // Half of them in the end, where the lines about the large file are.
        let least = if round % 2 == 0 { 0 } else { length as usize - 250 };
        let end = least + random.below(length as usize + 1 - least);
        File::options().write(true).open(&log).unwrap().set_len(end as u64).unwrap();

        let nest = pc.nest();
        let mut basket = nest.basket("a", &offer(round, &items)).unwrap();
        // `give` compares the checksum of the part.
        match basket.next() {
            (4, Some(part)) => {
                parts += 1;
                assert!(fs::metadata(&pc.parts()[0]).unwrap().len() >= part.bytes);
            }
            _ => anew += 1,
        }
        assert!(give_all(&mut basket, &items).iter().all(Result::is_ok));
        let landed = basket.over();
        assert_eq!(landed.failed, []);
        assert_eq!(fs::read(pc.at("large")).unwrap(), items[4].1.as_deref().unwrap());
        assert_eq!(fs::read(pc.at("3")).unwrap(), b"three");
        assert!(pc.parts().is_empty());
        nest.forget(None);
        fs::remove_dir_all(&pc.place.downloads).unwrap();
        fs::create_dir(&pc.place.downloads).unwrap();
    }
    println!("went on {parts} times, began anew {anew} times");
    assert!(parts > 0 && anew > 0);
}

#[test]
fn a_file_goes_on_after_a_break_and_after_a_crash() {
    let pc = Pc::new("break");
    let data: Vec<u8> = (0..3 * BLOCK as usize + 5).map(|n| (n % 251) as u8).collect();
    let items = [file("film", data.clone()), file("last", "x")];
    let begin = |basket: &mut Basket, end: usize| {
        basket.file(&head(0, &items[0])).unwrap();
        data[..end].chunks(MAX_PIECE).for_each(|piece| basket.write(piece).unwrap());
    };
    let nest = pc.nest();
    let mut basket = nest.basket("a", &offer(1, &items)).unwrap();
    assert_eq!(basket.next(), (0, None));
    begin(&mut basket, 2 * BLOCK as usize + 77);
    drop(basket);
    let mut basket = nest.basket("a", &offer(1, &items)).unwrap();
    let part = basket.next().1.unwrap();
    assert_eq!((part.bytes, part.check), (2 * BLOCK, check(&data[..2 * BLOCK as usize])));
    // Only there or from the beginning.
    let wrong = Head { from: BLOCK, ..head(0, &items[0]) };
    assert_eq!(basket.file(&wrong), Err(Why::Failed));
    assert_eq!(basket.next().0, 0);
    drop(basket);

    // The app ends without a goodbye. What was noted before is still true.
    let mut basket = nest.basket("a", &offer(1, &items)).unwrap();
    basket.file(&Head { from: 2 * BLOCK, ..head(0, &items[0]) }).unwrap();
    basket.write(&data[2 * BLOCK as usize..][..MAX_PIECE]).unwrap();
    std::mem::forget(basket);
    let nest = pc.nest();
    let mut basket = nest.basket("a", &offer(1, &items)).unwrap();
    assert_eq!(basket.next().1.map(|part| part.bytes), Some(2 * BLOCK));
    assert!(give_all(&mut basket, &items).iter().all(Result::is_ok));
    assert_eq!((basket.over().done, fs::read(pc.at("film")).unwrap() == data), (2, true));
    assert_eq!(pc.names(), ["film", "last"]);
}

#[test]
fn the_same_batch_never_arrives_twice() {
    let pc = Pc::new("twice");
    let items = [folder("a"), file("a/1", "1"), file("2", "2")];
    let nest = pc.nest();
    // The connection breaks after the last file.
    let mut basket = nest.basket("a", &offer(1, &items)).unwrap();
    give_all(&mut basket, &items);
    drop(basket);
    let basket = nest.basket("a", &offer(1, &items)).unwrap();
    assert_eq!(basket.next(), (3, None));
    basket.over();
    // The answer got lost, also after a restart.
    let over = Reply::Over { done: 2, failed: vec![], same: 0 };
    assert_eq!(nest.basket("a", &offer(1, &items)).err(), Some(over.clone()));
    assert_eq!(pc.nest().basket("a", &offer(1, &items)).err(), Some(over));
    // Another device with this number has nothing to do with it.
    assert_eq!(nest.basket("b", &offer(1, &items)).unwrap().next(), (0, None));
    // The numbers of finished ones go after a week, and the notes of the other device after three months.
    nest.sweep(SystemTime::now() + 8 * DAY);
    assert_eq!(pc.notes().len(), 1);
    nest.sweep(SystemTime::now() + 91 * DAY);
    assert!(pc.notes().is_empty());
    assert_eq!(pc.names(), ["2", "a", "a/1"]);
}

#[test]
fn a_crash_while_a_file_gets_its_name_loses_nothing() {
    let pc = Pc::new("naming");
    let items = [file("a", "first"), file("b", "second")];
    let nest = pc.nest();
    let mut basket = nest.basket("a", &offer(1, &items)).unwrap();
    basket.file(&head(0, &items[0])).unwrap();
    basket.write(b"first").unwrap();
    std::mem::forget(basket);
    // What `land` does before it gives the name.
    fs::write(pc.at("a"), "").unwrap();
    let log = pc.notes().pop().unwrap();
    let mut text = fs::read_to_string(&log).unwrap();
    text.push_str("{\"done\":{\"name\":\"a\",\"dir\":null,\"size\":5}}\n");
    fs::write(&log, text).unwrap();
    let nest = pc.nest();
    let mut basket = nest.basket("a", &offer(1, &items)).unwrap();
    assert_eq!(basket.next(), (0, None));
    assert!(give_all(&mut basket, &items).iter().all(Result::is_ok));
    assert_eq!(basket.over().done, 2);
    assert_eq!(fs::read(pc.at("a")).unwrap(), b"first");
    assert_eq!(pc.names(), ["a", "b"]);
}

/// Another content with the same size and time, as from a disk that forgets.
fn spoil(path: &Path) {
    let time = fs::metadata(path).unwrap().modified().unwrap();
    let mut data = fs::read(path).unwrap();
    *data.last_mut().unwrap() ^= 1;
    fs::write(path, data).unwrap();
    File::options().write(true).open(path).unwrap().set_modified(time).unwrap();
}

#[test]
fn everything_is_read_again_from_the_disk() {
    let pc = Pc::new("read-again");
    let big: Vec<u8> = (0..2 * BLOCK as usize + 5).map(|n| (n % 249) as u8).collect();
    let items = [
        file("big", big.clone()), folder("a"), file("a/empty", ""), file("a/bad", "bad"), file("moved", "moved"),
        file("changed", "changed"), file("sector", vec![9; 8_192]), file("bad", "also bad"),
    ];
    let sizes: u64 = items.iter().filter_map(|(_, data)| data.as_ref()).map(|data| data.len() as u64).sum();
    let nest = pc.nest();
    let mut basket = nest.basket("a", &offer(1, &items)).unwrap();
    assert!(give_all(&mut basket, &items).iter().all(Result::is_ok));
    spoil(&pc.at("a/bad"));
    spoil(&pc.at("bad"));
    fs::rename(pc.at("moved"), pc.at("mine")).unwrap();
    fs::write(pc.at("changed"), "by me").unwrap();
    let mut told = vec![];
    basket.read_again(|| false, |bytes| told.push(bytes)).unwrap();
    assert!(told.is_sorted() && told.last() == Some(&sizes), "{told:?}");
    // The second time there is nothing left to do.
    basket.read_again(|| false, |_| panic!("it reads twice")).unwrap();
    drop(basket);
    let basket = pc.nest().basket("a", &offer(1, &items)).unwrap();
    let landed = basket.over();
    assert_eq!((landed.done, landed.same, landed.first.as_deref()), (5, 3, Some("bad")));
    let bad = |n| Miss { n, why: Why::Changed };
    assert_eq!(landed.failed, [bad(3), bad(7)]);
    assert!(!landed.paths.contains(&pc.at("bad")) && landed.paths.contains(&pc.at("big")));
    assert_eq!(pc.names(), ["a", "a/empty", "big", "changed", "mine", "sector"]);
    assert_eq!(fs::read(pc.at("changed")).unwrap(), b"by me");
    // A giver that did not hear it hears the same.
    let over = Reply::Over { done: 5, failed: vec![bad(3), bad(7)], same: 3 };
    assert_eq!(pc.nest().basket("a", &offer(1, &items)).err(), Some(over));
}

#[test]
fn reading_again_goes_on_after_a_break() {
    let pc = Pc::new("reading");
    let data: Vec<u8> = (0..3 * BLOCK as usize + 5).map(|n| (n % 247) as u8).collect();
    let items = [file("small", "small"), file("film", data), file("last", "x")];
    let nest = pc.nest();
    let mut basket = nest.basket("a", &offer(1, &items)).unwrap();
    assert!(give_all(&mut basket, &items).iter().all(Result::is_ok));
    let read = Cell::new(0);
    let stopped = basket.read_again(|| read.get() > 2 * BLOCK, |bytes| read.set(bytes));
    assert_eq!((stopped, read.get()), (Err(Why::Cancelled), 5 + 2 * BLOCK));
    drop(basket);
    // Also through a restart. The giver has nothing more to send.
    let mut basket = pc.nest().basket("a", &offer(1, &items)).unwrap();
    assert_eq!(basket.next(), (3, None));
    let mut told = vec![];
    basket.read_again(|| false, |bytes| told.push(bytes)).unwrap();
    assert_eq!(told.first(), Some(&(5 + 3 * BLOCK)), "it began where it was");
    let landed = basket.over();
    assert_eq!((landed.done, landed.same, landed.failed.len()), (3, 3, 0));
}

#[test]
fn what_an_older_version_has_noted_is_not_read_again() {
    let pc = Pc::new("older");
    let items = [file("a", "first"), file("b", "second")];
    let mut basket = pc.nest().basket("a", &offer(1, &items)).unwrap();
    give(&mut basket, 0, &items[0]).unwrap();
    drop(basket);
    let log = pc.notes().pop().unwrap();
    let text = fs::read_to_string(&log).unwrap();
    let line = text.lines().find(|line| line.contains("\"done\"")).unwrap();
    fs::write(&log, text.replace(line, r#"{"done":{"name":"a","dir":null,"size":5}}"#)).unwrap();
    let mut basket = pc.nest().basket("a", &offer(1, &items)).unwrap();
    assert_eq!(basket.next(), (1, None));
    give(&mut basket, 1, &items[1]).unwrap();
    basket.read_again(|| false, |_| {}).unwrap();
    let landed = basket.over();
    assert_eq!((landed.done, landed.same, landed.failed.len()), (2, 1, 0));
}

#[test]
fn what_was_paused_for_weeks_does_not_arrive_twice() {
    let pc = Pc::new("paused");
    let items = [file("first", "1"), file("film", vec![7; BLOCK as usize + 1])];
    let nest = pc.nest();
    let mut basket = nest.basket("a", &offer(1, &items)).unwrap();
    give(&mut basket, 0, &items[0]).unwrap();
    basket.file(&head(1, &items[1])).unwrap();
    basket.write(&[7; BLOCK as usize]).unwrap();
    drop(basket);
    nest.sweep(SystemTime::now() + 30 * DAY);
    assert!(pc.parts().is_empty());
    let mut basket = nest.basket("a", &offer(1, &items)).unwrap();
    assert_eq!(basket.next(), (1, None));
    assert!(give_all(&mut basket, &items).iter().all(Result::is_ok));
    basket.read_again(|| false, |_| {}).unwrap();
    assert_eq!((basket.over().same, pc.names()), (2, vec!["film".to_string(), "first".to_string()]));
}

#[test]
fn old_things_go_and_nothing_else() {
    let pc = Pc::new("old");
    let old_way = pc.at("NodeDesk 5f3-1.part");
    let others = ["NodeDesk 1-1.part.txt", "NodeDesk x-1.part", "NodeDesk 1.part", "film.part"].map(|name| pc.at(name));
    let begin = |nest: &Nest, n| {
        let items = [file("film", vec![7; BLOCK as usize + 1])];
        let mut basket = nest.basket("a", &offer(n, &items)).unwrap();
        basket.file(&head(0, &items[0])).unwrap();
        basket.write(&items[0].1.as_ref().unwrap()[..BLOCK as usize]).unwrap();
        basket
    };
    let aged = |path: &Path| {
        let file = File::create(path).unwrap();
        file.set_modified(SystemTime::now() - 2 * DAY).unwrap();
    };
    others.iter().for_each(|path| aged(path));
    aged(&old_way);
    let nest = pc.nest();
    drop(begin(&nest, 1));
    let running = begin(&nest, 2);
    let stranger = pc.at(UNFINISHED).join(format!("{}-01234567.part", batch(99)));
    File::create(&stranger).unwrap().set_modified(SystemTime::now() - 8 * DAY).unwrap();
    assert_eq!(pc.parts().len(), 3);

    let now = SystemTime::now();
    nest.sweep(now);
    // Without notes it goes. What a crash left of the old way goes, too.
    assert!(!stranger.exists() && !old_way.exists());
    assert_eq!(pc.parts().len(), 2);
    // Later such a file can be one that is on its way.
    aged(&old_way);
    pc.free(6 * 1024);
    nest.sweep(now + 2 * DAY);
    assert_eq!(pc.parts().len(), 2);
    pc.free(4 * 1024);
    nest.sweep(now + DAY / 2);
    assert_eq!(pc.parts().len(), 2);
    nest.sweep(now + 2 * DAY);
    assert_eq!((pc.parts().len(), pc.notes().len()), (1, 2), "only the one that runs");
    pc.free(1 << 20);
    drop(running);
    nest.sweep(now + 6 * DAY);
    assert_eq!(pc.parts().len(), 1);
    nest.sweep(now + 8 * DAY);
    // Whoever paused it can still go on, only not in the middle of a file.
    assert_eq!((pc.notes().len(), pc.at(UNFINISHED).exists()), (2, false));
    nest.sweep(now + 91 * DAY);
    assert!(pc.notes().is_empty());
    assert!(old_way.exists() && others.iter().all(|path| path.exists()));

    // Opening alone deletes nothing: nobody knows yet who is signed in.
    drop(begin(&nest, 3));
    let nest = pc.nest();
    assert_eq!((pc.parts().len(), pc.notes().len()), (1, 1));
    // Signed out, also in the middle of a file.
    let mut running = begin(&nest, 4);
    nest.forget(None);
    assert_eq!(running.write(b"x"), Err(Why::Cancelled));
    drop(running);
    nest.forget(None);
    assert!(pc.notes().is_empty() && !pc.at(UNFINISHED).exists());
    assert_eq!(pc.names().len(), 5);
}

#[test]
fn only_the_device_that_was_removed_is_forgotten() {
    let pc = Pc::new("removed");
    let nest = pc.nest();
    let items = [file("x", vec![1; BLOCK as usize + 1])];
    for device in ["a", "b"] {
        let mut basket = nest.basket(device, &offer(1, &items)).unwrap();
        basket.file(&head(0, &items[0])).unwrap();
        basket.write(&vec![1; BLOCK as usize]).unwrap();
    }
    let small = [file("y", "1")];
    for device in ["a", "b"] {
        let mut basket = nest.basket(device, &offer(2, &small)).unwrap();
        give_all(&mut basket, &small);
        basket.over();
    }
    nest.forget(Some("a"));
    assert_eq!((pc.parts().len(), pc.notes().len()), (1, 2));
    assert!(nest.basket("a", &offer(2, &small)).is_ok());
    assert!(nest.basket("b", &offer(2, &small)).is_err());
    assert!(nest.basket("b", &offer(1, &items)).unwrap().next().1.is_some());
}

#[test]
fn a_cancelled_batch_stays_cancelled() {
    let pc = Pc::new("cancel");
    let nest = pc.nest();
    let items = [file("a", "1"), file("b", vec![1; BLOCK as usize + 1])];
    let mut basket = nest.basket("a", &offer(1, &items)).unwrap();
    give(&mut basket, 0, &items[0]).unwrap();
    basket.file(&head(1, &items[1])).unwrap();
    basket.write(&vec![1; BLOCK as usize]).unwrap();
    drop(basket);
    nest.cancel("b", &batch(1));
    assert!(nest.basket("a", &offer(1, &items)).unwrap().next().1.is_some());
    nest.cancel("a", &batch(1));
    assert_eq!(pc.nest().basket("a", &offer(1, &items)).err(), Some(Reply::Stop(Why::Cancelled)));
    nest.sweep(SystemTime::now());
    assert_eq!(pc.names(), ["a"]);
}

#[test]
fn a_disk_that_gets_full_stops_everything_in_time() {
    let pc = Pc::new("full");
    let nest = pc.nest();
    let promise = |n, mib: u64| Offer { batch: batch(n), files: 1, folders: 0, bytes: mib * MIB, after: None };
    let begin = |basket: &mut Basket, mib: u64| {
        basket.file(&Head { path: vec!["film".into()], size: mib * MIB, ..Head::default() })
    };
    let full = Some(Reply::Stop(Why::Full));
    pc.free(600);
    assert_eq!(nest.basket("a", &promise(1, 200)).err(), full);
    assert!(pc.names().is_empty() && pc.notes().is_empty());
    // The offer was too small.
    let mut basket = nest.basket("a", &promise(2, 1)).unwrap();
    assert_eq!(begin(&mut basket, 200), Err(Why::Full));
    assert_eq!(basket.next(), (0, None));
    drop(basket);
    assert!(pc.parts().is_empty());

    // Both would fit alone.
    pc.free(1024);
    let mut first = nest.basket("a", &promise(3, 400)).unwrap();
    assert_eq!(nest.basket("b", &promise(4, 400)).err(), full);
    begin(&mut first, 400).unwrap();
    let piece = vec![0; MAX_PIECE];
    (0..8).for_each(|_| first.write(&piece).unwrap());
    // The other one goes away, and its room is free again.
    drop(first);
    let mut second = nest.basket("b", &promise(4, 400)).unwrap();

    // Something else fills the disk.
    begin(&mut second, 400).unwrap();
    pc.free(100);
    let written = (0..).take_while(|_| second.write(&piece).is_ok()).count() * MAX_PIECE;
    println!("stopped after {} MiB", written as u64 / MIB);
    assert!(written as u64 <= 64 * MIB);
    assert_eq!(second.next(), (0, None));
    drop(second);
    // The notes stay, so it can go on later.
    assert!(!pc.parts().iter().any(|part| fs::metadata(part).unwrap().len() > 2 * MIB));
    pc.free(1 << 20);
    assert_eq!(nest.basket("b", &promise(4, 400)).unwrap().next(), (0, None));
}

#[test]
fn after_a_full_disk_the_rest_arrives_and_nothing_twice() {
    let pc = Pc::new("rest");
    let nest = pc.nest();
    let items: Vec<_> = (0..20).map(|n| file(&format!("{n:02}"), vec![n; 3000])).collect();
    let mut basket = nest.basket("a", &offer(1, &items)).unwrap();
    (0..9).for_each(|n| give(&mut basket, n, &items[n as usize]).unwrap());
    pc.free(1);
    assert_eq!(give(&mut basket, 9, &items[9]), Err(Why::Full));
    drop(basket);
    assert_eq!(nest.basket("a", &offer(1, &items)).err(), Some(Reply::Stop(Why::Full)));
    pc.free(1 << 20);
    let mut basket = nest.basket("a", &offer(1, &items)).unwrap();
    assert_eq!(basket.next(), (9, None));
    assert_eq!(give_all(&mut basket, &items).len(), 11);
    assert_eq!(basket.over().done, 20);
    assert_eq!(pc.names().len(), 20);
}

#[test]
fn trying_again_goes_into_the_same_folders() {
    let pc = Pc::new("again");
    let nest = pc.nest();
    fs::create_dir(pc.at("a")).unwrap();
    let items = [folder("a"), file("a/1", "1"), file("a/2", "2"), folder("a/b"), file("a/b/3", "3")];
    let mut basket = nest.basket("a", &offer(1, &items)).unwrap();
    for (n, item) in (0..).zip(&items) {
        if [2, 4].contains(&n) {
            assert_eq!(basket.file(&Head { why: Some(Why::InUse), ..head(n, item) }), Err(Why::InUse));
        } else {
            give(&mut basket, n, item).unwrap();
        }
    }
    let landed = basket.over();
    assert_eq!((landed.done, landed.first), (1, Some("2".into())));
    assert_eq!(landed.failed, [2, 4].map(|n| Miss { n, why: Why::InUse }));
    let items = [folder("a"), file("a/2", "2"), folder("a/b"), file("a/b/3", "3")];
    let again = |n, device| {
        let mut basket = nest.basket(device, &Offer { after: Some(batch(1)), ..offer(n, &items) }).unwrap();
        assert!(give_all(&mut basket, &items).iter().all(Result::is_ok));
        basket.over()
    };
    assert_eq!(again(2, "a").paths, [pc.at("a (2)")]);
    assert_eq!(pc.names(), ["a", "a (2)", "a (2)/1", "a (2)/2", "a (2)/b", "a (2)/b/3"]);
    // Another device cannot get in there.
    assert_eq!(again(3, "b").paths, [pc.at("a (3)")]);
}

#[test]
fn a_giver_that_breaks_the_rules_ends_its_batch() {
    let pc = Pc::new("rules");
    let nest = pc.nest();
    let items = [folder("a"), file("a/1", "123"), file("2", "2")];
    let mut basket = nest.basket("a", &offer(1, &items)).unwrap();
    let parts = |count| vec!["x".to_string(); count];
    for wrong in [
        Head { n: 1, ..head(0, &items[0]) },
        Head { path: vec![], ..head(0, &items[0]) },
        Head { path: parts(MAX_PARTS + 1), ..head(0, &items[0]) },
        Head { path: vec!["x".repeat(MAX_PART + 1)], ..head(0, &items[0]) },
        // In a folder that never came.
        Head { path: parts(2), ..head(0, &items[0]) },
    ] {
        assert_eq!(basket.folder(&wrong), Err(Why::Failed));
        assert_eq!(basket.file(&Head { folder: false, ..wrong }), Err(Why::Failed));
        assert_eq!(basket.next().0, 0);
    }
    assert_eq!(basket.file(&head(0, &items[0])), Err(Why::Failed));
    assert_eq!((basket.write(b"x"), basket.end("")), (Err(Why::Failed), Err(Why::Failed)));
    let huge = Head { path: parts(1), size: u64::MAX, ..Head::default() };
    assert_eq!(basket.file(&huge), Err(Why::Failed));
    basket.miss(7, Why::Gone);
    assert_eq!(basket.next().0, 0);
    give(&mut basket, 0, &items[0]).unwrap();

    // More than it said, less than it said, another checksum. These end only the item.
    basket.file(&head(1, &items[1])).unwrap();
    basket.write(b"12").unwrap();
    assert_eq!(basket.write(b"34"), Err(Why::Changed));
    assert_eq!((basket.next().0, basket.write(b"5")), (2, Err(Why::Failed)));
    basket.file(&head(2, &items[2])).unwrap();
    assert_eq!(basket.end(&check(b"2")), Err(Why::Changed));
    // No item more than in the offer.
    assert_eq!(basket.file(&Head { n: 3, ..head(2, &items[2]) }), Err(Why::Failed));
    assert_eq!(basket.over().failed, [1, 2].map(|n| Miss { n, why: Why::Changed }));
    assert_eq!(pc.names(), ["a"]);

    let wrong = |offer: Offer| nest.basket("a", &offer).err();
    let good = offer(9, &items);
    for number in ["", "../../x", &batch(9)[1..], &"A".repeat(32)] {
        assert_eq!(wrong(Offer { batch: number.into(), ..good.clone() }), Some(Reply::Stop(Why::Failed)));
    }
    assert_eq!(wrong(Offer { files: MAX_ITEMS, ..good.clone() }), Some(Reply::Stop(Why::Many)));
    assert_eq!(wrong(Offer { files: u32::MAX, ..good.clone() }), Some(Reply::Stop(Why::Many)));
    assert_eq!(wrong(Offer { bytes: u64::MAX, ..good.clone() }), Some(Reply::Stop(Why::Failed)));
    // Not the same batch as before.
    drop(nest.basket("a", &good).unwrap());
    assert_eq!(wrong(Offer { files: 7, ..good }), Some(Reply::Stop(Why::Failed)));
}

#[test]
fn an_item_can_begin_anew_but_not_for_ever() {
    let pc = Pc::new("anew");
    let nest = pc.nest();
    let items = [file("a", "123"), file("b", "4")];
    let mut basket = nest.basket("a", &offer(1, &items)).unwrap();
    basket.file(&Head { size: 100, ..head(0, &items[0]) }).unwrap();
    basket.write(b"old").unwrap();
    give(&mut basket, 0, &items[0]).unwrap();
    assert_eq!(fs::read(pc.at("a")).unwrap(), b"123");
    let begun = (0..).take_while(|_| basket.file(&head(1, &items[1])).is_ok()).count();
    assert_eq!((begun, basket.next().0), (3, 2));
    assert_eq!(basket.over().failed, [Miss { n: 1, why: Why::Changed }]);
    assert_eq!(pc.names(), ["a"]);
}

#[test]
fn too_many_failures_end_the_batch() {
    let pc = Pc::new("misses");
    let nest = pc.nest();
    let items: Vec<_> = (0..MAX_MISSES + 5).map(|n| file(&n.to_string(), "")).collect();
    let mut basket = nest.basket("a", &offer(1, &items)).unwrap();
    for n in 0..items.len() as u32 {
        basket.miss(n, Why::Gone);
    }
    let next = MAX_MISSES as u32;
    assert_eq!(basket.next().0, next);
    assert_eq!(give(&mut basket, next, &items[MAX_MISSES]), Err(Why::Failed));
    assert_eq!(basket.next().0, next);
    drop(basket);
    assert_eq!(nest.basket("a", &offer(1, &items)).err(), Some(Reply::Stop(Why::Failed)));
}

#[test]
fn only_one_basket_of_a_batch_at_a_time() {
    let pc = Pc::new("one");
    let nest = pc.nest();
    let items = [file("a", vec![1; BLOCK as usize + 1])];
    let mut older = nest.basket("a", &offer(1, &items)).unwrap();
    older.file(&head(0, &items[0])).unwrap();
    older.write(&vec![1; BLOCK as usize]).unwrap();
    std::thread::scope(|scope| {
        let newer = scope.spawn(|| nest.basket("a", &offer(1, &items)).unwrap().next());
        // Long enough to show a mistake most of the time. A slow PC only makes the test easier.
        std::thread::sleep(Duration::from_millis(200));
        assert!(!newer.is_finished());
        drop(older);
        // It sees what the older one has noted in its last moment.
        assert!(newer.join().unwrap().1.is_some());
    });
}

#[test]
fn a_giver_cannot_leave_behind_more_than_it_may_have() {
    let pc = Pc::new("waiting");
    let nest = pc.nest();
    let items = [file("a", vec![1; BLOCK as usize + 1])];
    for n in 0..53 {
        let mut basket = nest.basket("a", &offer(n, &items)).unwrap();
        if n % 10 == 0 {
            basket.file(&head(0, &items[0])).unwrap();
        }
    }
    assert_eq!(pc.notes().len(), 50);
}

/// Prints how long it takes. A virus scanner makes the most of it.
#[test]
fn many_small_files_arrive() {
    let pc = Pc::new("many");
    let items: Vec<_> = (0..3000).map(|n| file(&format!("a/{n}"), vec![n as u8; 2000])).collect();
    let items: Vec<_> = [folder("a")].into_iter().chain(items).collect();
    let begin = std::time::Instant::now();
    assert_eq!(deliver(&pc.nest(), 1, &items).done, 3000);
    println!("3000 files in {:?}", begin.elapsed());
    assert_eq!(pc.names().len(), 3001);
}

#[cfg(windows)]
#[test]
fn a_file_has_the_mark_and_the_right_time() {
    let pc = Pc::new("time");
    let before = SystemTime::now() - Duration::from_secs(5);
    let nest = pc.nest();
    let items = [folder("a"), file("a/1", "1"), file("2.exe", vec![2; 2 * MIB as usize])];
    let mut basket = nest.basket("a", &offer(1, &items)).unwrap();
    give(&mut basket, 0, &items[0]).unwrap();
    for n in [1, 2] {
        let item = &items[n as usize];
        let data = item.1.as_ref().unwrap();
        basket.file(&Head { time: 1_500_000_000_123, ..head(n, item) }).unwrap();
        data.chunks(MAX_PIECE).for_each(|piece| basket.write(piece).unwrap());
        basket.end(&check(data)).unwrap();
    }
    basket.over();
    let time = |name| fs::metadata(pc.at(name)).unwrap().modified().unwrap();
    assert_eq!(time("a/1"), SystemTime::UNIX_EPOCH + Duration::from_millis(1_500_000_000_123));
    assert!(time("2.exe") > before);
    for name in ["a/1", "2.exe"] {
        let mark = fs::read_to_string(format!("{}:Zone.Identifier", pc.at(name).display())).unwrap();
        assert!(mark.contains("ZoneId=3"), "{mark}");
    }
}

fn plan(things: Vec<Thing>) -> Result<Plan, Why> {
    walk(things, &AtomicBool::new(false))
}

fn paths(plan: &Plan) -> Vec<String> {
    (0..).map_while(|n| plan.item(n)).map(|item| item.head.path.join("/") + if item.head.folder { "/" } else { "" }).collect()
}

#[cfg(windows)]
#[test]
fn a_walk_takes_what_belongs_to_the_folder_and_ends() {
    let pc = Pc::new("walk");
    let root = pc.folder.join("Photos");
    fs::create_dir_all(root.join("b/c/empty")).unwrap();
    fs::create_dir_all(root.join("a empty")).unwrap();
    for (name, data) in [("z.txt", "12"), (".hidden", "3"), ("desktop.ini", "x"), ("b/2", ""), ("b/c/3", "456"), ("Thumbs", "")] {
        fs::write(root.join(name), data).unwrap();
    }
    run("attrib", &["+h", root.join(".hidden").to_str().unwrap()]);
    run("attrib", &["+h", "+s", root.join("desktop.ini").to_str().unwrap()]);
    junction(&root.join("b/around"), &root);
    let first = plan(vec![Thing::At(root.clone()), Thing::At(pc.folder.join("gone"))]).unwrap();
    let expected = [
        "Photos/", "Photos/.hidden", "Photos/Thumbs", "Photos/z.txt", "Photos/a empty/", "Photos/b/", "Photos/b/2", "Photos/b/c/",
        "Photos/b/c/3", "Photos/b/c/empty/", "gone",
    ];
    assert_eq!(paths(&first), expected);
    assert_eq!(first.counts(), Counts { files: 6, folders: 5, bytes: 6, links: 1 });
    assert_eq!(paths(&plan(vec![Thing::At(root.clone()), Thing::At(pc.folder.join("gone"))]).unwrap()), expected);
    assert_eq!(Body::open(&first.item(10).unwrap()).err(), Some(Why::Gone));

    // The person chose the link, so it is followed. Two with one name get two names.
    let link = pc.folder.join("other");
    fs::create_dir(&link).unwrap();
    junction(&link.join("Photos"), &root.join("b"));
    let two = plan(vec![Thing::At(root.join("b/c")), Thing::At(link.join("Photos")), Thing::At(root.clone())]).unwrap();
    assert_eq!(paths(&two)[..6], ["c/", "c/3", "c/empty/", "Photos/", "Photos/2", "Photos/c/"]);
    assert!(paths(&two).contains(&"Photos (2)/z.txt".into()));
    fs::remove_dir(link.join("Photos")).unwrap();
    fs::remove_dir(root.join("b/around")).unwrap();
}

#[test]
fn a_plan_survives_a_restart_and_can_get_smaller() {
    let pc = Pc::new("plan");
    let root = pc.folder.join("a");
    fs::create_dir_all(root.join("b")).unwrap();
    fs::create_dir_all(root.join("c")).unwrap();
    for name in ["1", "2", "b/3", "c/4"] {
        fs::write(root.join(name), name).unwrap();
    }
    let whole = plan(vec![Thing::At(root.clone())]).unwrap();
    let saved = pc.folder.join("out.list");
    whole.save(&saved).unwrap();
    let loaded = Plan::load(&saved).unwrap();
    assert_eq!((paths(&loaded), loaded.counts()), (paths(&whole), whole.counts()));
    let mut body = Body::open(&loaded.item(6).unwrap()).unwrap();
    let mut data = vec![];
    body.read(&mut data).unwrap();
    assert_eq!(data, b"c/4");

    let less = loaded.only(&[2, 6, 77]);
    assert_eq!(paths(&less), ["a/", "a/2", "a/c/", "a/c/4"]);
    assert_eq!(less.item(3).unwrap().head.n, 3);
    assert!(Body::open(&less.item(3).unwrap()).is_ok());

    let text = fs::read(&saved).unwrap();
    for end in 0..text.len() {
        fs::write(&saved, &text[..end]).unwrap();
        assert!(Plan::load(&saved).is_none(), "cut at {end}");
    }
    let file = File::open(root.join("1")).unwrap();
    let open = plan(vec![Thing::Open { name: "../x:y".into(), size: 1, file }]).unwrap();
    assert_eq!(paths(&open), ["x_y"]);
    assert!(open.save(&saved).is_err());
    assert_eq!(Plan::load(&pc.folder.join("nothing")).map(|_| ()), None);
}

#[test]
fn a_walk_can_be_stopped_and_has_limits() {
    let pc = Pc::new("limits");
    let things = |count: u32| (0..count).map(|_| Thing::At(pc.folder.clone())).collect();
    assert_eq!(walk(things(1), &AtomicBool::new(true)).err(), Some(Why::Cancelled));
    assert_eq!(plan(things(MAX_ITEMS + 1)).err(), Some(Why::Many));
    // Deeper than a path may be: said, and not left out without a word.
    let mut deep = pc.folder.join("0");
    (1..=MAX_PARTS).for_each(|n| deep.push(n.to_string()));
    fs::create_dir_all(&deep).unwrap();
    let plan = plan(vec![Thing::At(pc.folder.join("0"))]).unwrap();
    let last = plan.item(MAX_PARTS as u32 - 1).unwrap();
    assert_eq!((last.head.path.len(), last.head.folder, last.head.why), (MAX_PARTS, false, Some(Why::Long)));
    assert_eq!(Body::open(&last).err(), Some(Why::Long));
    assert!(plan.item(MAX_PARTS as u32).is_none());
}

/// Reads to the end.
fn rest(body: &mut Body) -> Result<Vec<u8>, Why> {
    let (mut all, mut piece) = (vec![], vec![1, 2, 3]);
    while body.read(&mut piece)? > 0 {
        assert!(piece.len() <= MAX_PIECE);
        all.extend_from_slice(&piece);
    }
    Ok(all)
}

#[test]
fn a_file_is_read_on_from_a_block_only_if_it_is_the_same() {
    let pc = Pc::new("read");
    let path = pc.folder.join("film");
    let data: Vec<u8> = (0..2 * BLOCK as usize + 99).map(|n| (n % 249) as u8).collect();
    fs::write(&path, &data).unwrap();
    let part = check(&data[..BLOCK as usize]);
    let item = plan(vec![Thing::At(path.clone())]).unwrap().item(0).unwrap();
    let mut body = Body::open(&item).unwrap();
    assert!(rest(&mut body).unwrap() == data);
    // Of what it knows.
    assert!(body.go_on(BLOCK, &part, || false));
    assert!(rest(&mut body).unwrap() == data[BLOCK as usize..]);
    assert!(!body.go_on(BLOCK, &check(b"other"), || false));
    assert!(rest(&mut body).unwrap() == data);
    assert!(!body.go_on(0, "", || false));
    assert!(rest(&mut body).unwrap() == data);
    assert_eq!(body.close().unwrap().check, check(&data));
    // After a restart.
    let mut body = Body::open(&item).unwrap();
    for wrong in [BLOCK - 1, 5 * BLOCK, u64::MAX] {
        assert!(!body.go_on(wrong, &part, || false));
    }
    assert!(body.go_on(BLOCK, &part, || false));
    assert!(rest(&mut body).unwrap() == data[BLOCK as usize..]);
    assert_eq!(body.close().unwrap().check, check(&data));

    // After a restart somebody cancels, or the connection breaks, while the first two blocks are read again.
    let mut body = Body::open(&item).unwrap();
    let both = check(&data[..2 * BLOCK as usize]);
    let read = Cell::new(0);
    let pieces = |most: u64| {
        read.set(0);
        let read = &read;
        move || read.replace(read.get() + 1) >= most
    };
    let block = BLOCK / MAX_PIECE as u64;
    assert!(!body.go_on(2 * BLOCK, &both, pieces(block + 3)));
    assert_eq!(read.get(), block + 4, "it stops at once");
    // The first one is not read once more.
    assert!(body.go_on(2 * BLOCK, &both, pieces(block)));
    assert_eq!(read.get(), block);
    assert!(rest(&mut body).unwrap() == data[2 * BLOCK as usize..]);
    assert_eq!(body.close().unwrap().check, check(&data));

    // Another file took its place during the break.
    let mut body = Body::open(&item).unwrap();
    rest(&mut body).unwrap();
    let new = vec![9; BLOCK as usize + 5];
    fs::write(pc.folder.join("new"), &new).unwrap();
    fs::rename(pc.folder.join("new"), &path).unwrap();
    assert!(!body.go_on(BLOCK, &part, || false));
    assert_eq!(body.size(), new.len() as u64);
    assert!(rest(&mut body).unwrap() == new);
    assert_eq!(body.close().unwrap().check, check(&new));
    // It was changed since the plan was made, so nobody knows whether the beginning is the same.
    assert!(!Body::open(&item).unwrap().go_on(BLOCK, &check(&new[..BLOCK as usize]), || false));
    fs::remove_file(&path).unwrap();
    assert_eq!(Body::open(&item).err(), Some(Why::Gone));
}

#[test]
fn a_file_that_changes_while_it_is_read_is_noticed() {
    let pc = Pc::new("changes");
    let path = pc.folder.join("log");
    fs::write(&path, vec![1; 3 * MAX_PIECE]).unwrap();
    let item = plan(vec![Thing::At(path.clone())]).unwrap().item(0).unwrap();
    let mut piece = vec![];
    // Longer: the rest is not sent.
    let mut body = Body::open(&item).unwrap();
    body.read(&mut piece).unwrap();
    fs::write(&path, vec![1; 4 * MAX_PIECE]).unwrap();
    assert_eq!(rest(&mut body).unwrap().len(), 2 * MAX_PIECE);
    assert_eq!(body.close(), Err(Why::Anew));
    // Shorter.
    let mut body = Body::open(&item).unwrap();
    assert_eq!(body.size(), 4 * MAX_PIECE as u64);
    body.read(&mut piece).unwrap();
    File::options().write(true).open(&path).unwrap().set_len(5).unwrap();
    assert_eq!(rest(&mut body), Err(Why::Anew));
}

#[cfg(windows)]
#[test]
fn a_file_that_became_a_link_is_not_followed() {
    let pc = Pc::new("became");
    let root = pc.folder.join("a");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("x"), "1").unwrap();
    let item = plan(vec![Thing::At(root.clone())]).unwrap().item(1).unwrap();
    fs::remove_file(root.join("x")).unwrap();
    junction(&root.join("x"), &pc.place.downloads);
    assert_eq!(Body::open(&item).err(), Some(Why::Gone));
    fs::remove_dir(root.join("x")).unwrap();
}

/// Nobody else can open it as long as this is there.
#[cfg(windows)]
fn hold(path: &Path) -> File {
    use std::os::windows::fs::OpenOptionsExt;
    File::options().read(true).share_mode(0).open(path).unwrap()
}

/// Two full blocks of a file that is longer.
fn half(nest: &Nest, n: u32) -> [Sent; 1] {
    let items = [file("film", vec![7; 2 * BLOCK as usize + 1])];
    let mut basket = nest.basket("a", &offer(n, &items)).unwrap();
    basket.file(&head(0, &items[0])).unwrap();
    items[0].1.as_ref().unwrap()[..2 * BLOCK as usize].chunks(MAX_PIECE).for_each(|piece| basket.write(piece).unwrap());
    items
}

fn has(nest: &Nest, n: u32, items: &[Sent]) -> u64 {
    nest.basket("a", &offer(n, items)).unwrap().next().1.map_or(0, |part| part.bytes)
}

/// Such as a virus scanner, or a program that makes a backup.
#[cfg(windows)]
#[test]
fn another_program_that_holds_the_notes_for_a_moment_costs_nothing() {
    let pc = Pc::new("held");
    let nest = pc.nest();
    let items = half(&nest, 1);
    let held = hold(&pc.notes()[0]);
    let moment = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        drop(held);
    });
    assert_eq!(has(&nest, 1, &items), 2 * BLOCK);
    moment.join().unwrap();
    // Longer than anybody waits here. The giver asks again.
    let held = hold(&pc.notes()[0]);
    assert_eq!(nest.basket("a", &offer(1, &items)).err(), Some(Reply::Later));
    drop(held);
    assert_eq!(has(&nest, 1, &items), 2 * BLOCK);
    // Cancelled all the same, and nothing is left of it.
    let held = hold(&pc.notes()[0]);
    nest.cancel("a", &batch(1));
    drop(held);
    assert_eq!(nest.basket("a", &offer(1, &items)).err(), Some(Reply::Stop(Why::Cancelled)));
    nest.sweep(SystemTime::now());
    assert!(pc.parts().is_empty() && pc.names().is_empty());
}

#[cfg(windows)]
#[test]
fn notes_that_are_held_at_the_start_are_not_strange() {
    let pc = Pc::new("start");
    let items = half(&pc.nest(), 1);
    let held = hold(&pc.notes()[0]);
    let nest = pc.nest();
    nest.sweep(SystemTime::now());
    // It could be this one, so nobody begins anew.
    assert_eq!(nest.basket("a", &offer(1, &items)).err(), Some(Reply::Later));
    drop(held);
    nest.sweep(SystemTime::now());
    assert_eq!(has(&nest, 1, &items), 2 * BLOCK);
    // Signed out before anybody could read them.
    let held = hold(&pc.notes()[0]);
    let nest = pc.nest();
    drop(held);
    nest.forget(None);
    assert!(pc.notes().is_empty() && pc.names().is_empty());
}

/// Whoever cannot read the notes knows at least whose file it is.
#[test]
fn damaged_notes_take_their_file_with_them() {
    let pc = Pc::new("damaged");
    half(&pc.nest(), 1);
    fs::write(&pc.notes()[0], "{}\n").unwrap();
    pc.nest().sweep(SystemTime::now());
    assert!(pc.notes().is_empty() && pc.names().is_empty());
}

#[test]
fn a_time_that_nobody_can_count_ends_nothing() {
    let pc = Pc::new("counted");
    let items = [file("a", "1")];
    deliver(&pc.nest(), 1, &items);
    let list = pc.folder.join("data/files/over.json");
    let text = fs::read_to_string(&list).unwrap();
    let (before, rest) = text.split_once("\"at\": ").unwrap();
    let after = rest.trim_start_matches(|letter: char| letter.is_ascii_digit());
    fs::write(&list, format!("{before}\"at\": {}{after}", u64::MAX)).unwrap();
    pc.nest().sweep(SystemTime::now());
}

/// Two PCs can save into the same folder of the network, or two people of one PC into the same folder.
#[test]
fn unfinished_files_of_another_pc_stay_alone() {
    let (pc, mut other) = (Pc::new("ours"), Pc::new("theirs"));
    other.place = pc.place.clone();
    let (nest, theirs) = (pc.nest(), other.nest());
    let items = half(&theirs, 1);
    nest.sweep(SystemTime::now());
    deliver(&nest, 2, &[file("mine", "1")]);
    nest.forget(None);
    assert_eq!(has(&theirs, 1, &items), 2 * BLOCK);
    let mut basket = theirs.basket("a", &offer(1, &items)).unwrap();
    assert!(give_all(&mut basket, &items).iter().all(Result::is_ok));
    assert_eq!((basket.over().done, pc.names()), (1, vec!["film".into(), "mine".into()]));
}

/// The file cannot get its name, and the notes cannot take back that it has it.
#[cfg(windows)]
#[test]
fn a_file_without_its_name_never_counts_as_done() {
    use std::os::windows::fs::OpenOptionsExt;
    let pc = Pc::new("undo");
    let items = [file("a", "first"), file("b", "second")];
    let nest = pc.nest();
    let mut basket = nest.basket("a", &offer(1, &items)).unwrap();
    basket.file(&head(0, &items[0])).unwrap();
    basket.write(b"first").unwrap();
    // Everybody may read and write it, and nobody can give it another name.
    let part = File::options().read(true).share_mode(3).open(&pc.parts()[0]).unwrap();
    let log = pc.notes().pop().unwrap();
    let busy = std::thread::spawn(move || {
        while !fs::read_to_string(&log).unwrap().contains("done") {
            std::thread::sleep(Duration::from_millis(1));
        }
        let log = File::options().read(true).write(true).open(log).unwrap();
        log.lock().unwrap();
        log
    });
    assert!(basket.end(&check(b"first")).is_err());
    let log = busy.join().unwrap();
    println!("next {:?}, {:?}", basket.next(), pc.names());
    assert_eq!(basket.next().0, 0, "nobody would ever hear that it is missing");
    drop((log, part));
    drop(basket);
    let mut basket = nest.basket("a", &offer(1, &items)).unwrap();
    assert!(give_all(&mut basket, &items).iter().all(Result::is_ok));
    let landed = basket.over();
    assert_eq!((landed.done, landed.failed), (2, vec![]));
    assert_eq!(pc.names(), ["a", "b"]);
}
