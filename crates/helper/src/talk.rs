//! A conversation with the AI that the person has chosen.

use crate::action::Action;
use crate::google::Google;
use crate::openai::OpenAi;
use crate::whole::{self, Whole};
use crate::{claude, Maker, Model, Problem, Service, Still};

/// What an AI says to one message.
pub struct Reply {
    /// For the person.
    pub notes: Vec<String>,
    /// What to do now, or for the AI why that cannot be done. Empty if it is the person's turn.
    pub calls: Vec<Result<Action, String>>,
    /// The service wants the person to agree to the calls first. This is why, if it says so.
    pub ask: Option<String>,
}

pub enum Talk {
    Claude(Box<claude::Talk>),
    OpenAi(Box<Whole<OpenAi>>),
    Google(Box<Whole<Google>>),
}

macro_rules! each {
    ($talk:expr, $one:ident => $what:expr) => {
        match $talk {
            Talk::Claude($one) => $what,
            Talk::OpenAi($one) => $what,
            Talk::Google($one) => $what,
        }
    };
}

/// Asks the service whether this key works. It costs nothing.
pub async fn check(service: &Service) -> Result<(), Problem> {
    match Model::of(&service.model).maker {
        Maker::Anthropic => claude::check(service).await,
        Maker::OpenAi => whole::check::<OpenAi>(service).await,
        Maker::Google => whole::check::<Google>(service).await,
    }
}

impl Talk {
    /// `before` is what was said in the conversation that this one takes the place of.
    pub fn new(service: &Service, before: &str) -> Result<Self, Problem> {
        let mut talk = match Model::of(&service.model).maker {
            Maker::Anthropic => Self::Claude(claude::Talk::new(service)?.into()),
            Maker::OpenAi => Self::OpenAi(Whole::new(service)?.into()),
            Maker::Google => Self::Google(Whole::new(service)?.into()),
        };
        if !before.is_empty() {
            talk.say(&format!("(This was said before. The pictures from then are gone.)\n{before}\n(Now it goes on.)"));
        }
        Ok(talk)
    }

    /// Going on with it is better than beginning again.
    pub fn is_fresh(&self) -> bool {
        each!(self, talk => talk.is_fresh())
    }

    /// It has so many pictures that a new one has to begin.
    pub fn is_full(&self) -> bool {
        each!(self, talk => talk.is_full())
    }

    /// In US dollars.
    pub fn spent(&self) -> f64 {
        each!(self, talk => talk.spent)
    }

    pub fn say(&mut self, text: &str) {
        each!(self, talk => talk.say(text));
    }

    /// Shows the whole screen.
    pub fn show(&mut self, still: Still) {
        each!(self, talk => talk.show(still));
    }

    /// What came of the calls, in their order. Every one of them needs an answer. `agreed` if the service wanted a
    /// yes of the person and got it.
    pub fn take(&mut self, results: Vec<Result<Option<Still>, String>>, agreed: bool) {
        match self {
            Self::Claude(talk) => talk.take(results),
            Self::OpenAi(talk) => talk.take(results, agreed),
            Self::Google(talk) => talk.take(results, agreed),
        }
    }

    /// Sends what is next and waits for the answer. Whoever stops waiting can go on later.
    pub async fn think(&mut self, log: &(dyn Fn(&str) + Send + Sync)) -> Result<Reply, Problem> {
        each!(self, talk => talk.think(log).await)
    }
}
