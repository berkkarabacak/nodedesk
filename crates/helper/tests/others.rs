//! What is different with OpenAI and Google, with a pretended PC and a pretended service.

use nodedesk_helper::pretend::{call, heard, note, obey, talk, text, Answer, Server};
use nodedesk_helper::{check, Helper, Maker, Part, Pc, Problem, Seat, Service, Still, MODELS};
use nodedesk_wire::{Button, HelperState, Input, Order, ToViewer, Who};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;
use tokio::time::sleep;

const OTHERS: [Maker; 2] = [Maker::OpenAi, Maker::Google];

#[derive(Default)]
struct Room {
    dark: AtomicBool,
    done: Mutex<Vec<Input>>,
    told: Mutex<Vec<ToViewer>>,
}

impl Pc for Room {
    fn display(&self) -> u32 {
        0
    }

    fn look(&self, _: u32, _: Option<Part>) -> Option<Still> {
        (!self.dark.load(Relaxed)).then(|| Still { size: (1000, 1000), jpeg: vec![0xff, 0xd8, 0xff, 0xe0] })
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

struct Scene {
    maker: Maker,
    server: Server,
    helper: Helper,
    room: Arc<Room>,
    _seat: Seat,
}

fn service(maker: Maker, server: &Server) -> Service {
    let model = MODELS.iter().find(|model| model.maker == maker).unwrap();
    Service { key: "key".into(), model: model.id.into(), address: Some(server.address()) }
}

impl Scene {
    fn new(maker: Maker, script: impl Fn(&[Value]) -> Answer + Send + Sync + 'static) -> Self {
        let server = Server::start(0, script).unwrap();
        let helper = Helper::start(|_| {});
        helper.set(Some(service(maker, &server)));
        let room = Arc::<Room>::default();
        let _seat = helper.sit(room.clone());
        Self { maker, server, helper, room, _seat }
    }

    fn begin(&self, text: &str) -> usize {
        let before = self.room.told.lock().unwrap().len();
        self.helper.order(Order::Say { text: text.into() });
        before
    }

    async fn end(&self, before: usize) {
        let begin = Instant::now();
        loop {
            let states: Vec<_> = self.room.told.lock().unwrap()[before..]
                .iter()
                .filter_map(|m| if let ToViewer::Helper { state } = m { Some(*state) } else { None })
                .collect();
            if states.contains(&HelperState::Working) && states.last() == Some(&HelperState::Ready) {
                return;
            }
            assert!(begin.elapsed() < Duration::from_secs(20), "waited too long: {:?}", self.lines());
            sleep(Duration::from_millis(5)).await;
        }
    }

    async fn order(&self, text: &str) {
        self.end(self.begin(text)).await;
    }

    fn lines(&self) -> Vec<(Who, String)> {
        let told = self.room.told.lock().unwrap();
        let line = |m: &ToViewer| if let ToViewer::HelperLine { who, text, .. } = m { Some((*who, text.clone())) } else { None };
        told.iter().filter_map(line).collect()
    }

    fn last(&self) -> (Who, String) {
        self.lines().into_iter().rfind(|line| !line.1.starts_with("This cost")).unwrap()
    }

    fn heard(&self) -> Vec<String> {
        heard(&talk(self.maker, self.server.asked().last().unwrap()))
    }

    fn clicks(&self) -> usize {
        let down = Input::Button { button: Button::Left, down: true };
        self.room.done.lock().unwrap().iter().filter(|input| **input == down).count()
    }
}

#[tokio::test]
async fn they_do_what_the_person_wants() {
    for maker in OTHERS {
        let scene = Scene::new(maker, |talk| match talk.len() {
            1 => Answer::Say(vec![
                note("I'm opening the editor."),
                call("a", "key", json!({ "text": "ctrl+a" })),
                call("b", "type", json!({ "text": "Note" })),
                call("c", "scroll", json!({ "scroll_direction": "down" })),
            ]),
            3 => Answer::Say(vec![call("d", "left_click", json!({ "coordinate": [500, 250] }))]),
            5 => Answer::Say(vec![call("e", "dance", json!({}))]),
            _ => Answer::Say(vec![text("The editor is open.")]),
        });
        scene.order("Open the editor").await;
        let key = |vk, down| Input::Key { vk, down };
        let left = |down| Input::Button { button: Button::Left, down };
        let wheel = Input::Wheel { dx: 0, dy: -120 };
        let place = |inputs: &[Input]| inputs.iter().filter(|i| !matches!(i, Input::Move { .. })).cloned().collect::<Vec<_>>();
        let done = scene.room.done.lock().unwrap().clone();
        assert!(done.contains(&Input::Move { x: 32_800, y: 16_416 }), "{done:?}");
        let expected = [
            Input::Release, key(0x11, true), key(0x41, true), key(0x41, false), key(0x11, false),
            Input::Text { text: "Note".into() }, wheel.clone(), wheel.clone(), wheel, left(true), left(false), Input::Release,
        ];
        assert_eq!(place(&done), expected, "{maker:?}");
        let lines = scene.lines();
        assert_eq!(lines[1], (Who::Helper, "I'm opening the editor.".into()));
        assert_eq!(scene.last(), (Who::Helper, "The editor is open.".into()));
        let cost = if maker == Maker::OpenAi { "This cost about 4 US cents." } else { "This cost about 7 US cents." };
        assert_eq!(lines.last().unwrap(), &(Who::Step, cost.into()));
        let asked = scene.server.asked();
        assert_eq!(asked.len(), 4);
        // What the AI cannot do here is said in words.
        let heard = scene.heard().join(" | ");
        assert!(heard.contains("Error: dance is not available here."), "{heard}");
        assert_eq!(heard.contains("There is no new picture"), maker == Maker::OpenAi, "{heard}");
        // The service is told to keep nothing.
        assert!(asked.iter().all(|ask| ask["store"] == false));
    }
}

#[tokio::test]
async fn the_service_gets_a_yes_only_from_the_person() {
    for maker in OTHERS {
        let scene = Scene::new(maker, obey);
        scene.order("click 1 1 & risky click 500 300; look").await;
        // Not even the harmless part happens before.
        assert_eq!((scene.clicks(), scene.server.asked().len()), (0, 1));
        let (who, question) = scene.last();
        assert_eq!(who, Who::Helper);
        for part in ["wants your yes", "Next step: Clicks, Clicks", "Reason: This cannot be undone.", "\nMay I do this?"] {
            assert!(question.contains(part), "{question}");
        }
        // These two are for a pause and are no answer.
        scene.helper.order(Order::Go);
        scene.helper.order(Order::Stop);
        sleep(Duration::from_millis(100)).await;
        assert_eq!(scene.clicks(), 0);

        scene.order("Yes!").await;
        assert_eq!(scene.clicks(), 2);
        let after = heard(&talk(maker, &scene.server.asked()[1]));
        assert_eq!(after.iter().filter(|line| line.contains("agreed")).count(), 1, "{after:?}");
        assert_eq!(after.last().unwrap(), "Yes!");
    }
}

#[tokio::test]
async fn whatever_is_not_a_yes_is_a_no() {
    for maker in OTHERS {
        for (answer, touch) in [("yes, but not there", false), ("no", false), ("yes", true)] {
            let scene = Scene::new(maker, obey);
            scene.order("risky click 500 300").await;
            if touch {
                // The screen may look different now.
                assert!(scene.helper.allows(&Input::Key { vk: 0x41, down: true }));
            }
            scene.order(answer).await;
            assert_eq!(scene.clicks(), 0, "{maker:?} {answer}");
            let heard = scene.heard();
            assert!(!heard.iter().any(|line| line.starts_with("agreed")), "{heard:?}");
            let why = if touch { "they used the PC in the meantime" } else { "has not agreed" };
            assert!(heard.iter().any(|line| line.contains(why)), "{heard:?}");
            assert!(heard.contains(&answer.to_string()) && heard.last().unwrap() == "picture", "{heard:?}");
        }
        // Somebody else cannot say yes to it.
        let scene = Scene::new(maker, obey);
        scene.order("risky click 500 300").await;
        scene.helper.forget();
        scene.order("yes").await;
        assert_eq!(scene.clicks(), 0);
        assert_eq!(scene.heard(), ["yes", "picture"]);
    }
}

#[tokio::test]
async fn stop_works_and_the_conversation_goes_on() {
    for maker in OTHERS {
        let scene = Scene::new(maker, obey);
        let before = scene.begin("wait 50 & type never; look");
        let begin = Instant::now();
        while scene.server.asked().is_empty() || begin.elapsed() < Duration::from_millis(1200) {
            sleep(Duration::from_millis(5)).await;
        }
        scene.helper.order(Order::Stop);
        scene.end(before).await;
        assert!(begin.elapsed() < Duration::from_secs(4));
        assert!(!scene.room.done.lock().unwrap().iter().any(|input| matches!(input, Input::Text { .. })));
        scene.order("ask Really?").await;
        assert_eq!(scene.last(), (Who::Helper, "Really?".into()));
        assert!(scene.heard().iter().any(|line| line.contains("The person pressed Stop")));
    }
}

#[tokio::test]
async fn trouble_has_the_same_words_everywhere() {
    for maker in OTHERS {
        let scene = Scene::new(maker, obey);
        let good = service(maker, &scene.server);
        assert_eq!(check(&good).await, Ok(()));
        for key in ["wrong", "", " ", "a\nb"] {
            assert_eq!(check(&Service { key: key.into(), ..good.clone() }).await, Err(Problem::Key), "{key}");
        }
        let away = Service { address: Some("http://127.0.0.1:9".into()), ..good.clone() };
        assert_eq!(check(&away).await, Err(Problem::Unreachable));
        scene.order("poor").await;
        assert_eq!(scene.last(), (Who::Problem, Problem::Credit.line().into()));
        scene.order("refuse").await;
        assert_eq!(scene.last(), (Who::Problem, Problem::Refused.line().into()));
        scene.order("ask Really?").await;
        assert_eq!(scene.heard(), ["ask Really?", "picture"]);
        scene.room.dark.store(true, Relaxed);
        scene.order("look").await;
        assert_eq!(scene.last().0, Who::Problem);
    }
    let server = Server::start(0, obey).unwrap();
    let gone = Service { model: "gpt-6-luna".into(), ..service(Maker::OpenAi, &server) };
    assert_eq!(check(&gone).await, Err(Problem::Model));
}

#[tokio::test]
async fn they_cope_with_a_service_that_is_busy_or_knows_less() {
    for (maker, part) in [(Maker::OpenAi, "detail"), (Maker::Google, "enable_prompt_injection_detection")] {
        let scene = Scene::new(maker, obey);
        scene.server.refuse(part, None);
        scene.order("look; look").await;
        assert_eq!(scene.last(), (Who::Helper, "Done.".into()), "{maker:?}");
        assert_eq!(scene.server.asked().len(), 4);

        let count = AtomicUsize::new(0);
        let scene = Scene::new(maker, move |talk| match count.fetch_add(1, Relaxed) {
            0 => Answer::Fail(503, "service_unavailable", "Later.", None),
            _ => obey(talk),
        });
        scene.order("ask Really?").await;
        assert_eq!(scene.last(), (Who::Helper, "Really?".into()));
        let scene = Scene::new(maker, |_| Answer::Fail(503, "service_unavailable", "Later.", None));
        scene.order("look").await;
        assert_eq!((scene.last().1.as_str(), scene.server.asked().len()), (Problem::Busy.line(), 3));
    }
}
