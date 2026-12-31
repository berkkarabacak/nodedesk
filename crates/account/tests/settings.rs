//! The settings of a person on several devices, with a pretended Google.

use nodedesk_account::pretend::{Fault, Server};
use nodedesk_account::{Account, Me, State};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;
use tokio::time::{sleep, timeout};

const ANN: &str = "ann@example.com";
const BOB: &str = "bob@example.com";

/// A folder that is gone after the test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("nodedesk-settings-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn device(letter: char) -> Me {
    let (id, name) = (letter.to_string().repeat(64), format!("PC {letter}"));
    Me { id, name, platform: "windows".into(), version: "2.0.0".into(), machine: format!("m{letter}") }
}

fn keep(account: &Account, name: &str, value: impl Into<Value>) {
    account.keep(BTreeMap::from([(name.to_string(), value.into())]));
}

/// Looks again and again until its settings are these.
async fn soon(account: &Account, settings: Value) {
    let there = || account.settings().map(|all| json!(all));
    let wait = async {
        while there().as_ref() != Some(&settings) {
            account.refresh();
            sleep(Duration::from_millis(200)).await;
        }
    };
    assert!(timeout(Duration::from_secs(25), wait).await.is_ok(), "{:?} is not {settings}", there());
}

/// Waits until the one file of this person holds these.
async fn at_google(google: &Server, person: &str, settings: Value) {
    let there = || {
        let all: Vec<_> = google.settings(person).iter().map(|text| serde_json::from_str::<BTreeMap<String, Value>>(text).unwrap()).collect();
        let values = |all: &BTreeMap<String, Value>| json!(all.iter().map(|(name, entry)| (name, &entry["value"])).collect::<BTreeMap<_, _>>());
        all.iter().map(values).collect::<Vec<_>>()
    };
    let wait = async { while there() != [settings.clone()] { sleep(Duration::from_millis(100)).await } };
    assert!(timeout(Duration::from_secs(25), wait).await.is_ok(), "{:?} is not {settings}", there());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_setting_goes_to_every_device_of_the_person_and_to_nobody_else() {
    let folders = ["one", "two", "three"].map(Folder::new);
    let google = Server::start(0).await.unwrap();
    let a = google.sign_in(&folders[0].0, device('a'), ANN).await;
    let b = google.sign_in(&folders[1].0, device('b'), ANN).await;
    let bob = google.sign_in(&folders[2].0, device('c'), BOB).await;
    for account in [&a, &b, &bob] {
        soon(account, json!({})).await;
    }
    assert!(google.settings(ANN).is_empty(), "nobody has chosen anything, so there is no file");

    keep(&a, "quality", "sharp");
    at_google(&google, ANN, json!({ "quality": "sharp" })).await;
    soon(&b, json!({ "quality": "sharp" })).await;
    // Both change something at the same time.
    keep(&a, "one", 1);
    keep(&b, "two", 2.5);
    keep(&b, "quality", Value::Null);
    let all = json!({ "quality": null, "one": 1, "two": 2.5 });
    soon(&a, all.clone()).await;
    soon(&b, all.clone()).await;
    at_google(&google, ANN, all.clone()).await;
    soon(&bob, json!({})).await;
    assert!(a.devices().len() == 1 && google.settings(BOB).is_empty(), "the file is no device");

    // It is there after a restart, also before Google has answered.
    drop(a);
    google.fault(Fault::Silent);
    let a = Account::open(&folders[0].0, device('a'), google.google(), std::sync::Arc::new(nodedesk_account::pretend::Person(ANN.into())), |_| ());
    assert_eq!(json!(a.settings()), all);
    // What is changed without a network goes out later.
    keep(&a, "one", 7);
    drop(a);
    google.fault(Fault::None);
    let a = google.sign_in(&folders[0].0, device('a'), ANN).await;
    soon(&b, json!({ "quality": null, "one": 7, "two": 2.5 })).await;

    // Whoever signs out has none, and they are there again later. Another person has their own.
    a.sign_out();
    assert_eq!(a.settings(), None);
    keep(&a, "one", 8);
    let a = google.sign_in(&folders[0].0, device('a'), ANN).await;
    soon(&a, json!({ "quality": null, "one": 7, "two": 2.5 })).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_can_keep_its_settings_to_itself() {
    let folders = ["own", "other"].map(Folder::new);
    let google = Server::start(0).await.unwrap();
    let a = google.sign_in(&folders[0].0, device('a'), ANN).await;
    let b = google.sign_in(&folders[1].0, device('b'), ANN).await;
    soon(&a, json!({})).await;
    soon(&b, json!({})).await;
    a.share(false);
    assert!(!a.shares() && a.settings().is_none());
    keep(&a, "x", 1);
    keep(&b, "x", 2);
    at_google(&google, ANN, json!({ "x": 2 })).await;
    // Also after signing out and a restart.
    a.sign_out();
    drop(a);
    let a = google.sign_in(&folders[0].0, device('a'), ANN).await;
    sleep(Duration::from_secs(1)).await;
    assert!(!a.shares() && a.settings().is_none() && a.status().state == State::In);
    a.share(true);
    soon(&a, json!({ "x": 2 })).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn two_files_become_one_and_a_strange_one_stays_as_it_is() {
    let folders = ["both", "large"].map(Folder::new);
    let google = Server::start(0).await.unwrap();
    google.add_settings(ANN, r#"{"a":{"value":1,"at":5},"b":{"value":1,"at":5}}"#);
    google.add_settings(ANN, r#"{"a":{"value":2,"at":9},"c":{"value":2,"at":1},"d":"damaged"}"#);
    let a = google.sign_in(&folders[0].0, device('a'), ANN).await;
    let all = json!({ "a": 2, "b": 1, "c": 2 });
    soon(&a, all.clone()).await;
    at_google(&google, ANN, all).await;

    let large = format!("\"{}\"", "x".repeat(70_000));
    google.add_settings(BOB, &large);
    let b = google.sign_in(&folders[1].0, device('b'), BOB).await;
    sleep(Duration::from_secs(1)).await;
    assert!(b.settings().is_none() && b.status().problem.is_none());
    assert_eq!(google.settings(BOB), [large]);
}

#[tokio::test(flavor = "multi_thread")]
async fn settings_survive_a_bad_line_and_a_late_list() {
    let folders = ["bad", "late"].map(Folder::new);
    let google = Server::start(0).await.unwrap();
    let a = google.sign_in(&folders[0].0, device('a'), ANN).await;
    soon(&a, json!({})).await;
    google.fault(Fault::Late(Duration::from_secs(4)));
    keep(&a, "x", 1);
    at_google(&google, ANN, json!({ "x": 1 })).await;
    keep(&a, "x", 2);
    at_google(&google, ANN, json!({ "x": 2 })).await;
    google.fault(Fault::Flaky);
    let b = google.sign_in(&folders[1].0, device('b'), ANN).await;
    keep(&a, "y", 3);
    soon(&b, json!({ "x": 2, "y": 3 })).await;
    at_google(&google, ANN, json!({ "x": 2, "y": 3 })).await;
}
