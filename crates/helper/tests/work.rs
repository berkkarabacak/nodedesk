//! The helper with a pretended PC and a pretended AI service.

use nodedesk_helper::pretend::{call, heard, note, obey, text, Answer, Server};
use nodedesk_helper::{check, Helper, Part, Pc, Problem, Seat, Service, Still, MODELS};
use nodedesk_wire::{Button, HelperState, Input, Order, ToViewer, Who};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;
use tokio::time::sleep;

/// A PC that writes everything down.
#[derive(Default)]
struct Room {
    display: AtomicU32,
    /// It cannot take pictures.
    dark: AtomicBool,
    /// So many milliseconds it takes for a picture.
    slow: AtomicU32,
    looks: Mutex<Vec<(u32, Option<Part>)>>,
    done: Mutex<Vec<Input>>,
    told: Mutex<Vec<ToViewer>>,
}

impl Pc for Room {
    fn display(&self) -> u32 {
        self.display.load(Relaxed)
    }

    fn look(&self, display: u32, part: Option<Part>) -> Option<Still> {
        std::thread::sleep(Duration::from_millis(self.slow.load(Relaxed).into()));
        if self.dark.load(Relaxed) {
            return None;
        }
        self.looks.lock().unwrap().push((display, part));
        Some(Still { size: (1000, 500), jpeg: vec![0xff, 0xd8, 0xff, 0xe0] })
    }

    fn touch(&self, inputs: Vec<Input>) -> oneshot::Receiver<()> {
        self.done.lock().unwrap().extend(inputs);
        let (done, answer) = oneshot::channel();
        done.send(()).unwrap();
        answer
    }

    fn say(&self, message: ToViewer) {
        self.told.lock().unwrap().push(message);
    }
}

impl Room {
    fn state(&self) -> Option<HelperState> {
        let told = self.told.lock().unwrap();
        told.iter().rev().find_map(|m| if let ToViewer::Helper { state } = m { Some(*state) } else { None })
    }

    /// The lines on the device, as it would show them.
    fn lines(&self) -> Vec<(Who, String)> {
        let mut lines = vec![];
        for message in self.told.lock().unwrap().iter() {
            if let ToViewer::HelperLine { first, who, text } = message {
                if *first {
                    lines.clear();
                }
                lines.push((*who, text.clone()));
            }
        }
        lines
    }

    fn has(&self, who: Who, text: &str) -> bool {
        self.lines().iter().any(|line| line.0 == who && line.1 == text)
    }

    fn done(&self) -> Vec<Input> {
        self.done.lock().unwrap().clone()
    }
}

struct Scene {
    server: Server,
    helper: Helper,
    room: Arc<Room>,
    seat: Option<Seat>,
    log: Arc<Mutex<Vec<String>>>,
}

async fn until(what: &str, ready: impl Fn() -> bool) {
    let begin = Instant::now();
    while !ready() {
        assert!(begin.elapsed() < Duration::from_secs(20), "waited too long: {what}");
        sleep(Duration::from_millis(5)).await;
    }
}

fn service(server: &Server) -> Service {
    Service { key: "key".into(), model: MODELS[0].id.into(), address: Some(server.address()) }
}

fn say(text: &str) -> Order {
    Order::Say { text: text.into() }
}

fn pressed(button: Button) -> Input {
    Input::Button { button, down: true }
}

impl Scene {
    fn new(script: impl Fn(&[Value]) -> Answer + Send + Sync + 'static) -> Self {
        let server = Server::start(0, script).unwrap();
        let log = Arc::<Mutex<Vec<String>>>::default();
        let lines = log.clone();
        let helper = Helper::start(move |line| lines.lock().unwrap().push(line.into()));
        helper.set(Some(service(&server)));
        let room = Arc::<Room>::default();
        let seat = Some(helper.sit(room.clone()));
        Self { server, helper, room, seat, log }
    }

