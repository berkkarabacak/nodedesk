//! The settings of the helper: whether the devices may give orders to an AI on this PC, which one does the work,
//! and the keys of the person for it.

use crate::home::Home;
use crate::log;
use crate::remote::{Answer, Remote};
use crate::vault::{Paper, Vault, HELPER, HELPER_GOOGLE, HELPER_OPENAI, HELPER_SKYCUA};
use nodedesk_account::Safe;
use nodedesk_host::helper::{check, Maker, Model, Problem, Service, MODELS};
use serde::Serialize;
use tauri::State;

const KEPT: &str = "Windows could not keep the key. Restart this PC and try again.";
const GONE: &str = "Windows could not delete the key. Restart this PC and try again.";
const SAVED: &str = "This could not be saved, so it only holds until NodeDesk starts again. Check that the disk is not full.";

/// What the window shows. It never gets to see a key.
#[derive(Debug, PartialEq, Serialize)]
pub struct Status {
    on: bool,
    /// The id of the model that does the work.
    model: &'static str,
    makers: Vec<Offer>,
}

/// One AI service.
#[derive(Debug, PartialEq, Serialize)]
struct Offer {
    id: &'static str,
    /// There is a key for it.
    key: bool,
    models: Vec<Choice>,
}

#[derive(Debug, PartialEq, Serialize)]
struct Choice {
    id: &'static str,
    name: &'static str,
}

/// The address of a pretended AI service. Published versions know only the real one.
fn pretended() -> Option<String> {
    let address = std::env::var("NODEDESK_HELPER").ok();
    address.filter(|address| cfg!(feature = "pretend") && !address.is_empty())
}

/// Every service has its own place, so that nobody has to look for a key again after trying another one.
fn safe(home: &Home, maker: Maker) -> Box<dyn Safe> {
    if home.test {
        return Box::new(Paper(home.data.join(format!("helper-key-{}", maker.id()))));
    }
    let name = match maker {
        Maker::Anthropic => HELPER,
        Maker::OpenAi => HELPER_OPENAI,
        Maker::Google => HELPER_GOOGLE,
        Maker::SkyCua => HELPER_SKYCUA,
    };
    Box::new(Vault(name.into()))
}

fn key(home: &Home, maker: Maker) -> Option<String> {
    let key = safe(home, maker).read();
    let key = key.inspect_err(|error| log::say(&format!("The key of the helper cannot be read: {error}")));
    key.ok().flatten().filter(|key| !key.is_empty())
}

/// The best one if the person has not chosen, or if this version does not know it any more.
fn model(home: &Home) -> &'static Model {
    Model::of(home.settings().helper_model.as_deref().unwrap_or_default())
}

fn status(home: &Home) -> Status {
    let model = model(home);
    let offer = |maker: Maker| Offer {
        id: maker.id(),
        key: key(home, maker).is_some(),
        models: MODELS.iter().filter(|m| m.maker == maker).map(|m| Choice { id: m.id, name: m.name }).collect(),
    };
    let makers: Vec<_> = Maker::ALL.into_iter().map(offer).collect();
    let key = makers.iter().any(|offer| offer.key && offer.id == model.maker.id());
    Status { on: key && home.settings().helper, model: model.id, makers }
}

/// What the host needs for it. `None` if it is off.
pub fn service(home: &Home) -> Option<Service> {
    let model = model(home);
    let key = home.settings().helper.then(|| key(home, model.maker)).flatten()?;
    Some(Service { key, model: model.id.into(), address: pretended() })
}

/// Nothing changes if the AI service does not accept this key.
async fn begin(home: &Home, service: Service) -> Answer {
    check(&service).await.map_err(|problem| {
        log::say(&format!("The key of the helper was not accepted: {problem:?}"));
        sentence(problem)
    })?;
    safe(home, Model::of(&service.model).maker).write(&service.key).map_err(|error| {
        log::say(&format!("The key of the helper cannot be saved: {error}"));
        KEPT
    })?;
    choose(home, true, service.model)
}

fn choose(home: &Home, on: bool, model: String) -> Answer {
    let changed = home.change(|settings| (settings.helper, settings.helper_model) = (on, Some(model)));
    changed.map_err(|_| SAVED.into())
}

fn forget(home: &Home, maker: Maker) -> Answer {
    // Without this setting nobody can use the key, even if Windows does not let go of it.
    let working = model(home).maker == maker;
    let off = if working { home.change(|settings| settings.helper = false) } else { Ok(()) };
    safe(home, maker).clear().map_err(|error| {
        log::say(&format!("The key of the helper cannot be deleted: {error}"));
        GONE
    })?;
    off.map_err(|_| SAVED.into())
}

/// For somebody who has just put in a key.
fn sentence(problem: Problem) -> &'static str {
    match problem {
        Problem::Key => "The AI service does not accept this key. Check that you have copied all of it.",
        Problem::Scope => "This key belongs to no workspace. Make another one and choose a workspace under “Scope”.",
        Problem::Credit => "There is no credit left in your account at the AI service. Add some there and try again.",
        Problem::Limit => "Your account at the AI service has reached its spending limit.",
        Problem::Model => "This key does not work for this model. Choose another model.",
        Problem::Busy => "The AI service has too much to do right now. Try again in a minute.",
        Problem::Unreachable => "This PC cannot reach the AI service. Check your internet connection and try again.",
        Problem::Asleep => "Nobody starts at this address. Look at the computer that you rent for the AI, and go through the guide again.",
        Problem::Refused | Problem::Long | Problem::Other => {
            "The AI service gave an answer that NodeDesk does not understand. Try again in a moment."
        }
    }
}

