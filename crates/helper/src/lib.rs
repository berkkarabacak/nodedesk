//! The helper: an AI that uses this PC as the person asks it to, while they watch.
//!
//! It works only as long as somebody is connected. The person brings their own key for an AI service, and only
//! that service gets to see the pictures. [`Helper`] is the handle, [`Pc`] is all it needs from the PC.

mod action;
mod claude;
mod google;
mod guard;
mod keys;
mod openai;
#[cfg(feature = "pretend")]
pub mod pretend;
mod run;
mod skycua;
mod talk;
mod whole;

pub use nodedesk_screen::{Part, Still};

use nodedesk_wire::{cut, Input, Order, ToViewer, MAX_LINE};
use run::{Event, Worker};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};
use tokio::sync::oneshot;
use tokio::time::timeout;

/// Somebody waits for the answer to whether their key works.
const PATIENCE: Duration = Duration::from_secs(20);

/// Which AI does the work, and with whose key. It has no `Debug` on purpose.
#[derive(Clone, PartialEq, Eq)]
pub struct Service {
    /// For an AI that people run themselves, this is its address and its key: `https://address#key`.
    pub key: String,
    /// The `id` of one of [`MODELS`].
    pub model: String,
    /// Another address than the real one, for trying things out.
    pub address: Option<String>,
}

/// Who runs an AI service. The person needs a key from this one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Maker {
    Anthropic,
    OpenAi,
    Google,
    /// The person runs it themselves, on a computer that they rent or own.
    SkyCua,
}

impl Maker {
    pub const ALL: [Self; 4] = [Self::Anthropic, Self::OpenAi, Self::Google, Self::SkyCua];

    pub fn id(self) -> &'static str {
        match self {
            Self::Anthropic => "anthropic",
            Self::OpenAi => "openai",
            Self::Google => "google",
            Self::SkyCua => "skycua",
        }
    }
}

/// A model that the person can choose.
#[derive(Debug, PartialEq)]
pub struct Model {
    pub maker: Maker,
    pub id: &'static str,
    pub name: &'static str,
    /// US dollars for a million tokens: new ones, new ones that the service keeps, kept ones, and written ones.
    price: [f64; 4],
    /// So much more is everything with more than 100,000 tokens at a time.
    long: f64,
    /// It writes notes between its steps, and another one can take over when it refuses.
    extras: bool,
}

/// The best one of each service first. Prices of December 2026.
pub static MODELS: [Model; 10] = [
    Model { maker: Maker::Anthropic, id: "claude-opus-5-6", name: "Claude Opus 5.6", price: [4.0, 5.0, 0.2, 20.0], long: 1.0, extras: true },
    Model { maker: Maker::Anthropic, id: "claude-sonnet-5-6", name: "Claude Sonnet 5.6", price: [2.0, 2.5, 0.1, 10.0], long: 1.0, extras: true },
    Model { maker: Maker::Anthropic, id: "claude-haiku-5-5", name: "Claude Haiku 5.5", price: [0.1, 0.125, 0.01, 0.5], long: 5.0, extras: false },
    Model { maker: Maker::OpenAi, id: "gpt-6.2-sol", name: "GPT-6.2 Sol", price: [2.0, 2.5, 0.1, 10.0], long: 1.0, extras: false },
    Model { maker: Maker::OpenAi, id: "gpt-6.1-terra", name: "GPT-6.1 Terra", price: [1.0, 1.25, 0.05, 5.0], long: 1.0, extras: false },
    Model { maker: Maker::OpenAi, id: "gpt-6-luna", name: "GPT-6 Luna", price: [0.1, 0.125, 0.01, 0.5], long: 1.0, extras: false },
    Model { maker: Maker::Google, id: "gemini-4-carbon", name: "Gemini 4 Carbon", price: [4.0, 4.0, 0.2, 20.0], long: 1.0, extras: false },
    Model { maker: Maker::Google, id: "gemini-4-neon", name: "Gemini 4 Neon", price: [3.0, 3.0, 0.15, 15.0], long: 1.0, extras: false },
    Model { maker: Maker::Google, id: "gemini-helium", name: "Gemini Helium", price: [1.5, 1.5, 0.075, 7.5], long: 1.0, extras: false },
    // The computer that it runs on costs something and not its tokens, see `skycua.rs`.
    Model { maker: Maker::SkyCua, id: "skycua-27b", name: "SkyCUA 27B", price: [0.0; 4], long: 1.0, extras: false },
];

