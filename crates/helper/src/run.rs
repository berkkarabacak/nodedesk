//! What the helper does, from an order to its end.

use crate::action::Action;
use crate::guard::{self, Verdict, Where};
use crate::talk::Talk;
use crate::{hold, Gate, Part, Pc, Problem, Service, Still, Thing};
use nodedesk_wire::{cut, HelperState, Input, ToViewer, Who, MAX_LINE};
use std::collections::VecDeque;
use std::future::{pending, Future};
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::task::spawn_blocking;
use tokio::time::{sleep, timeout, timeout_at, Instant};

/// So many answers of the AI may one order take.
const STEPS: usize = 60;
/// A device that loses its connection is back within this time, as a rule.
const AWAY: Duration = Duration::from_secs(90);
/// Whoever is away for longer does not come back to this conversation.
const GONE: Duration = Duration::from_secs(600);
/// So many lines are kept for a device that connects again.
const LINES: usize = 300;
/// So much of them gets a new conversation to know, in bytes.
const BEFORE: usize = 6000;
/// So much of the reason of a service is shown, in bytes.
const REASON: usize = 1000;
/// Windows open and pages change within this time, as a rule.
const SETTLE: Duration = Duration::from_millis(350);
/// Some things change as soon as the pointer is on them.
const HOVER: Duration = Duration::from_millis(80);
/// A program that does not say within this time what is there has not said it.
const ANSWER: Duration = Duration::from_secs(3);

const ENOUGH: &str = "The helper stopped after many steps so that it does not go on forever. Write “go on” to continue.";
const BLIND: &str = "The helper cannot see the screen of the PC right now. Write “go on” to try again.";

// For the AI.
const HALT: &str = "Not executed: an earlier computer action in this turn failed.";
const LOST: &str = "Error: The connection was interrupted, so this may not be done. Take a new screenshot first.";
const OTHER_SCREEN: &str = "Error: The person switched to another screen of this PC. Take a new screenshot first.";
const NO_PICTURE: &str = "Error: Failed to capture screenshot. Display may be locked or unavailable.";
const STOPPED: &str = "(The person pressed Stop before this was finished.)";
const TAKEN: &str = "(The person used the PC themselves in the meantime.)";
const ALONE: &str = "(Nobody watched for a while, so you had to wait.)";
pub const NOT_AGREED: &str = "Error: Not executed. The person has not agreed to this. Read what they say instead.";
const AGREED_LATE: &str = "Error: Not executed. The person agreed, but they used the PC in the meantime, so the screen may have changed. Look at the new picture and try again.";
const CHANGED: &str = "Error: Not executed. The person agreed, but something else is there now. Look at the new picture and try again.";
const THEIRS: &str = "Error: Not executed. Only the person may do this.";
const GO_ON: &str = "Go on with what you were doing.";

pub enum Event {
    /// A device watches now.
    Came,
    /// One does not watch any more.
    Left,
    Say(String),
    Go,
    Stop,
    /// The person uses the PC themselves.
    Taken,
    /// The conversation is nobody's business any more.
    Forget,
    Service(Option<Service>),
}

/// Every way to agree that is surely nothing else. Whatever else somebody says goes to the AI.
const YES: &[&str] = &[
    "yes", "yes please", "yes go ahead", "yes do it", "yeah", "yep", "ok", "okay", "sure", "go ahead", "do it", "i agree", "ja",
    "ja bitte", "ja mach das", "evet", "evet lütfen", "tamam", "olur", "oui", "oui vas y", "d accord", "sí", "si", "sim", "da", "tak", "ano", "да", "はい", "是", "是的", "好的", "네",
];

/// What waits for a yes of the person.
struct Held {
    calls: Vec<Result<Action, String>>,
    /// What was there when NodeDesk asked. `None` if the AI service asked.
    there: Option<Option<Thing>>,
}

/// Why the work is over.
enum Over {
    Done,
    /// The person has to agree to the next step first.
    Asked,
    Stopped,
    Taken,
    /// Nobody watched for too long.
    Alone,
    /// It took too many steps.
    Enough,
    Blind,
    Trouble(Problem),
    /// Nothing of it may stay.
    Forgotten,
    /// Somebody changed the settings.
    Changed(Option<Service>),
    /// NodeDesk closes.
    Closing,
}

/// Why an action did not work.
enum Cut {
    /// The AI has to know why, and finds another way.
    Failed(String),
    Over(Over),
}