    async fn state(&self, state: HelperState) {
        until(&format!("{state:?} {:?}", self.room.lines()), || self.room.state() == Some(state)).await;
    }

    /// Gives an order and waits for the end, which may come very soon.
    async fn order(&self, text: &str) {
        let before = self.room.told.lock().unwrap().len();
        self.helper.order(say(text));
        until(text, || {
            let told = self.room.told.lock().unwrap();
            let state = |m: &ToViewer| if let ToViewer::Helper { state } = m { Some(*state) } else { None };
            let mut states = told[before..].iter().filter_map(state);
            states.any(|state| state == HelperState::Working) && states.next_back() == Some(HelperState::Ready)
        })
        .await;
    }

    async fn line(&self, who: Who, text: &str) {
        until(text, || self.room.has(who, text)).await;
    }

    /// What the service heard in its last question.
    fn heard(&self) -> Vec<String> {
        heard(self.server.asked().last().unwrap()["messages"].as_array().unwrap())
    }
}

#[tokio::test]
async fn it_does_what_the_person_wants_and_tells_them() {
    let scene = Scene::new(|talk| match talk.len() {
        1 => Answer::Say(vec![
            note("I'm opening the editor."),
            call("a", "key", json!({ "text": "super" })),
            call("b", "type", json!({ "text": "note" })),
            call("c", "screenshot", json!({})),
        ]),
        3 => Answer::Say(vec![call("d", "left_click", json!({ "coordinate": [500, 250] }))]),
        _ => Answer::Say(vec![text("The editor is open.")]),
    });
    scene.order("Open the editor").await;
    let key = |down| Input::Key { vk: 0x5b, down };
    let left = |down| Input::Button { button: Button::Left, down };
    assert_eq!(
        scene.room.done(),
        [
            Input::Release,
            key(true),
            key(false),
            Input::Text { text: "note".into() },
            Input::Move { x: 32_800, y: 32_833 },
            left(true),
            left(false),
            Input::Release,
        ]
    );
    let expected = [
        (Who::Person, "Open the editor"),
        (Who::Helper, "I'm opening the editor."),
        (Who::Step, "Presses Windows"),
        (Who::Step, "Types “note”"),
        (Who::Step, "Clicks"),
        (Who::Helper, "The editor is open."),
        (Who::Step, "This cost about 6 US cents."),
    ];
    assert_eq!(scene.room.lines(), expected.map(|(who, text)| (who, text.to_string())));
    let asked = scene.server.asked();
    assert_eq!(asked.len(), 3);
    // Everything goes there only once.
    assert!(asked[0]["system"].as_str().unwrap().contains("NodeDesk"));
    assert_eq!(asked[0]["tools"][0]["type"], "computer_toolset_20260801");
    let news: Vec<_> = asked.iter().map(|ask| ask["messages"].as_array().unwrap().len()).collect();
    assert_eq!(news, [1, 1, 1]);
    assert_eq!(asked[2]["thread"]["previous_message_id"], "msg_2");
    assert_eq!(heard(asked[0]["messages"].as_array().unwrap()), ["Open the editor", "picture"]);
    assert_eq!(heard(asked[1]["messages"].as_array().unwrap()), ["OK", "OK", "picture"]);
    // The last action brings a picture along.
    assert_eq!(scene.heard(), ["OK and picture"]);
    // Nothing that somebody wrote is in the log.
    assert_eq!(*scene.log.lock().unwrap(), ["Helper: works"]);
}