#[tauri::command]
pub async fn helper_status(remote: State<'_, Remote>) -> Answer<Status> {
    Ok(status(&remote.home))
}

/// Puts in a key and turns the helper on.
#[tauri::command]
pub async fn helper_start(remote: State<'_, Remote>, key: String, model: String) -> Answer {
    let result = begin(&remote.home, Service { key: key.trim().into(), model, address: pretended() }).await;
    remote.help();
    result
}

#[tauri::command]
pub async fn helper_settings(remote: State<'_, Remote>, on: bool, model: String) -> Answer {
    let result = choose(&remote.home, on, model);
    remote.help();
    result
}

/// Deletes the key for this service, and turns the helper off if it worked with it.
#[tauri::command]
pub async fn helper_forget(remote: State<'_, Remote>, maker: String) -> Answer {
    let maker = Maker::ALL.into_iter().find(|known| known.id() == maker).ok_or(GONE)?;
    let result = forget(&remote.home, maker);
    remote.help();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use nodedesk_host::helper::pretend::{obey, Server};
    use serde_json::json;

    #[test]
    fn every_problem_is_a_finished_sentence() {
        let problems = [
            Problem::Key,
            Problem::Scope,
            Problem::Credit,
            Problem::Limit,
            Problem::Model,
            Problem::Busy,
            Problem::Unreachable,
            Problem::Asleep,
            Problem::Other,
        ];
        for text in problems.map(sentence).into_iter().chain([KEPT, GONE, SAVED]) {
            assert!(text.ends_with('.') && text.starts_with(char::is_uppercase), "{text}");
        }
    }

    #[tokio::test]
    async fn it_is_off_until_a_key_works() {
        let folder = std::env::temp_dir().join(format!("nodedesk-helper-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let home = || Home::at(&folder);
        let server = Server::start(0, obey).unwrap();
        let with = |key: &str, n: usize| Service {
            key: key.into(),
            model: MODELS[n].id.into(),
            address: Some(server.address()),
        };
        let off = serde_json::to_value(status(&home())).unwrap();
        assert_eq!((&off["on"], &off["model"]), (&json!(false), &json!(MODELS[0].id)));
        let makers: Vec<_> = off["makers"].as_array().unwrap().iter().map(|maker| (&maker["id"], &maker["key"])).collect();
        assert_eq!(json!(makers), json!([["anthropic", false], ["openai", false], ["google", false], ["skycua", false]]));
        assert_eq!(off["makers"][0]["models"][0], json!({ "id": MODELS[0].id, "name": MODELS[0].name }));
        let has = |maker: Maker| key(&home(), maker).is_some();
        assert!(service(&home()).is_none());

        for (key, part) in [("wrong", "does not accept"), ("", "does not accept"), ("everywhere", "no workspace")] {
            assert!(begin(&home(), with(key, 0)).await.unwrap_err().contains(part), "{key}");
        }
        assert_eq!(serde_json::to_value(status(&home())).unwrap(), off);

        begin(&home(), with("right", 1)).await.unwrap();
        let after = status(&home());
        assert_eq!((after.on, after.model, has(Maker::Anthropic)), (true, MODELS[1].id, true));
        let found = service(&home()).unwrap();
        assert_eq!((found.key.as_str(), found.model.as_str()), ("right", MODELS[1].id));
        // The key is in no file that people send around when they look for a mistake.
        assert!(!std::fs::read_to_string(folder.join("settings.json")).unwrap().contains("right"));

        choose(&home(), false, MODELS[2].id.into()).unwrap();
        assert!(service(&home()).is_none());
        let after = status(&home());
        assert_eq!((after.on, after.model, has(Maker::Anthropic)), (false, MODELS[2].id, true));
        choose(&home(), true, "gone".into()).unwrap();
        assert_eq!(service(&home()).unwrap().model, MODELS[0].id);

        // Another service has a key of its own, and nobody else gets to see that one.
        let first = |maker| MODELS.iter().position(|model| model.maker == maker).unwrap();
        choose(&home(), true, MODELS[first(Maker::OpenAi)].id.into()).unwrap();
        assert!(!status(&home()).on && service(&home()).is_none());
        for (maker, key) in [(Maker::OpenAi, "one"), (Maker::Google, "two"), (Maker::SkyCua, "three")] {
            begin(&home(), with(key, first(maker))).await.unwrap();
            assert_eq!(service(&home()).unwrap().key, key);
        }
        choose(&home(), true, MODELS[0].id.into()).unwrap();
        assert_eq!(service(&home()).unwrap().key, "right");
        // The helper goes on if it does not need the key that goes.
        forget(&home(), Maker::Google).unwrap();
        assert!(status(&home()).on && !has(Maker::Google) && has(Maker::OpenAi));

        forget(&home(), Maker::Anthropic).unwrap();
        assert!(!status(&home()).on && !has(Maker::Anthropic) && has(Maker::OpenAi));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
