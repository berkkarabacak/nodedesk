//! Newer versions of this app: what `nodedesk_news` finds, loads and checks, told to the app in events.
//!
//! There is one piece of work at a time, and only the newest one is heard.

use crate::app::hold;
use crate::log::say;
use nodedesk_news::{Source, Step, Trouble, Version, Web, KEY};
use nodedesk_viewer::Stage;
use serde_json::{json, Value};
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::task::AbortHandle;

const PLATFORM: &str = "android";
/// What the file ends with.
const KIND: &str = ".apk";
/// The app hears at most once in this time how far a loading is.
const BEAT: Duration = Duration::from_millis(250);

/// Whose versions the app wants to hear of.
#[derive(Clone)]
struct Ask {
    source: Source,
    mine: Version,
    sdk: u32,
}

#[derive(Default)]
struct State {
    ask: Option<Ask>,
    /// The version that the app has heard of last.
    known: Option<Version>,
    /// Where the last loading put its file.
    folder: Option<PathBuf>,
    /// Counts the pieces of work.
    turn: u64,
    work: Work,
}

#[derive(Default)]
enum Work {
    #[default]
    None,
    Looking(AbortHandle),
    Loading(AbortHandle),
}

pub struct News {
    stage: Arc<dyn Stage>,
    state: Mutex<State>,
}

/// Where the list is. Published copies pass neither of the two, and then only this project counts.
pub fn source(address: Option<String>, key: Option<String>) -> Source {
    match address {
        Some(address) => Source::at(&address, key.as_deref().unwrap_or(KEY)),
        None => Source::real(),
    }
}

fn failed(why: &str, loading: bool) -> Value {
    json!({ "e": "news", "state": "failed", "why": why, "loading": loading })
}

fn why(trouble: &Trouble) -> &'static str {
    match trouble {
        Trouble::Net(_) => "noInternet",
        Trouble::Disk(error) => match error.kind() {
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => "full",
            _ => "failed",
        },
        Trouble::Gone(_) => "gone",
        Trouble::Large | Trouble::Damaged => "wrong",
        Trouble::Answer(_) => "failed",
    }
}

/// These have to be called where tokio runs, and none of them waits.
impl News {
    pub fn new(stage: Arc<dyn Stage>) -> Arc<Self> {
        Arc::new(Self { stage, state: Mutex::default() })
    }

    /// Looks for something newer than `mine` that runs on a phone with the level `sdk` of Android. If something is
    /// on its way already, its events are the answer.
    pub fn look(self: &Arc<Self>, mine: &str, sdk: u32, source: Source) {
        let mut state = hold(&self.state);
        if !matches!(state.work, Work::None) {
            return;
        }
        match Version::parse(mine) {
            Ok(mine) => {
                let ask = Ask { source, mine, sdk };
                state.ask = Some(ask.clone());
                state.work = Work::Looking(self.begin(&mut state, ask, None));
            }
            Err(_) => {
                say("News: this version has no proper number");
                self.stage.event(failed("failed", false).to_string());
            }
        }
    }

    /// Reads the list again, loads the newest version into this folder and checks it.
    pub fn load(self: &Arc<Self>, folder: PathBuf) {
        let mut state = hold(&self.state);
        match &state.work {
            Work::Loading(_) => return,
            Work::Looking(look) => look.abort(),
            Work::None => {}
        }
        let Some(ask) = state.ask.clone() else {
            say("News: nobody has looked before");
            return self.stage.event(failed("failed", true).to_string());
        };
        state.folder = Some(folder.clone());
        state.work = Work::Loading(self.begin(&mut state, ask, Some(folder)));
    }

    /// Ends a loading. After this nothing of it is heard any more. With `forget`, what it has loaded is deleted.
    pub fn stop(&self, forget: bool) {
        let mut state = hold(&self.state);
        if let Work::Loading(work) = &state.work {
            work.abort();
            state.turn += 1;
            state.work = Work::None;
        }
        if let (true, Some(folder)) = (forget, &state.folder) {
            nodedesk_news::forget(folder);
        }
    }

    fn begin(self: &Arc<Self>, state: &mut State, ask: Ask, folder: Option<PathBuf>) -> AbortHandle {
        state.turn += 1;
        let (news, turn, loading) = (self.clone(), state.turn, folder.is_some());
        let work = async move {
            let last = news.work(turn, &ask, folder).await.unwrap_or_else(|trouble| {
                say(&format!("News: {trouble}"));
                failed(why(&trouble), loading)
            });
            news.tell(turn, true, &last);
        };
        tokio::spawn(work).abort_handle()
    }

    /// Passes an event on, unless something newer has begun or somebody has stopped this.
    fn tell(&self, turn: u64, last: bool, event: &Value) {
        let mut state = hold(&self.state);
        if state.turn == turn {
            if last {
                state.work = Work::None;
            }
            // Still with the lock, so that nobody can stop it in between.
            self.stage.event(event.to_string());
        }
    }

    /// Whether the app has not heard of this version yet.
    fn learn(&self, version: &Version) -> bool {
        hold(&self.state).known.replace(version.clone()).as_ref() != Some(version)
    }

    /// Returns the last event.
    async fn work(&self, turn: u64, ask: &Ask, folder: Option<PathBuf>) -> Result<Value, Trouble> {
        let web = Web::new().ok_or_else(|| Trouble::Disk(ErrorKind::Unsupported.into()))?;
        let Some(offer) = ask.source.find(&web, PLATFORM, KIND, &ask.mine).await? else {
            say("News: nothing newer");
            // Whoever wants to load has seen an offer before.
            return if folder.is_none() { Ok(json!({ "e": "news", "state": "none" })) } else { Err(Trouble::Gone(404)) };
        };
        let (version, size) = (offer.version.to_string(), offer.size.unwrap_or(0));
        let fresh = self.learn(&offer.version);
        if !offer.fits(ask.sdk) {
            say(&format!("News: {version} needs a newer Android"));
            return Ok(json!({ "e": "news", "state": "tooNew", "version": version }));
        }
        let there = json!({ "e": "news", "state": "there", "version": version, "size": size });
        let Some(folder) = folder else {
            say(&format!("News: {version} is there"));
            return Ok(there);
        };
        if fresh {
            self.tell(turn, false, &there);
        }
        say(&format!("News: {version} is being loaded, {size} bytes"));
        let mut told = None::<Instant>;
        let step = |step| {
            let event = match step {
                Step::Moving(_) if told.is_some_and(|at| at.elapsed() < BEAT) => return,
                Step::Moving(bytes) => {
                    told = Some(Instant::now());
                    json!({ "e": "news", "state": "moving", "version": version, "bytes": bytes, "size": size })
                }
                Step::Checking => json!({ "e": "news", "state": "checking", "version": version }),
            };
            self.tell(turn, false, &event);
        };
        let file = ask.source.load(&web, &offer, KIND, &folder, step).await?;
        say(&format!("News: {version} is complete and right"));
        Ok(json!({ "e": "news", "state": "ready", "version": version, "size": size, "file": file }))
    }
}

#[cfg(test)]
mod tests;