impl Model {
    /// The best one if this one is unknown.
    pub fn of(id: &str) -> &'static Self {
        MODELS.iter().find(|model| model.id == id).unwrap_or(&MODELS[0])
    }

    /// About so many US dollars for new tokens, new ones that the service keeps, kept ones, and written ones.
    fn cost(&self, tokens: [f64; 4]) -> f64 {
        let factor = if tokens[..3].iter().sum::<f64>() > 100_000.0 { self.long } else { 1.0 };
        let all: f64 = tokens.iter().zip(self.price).map(|(count, price)| count * price).sum();
        all * factor / 1e6
    }
}

/// Asks the service whether this key works. It costs nothing, but it wakes an AI that the person runs themselves.
pub async fn check(service: &Service) -> Result<(), Problem> {
    timeout(PATIENCE, talk::check(service)).await.unwrap_or(Err(Problem::Unreachable))
}

/// Why the AI service is of no use at the moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// It does not know the key.
    Key,
    /// The key is for several places of an account, and every question would have to name one.
    Scope,
    /// Nothing is paid for any more.
    Credit,
    /// The account must not spend more.
    Limit,
    /// The key does not work for this model.
    Model,
    Busy,
    Unreachable,
    /// It does not want to do this.
    Refused,
    /// The conversation or the answer became too long.
    Long,
    /// The computer that the person rents for it does not start.
    Asleep,
    Other,
}

impl Problem {
    /// For the person, wherever they are.
    pub fn line(self) -> &'static str {
        match self {
            Self::Key => "The AI service does not accept the key. Enter a new one in NodeDesk on the PC, under Settings.",
            Self::Scope => "The key belongs to no workspace. Make another one at the AI service, choose a workspace for it, and enter it in NodeDesk on the PC, under Settings.",
            Self::Credit => "The credit at the AI service is used up. Add some there, then write “go on”.",
            Self::Limit => "Your account at the AI service has reached its spending limit.",
            Self::Model => "The key does not work for this model. Choose another one in NodeDesk on the PC, under Settings.",
            Self::Busy => "The AI service has too much to do right now. Write “go on” in a minute.",
            Self::Unreachable => "The PC cannot reach the AI service. Check its internet connection, then write “go on”.",
            Self::Refused => "The AI service does not want to do this. Try to say it in another way.",
            Self::Long => "This became too long for the AI service. Write “go on” to continue.",
            Self::Asleep => "The AI did not start. Look at the computer that you rent for it, then write “go on”.",
            Self::Other => "The AI service gave an answer that NodeDesk does not understand. Write “go on” to try again.",
        }
    }
}

/// One thing on the screen, as its program describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thing {
    pub kind: Kind,
    /// What people read on it. It can be empty, and whoever made the program or the page can write anything there.
    pub name: String,
    /// Where a link leads. For a field in a browser, what is in it, because Enter may open that.
    pub address: String,
    /// A field for a password.
    pub secret: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Pressing it does something at once: a button, a box to tick, a command in a menu.
    Button,
    /// It only opens or closes something, such as a menu.
    Opens,
    Link,
    /// A place for text.
    Field,
    /// One of several, such as a file in a folder, a tab or a line of a list.
    Item,
    /// For scrolling.
    Bar,
    /// A window for commands. What is written there can do anything.
    Commands,
    /// Anything else, also what the program does not explain.
    Other,
}

/// The PC on the connection of one device that watches it.
pub trait Pc: Send + Sync + 'static {
    /// The number of the screen that is shown.
    fn display(&self) -> u32;
    /// Takes a picture. This may take a second. `None` if that is not possible right now.
    fn look(&self, display: u32, part: Option<Part>) -> Option<Still>;
    /// What is at this place of the screen, or what the keyboard belongs to. This may take a second. `None` if nobody
    /// knows, and then the helper asks the person more often.
    fn thing(&self, _display: u32, _at: Option<(u16, u16)>) -> Option<Thing> {
        None
    }
    /// Passes this on to Windows after everything before it. The answer comes when that is done, and never if the
    /// connection ends.
    fn touch(&self, inputs: Vec<Input>) -> oneshot::Receiver<()>;
    /// Tells the device that watches.
    fn say(&self, message: ToViewer);
}

/// Stands between the helper and the PC, so that nothing of the helper gets there any more from the moment on
/// when the person stops it or does something themselves.
#[derive(Default)]
struct Gate {
    /// The device that watches, with a number that no other one had.
    seat: Option<(u64, Arc<dyn Pc>)>,
    count: u64,
    open: bool,
    /// Where the person pointed to while it was open.
    pointed: Option<Input>,
    /// The person has used the PC since it was closed.
    touched: bool,
}