impl From<Over> for Cut {
    fn from(over: Over) -> Self {
        Self::Over(over)
    }
}

/// What came of one call of the AI: a picture, nothing to see, or why it did not work.
type Outcome = Result<Option<Still>, String>;

pub struct Worker {
    gate: Arc<Mutex<Gate>>,
    events: UnboundedReceiver<Event>,
    log: Arc<dyn Fn(&str) + Send + Sync>,
    service: Option<Service>,
    state: HelperState,
    lines: VecDeque<(Who, String)>,
    /// So many of the lines must not get into a new conversation.
    refused: usize,
    talk: Option<Talk>,
    held: Option<Held>,
    /// What the AI has to know before the person's next words.
    note: Option<&'static str>,
    /// What the person said while the helper worked.
    said: Vec<String>,
    /// The screen on the last picture.
    display: u32,
    /// What the person does not know about yet, in US dollars.
    spent: f64,
}

impl Worker {
    pub fn new(
        gate: Arc<Mutex<Gate>>,
        events: UnboundedReceiver<Event>,
        log: Arc<dyn Fn(&str) + Send + Sync>,
    ) -> Self {
        Self {
            gate,
            events,
            log,
            service: None,
            state: HelperState::Off,
            lines: VecDeque::new(),
            refused: 0,
            talk: None,
            held: None,
            note: None,
            said: vec![],
            display: 0,
            spent: 0.0,
        }
    }

    pub async fn run(mut self) {
        loop {
            let alone = hold(&self.gate).seat.is_none();
            let event = if alone && !self.lines.is_empty() {
                match timeout(GONE, self.events.recv()).await {
                    Ok(event) => event,
                    Err(_) => {
                        self.forget();
                        continue;
                    }
                }
            } else {
                self.events.recv().await
            };
            let paused = self.state == HelperState::Paused;
            let over = match event {
                None => return,
                Some(Event::Came) => {
                    self.greet();
                    continue;
                }
                Some(Event::Say(text)) => self.begin(Some(text)).await,
                Some(Event::Go) if paused => self.begin(None).await,
                Some(Event::Stop) if paused => Over::Stopped,
                Some(Event::Forget) => Over::Forgotten,
                Some(Event::Service(service)) => Over::Changed(service),
                Some(Event::Left | Event::Go | Event::Stop | Event::Taken) => continue,
            };
            if matches!(over, Over::Closing) {
                return;
            }
            self.end(over);
        }
    }

    /// Works until something ends it. The conversation is complete then, so that it can go on later.
    async fn begin(&mut self, text: Option<String>) -> Over {
        let Some(service) = self.service.clone() else { return Over::Changed(None) };
        let before = self.before();
        if let Some(text) = &text {
            self.add(Who::Person, text);
        }
        let held = self.held.take();
        let good = |talk: &Talk| held.is_some() || talk.is_fresh();
        let talk = self.talk.take().filter(good).map_or_else(|| Talk::new(&service, &before), Ok);
        let mut talk = match talk {
            Ok(talk) => talk,
            Err(problem) => return Over::Trouble(problem),
        };
        self.set(HelperState::Working);
        (self.log)("Helper: works");
        let touched = {
            let mut gate = hold(&self.gate);
            let touched = gate.touched;
            gate.turn(true);
            touched
        };
        let spent = talk.spent();
        let over = self.work(&mut talk, text, held, touched).await;
        hold(&self.gate).turn(false);
        self.spent += talk.spent() - spent;
        for text in std::mem::take(&mut self.said) {
            talk.say(&text);
        }
        self.talk = Some(talk);
        over
    }

