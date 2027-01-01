//! A native PC and the browser module meet through a public forwarding server.

use nodedesk_link::{Link, Net};
use nodedesk_wire::{frame, parse, End, Picture, SoundFormat, SoundPacket, ToHost, PICTURES, SOUND, VERSION};
use serde_json::json;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;
use tokio::time::{sleep, timeout};

const SOON: Duration = Duration::from_secs(40);

async fn soon<T>(what: &str, future: impl std::future::Future<Output = T>) -> T {
    timeout(SOON, future).await.unwrap_or_else(|_| panic!("{what} took too long"))
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "uses the internet and a built browser module"]
async fn a_browser_exchanges_messages_pictures_and_sound() {
    let module = std::env::var("NODEDESK_WEB_MODULE").expect("build the module and set NODEDESK_WEB_MODULE");
    let pc = Link::open(&nodedesk_link::new_key(), Net::Public).await.unwrap();
    soon("finding a forwarding server", async { while !pc.has_internet() { sleep(Duration::from_millis(50)).await } }).await;
    let host = pc.clone();
    let accepting = tokio::spawn(async move {
        let arrival = soon("the browser at the door", host.accept()).await.unwrap();
        let knock = soon("its key", arrival.knock()).await.unwrap();
        let (session, mut out, mut inn) = soon("the welcome", knock.welcome()).await.unwrap();
        let hello = parse::<ToHost>(&soon("the greeting", inn.next()).await.unwrap()).unwrap();
        assert!(matches!(hello, ToHost::Hello { version: VERSION, mends: true, .. }));
        session.mend();
        let welcome = json!({
            "t": "welcome", "version": VERSION, "name": "Test PC", "displays": [], "display": 0, "mends": true,
        });
        out.send(&frame(&welcome)).await.unwrap();

        let mut pictures = session.open(PICTURES).await.unwrap();
        for id in 1..=2 {
            let picture = Picture { id, key: id == 1, at: 100 + u64::from(id), data: vec![id as u8; 20_000] };
            pictures.send(&picture.to_bytes()).await.unwrap();
            sleep(Duration::from_millis(30)).await;
        }
        pictures.finish();
        let mut sound = session.open(SOUND).await.unwrap();
        let format = SoundFormat { rate: 48_000, channels: 2, config: "ESE=".into() };
        sound.send(&frame(&format)).await.unwrap();
        for at in 1..=2 {
            sound.send(&SoundPacket { at, data: vec![at as u8; 24] }.to_bytes()).await.unwrap();
            sleep(Duration::from_millis(30)).await;
        }
        sound.finish();

        let (mut answered, mut asked, mut heard_sound) = (false, false, false);
        while !(answered && asked && heard_sound) {
            match parse::<ToHost>(&soon("an answer", inn.next()).await.unwrap()) {
                Some(ToHost::Ack { id: 1, .. }) => {}
                Some(ToHost::Ack { id: 2, .. }) => answered = true,
                Some(ToHost::NeedKey) => asked = true,
                Some(ToHost::Sound { on: false }) => heard_sound = true,
                other => panic!("unexpected message: {other:?}"),
            }
        }
        out.send(&frame(&json!({ "t": "screen", "state": "shown" }))).await.unwrap();
        session.end(End::EndedThere);
        host.close().await;
    });

    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/browser.mjs");
    let child = Command::new("node")
        .arg(script)
        .arg(pc.id())
        .env("NODEDESK_WEB_MODULE", module)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let output = soon("the browser's end", child.wait_with_output()).await.unwrap();
    println!("{}", String::from_utf8_lossy(&output.stdout));
    eprintln!("{}", String::from_utf8_lossy(&output.stderr));
    if !output.status.success() {
        accepting.abort();
        pc.close().await;
        panic!("the browser side failed");
    }
    soon("the PC's end", accepting).await.unwrap();
    pc.close().await;
}
