//! Several devices and a pretended Google.

use nodedesk_account::pretend::{allow, Fault, Person, Server};
use nodedesk_account::{Account, Browser, Client, Google, Me, Problem, Safe, State, Status, Tokens, Wait};
use serde_json::json;
use std::future::Future;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::watch;
use tokio::time::{sleep, timeout};

const ANN: &str = "ann@example.com";
const BOB: &str = "bob@example.com";

/// A folder that is gone after the test.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let name = format!("nodedesk-account-{}-{}", std::process::id(), COUNT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn id(letter: char) -> String {
    letter.to_string().repeat(64)
}

/// A PC with this letter as its key and its machine.
fn pc(letter: char) -> Me {
    let name = format!("PC {letter}");
    Me { id: id(letter), name, platform: "windows".into(), version: "2.0.0".into(), machine: format!("m{letter}") }
}

fn phone(letter: char) -> Me {
    Me { name: format!("Phone {letter}"), platform: "android".into(), ..pc(letter) }
}

fn names(account: &Account) -> Vec<String> {
    account.devices().into_iter().map(|device| device.name).collect()
}

/// Waits until it is so.
async fn soon(account: &Account, what: &str, is: impl Fn(&Account) -> bool) {
    let mut changes = account.changes();
    let wait = async { while !is(account) && changes.changed().await.is_ok() {} };
    let state = || format!("{what}: {:?} {:?}", account.status(), names(account));
    assert!(timeout(Duration::from_secs(25), wait).await.is_ok(), "{}", state());
}

async fn signed_out(account: &Account, why: Option<Problem>) {
    soon(account, "signed out", |account| account.status().state == State::Out).await;
    let status = account.status();
    assert_eq!((status.problem, status.email, account.devices().len()), (why, None, 0));
}

/// Several things at once take no longer than the longest.
async fn both<A, B>(a: impl Future<Output = A>, b: impl Future<Output = B>) -> (A, B) {
    tokio::join!(a, b)
}