    /// `held` is what waited for a yes. `touched` if the person has used the PC since then.
    async fn work(
        &mut self,
        talk: &mut Talk,
        text: Option<String>,
        held: Option<Held>,
        touched: bool,
    ) -> Over {
        // Before anything that can end it, so that an order is never lost.
        if let Some(note) = self.note.take() {
            talk.hint(note);
        }
        match &text {
            Some(text) => talk.say(text),
            None => talk.hint(GO_ON),
        }
        let mut seen = false;
        if let Some(Held { calls, there }) = held {
            let agreed = text.as_deref().is_some_and(agrees);
            let same = match (there, calls.first()) {
                (Some(there), Some(Ok(action))) if agreed && !touched => match self.thing(action).await {
                    Ok(now) => now == there,
                    Err(over) => {
                        talk.take(vec![Err(CHANGED.into())], false);
                        return over;
                    }
                },
                _ => true,
            };
            if agreed && !touched && same {
                let (results, over) = self.act(calls).await;
                seen = matches!(results.last(), Some(Ok(Some(_))));
                talk.take(results, true);
                if let Some(over) = over {
                    return over;
                }
            } else {
                let why = match agreed {
                    false => NOT_AGREED,
                    true if touched => AGREED_LATE,
                    true => CHANGED,
                };
                talk.take(calls.iter().map(|_| Err(why.into())).collect(), false);
            }
        }
        if !seen {
            match self.look(None).await {
                Ok(still) => talk.show(still),
                Err(Cut::Failed(_)) => return Over::Blind,
                Err(Cut::Over(over)) => return over,
            }
        }
        for _ in 0..STEPS {
            if talk.is_full() {
                return Over::Enough;
            }
            if let Err(over) = self.watched().await {
                return over;
            }
            let log = self.log.clone();
            let reply = match self.unless(talk.think(&*log)).await {
                Ok(Ok(reply)) => reply,
                Ok(Err(problem)) => return Over::Trouble(problem),
                Err(over) => return over,
            };
            for note in &reply.notes {
                self.add(Who::Helper, note);
            }
            if let Some(why) = reply.ask {
                let steps: Vec<_> = reply.calls.iter().filter_map(|call| call.as_ref().ok()?.line()).collect();
                self.add(Who::Helper, &question("The AI service", &steps.join(", "), &why));
                self.held = Some(Held { calls: reply.calls, there: None });
                return Over::Asked;
            }
            // Such an AI wants one thing after the other.
            if let (true, [Ok(action)]) = (talk.never_asks(), &reply.calls[..]) {
                let thing = match self.thing(action).await {
                    Ok(thing) => thing,
                    Err(over) => {
                        talk.take(vec![Err(STOPPED.into())], false);
                        return over;
                    }
                };
                match guard::judge(action, thing.as_ref()) {
                    Verdict::Free => {}
                    Verdict::Ask(why) => {
                        let step = guard::step(action, thing.as_ref()).unwrap_or_default();
                        self.add(Who::Helper, &question("NodeDesk", &step, why));
                        self.held = Some(Held { calls: reply.calls, there: Some(thing) });
                        return Over::Asked;
                    }
                    Verdict::Never(why) => {
                        self.add(Who::Helper, why);
                        talk.take(vec![Err(THEIRS.into())], false);
                        return Over::Done;
                    }
                }
            }
            let done = reply.calls.is_empty();
            if done && self.said.is_empty() {
                return Over::Done;
            }
            let (results, over) = self.act(reply.calls).await;
            talk.take(results, false);
            if let Some(over) = over {
                return over;
            }
            for text in std::mem::take(&mut self.said) {
                talk.say(&text);
            }
            if done {
                match self.look(None).await {
                    Ok(still) => talk.show(still),
                    Err(Cut::Failed(_)) => {}
                    Err(Cut::Over(over)) => return over,
                }
            }
        }
        Over::Enough
    }

    /// Does one after the other until something goes wrong. The AI needs an answer to every one of them.
    async fn act(&mut self, calls: Vec<Result<Action, String>>) -> (Vec<Outcome>, Option<Over>) {
        let (count, mut results, mut why) = (calls.len(), Vec::<Outcome>::new(), None);
        for (n, call) in calls.into_iter().enumerate() {
            let done = match call {
                _ if results.last().is_some_and(Result::is_err) => Err(Cut::Failed(HALT.into())),
                Err(wrong) => Err(Cut::Failed(wrong)),
                Ok(action) => self.perform(&action, n + 1 == count).await,
            };
            results.push(done.map_err(|cut| match cut {
                Cut::Failed(text) => text,
                Cut::Over(over) => {
                    let text = match over {
                        Over::Taken => "Error: The person is using the PC themselves now, so this may not be done.",
                        Over::Alone => "Error: Nobody is watching any more, so this was not done.",
                        _ => "Error: The person pressed Stop, so this may not be done.",
                    };
                    why = Some(over);
                    text.into()
                }
            }));
        }
        (results, why)
    }