#[tokio::test]
async fn stop_ends_it_at_once_and_it_knows_later() {
    let scene = Scene::new(obey);
    scene.helper.order(say("key shift & wait 50 & type never; look"));
    scene.line(Who::Step, "Waits 50 seconds").await;
    let begin = Instant::now();
    scene.helper.order(Order::Stop);
    scene.state(HelperState::Ready).await;
    assert!(begin.elapsed() < Duration::from_secs(1), "{:?}", begin.elapsed());
    assert_eq!(scene.room.done().last(), Some(&Input::Release));
    // Stopping twice does nothing.
    scene.helper.order(Order::Stop);
    scene.order("look").await;
    let heard = heard(scene.server.asked()[1]["messages"].as_array().unwrap());
    assert_eq!(heard[0], "OK");
    assert!(heard[1].starts_with("Error: The person pressed Stop"), "{heard:?}");
    assert!(heard[2].starts_with("Not executed: "), "{heard:?}");
    assert_eq!(heard[3..], ["(The person pressed Stop before this was finished.)", "look", "picture"]);
    assert!(!scene.room.done().iter().any(|input| matches!(input, Input::Text { .. })));
}

#[tokio::test]
async fn whoever_uses_the_pc_makes_the_helper_pause() {
    let scene = Scene::new(obey);
    let allows = |input| scene.helper.allows(&input);
    assert!(allows(Input::Move { x: 1, y: 1 }) && allows(pressed(Button::Left)));
    scene.helper.order(say("wait 50; type hello"));
    scene.line(Who::Step, "Waits 50 seconds").await;
    // A finger or a mouse that only moves is in nobody's way, and neither is a key that comes up again.
    assert!(!allows(Input::Move { x: 7, y: 8 }));
    assert!(!allows(Input::Key { vk: 0x41, down: false }));
    assert!(!allows(Input::Release));
    let before = scene.room.done().len();
    assert!(allows(pressed(Button::Right)));
    // The click goes to where the person points, with no key of the helper held down.
    assert_eq!(scene.room.done()[before..], [Input::Release, Input::Move { x: 7, y: 8 }]);
    scene.state(HelperState::Paused).await;
    assert!(allows(Input::Move { x: 9, y: 9 }));
    scene.helper.order(Order::Go);
    scene.line(Who::Step, "Types “hello”").await;
    scene.state(HelperState::Ready).await;
    let heard = heard(scene.server.asked()[1]["messages"].as_array().unwrap());
    assert!(heard[0].starts_with("Error: The person is using the PC"), "{heard:?}");
    let rest = ["(The person used the PC themselves in the meantime.)", "Go on with what you were doing.", "picture"];
    assert_eq!(heard[1..], rest);
    // There is nothing left to go on with.
    scene.helper.order(Order::Go);
    sleep(Duration::from_millis(100)).await;
    assert_eq!(scene.room.state(), Some(HelperState::Ready));
}

#[tokio::test]
async fn it_goes_on_after_a_pause_at_the_very_beginning() {
    let scene = Scene::new(obey);
    // While the service thinks and while the first picture is taken, in a new conversation and in the middle of it.
    for (word, slow) in [("one", 0), ("two", 0), ("three", 600), ("four", 600)] {
        scene.room.slow.store(slow, Relaxed);
        if word == "four" {
            scene.helper.set(None);
            scene.helper.set(Some(service(&scene.server)));
        }
        scene.helper.order(say(&format!("type {word}")));
        scene.state(HelperState::Working).await;
        sleep(Duration::from_millis(200)).await;
        assert!(scene.helper.allows(&pressed(Button::Left)));
        scene.state(HelperState::Paused).await;
        scene.room.slow.store(0, Relaxed);
        scene.helper.order(Order::Go);
        scene.line(Who::Step, &format!("Types “{word}”")).await;
        scene.state(HelperState::Ready).await;
    }
}

