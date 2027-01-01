//! The settings that are the same on all PCs of the person. See "Shared settings" in docs/one-app.md.

use crate::home::Settings;
use nodedesk_account::Account;
use nodedesk_wire::{cut, Quality};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

type Values = BTreeMap<String, Value>;

const QUALITY: &str = "pc.quality";
const KEYS: &str = "pc.keys";
const TOUCHPAD: &str = "pc.touchpad";
const JUMPS: &str = "pc.jumps";
const MOST_JUMPS: usize = 200;
/// The shortcuts that the person has made on a phone.
const MINE: &str = "mine";
const MOST_MINE: usize = 20;

/// One of the person's own shortcuts.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Mine {
    name: String,
    /// In the order in which they go down.
    keys: Vec<u8>,
}

/// What of these settings goes to the other PCs. Nothing that protects this PC may be in it, because whoever gets into
/// the account could change it.
fn told(settings: &Settings) -> Values {
    let all = [
        (QUALITY, json!(settings.quality)), (KEYS, json!(!settings.keeps_keys)), (TOUCHPAD, json!(settings.touchpad)), (JUMPS, json!(settings.jumps)),
    ];
    all.map(|(name, value)| (name.to_string(), value)).into()
}

/// Those that the person has changed.
pub fn changed(before: &Settings, after: &Settings) -> Values {
    let before = told(before);
    told(after).into_iter().filter(|(name, value)| before.get(name) != Some(value)).collect()
}

/// Takes over what the account knows. What makes no sense changes nothing.
pub fn take(settings: &mut Settings, all: &Values) {
    let first = Settings::default();
    // `null` is one that was put back.
    let flag = |name: &str, now: bool, first: bool| match all.get(name) {
        Some(Value::Null) => first,
        Some(value) => value.as_bool().unwrap_or(now),
        None => now,
    };
    settings.keeps_keys = !flag(KEYS, !settings.keeps_keys, !first.keeps_keys);
    settings.touchpad = flag(TOUCHPAD, settings.touchpad, first.touchpad);
    settings.quality = match all.get(QUALITY) {
        Some(Value::Null) => first.quality,
        Some(value) => serde_json::from_value::<Quality>(value.clone()).unwrap_or(settings.quality),
        None => settings.quality,
    };
    match all.get(JUMPS) {
        Some(Value::Null) => settings.jumps.clear(),
        Some(Value::Object(jumps)) => {
            let keys = |keys: &Value| keys.as_str().filter(|keys| are_keys(keys)).map(String::from);
            settings.jumps = jumps.iter().filter_map(|(to, one)| Some((to.clone(), keys(one)?))).take(MOST_JUMPS).collect();
        }
        _ => {}
    }
}

/// Such as `Ctrl+Alt+PageDown`, or nothing. Only the page knows what it means.
pub fn are_keys(text: &str) -> bool {
    text.len() <= 40 && text.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '+')
}

/// What the person has chosen here and the account does not know.
pub fn missing(settings: &Settings, all: &Values) -> Values {
    changed(&Settings::default(), settings).into_iter().filter(|(name, _)| !all.contains_key(name)).collect()
}

/// The person's own shortcuts. The phone keeps them as a text of its own.
pub fn mine(all: Option<&Values>) -> Vec<Mine> {
    let text = all.and_then(|all| all.get(MINE)).and_then(Value::as_str).unwrap_or("[]");
    let list: Vec<Value> = serde_json::from_str(text).unwrap_or_default();
    let one = |one: &Value| {
        let name: String = one["name"].as_str()?.chars().filter(|letter| !letter.is_control()).collect();
        let name = cut(name.trim(), 100).to_string();
        let keys: Vec<u8> = one["keys"].as_array()?.iter().map(|key| u8::try_from(key.as_u64()?).ok()).collect::<Option<_>>()?;
        (!name.is_empty() && (1..=5).contains(&keys.len()) && !keys.contains(&0)).then_some(Mine { name, keys })
    };
    list.iter().filter_map(one).take(MOST_MINE).collect()
}

/// Whether this PC has the same settings as the others. `None` while nobody is signed in.
pub fn on(account: &Account) -> Option<bool> {
    (account.status().state == nodedesk_account::State::In).then(|| account.shares())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(json: Value) -> Values {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn only_what_protects_nothing_goes_to_other_pcs() {
        let mut settings = Settings::default();
        (settings.quiet, settings.keeps_clipboard, settings.helper, settings.no_menu) = (true, true, true, true);
        (settings.silent, settings.start_with_windows, settings.folder) = (true, Some(false), Some("C:\\x".into()));
        assert_eq!(changed(&Settings::default(), &settings), Values::new());
        let before = settings.clone();
        take(&mut settings, &all(json!({ "pc.clipboard": true, "pc.helper": false, "quiet": false, "pc.folder": "D:\\" })));
        assert_eq!(settings, before);
        (settings.keeps_keys, settings.quality) = (true, Quality::Sharp);
        assert_eq!(changed(&before, &settings), all(json!({ "pc.keys": false, "pc.quality": "sharp" })));
    }

    #[test]
    fn what_another_pc_has_chosen_counts_and_nonsense_does_not() {
        let mut settings = Settings::default();
        take(&mut settings, &all(json!({ "pc.keys": false, "pc.quality": "saver", "pc.touchpad": 7, "phone.touchpad": true })));
        assert_eq!((settings.keeps_keys, settings.quality, settings.touchpad), (true, Quality::Saver, false));
        take(&mut settings, &all(json!({ "pc.keys": null, "pc.quality": "best" })));
        assert_eq!((settings.keeps_keys, settings.quality), (false, Quality::Saver));
        take(&mut settings, &all(json!({ "pc.jumps": { "next": "Ctrl+Alt+N", "a": "no\nkeys", "b": 7, "c": "" } })));
        assert_eq!(settings.jumps, [("next".into(), "Ctrl+Alt+N".into()), ("c".into(), String::new())].into());
        take(&mut settings, &all(json!({ "pc.jumps": "nonsense" })));
        assert_eq!(settings.jumps.len(), 2);
        take(&mut settings, &all(json!({ "pc.jumps": null })));
        assert!(settings.jumps.is_empty());
        settings.touchpad = true;
        assert_eq!(missing(&settings, &all(json!({ "pc.quality": "saver" }))), all(json!({ "pc.touchpad": true })));
        assert_eq!(missing(&Settings::default(), &Values::new()), Values::new());
    }

    #[test]
    fn shortcuts_come_from_the_phone() {
        let text = r#"[{"id":1,"name":" Mail\n","keys":[17,18,124]},{"id":2,"name":"","keys":[1]},{"id":3,"name":"x","keys":[]},{"id":4,"name":"y","keys":[999]},7]"#;
        let found = mine(Some(&all(json!({ "mine": text }))));
        assert_eq!(found, [Mine { name: "Mail".into(), keys: vec![17, 18, 124] }]);
        assert_eq!(mine(Some(&all(json!({ "mine": 5 })))), []);
        assert_eq!(mine(None), []);
    }
}