    /// The last action of several brings a picture along, so that the AI does not have to ask for it.
    async fn perform(&mut self, action: &Action, last: bool) -> Result<Option<Still>, Cut> {
        let (seat, pc) = self.watched().await?;
        if let Some(line) = action.line() {
            self.add(Who::Step, &line);
        }
        if action.points() && pc.display() != self.display {
            return Err(Cut::Failed(OTHER_SCREEN.into()));
        }
        match action {
            Action::Look => return self.look(None).await.map(Some),
            Action::LookCloser(part) => return self.look(Some(*part)).await.map(Some),
            _ => {}
        }
        for (inputs, pause) in action.touches() {
            if !inputs.is_empty() {
                let passed = hold(&self.gate).pass(seat, inputs);
                let Some(done) = passed else {
                    // Whoever closed the gate has said why.
                    self.unless(pending::<()>()).await?;
                    return Err(Over::Stopped.into());
                };
                self.unless(done).await?.map_err(|_| Cut::Failed(LOST.into()))?;
            }
            self.unless(sleep(pause)).await?;
        }
        if !last {
            return Ok(None);
        }
        self.unless(sleep(SETTLE)).await?;
        match self.look(None).await {
            Err(Cut::Failed(_)) => Ok(None),
            still => still.map(Some),
        }
    }

    /// What this action would reach. The pointer goes there first, so that the person sees what is meant.
    async fn thing(&mut self, action: &Action) -> Result<Option<Thing>, Over> {
        let at = match guard::whereabouts(action) {
            None => return Ok(None),
            Some(Where::Keyboard) => None,
            Some(Where::At(at)) => Some(at),
        };
        let (seat, pc) = self.watched().await?;
        let display = self.display;
        if let Some((x, y)) = at.filter(|_| pc.display() == display) {
            let passed = hold(&self.gate).pass(seat, vec![Input::Move { x, y }]);
            if let Some(done) = passed {
                // If the connection is gone, the action itself finds out.
                self.unless(done).await?.ok();
            }
            self.unless(sleep(HOVER)).await?;
        }
        let answer = timeout(ANSWER, spawn_blocking(move || pc.thing(display, at)));
        Ok(self.unless(answer).await?.ok().and_then(Result::ok).flatten())
    }

    async fn look(&mut self, part: Option<Part>) -> Result<Still, Cut> {
        let (_, pc) = self.watched().await?;
        let display = if part.is_some() { self.display } else { pc.display() };
        let still = self.unless(spawn_blocking(move || pc.look(display, part))).await?;
        let still = still.ok().flatten().ok_or_else(|| Cut::Failed(NO_PICTURE.into()))?;
        self.display = display;
        Ok(still)
    }

    /// The device that watches. Without one the helper waits for a while.
    async fn watched(&mut self) -> Result<(u64, Arc<dyn Pc>), Over> {
        let end = Instant::now() + AWAY;
        loop {
            let seat = hold(&self.gate).seat.clone();
            if let Some(seat) = seat {
                return Ok(seat);
            }
            match timeout_at(end, self.events.recv()).await {
                Ok(event) => self.hear(event)?,
                Err(_) => return Err(Over::Alone),
            }
        }
    }

    /// Waits for something and listens to the person meanwhile.
    async fn unless<T>(&mut self, what: impl Future<Output = T>) -> Result<T, Over> {
        let mut what = pin!(what);
        loop {
            tokio::select! {
                biased;
                event = self.events.recv() => self.hear(event)?,
                done = &mut what => return Ok(done),
            }
        }
    }

    /// Something happens while the helper works.
    fn hear(&mut self, event: Option<Event>) -> Result<(), Over> {
        match event {
            None => return Err(Over::Closing),
            Some(Event::Came) => self.greet(),
            Some(Event::Say(text)) => {
                self.add(Who::Person, &text);
                self.said.push(text);
            }
            Some(Event::Left | Event::Go) => {}
            Some(Event::Stop) => return Err(Over::Stopped),
            Some(Event::Taken) => return Err(Over::Taken),
            Some(Event::Forget) => return Err(Over::Forgotten),
            Some(Event::Service(service)) => return Err(Over::Changed(service)),
        }
        Ok(())
    }