#[tokio::test]
async fn it_waits_for_a_device_that_loses_its_connection() {
    let mut scene = Scene::new(obey);
    scene.helper.order(say("wait 1; type hello; type again"));
    scene.line(Who::Helper, "Now: wait 1").await;
    drop(scene.seat.take());
    sleep(Duration::from_millis(2500)).await;
    assert!(!scene.room.done().iter().any(|input| matches!(input, Input::Text { .. })), "nobody watched");
    let old = std::mem::take(&mut scene.room);
    scene.seat = Some(scene.helper.sit(scene.room.clone()));
    scene.line(Who::Step, "Types “again”").await;
    scene.state(HelperState::Ready).await;
    // The new connection knows everything from before.
    let lines = scene.room.lines();
    assert_eq!(lines[..2], [(Who::Person, "wait 1; type hello; type again".into()), old.lines()[1].clone()]);
    assert!(matches!(scene.room.told.lock().unwrap()[0], ToViewer::Helper { state: HelperState::Working }));
}

#[tokio::test]
async fn it_does_not_wait_forever() {
    let mut scene = Scene::new(obey);
    scene.helper.order(say("wait 1; type hello"));
    scene.line(Who::Helper, "Now: wait 1").await;
    drop(scene.seat.take());
    sleep(Duration::from_millis(2500)).await;
    let pass = |time| async move {
        tokio::time::pause();
        tokio::time::advance(Duration::from_secs(time)).await;
        tokio::time::resume();
        sleep(Duration::from_millis(50)).await;
    };
    pass(91).await;
    scene.room = Arc::default();
    scene.seat = Some(scene.helper.sit(scene.room.clone()));
    scene.state(HelperState::Paused).await;
    assert!(scene.room.has(Who::Person, "wait 1; type hello"));
    // Whoever comes back much later finds nothing of it.
    drop(scene.seat.take());
    sleep(Duration::from_millis(50)).await;
    pass(601).await;
    scene.room = Arc::default();
    scene.seat = Some(scene.helper.sit(scene.room.clone()));
    scene.state(HelperState::Ready).await;
    assert_eq!(scene.room.lines(), []);
    scene.order("look").await;
    assert_eq!(scene.heard(), ["picture"]);
    let asked = scene.server.asked();
    let first = &asked[asked.len() - 2]["messages"].as_array().unwrap()[..];
    assert_eq!(heard(first), ["look", "picture"]);
}

#[tokio::test]
async fn it_listens_while_it_works() {
    let scene = Scene::new(|talk| match talk.len() {
        1 => Answer::Say(vec![call("a", "wait", json!({ "duration": 1 }))]),
        3 => Answer::Slowly(Duration::from_millis(500), vec![text("Done.")]),
        _ => Answer::Say(vec![text("Both are done.")]),
    });
    scene.helper.order(say("One thing"));
    scene.state(HelperState::Working).await;
    sleep(Duration::from_millis(300)).await;
    scene.helper.order(say("Quickly please"));
    until("the second question", || scene.server.asked().len() == 2).await;
    assert_eq!(scene.heard(), ["OK and picture", "Quickly please"]);
    // Too late for this answer, so there is one more.
    scene.helper.order(say("And another one"));
    scene.line(Who::Helper, "Both are done.").await;
    scene.state(HelperState::Ready).await;
    assert_eq!(scene.heard(), ["And another one", "picture"]);
}

#[tokio::test]
async fn questions_are_answered_in_the_same_conversation() {
    let scene = Scene::new(obey);
    scene.order("ask Shall I send it?").await;
    assert_eq!(scene.room.lines()[1], (Who::Helper, "Shall I send it?".into()));
    scene.order("Yes").await;
    assert_eq!(scene.server.asked()[1]["thread"]["type"], "continue");
    // After a long time the service would have forgotten it, and only the words go there again.
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(300)).await;
    tokio::time::resume();
    scene.order("Thanks").await;
    let last = scene.server.asked().pop().unwrap();
    assert_eq!(last["thread"]["type"], "create");
    let before = "(This was said before. The pictures from then are gone.)\nPerson: ask Shall I send it?\n\
                  You: Shall I send it?\nPerson: Yes\nYou: You said: Yes\n(Now it goes on.)";
    assert_eq!(scene.heard(), [before, "Thanks", "picture"]);
    // The person still sees everything.
    assert_eq!(scene.room.lines()[0].1, "ask Shall I send it?");
}

