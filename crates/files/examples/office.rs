//! A pretended PC for trying files with the phone app in the emulator. It takes files and sends some.
//!
//! `cargo run --example office -- <folder>` is a pretended Google at port 8811 and a PC of Ann with the name Office. It
//! needs a phone app that was built with `-Pgoogle=http://10.0.2.2:8811`. What the phone sends lands in
//! `<folder>/Downloads`. Lines that somebody types: `send <path>` sends to every phone of Ann, `now` shows what happens.

use nodedesk_account::{pretend::Server, Me};
use nodedesk_files::{Files, Past, Place, Thing};
use nodedesk_link::{Link, Net};
use nodedesk_wire::End;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::mpsc::unbounded_channel;

struct Office(PathBuf);

impl Place for Office {
    fn downloads(&self) -> Option<PathBuf> {
        Some(self.0.join("Downloads"))
    }
    fn free(&self, _: &Path) -> Option<u64> {
        Some(1 << 40)
    }
    fn hide(&self, _: &Path) {}
    fn busy(&self, _: bool) {}
    fn alone(&self) -> bool {
        true
    }
    fn changed(&self) {}
    fn over(&self, past: &Past) {
        println!("over: {past:?}");
    }
}

fn main() {
    let folder = PathBuf::from(std::env::args().nth(1).expect("a folder"));
    std::fs::create_dir_all(folder.join("Downloads")).unwrap();
    tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap().block_on(run(folder));
}

async fn run(folder: PathBuf) {
    let google = Server::start(8811).await.unwrap();
    let link = Link::open(&nodedesk_link::new_key(), Net::Public).await.unwrap();
    let me = Me { id: link.id(), name: "Office".into(), platform: "windows".into(), version: "2".into(), machine: "office".into() };
    let account = google.sign_in(&folder, me, "ann@example.com").await;
    account.watched(true);
    let files = Files::start(link.clone(), account.clone(), &folder, Arc::new(Office(folder.clone())), |line| println!("{line}"));
    let (taker, list) = (files.clone(), account.clone());
    tokio::spawn(async move {
        while let Some(arrival) = link.accept().await {
            let (taker, list) = (taker.clone(), list.clone());
            tokio::spawn(async move {
                let Some(knock) = arrival.knock().await else { return };
                let device = knock.id();
                if !list.finds(&device).await {
                    return knock.end(End::Removed);
                }
                if !knock.brings_files() {
                    // Somebody has opened the list on the phone.
                    taker.there(Some(&device));
                    return knock.end(End::Closed);
                }
                if let Ok((session, out, inn)) = knock.welcome().await {
                    taker.came(session, out, inn);
                }
            });
        }
    });
    println!("ready");
    let (lines, mut typed) = unbounded_channel();
    std::thread::spawn(move || std::io::stdin().lines().map_while(Result::ok).try_for_each(|line| lines.send(line)));
    while let Some(line) = typed.recv().await {
        match line.split_once(' ') {
            Some(("send", path)) => {
                for phone in account.devices().iter().filter(|device| device.platform == "android") {
                    println!("{} {:?}", phone.name, files.send(&phone.id, vec![Thing::At(path.trim().into())]));
                }
            }
            _ => println!("{:?}", files.now()),
        }
    }
}