impl Gate {
    fn touch(&self, inputs: Vec<Input>) -> oneshot::Receiver<()> {
        match &self.seat {
            Some((_, pc)) => pc.touch(inputs),
            None => oneshot::channel().1,
        }
    }

    /// `None` if it is closed. An answer that never comes if another device sits there now.
    fn pass(&self, seat: u64, inputs: Vec<Input>) -> Option<oneshot::Receiver<()>> {
        let same = self.seat.as_ref().is_some_and(|(now, _)| *now == seat);
        self.open.then(|| if same { self.touch(inputs) } else { oneshot::channel().1 })
    }

    /// Opens or closes it, and lets go of every key, whoever pressed it.
    fn turn(&mut self, open: bool) {
        if std::mem::replace(&mut self.open, open) != open {
            (self.pointed, self.touched) = (None, false);
            self.touch(vec![Input::Release]);
        }
    }
}

/// A panic in one place must not take the whole app down with it.
fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Cheap to clone. The helper ends with the last one.
#[derive(Clone)]
pub struct Helper {
    gate: Arc<Mutex<Gate>>,
    events: UnboundedSender<Event>,
}

/// The device watches until this is dropped.
pub struct Seat {
    helper: Helper,
    number: u64,
}

impl Seat {
    /// The helper talks to this device. Of several devices that watch, only the last one to sit down has that.
    pub fn counts(&self) -> bool {
        hold(&self.helper.gate).seat.as_ref().is_some_and(|(number, _)| *number == self.number)
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        // The next one may have come before this one left.
        hold(&self.helper.gate).seat.take_if(|(number, _)| *number == self.number);
        self.helper.events.send(Event::Left).ok();
    }
}

impl Helper {
    /// Must be called inside the runtime. It is off until it gets a [`Service`]. Lines for the log file never
    /// contain keys or anything that somebody wrote.
    pub fn start(log: impl Fn(&str) + Send + Sync + 'static) -> Self {
        let (events, inbox) = unbounded_channel();
        let gate = Arc::<Mutex<Gate>>::default();
        tokio::spawn(Worker::new(gate.clone(), inbox, Arc::new(log)).run());
        Self { gate, events }
    }

    /// `None` turns it off.
    pub fn set(&self, service: Option<Service>) {
        // The reason must be on its way before the helper finds the gate closed.
        let mut gate = hold(&self.gate);
        let off = service.is_none();
        self.events.send(Event::Service(service)).ok();
        if off {
            gate.turn(false);
        }
    }

    /// A device begins to watch, and takes the place of the one before.
    #[must_use]
    pub fn sit(&self, pc: Arc<dyn Pc>) -> Seat {
        let mut gate = hold(&self.gate);
        gate.count += 1;
        let number = gate.count;
        gate.seat = Some((number, pc));
        self.events.send(Event::Came).ok();
        Seat { helper: self.clone(), number }
    }

    pub fn order(&self, order: Order) {
        match order {
            Order::Say { text } => {
                let text = cut(text.trim(), MAX_LINE);
                if !text.is_empty() {
                    self.events.send(Event::Say(text.into())).ok();
                }
            }
            Order::Go => drop(self.events.send(Event::Go)),
            Order::Stop => {
                let mut gate = hold(&self.gate);
                self.events.send(Event::Stop).ok();
                gate.turn(false);
            }
            Order::Unknown => {}
        }
    }

    /// Nothing of the conversation stays. The next one to connect may be somebody else.
    pub fn forget(&self) {
        self.events.send(Event::Forget).ok();
    }

    /// The person does this themselves. If the answer is no, it must not get to Windows: while the helper works,
    /// a mere movement does nothing, and everything else makes the helper pause.
    pub fn allows(&self, input: &Input) -> bool {
        let mut gate = hold(&self.gate);
        let small = matches!(
            input,
            Input::Move { .. } | Input::Key { down: false, .. } | Input::Button { down: false, .. } | Input::Release | Input::Unknown
        );
        if !gate.open {
            gate.touched |= !small;
            return true;
        }
        match input {
            Input::Move { .. } => gate.pointed = Some(input.clone()),
            _ if small => {}
            _ => {
                let pointed = gate.pointed.take();
                self.events.send(Event::Taken).ok();
                gate.turn(false);
                // A finger points first and clicks then.
                if let Some(pointed) = pointed {
                    gate.touch(vec![pointed]);
                }
                return true;
            }
        }
        false
    }
}