    /// Tells the person how it ended, and gets ready for what comes next.
    fn end(&mut self, over: Over) {
        let mut paused = false;
        match over {
            Over::Done | Over::Asked | Over::Closing => {}
            Over::Stopped => self.note = Some(STOPPED),
            Over::Taken => (self.note, paused) = (Some(TAKEN), true),
            Over::Alone => (self.note, paused) = (Some(ALONE), true),
            Over::Enough => self.add(Who::Problem, ENOUGH),
            Over::Blind => self.add(Who::Problem, BLIND),
            Over::Trouble(problem) => {
                self.add(Who::Problem, problem.line());
                // The same conversation would only lead there again.
                if matches!(problem, Problem::Refused | Problem::Long | Problem::Other) {
                    self.talk = None;
                }
                if problem == Problem::Refused {
                    self.refused = self.lines.len();
                }
            }
            Over::Forgotten => self.forget(),
            Over::Changed(service) => {
                if service != self.service {
                    // Another model cannot read the thoughts of this one.
                    (self.talk, self.held) = (None, None);
                    self.service = service;
                }
                if self.service.is_none() {
                    self.forget();
                }
            }
        }
        // A pause is not the end yet.
        if !paused && self.spent > 0.0 {
            self.add(Who::Step, &price(self.spent));
            self.spent = 0.0;
        }
        self.set(match self.service {
            None => HelperState::Off,
            Some(_) if paused => HelperState::Paused,
            Some(_) => HelperState::Ready,
        });
    }

    fn forget(&mut self) {
        (self.talk, self.held, self.note, self.spent, self.refused) = (None, None, None, 0.0, 0);
        self.lines.clear();
        if self.state == HelperState::Paused {
            self.set(HelperState::Ready);
        }
    }

    fn set(&mut self, state: HelperState) {
        if std::mem::replace(&mut self.state, state) != state {
            self.tell(ToViewer::Helper { state });
        }
    }

    fn add(&mut self, who: Who, text: &str) {
        let text = cut(text, MAX_LINE).to_string();
        self.tell(ToViewer::HelperLine { first: self.lines.is_empty(), who, text: text.clone() });
        self.lines.push_back((who, text));
        if self.lines.len() > LINES {
            self.lines.pop_front();
            self.refused = self.refused.saturating_sub(1);
        }
    }

    fn tell(&self, message: ToViewer) {
        let seat = hold(&self.gate).seat.clone();
        if let Some((_, pc)) = seat {
            pc.say(message);
        }
    }

    /// Tells a new device everything.
    fn greet(&self) {
        self.tell(ToViewer::Helper { state: self.state });
        for (n, (who, text)) in self.lines.iter().enumerate() {
            self.tell(ToViewer::HelperLine { first: n == 0, who: *who, text: text.clone() });
        }
    }

    /// What was said so far, for a conversation that begins again.
    fn before(&self) -> String {
        let (mut parts, mut room) = (vec![], BEFORE);
        for (who, text) in self.lines.iter().skip(self.refused).rev() {
            let part = match who {
                Who::Person => format!("Person: {text}"),
                Who::Helper => format!("You: {text}"),
                _ => continue,
            };
            if part.len() > room {
                break;
            }
            room -= part.len();
            parts.push(part);
        }
        parts.reverse();
        parts.join("\n")
    }
}

/// Whether somebody says yes and nothing else.
fn agrees(text: &str) -> bool {
    let words: String = text.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    YES.contains(&words.as_str())
}

/// What the person reads when somebody wants their yes.
fn question(who: &str, steps: &str, why: &str) -> String {
    let mut text = format!("{who} wants your yes before the next step.");
    if !steps.is_empty() {
        text += &format!("\nNext step: {steps}");
    }
    if !why.is_empty() {
        text += &format!("\nReason: {}", cut(why, REASON));
    }
    // The apps show Yes and No below a question.
    text + "\nMay I do this?"
}

/// About what the work cost.
fn price(dollars: f64) -> String {
    let cents = (dollars * 100.0).round();
    if cents < 1.0 {
        "This cost less than 1 US cent.".into()
    } else if cents == 1.0 {
        "This cost about 1 US cent.".into()
    } else if cents < 100.0 {
        format!("This cost about {cents} US cents.")
    } else {
        format!("This cost about {dollars:.2} US dollars.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_clear_yes_is_a_yes() {
        for text in ["yes", "Yes!", " OK. ", "Yes, go ahead.", "Evet", "Oui, vas-y", "Sí"] {
            assert!(agrees(text), "{text}");
        }
        for text in ["", "no", "yes, but not to Dana", "go on", "yes and then delete it", "Not okay", "?"] {
            assert!(!agrees(text), "{text}");
        }
    }

    #[test]
    fn the_cost_is_easy_to_read() {
        assert_eq!(price(0.0004), "This cost less than 1 US cent.");
        assert_eq!(price(0.012), "This cost about 1 US cent.");
        assert_eq!(price(0.301), "This cost about 30 US cents.");
        assert_eq!(price(1.5), "This cost about 1.50 US dollars.");
    }
}