#[tokio::test]
async fn it_copes_with_a_service_that_forgets_or_knows_less() {
    let scene = Scene::new(obey);
    scene.helper.order(say("wait 1; wait 1; look"));
    scene.line(Who::Helper, "Now: wait 1").await;
    scene.server.forget();
    scene.state(HelperState::Ready).await;
    let kinds = |asked: Vec<Value>| -> Vec<(String, usize)> {
        let kind = |ask: &Value| ask["thread"]["type"].as_str().unwrap_or("none").to_string();
        asked.iter().map(|ask| (kind(ask), ask["messages"].as_array().unwrap().len())).collect()
    };
    let same = |kinds: Vec<(String, usize)>, expected: &[(&str, usize)]| {
        let kinds: Vec<_> = kinds.iter().map(|(kind, count)| (kind.as_str(), *count)).collect();
        assert_eq!(kinds, expected);
    };
    // The second one failed, and the third one told the whole story again.
    let all = kinds(scene.server.asked());
    same(all, &[("create", 1), ("continue", 1), ("create", 3), ("continue", 1), ("continue", 1)]);
    // A service that does not keep conversations gets everything every time.
    let scene = Scene::new(obey);
    scene.server.refuse("thread", Some("thread_unsupported_request"));
    scene.order("wait 1; look").await;
    same(kinds(scene.server.asked()), &[("create", 1), ("none", 1), ("none", 3), ("none", 5)]);
    assert!(scene.server.asked()[3].get("fallbacks").is_some());
    // And one that does not know the newest things any more gets none of them.
    let scene = Scene::new(obey);
    scene.server.refuse("fallbacks", None);
    scene.order("wait 1; look").await;
    same(kinds(scene.server.asked()), &[("create", 1), ("none", 1), ("none", 3), ("none", 5)]);
    assert!(scene.server.asked()[1].get("thinking").is_none());
    let log = scene.log.lock().unwrap().clone();
    assert_eq!(log[1], "Helper: the AI service says 400 InvalidRequest");
}

#[tokio::test]
async fn trouble_is_told_in_plain_words() {
    let scene = Scene::new(obey);
    let wrong = Service { key: "wrong".into(), ..service(&scene.server) };
    assert_eq!(check(&wrong).await, Err(Problem::Key));
    for key in ["", " ", "a\nb"] {
        assert_eq!(check(&Service { key: key.into(), ..wrong.clone() }).await, Err(Problem::Key));
    }
    let everywhere = Service { key: "everywhere".into(), ..wrong.clone() };
    assert_eq!(check(&everywhere).await, Err(Problem::Scope));
    assert_eq!(check(&service(&scene.server)).await, Ok(()));
    assert_eq!(check(&Service { model: "gone".into(), ..service(&scene.server) }).await, Err(Problem::Model));
    scene.helper.set(Some(wrong));
    scene.order("look").await;
    assert_eq!(scene.room.lines().last().unwrap(), &(Who::Problem, Problem::Key.line().to_string()));
    scene.helper.set(Some(service(&scene.server)));
    scene.order("poor").await;
    assert!(scene.room.has(Who::Problem, Problem::Credit.line()));
    scene.order("refuse").await;
    assert!(scene.room.has(Who::Problem, Problem::Refused.line()));
    // It begins again after that, without what was refused, and works.
    scene.order("ask Really?").await;
    assert_eq!(scene.heard(), ["ask Really?", "picture"]);
    assert!(scene.room.has(Who::Helper, "Really?"));
    scene.room.dark.store(true, Relaxed);
    scene.order("look").await;
    let last = scene.room.lines().pop().unwrap();
    assert!(last.0 == Who::Problem && last.1.starts_with("The helper cannot see the screen"), "{last:?}");
    scene.room.dark.store(false, Relaxed);
    // What the person wanted is not lost.
    scene.order("go on").await;
    assert_eq!(scene.heard(), ["look", "go on", "picture"]);
    // Nobody listens there.
    let away = Service { address: Some("http://127.0.0.1:9".into()), ..service(&scene.server) };
    assert_eq!(check(&away).await, Err(Problem::Unreachable));
}

