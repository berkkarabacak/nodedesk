//! The form of what goes through the connection for files. The examples of the messages are in `messages.json`.

use nodedesk_wire::post::{piece, Head, Post, Start, Tail, Why, MAX_HEAD};
use nodedesk_wire::{frame, parse, FILES};
use serde::{de::DeserializeOwned, Serialize};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::fmt::Debug;

const BATCH: &str = "0123456789abcdef0123456789abcdef";
/// The stream of a folder "Photos" with "a.txt" ("abc"), "b.txt" that is gone, and an empty folder. A small script
/// that does not know this crate has written it.
const EXAMPLE: &str = "\
    030000002c7b226261746368223a223031323334353637383961626364656630313233343536373839616263646566227d000000277b226e22\
    3a302c2270617468223a5b2250686f746f73225d2c22666f6c646572223a747275657d0000003f7b226e223a312c2270617468223a5b225068\
    6f746f73222c22612e747874225d2c2273697a65223a332c2274696d65223a313736363838303030303030307d00000003616263000000000000\
    004c7b22636865636b223a2234663862343263323264643337323962353139626136663638643264613763633562326436303664303564616564\
    356164353132386363303365366336333538227d0000002e7b226e223a322c2270617468223a5b2250686f746f73222c22622e747874225d2c22\
    776879223a22676f6e65227d0000002f7b226e223a332c2270617468223a5b2250686f746f73222c22456d707479225d2c22666f6c646572223a\
    747275657d";

fn example() -> Vec<u8> {
    let hex = EXAMPLE.as_bytes().chunks(2);
    hex.map(|two| u8::from_str_radix(std::str::from_utf8(two).unwrap(), 16).unwrap()).collect()
}

fn records(mut stream: &[u8]) -> Vec<&[u8]> {
    let mut all = vec![];
    while !stream.is_empty() {
        let (length, rest) = stream.split_at(4);
        let (record, rest) = rest.split_at(u32::from_be_bytes(length.try_into().unwrap()) as usize);
        all.push(record);
        stream = rest;
    }
    all
}

#[test]
fn a_whole_stream_is_read_and_written_the_same() {
    let bytes = example();
    assert_eq!((bytes.len(), bytes[0]), (351, FILES));
    let all = records(&bytes[1..]);
    assert_eq!(all.len(), 8);
    let start: Start = parse(all[0]).unwrap();
    assert_eq!(start.batch, BATCH);
    let heads: Vec<Head> = [1, 2, 6, 7].map(|at| parse(all[at]).unwrap()).into();
    let path = |parts: &[&str]| parts.iter().map(|part| part.to_string()).collect::<Vec<_>>();
    assert_eq!(heads, [
        Head { n: 0, path: path(&["Photos"]), folder: true, ..Head::default() },
        Head { n: 1, path: path(&["Photos", "a.txt"]), size: 3, time: 1_766_880_000_000, ..Head::default() },
        Head { n: 2, path: path(&["Photos", "b.txt"]), why: Some(Why::Gone), ..Head::default() },
        Head { n: 3, path: path(&["Photos", "Empty"]), folder: true, ..Head::default() },
    ]);
    assert_eq!((all[3], all[4]), (&b"abc"[..], &b""[..]));
    let tail: Tail = parse(all[5]).unwrap();

    let again = [
        vec![FILES], frame(&start), frame(&heads[0]), frame(&heads[1]), piece(b"abc"), piece(b""), frame(&tail),
        frame(&heads[2]), frame(&heads[3]),
    ];
    assert_eq!(again.concat(), bytes);
}

/// Counts what this thread holds, and the most that it ever held.
struct Counting;

thread_local! {
    static HELD: Cell<(isize, isize)> = const { Cell::new((0, 0)) };
}

fn count(change: isize) {
    // It is called at the end of a thread too, when there is nothing left to count with.
    HELD.try_with(|held| {
        let now = held.get().0 + change;
        held.set((now, held.get().1.max(now)));
    }).ok();
}

// SAFETY: everything is done by the allocator of the system, with the same arguments.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size() as isize);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        count(-(layout.size() as isize));
        unsafe { System.dealloc(at, layout) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

/// The most memory that reading this as a `T` needs, in bytes. What was understood is written and read the same.
fn read<T: DeserializeOwned + Serialize + PartialEq + Debug>(body: &[u8]) -> isize {
    let before = HELD.with(|held| {
        held.set((held.get().0, held.get().0));
        held.get().0
    });
    let understood = parse::<T>(body);
    let most = HELD.with(|held| held.get().1) - before;
    if let Some(understood) = understood {
        assert_eq!(parse::<T>(&frame(&understood)[4..]), Some(understood));
    }
    most
}

fn read_all(body: &[u8]) -> isize {
    if let Some(tail) = parse::<Tail>(body) {
        tail.check().ok();
    }
    [read::<Head>(body), read::<Tail>(body), read::<Start>(body), read::<Post>(body)].into_iter().max().unwrap()
}

#[test]
fn damaged_records_do_no_harm() {
    let bytes = example();
    let mut good: Vec<Vec<u8>> = records(&bytes[1..]).into_iter().map(<[u8]>::to_vec).collect();
    let messages: Vec<serde_json::Value> = serde_json::from_str(include_str!("messages.json")).unwrap();
    good.extend(messages.iter().filter(|line| line["to"] == "files").map(|line| line["json"].to_string().into_bytes()));
    // Random enough for this, and the same in every run (xorshift).
    let mut dice = 0x9e37_79b9_7f4a_7c15_u64;
    let mut below = |end: usize| {
        dice ^= dice << 13;
        dice ^= dice >> 7;
        dice ^= dice << 17;
        (dice >> 16) as usize % end.max(1)
    };
    const NUMBERS: [&str; 6] = ["-1", "4294967296", "18446744073709551616", "1e999", "0.5", "null"];
    let mut most = 0;
    for _ in 0..20_000 {
        let mut body = good[below(good.len())].clone();
        match below(3) {
            0 => body.truncate(below(body.len())),
            1 => for _ in 0..=below(4) {
                if !body.is_empty() {
                    let at = below(body.len());
                    body[at] ^= 1 << below(8);
                }
            },
            _ => {
                let digits: Vec<usize> = (0..body.len()).filter(|at| body[*at].is_ascii_digit()).collect();
                if !digits.is_empty() {
                    let at = digits[below(digits.len())];
                    body.splice(at..=at, NUMBERS[below(NUMBERS.len())].bytes());
                }
            }
        }
        most = most.max(read_all(&body));
    }
    // As much as fits into a head: many tiny parts of a path, and lists inside of lists.
    let parts = (MAX_HEAD - 32) / 3;
    let path = format!(r#"{{"n":1,"path":[{}""]}}"#, r#""","#.repeat(parts));
    assert!(path.len() <= MAX_HEAD && parse::<Head>(path.as_bytes()).is_some());
    let misses = format!(r#"{{"t":"over","batch":"","done":0,"failed":[{}0]}}"#, "0,".repeat(MAX_HEAD / 2 - 40));
    let deep = format!(r#"{{"n":1,"path":{}"#, "[".repeat(MAX_HEAD - 32));
    for body in [path, misses, deep] {
        most = most.max(read_all(body.as_bytes()));
    }
    println!("at most {} KB of memory for one record", most / 1024);
    assert!(most < 2 << 20, "{most} bytes");
}