#[tokio::test(flavor = "multi_thread")]
async fn devices_of_one_account_see_each_other_and_nobody_else() {
    let (one, two, three, four) = (Folder::new(), Folder::new(), Folder::new(), Folder::new());
    let google = Server::start(0).await.unwrap();
    let a = google.sign_in(&one.0, pc('a'), ANN).await;
    let status = a.status();
    assert_eq!((status.state, status.email.as_deref(), status.problem), (State::In, Some(ANN), None));
    assert!(names(&a).is_empty() && !a.knows(&id('a')), "a device is not in its own list");

    let b = google.sign_in(&two.0, phone('b'), ANN).await;
    let bob = google.sign_in(&three.0, pc('c'), "bob@example.com").await;
    assert_eq!(names(&b), ["PC a"]);
    assert!(b.newcomers().is_empty(), "everything is old for a device that has just signed in");
    assert_eq!((names(&bob).len(), a.knows(&id('b'))), (0, false));

    // Somebody knocks who is not known yet.
    assert!(a.finds(&id('b')).await && a.knows(&id('b')));
    let devices = a.devices();
    assert_eq!((devices[0].name.as_str(), devices[0].platform.as_str(), devices[0].used), ("Phone b", "android", None));
    assert_eq!(a.newcomers(), devices);
    assert!(a.newcomers().is_empty(), "each is new only once");

    let begin = Instant::now();
    assert!(!a.finds(&id('c')).await, "Bob's PC is a stranger");
    assert!(begin.elapsed() < Duration::from_secs(10));

    // More devices than Google gives at a time, and files that are no devices.
    google.add(ANN, json!({ "id": "x", "name": "Nonsense" }));
    google.add(ANN, json!({}));
    for letter in ['1', '2', '3', '4', '5'] {
        google.add(ANN, json!({ "id": id(letter), "name": format!("PC {letter}"), "platform": "windows" }));
    }
    let c = google.sign_in(&four.0, pc('d'), ANN).await;
    assert_eq!(names(&c), ["PC 1", "PC 2", "PC 3", "PC 4", "PC 5", "PC a", "Phone b"]);
    // The one that was used last comes first, also after a restart.
    c.used(&id('3'));
    assert_eq!(names(&c)[0], "PC 3");
    drop(c);
    let c = google.sign_in(&four.0, pc('d'), ANN).await;
    assert_eq!(names(&c)[..2], ["PC 3", "PC 1"]);
    c.refresh();
    soon(&c, "used", |c| c.devices()[0].used.is_some()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_that_signed_in_just_now_is_found_although_google_is_late() {
    let (one, two) = (Folder::new(), Folder::new());
    let google = Server::start(0).await.unwrap();
    let a = google.sign_in(&one.0, pc('a'), ANN).await;
    google.fault(Fault::Late(Duration::from_secs(3)));
    let b = google.sign_in(&two.0, phone('b'), ANN).await;
    // Its own file is not in the list either. That alone does not mean that somebody removed it.
    b.refresh();
    let before = google.asked();
    let many: Vec<_> = (0..50).map(|_| tokio::spawn({ let a = a.clone(); async move { a.finds(&id('b')).await } })).collect();
    for one in many {
        assert!(one.await.unwrap());
    }
    assert!(google.asked() - before < 8, "fifty who wait share the requests: {}", google.asked() - before);
    assert_eq!(b.status().state, State::In);
    assert_eq!(google.entries(ANN).len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn names_are_changed_for_everybody() {
    let (one, two) = (Folder::new(), Folder::new());
    let google = Server::start(0).await.unwrap();
    let a = google.sign_in(&one.0, pc('a'), ANN).await;
    let b = google.sign_in(&two.0, phone('b'), ANN).await;
    a.watched(true);
    soon(&a, "sees the phone", |a| a.knows(&id('b'))).await;
    b.rename(&id('a'), "  Office\n").await.unwrap();
    assert_eq!((names(&b), names(&a)), (vec!["Office".into()], vec!["Phone b".to_string()]));
    a.rename(&id('b'), &"ş".repeat(80)).await.unwrap();
    assert_eq!(names(&a), ["ş".repeat(32)]);
    soon(&a, "its own name", |a| a.name() == "Office").await;
    // It keeps the name although it writes its own entry again.
    drop(a);
    let a = google.sign_in(&one.0, Me { version: "2.0.1".into(), name: "PC new".into(), ..pc('a') }, ANN).await;
    a.watched(true);
    let version = || google.entries(ANN).iter().any(|entry| entry["version"] == "2.0.1" && entry["called"] == "Office");
    for _ in 0..200 {
        if version() {
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    assert!(version(), "{:?}", google.entries(ANN));
    assert_eq!(a.name(), "Office");
    a.rename(&id('a'), "").await.unwrap();
    assert_eq!(a.name(), "PC new");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_that_google_has_not_heard_of_can_be_stopped() {
    let (one, two) = (Folder::new(), Folder::new());
    let google = Server::start(0).await.unwrap();
    let a = google.sign_in(&one.0, pc('a'), ANN).await;
    let _b = google.sign_in(&two.0, phone('b'), ANN).await;
    assert!(a.finds(&id('b')).await);
    let before = google.entries(ANN);
    let change = a.remove(&id('b'));
    a.stop_changes();
    assert_eq!(change.await, Err(Problem::Cancelled), "stopped before it began");
    assert_eq!(a.rename(&id('b'), "").await, Ok(()), "the next one goes on");
    google.fault(Fault::Silent);
    for remove in [false, true] {
        let change = tokio::spawn(if remove { a.remove(&id('b')) } else { a.rename(&id('b'), "Mine") });
        sleep(Duration::from_millis(200)).await;
        assert!(!change.is_finished());
        a.stop_changes();
        assert_eq!(timeout(Duration::from_secs(1), change).await.unwrap().unwrap(), Err(Problem::Cancelled));
    }
    google.fault(Fault::None);
    sleep(Duration::from_millis(200)).await;
    assert_eq!(google.entries(ANN), before);
    assert_eq!(names(&a), ["Phone b"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_is_removed_or_leaves_is_gone_for_everybody() {
    let (one, two, three) = (Folder::new(), Folder::new(), Folder::new());
    let google = Server::start(0).await.unwrap();
    let a = google.sign_in(&one.0, pc('a'), ANN).await;
    let b = google.sign_in(&two.0, phone('b'), ANN).await;
    let c = google.sign_in(&three.0, pc('c'), ANN).await;
    assert!(both(a.finds(&id('b')), a.finds(&id('c'))).await == (true, true));

    a.remove(&id('b')).await.unwrap();
    assert!(!a.knows(&id('b')) && !a.finds(&id('b')).await);
    b.watched(true);
    signed_out(&b, Some(Problem::Removed)).await;
    // It can come back at any time.
    b.sign_in(async { Ok(()) });
    soon(&b, "back", |b| b.status().state == State::In).await;
    assert!(a.finds(&id('b')).await);

    c.sign_out();
    signed_out(&c, None).await;
    a.watched(true);
    soon(&a, "one left", |a| !a.knows(&id('c')) && a.knows(&id('b'))).await;
    assert_eq!(google.entries(ANN).len(), 2);

    // Removing the own device is the same as signing out.
    a.remove(&id('a')).await.unwrap();
    signed_out(&a, None).await;
    assert!(!a.knows(&id('b')) && !a.finds(&id('b')).await, "a PC that is signed out knows nobody");
}

/// Lets this device in as the person who allowed it last, as the browser does. While it is shut, everybody waits.
struct Door {
    person: Mutex<Option<&'static str>>,
    open: watch::Sender<bool>,
}

impl Door {
    fn new() -> Arc<Self> {
        Arc::new(Self { person: Mutex::default(), open: watch::Sender::new(true) })
    }

    fn enter(self: &Arc<Self>, account: &Account, person: &'static str) {
        let door = self.clone();
        account.sign_in(async move {
            *door.person.lock().unwrap() = Some(person);
            Ok(())
        });
    }
}

impl Tokens for Door {
    fn token<'a>(&'a self, _: Option<&'a str>, refused: Option<&'a str>) -> Wait<'a, Result<String, Problem>> {
        Box::pin(async move {
            self.open.subscribe().wait_for(|open| *open).await.ok();
            if refused.is_some() {
                return Err(Problem::Ended);
            }
            self.person.lock().unwrap().map(|person| format!("person:{person}")).ok_or(Problem::Ended)
        })
    }

    fn forget(&self) {
        *self.person.lock().unwrap() = None;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_changes_the_account_while_google_is_slow_is_gone_from_the_old_one() {
    let folder = Folder::new();
    let google = Server::start(0).await.unwrap();
    let door = Door::new();
    let a = Account::open(&folder.0, pc('a'), google.google(), door.clone(), |_| ());
    // The list does not have the entry yet.
    google.fault(Fault::Late(Duration::from_secs(600)));
    door.enter(&a, ANN);
    // The second time it is the same account.
    for _ in 0..2 {
        soon(&a, "signed in", |a| a.status().state == State::In).await;
        door.open.send_replace(false);
        a.refresh();
        while door.open.receiver_count() == 0 {
            sleep(Duration::from_millis(10)).await;
        }
        // This waits for that look, and then it is too late for it.
        let rename = tokio::spawn(a.rename(&id('b'), "Desk"));
        sleep(Duration::from_millis(100)).await;
        a.sign_out();
        signed_out(&a, None).await;
        // A person is much slower.
        sleep(Duration::from_millis(100)).await;
        door.enter(&a, BOB);
        sleep(Duration::from_millis(100)).await;
        door.open.send_replace(true);
        soon(&a, "signed in again", |a| a.status().state == State::In).await;
        assert_eq!((google.entries(ANN).len(), google.entries(BOB).len()), (0, 1));
        assert_eq!(rename.await.unwrap(), Err(Problem::Ended));
    }
    let before = google.asked();
    a.refresh();
    while google.asked() == before {
        sleep(Duration::from_millis(50)).await;
    }
    sleep(Duration::from_millis(500)).await;
    assert_eq!((a.status().state, a.status().problem), (State::In, None), "the entry is not the deleted one");
}

/// Signs in and out again while Google does not hear it.
async fn leaves_unheard(google: &Server, folder: &Folder, door: &Arc<Door>) -> Account {
    google.fault(Fault::None);
    let a = Account::open(&folder.0, pc('a'), google.google(), door.clone(), |_| ());
    door.enter(&a, ANN);
    soon(&a, "signed in", |a| a.status().state == State::In).await;
    google.fault(Fault::Broken);
    a.sign_out();
    signed_out(&a, None).await;
    soon(&a, "says so", |a| a.status().problem == Some(Problem::Leaving)).await;
    assert!(door.person.lock().unwrap().is_some() && google.entries(ANN).len() == 1);
    a
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_signs_out_without_google_is_gone_as_soon_as_it_is_back() {
    let (folder, door) = (Folder::new(), Door::new());
    let google = Server::start(0).await.unwrap();
    let a = leaves_unheard(&google, &folder, &door).await;
    assert!(!a.knows(&id('b')) && a.devices().is_empty(), "it lets nobody in meanwhile");
    // Somebody begins to sign in and does not want to after all.
    a.sign_in(std::future::pending());
    assert_eq!((a.status().state, a.status().problem), (State::Opening, None));
    a.cancel();
    soon(&a, "still says so", |a| a.status() == Status { state: State::Out, email: None, problem: Some(Problem::Leaving) }).await;
    drop(a);

    // It knows it after a restart too, and does it by itself.
    let a = Account::open(&folder.0, pc('a'), google.google(), door.clone(), |_| ());
    assert_eq!((a.status().state, a.status().problem), (State::Out, Some(Problem::Leaving)));
    google.fault(Fault::None);
    soon(&a, "gone", |a| a.status().problem.is_none()).await;
    assert!(google.entries(ANN).is_empty());
    assert!(door.person.lock().unwrap().is_none(), "nothing lets it into the account any more");
    drop(a);
    let a = Account::open(&folder.0, pc('a'), google.google(), door, |_| ());
    signed_out(&a, None).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_signs_in_again_before_it_was_heard_leaves_nothing_behind() {
    let (folder, door) = (Folder::new(), Door::new());
    let google = Server::start(0).await.unwrap();
    for person in [BOB, ANN] {
        let a = leaves_unheard(&google, &folder, &door).await;
        google.fault(Fault::None);
        door.enter(&a, person);
        soon(&a, "signed in again", |a| a.status().state == State::In).await;
        let there = |who| google.entries(who).len();
        assert_eq!((a.status().problem, there(ANN) + there(BOB), there(person)), (None, 1, 1));
        a.sign_out();
        let end = Instant::now() + Duration::from_secs(15);
        while there(person) > 0 || door.person.lock().unwrap().is_some() {
            assert!(Instant::now() < end, "{:?}", google.entries(person));
            sleep(Duration::from_millis(20)).await;
        }
    }
    // Google has ended the sign-in meanwhile. Then there is nothing left that this device could do.
    let a = leaves_unheard(&google, &folder, &door).await;
    google.fault(Fault::Refuse);
    a.refresh();
    soon(&a, "gives up", |a| a.status().problem.is_none()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_stops_signing_in_while_the_entry_is_made_leaves_none_behind() {
    let google = Server::start(0).await.unwrap();
    let door = Door::new();
    // The PC cancels, and the phone signs out.
    for stop in [Account::cancel, Account::sign_out] {
        let folder = Folder::new();
        let a = Account::open(&folder.0, pc('a'), google.google(), door.clone(), |_| ());
        for again in [false, true] {
            // Google makes the entry, and nobody hears of it.
            google.fault(Fault::Flaky);
            door.enter(&a, ANN);
            while google.entries(ANN).is_empty() {
                sleep(Duration::from_millis(5)).await;
            }
            assert_eq!(a.status().state, State::Opening);
            stop(&a);
            signed_out(&a, None).await;
            google.fault(Fault::None);
            if again {
                sleep(Duration::from_millis(100)).await;
                door.enter(&a, ANN);
                soon(&a, "signed in", |a| a.status().state == State::In).await;
                a.sign_out();
            }
            let end = Instant::now() + Duration::from_secs(15);
            while !google.entries(ANN).is_empty() || door.person.lock().unwrap().is_some() {
                assert!(Instant::now() < end, "{:?}", google.entries(ANN));
                sleep(Duration::from_millis(20)).await;
            }
        }
    }
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn a_list_that_another_program_holds_at_the_start_counts_as_soon_as_it_is_free() {
    use std::os::windows::fs::OpenOptionsExt;
    let folder = Folder::new();
    let google = Server::start(0).await.unwrap();
    drop(google.sign_in(&folder.0, pc('a'), ANN).await);
    let held = loop {
        match std::fs::OpenOptions::new().read(true).share_mode(0).open(folder.0.join("account.json")) {
            Ok(file) => break file,
            // The last look may still write it.
            Err(_) => sleep(Duration::from_millis(20)).await,
        }
    };
    let a = Account::open(&folder.0, pc('a'), google.google(), Arc::new(Person(ANN.into())), |_| ());
    assert_eq!(a.status().state, State::Out);
    drop(held);
    soon(&a, "signed in although nobody did anything", |a| a.status().state == State::In).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_installation_takes_the_place_of_the_old_one() {
    let (one, two) = (Folder::new(), Folder::new());
    let google = Server::start(0).await.unwrap();
    drop(google.sign_in(&one.0, pc('a'), ANN).await);
    let b = google.sign_in(&two.0, Me { machine: "ma".into(), ..pc('b') }, ANN).await;
    assert!(names(&b).is_empty());
    assert_eq!(google.entries(ANN).len(), 1);
    // The old one, should it still run somewhere, does not come back by itself.
    let a = google.sign_in(&one.0, pc('a'), ANN).await;
    signed_out(&a, Some(Problem::Removed)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn without_google_the_last_list_counts() {
    let (one, two) = (Folder::new(), Folder::new());
    let google = Server::start(0).await.unwrap();
    let a = google.sign_in(&one.0, pc('a'), ANN).await;
    let b = google.sign_in(&two.0, phone('b'), ANN).await;
    assert!(a.finds(&id('b')).await);
    drop((a, b));

    let nowhere = Google::at("http://127.0.0.1:9");
    let a = Account::open(&one.0, pc('a'), nowhere, Arc::new(Person(ANN.into())), |_| ());
    assert!(a.knows(&id('b')), "at once");
    soon(&a, "says so", |a| a.status().problem == Some(Problem::NoInternet)).await;
    assert_eq!((a.status().state, a.status().email.as_deref()), (State::In, Some(ANN)));
    let begin = Instant::now();
    assert!(!a.finds(&id('c')).await);
    assert!(begin.elapsed() < Duration::from_secs(10));
    assert_eq!(a.rename(&id('b'), "Mine").await, Err(Problem::NoInternet));
    assert_eq!(a.remove(&id('b')).await, Err(Problem::NoInternet));
    assert!(a.knows(&id('b')));
    drop(a);

    // Google has too much to do, and then it is well again.
    google.fault(Fault::Broken);
    let a = google.sign_in(&one.0, pc('a'), ANN).await;
    soon(&a, "says so too", |a| a.status().problem == Some(Problem::Failed)).await;
    assert!(a.knows(&id('b')));
    google.fault(Fault::None);
    a.refresh();
    soon(&a, "is well", |a| a.status().problem.is_none()).await;

    // Signing out works all the same.
    google.fault(Fault::Broken);
    a.sign_out();
    signed_out(&a, None).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bad_line_keeps_nobody_out() {
    let (one, two) = (Folder::new(), Folder::new());
    let google = Server::start(0).await.unwrap();
    google.fault(Fault::Flaky);
    let a = google.sign_in(&one.0, pc('a'), ANN).await;
    assert_eq!((a.status().state, a.status().problem), (State::In, None));
    // The entry was made twice, because nobody heard that the first time had worked.
    let end = Instant::now() + Duration::from_secs(20);
    while google.entries(ANN).len() != 1 {
        assert!(Instant::now() < end, "{:?}", google.entries(ANN));
        sleep(Duration::from_millis(50)).await;
    }
    let b = google.sign_in(&two.0, phone('b'), ANN).await;
    assert_eq!(names(&b), ["PC a"]);
    assert!(a.finds(&id('b')).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sign_in_that_google_ended_lets_nobody_in() {
    let (one, two) = (Folder::new(), Folder::new());
    let google = Server::start(0).await.unwrap();
    let a = google.sign_in(&one.0, pc('a'), ANN).await;
    drop(google.sign_in(&two.0, phone('b'), ANN).await);
    assert!(a.finds(&id('b')).await);
    google.fault(Fault::Refuse);
    a.refresh();
    signed_out(&a, Some(Problem::Ended)).await;
    assert!(!a.knows(&id('b')));
    drop(a);
    let a = Account::open(&one.0, pc('a'), google.google(), Arc::new(Person(ANN.into())), |_| ());
    assert_eq!((a.status().state, a.knows(&id('b'))), (State::Out, false), "also after a restart");
}

/// A credential store that only lasts as long as the test.
#[derive(Clone, Default)]
struct Drawer(Arc<Mutex<Option<String>>>);

impl Safe for Drawer {
    fn read(&self) -> std::io::Result<Option<String>> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn write(&self, secret: &str) -> std::io::Result<()> {
        *self.0.lock().unwrap() = Some(secret.into());
        Ok(())
    }
    fn clear(&self) -> std::io::Result<()> {
        *self.0.lock().unwrap() = None;
        Ok(())
    }
}

fn browser(google: &Server, id: &str, drawer: &Drawer) -> Arc<Browser> {
    let client = Client { id: id.into(), secret: "not secret".into() };
    Arc::new(Browser::new(google.google(), client, Box::new(drawer.clone()), |line| println!("{line}")))
}

fn sign_in(account: &Account, browser: &Arc<Browser>) {
    let browser = browser.clone();
    let open = |page: &str| {
        let page = page.to_string();
        tokio::spawn(async move { allow(&page).await });
        true
    };
    account.sign_in(async move { browser.ask(open).await });
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pc_signs_in_with_the_browser() {
    let folder = Folder::new();
    let google = Server::start(0).await.unwrap();
    let drawer = Drawer::default();
    let door = browser(&google, "nodedesk", &drawer);
    let account = Account::open(&folder.0, pc('a'), google.google(), door.clone(), |_| ());

    // The person refuses first.
    google.person(None);
    sign_in(&account, &door);
    assert_eq!(account.status().state, State::Opening);
    signed_out(&account, Some(Problem::Cancelled)).await;
    assert_eq!((door.page(), drawer.read().unwrap()), (None, None));

    google.person(Some("bob@example.com"));
    sign_in(&account, &door);
    soon(&account, "signed in", |account| account.status().state == State::In).await;
    assert_eq!(account.status().email.as_deref(), Some("bob@example.com"));
    assert!(drawer.read().unwrap().unwrap().starts_with("refresh-"));
    // A second click changes nothing.
    sign_in(&account, &door);
    assert_eq!(account.status().state, State::In);

    // A token that Google does not accept any more is replaced without the person.
    let token = door.token(None, None).await.unwrap();
    assert_eq!(door.token(None, None).await.as_ref(), Ok(&token));
    assert_ne!(door.token(None, Some(&token)).await.unwrap(), token);
    drop(account);
    let door = browser(&google, "nodedesk", &drawer);
    let account = Account::open(&folder.0, pc('a'), google.google(), door.clone(), |_| ());
    account.rename(&id('a'), "Desk").await.unwrap();
    assert_eq!(google.entries("bob@example.com")[0]["called"], "Desk");

    // The person takes back the permission at Google.
    google.end();
    account.refresh();
    signed_out(&account, Some(Problem::Ended)).await;
    assert_eq!(drawer.read().unwrap(), None);

    // Signing out leaves nothing behind, here and there.
    sign_in(&account, &door);
    soon(&account, "signed in again", |account| account.status().state == State::In).await;
    account.sign_out();
    signed_out(&account, None).await;
    for _ in 0..100 {
        if drawer.read().unwrap().is_none() {
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    assert_eq!((drawer.read().unwrap(), google.entries("bob@example.com").len()), (None, 0));

    let unknown = browser(&google, "", &drawer);
    sign_in(&account, &unknown);
    signed_out(&account, Some(Problem::Unavailable)).await;
    // There is no browser.
    account.sign_in(async move { door.ask(|_| false).await });
    signed_out(&account, Some(Problem::Failed)).await;
}

#[test]
fn a_machine_is_always_called_the_same() {
    let machine = Me::machine("something of this PC");
    assert_eq!((machine.len(), &machine), (32, &Me::machine("something of this PC")));
    assert_ne!(machine, Me::machine("something of another PC"));
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_answer_to_the_right_question_counts() {
    let folder = Folder::new();
    let google = Server::start(0).await.unwrap();
    let drawer = Drawer::default();
    let door = browser(&google, "nodedesk", &drawer);
    let account = Account::open(&folder.0, pc('a'), google.google(), door.clone(), |_| ());
    let begin = |account: &Account| {
        let door = door.clone();
        account.sign_in(async move { door.ask(|_| true).await });
    };
    begin(&account);
    let page = shown(&door).await;
    let back = page.split("127.0.0.1%3A").nth(1).unwrap().split('&').next().unwrap();
    // Something else on this PC tries to sign it in to its own account, and browsers open connections for nothing.
    let quiet = tokio::net::TcpStream::connect(format!("127.0.0.1:{back}")).await.unwrap();
    for wrong in ["/?state=guess&code=code-1", "/?code=code-1", "/favicon.ico", "/x?error=access_denied"] {
        assert!(get(back, wrong).await.starts_with("HTTP/1.1 404 "), "{wrong}");
    }
    assert_eq!((account.status().state, door.page().as_ref()), (State::Opening, Some(&page)));

    // The page can be opened once more. Then the person does not want to any more.
    begin(&account);
    let next = loop {
        let next = shown(&door).await;
        if next != page {
            break next;
        }
        sleep(Duration::from_millis(20)).await;
    };
    account.cancel();
    signed_out(&account, None).await;
    for _ in 0..100 {
        if door.page().is_none() {
            break;
        }
        sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(door.page(), None);
    // Allowing it afterwards does nothing.
    allow(&next).await;
    sleep(Duration::from_millis(300)).await;
    assert_eq!((account.status().state, drawer.read().unwrap()), (State::Out, None));
    drop(quiet);

    // In the end the person sees in the browser that it worked.
    begin(&account);
    let page = shown(&door).await;
    let back = page.split("127.0.0.1%3A").nth(1).unwrap().split('&').next().unwrap();
    let state = page.split("state=").nth(1).unwrap().split('&').next().unwrap();
    let answer = get(back, &format!("/?state={state}&code=wrong")).await;
    assert!(answer.contains("That did not work"), "{answer}");
    signed_out(&account, Some(Problem::Failed)).await;
}

/// The page that is open at the moment.
async fn shown(door: &Browser) -> String {
    loop {
        if let Some(page) = door.page() {
            return page;
        }
        sleep(Duration::from_millis(20)).await;
    }
}

async fn get(port: &str, path: &str) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = tokio::net::TcpStream::connect(format!("127.0.0.1:{port}")).await.unwrap();
    stream.write_all(format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").as_bytes()).await.unwrap();
    let mut answer = String::new();
    timeout(Duration::from_secs(25), stream.read_to_string(&mut answer)).await.unwrap().unwrap();
    answer
}

#[tokio::test(flavor = "multi_thread")]
async fn strangers_cannot_keep_a_pc_busy() {
    let folder = Folder::new();
    let google = Server::start(0).await.unwrap();
    let a = google.sign_in(&folder.0, pc('a'), ANN).await;
    // The first look comes right after signing in.
    sleep(Duration::from_secs(4)).await;
    let before = google.asked();
    let strangers: Vec<_> = "bcdef0123456789".chars().map(|c| {
        let a = a.clone();
        tokio::spawn(async move { a.finds(&id(c)).await })
    }).collect();
    for stranger in strangers {
        assert!(!stranger.await.unwrap());
    }
    assert!((1..=4).contains(&(google.asked() - before)), "{}", google.asked() - before);
}