#[tokio::test]
async fn a_click_needs_a_picture_of_the_same_screen() {
    let scene = Scene::new(|talk| match talk.len() {
        1 => Answer::Say(vec![
            call("a", "wait", json!({ "duration": 1 })),
            call("b", "left_click", json!({ "coordinate": [5, 5] })),
            call("c", "type", json!({ "text": "x" })),
        ]),
        3 => Answer::Say(vec![call("d", "screenshot", json!({})), call("e", "left_click", json!({ "coordinate": [2000, 5] }))]),
        5 => Answer::Say(vec![call("f", "zoom", json!({ "region": [0, 0, 500, 250] }))]),
        _ => Answer::Say(vec![text("Hm.")]),
    });
    scene.helper.order(say("Click"));
    scene.state(HelperState::Working).await;
    until("a question", || !scene.server.asked().is_empty()).await;
    scene.room.display.store(2, Relaxed);
    scene.state(HelperState::Ready).await;
    let asked = scene.server.asked();
    let second = heard(asked[1]["messages"].as_array().unwrap());
    assert_eq!((second[0].as_str(), second[2].starts_with("Not executed")), ("OK", true));
    assert!(second[1].contains("another screen"), "{second:?}");
    let third = heard(asked[2]["messages"].as_array().unwrap());
    assert_eq!(third, ["picture", "Error: (2000, 5) is outside of the screenshot, which is 1000 x 500."]);
    assert_eq!(scene.room.done(), [Input::Release, Input::Release]);
    let looks = scene.room.looks.lock().unwrap();
    assert_eq!(looks.iter().map(|look| look.0).collect::<Vec<_>>(), [0, 2, 2]);
    assert!(looks[2].1.is_some());
}

#[tokio::test]
async fn nothing_stays_for_somebody_else() {
    let mut scene = Scene::new(obey);
    scene.order("ask Shall I send it?").await;
    scene.helper.order(say("wait 50"));
    scene.line(Who::Step, "Waits 50 seconds").await;
    scene.helper.forget();
    scene.state(HelperState::Ready).await;
    scene.room = Arc::default();
    scene.seat = Some(scene.helper.sit(scene.room.clone()));
    scene.order("look").await;
    assert_eq!(scene.room.lines()[0], (Who::Person, "look".into()));
    let asked = scene.server.asked();
    let first = asked.iter().rfind(|ask| ask["thread"]["type"] == "create").unwrap();
    assert_eq!(heard(first["messages"].as_array().unwrap()), ["look", "picture"]);
}

#[tokio::test]
async fn it_is_off_until_somebody_turns_it_on() {
    let scene = Scene::new(obey);
    scene.helper.order(say("wait 50"));
    scene.line(Who::Step, "Waits 50 seconds").await;
    scene.helper.set(None);
    scene.state(HelperState::Off).await;
    let count = scene.server.asked().len();
    scene.helper.order(say("look"));
    scene.helper.order(Order::Go);
    scene.helper.order(Order::Unknown);
    sleep(Duration::from_millis(200)).await;
    assert_eq!((scene.room.state(), scene.server.asked().len()), (Some(HelperState::Off), count));
    scene.helper.set(Some(service(&scene.server)));
    scene.state(HelperState::Ready).await;
    // It has forgotten everything.
    scene.order("look").await;
    assert_eq!(scene.room.lines()[0].1, "look");
    assert_eq!(scene.server.asked()[count]["messages"][0]["content"][0]["text"], "look");
}
