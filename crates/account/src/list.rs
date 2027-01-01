//! The entries of the list, and what is saved of it on this device.

use crate::google::File;
use crate::{Device, Me};
use nodedesk_wire::cut;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Google allows 124 bytes for the name and the value of a property together.
const LONGEST: usize = 100;

/// Names come from other devices and are shown on the screen.
pub(crate) fn tidy(name: &str) -> String {
    let clean: String = name.chars().filter(|c| !c.is_control() && !matches!(c, '\u{FFFE}' | '\u{FFFF}')).collect();
    cut(clean.trim(), 64).trim().to_string()
}

/// A browser that somebody has signed in with. It is no device, and is only in the list for a short time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Visitor {
    pub id: String,
    /// Such as `Edge on Windows`.
    pub name: String,
    /// In seconds since 1970.
    pub until: u64,
}

impl Visitor {
    /// The longest time that one may have, with a little more for clocks that differ.
    const LONGEST: u64 = 60 * 60 + 5 * 60;

    pub fn counts(&self, now: u64) -> bool {
        (now + 1..=now + Self::LONGEST).contains(&self.until)
    }
}

/// How a device describes itself.
pub(crate) fn describe(me: &Me) -> Value {
    json!({
        "id": me.id, "name": tidy(&me.name), "platform": me.platform,
        "version": cut(&me.version, LONGEST), "machine": cut(&me.machine, LONGEST),
    })
}

impl File {
    pub fn get(&self, property: &str) -> &str {
        self.properties.get(property).map_or("", String::as_str)
    }

    /// Whose entry it is. `None` if it is not one.
    pub fn device(&self) -> Option<&str> {
        self.key("id")
    }

    /// The entry of a browser. It has another name than the one of a device, so that versions of NodeDesk which know
    /// nothing of browsers and their end let none in.
    pub fn visitor(&self) -> Option<Visitor> {
        let id = self.key("browser")?.to_string();
        let name = Some(tidy(self.get("name"))).filter(|name| !name.is_empty()).unwrap_or_else(|| "Browser".into());
        Some(Visitor { id, name, until: self.get("until").parse().unwrap_or(0) })
    }

    fn key(&self, property: &str) -> Option<&str> {
        let id = self.get(property);
        let good = id.len() == 64 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        good.then_some(id)
    }

    /// The name that a person gave the device.
    pub fn called(&self) -> Option<String> {
        Some(tidy(self.get("called"))).filter(|name| !name.is_empty())
    }

    pub fn describes(&self, me: &Me) -> bool {
        describe(me).as_object().is_some_and(|all| all.iter().all(|(key, value)| Some(self.get(key)) == value.as_str()))
    }

    fn name(&self) -> String {
        let own = self.called().unwrap_or_else(|| tidy(self.get("name")));
        match (own.is_empty(), self.get("platform")) {
            (false, _) => own,
            (true, "windows") => "PC".into(),
            (true, _) => "Phone".into(),
        }
    }
}

/// The file `account.json`. Damaged or missing, it means signed out.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Saved {
    pub signed_in: bool,
    pub email: Option<String>,
    /// The file with the entry of this device.
    pub own: Option<String>,
    /// The name that a person gave this device.
    pub called: Option<String>,
    pub devices: Vec<Device>,
    /// Those that may still count.
    pub visitors: Vec<Visitor>,
    /// Signed out, but not gone from the account yet.
    pub leaving: Option<Leaving>,
}

/// What this device still has to delete at Google.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Leaving {
    pub email: Option<String>,
    /// The file with the entry of this device.
    pub own: Option<String>,
    /// It was just signing in. Nobody has heard whether Google made the entry, and there may be two.
    pub cut_off: bool,
}

impl Saved {
    /// The same after Google has sent the list. `own` is the entry of the device `me`.
    pub fn after(&self, files: &[File], me: &str, own: &File, now: u64) -> Self {
        let mut visitors: Vec<_> = files.iter().filter_map(File::visitor).filter(|visitor| visitor.counts(now)).collect();
        visitors.sort_by(|a, b| a.id.cmp(&b.id).then(b.until.cmp(&a.until)));
        visitors.dedup_by(|a, b| a.id == b.id);
        let mut devices: Vec<Device> = vec![];
        let mut files: Vec<_> = files.iter().filter_map(|file| Some((file.device()?, file))).collect();
        // Two entries of one device can only be a leftover. The newest counts.
        files.sort_by(|a, b| b.1.modified.cmp(&a.1.modified));
        for (id, file) in files {
            if id != me && devices.iter().all(|device| device.id != id) {
                let used = self.devices.iter().find(|device| device.id == id).and_then(|device| device.used);
                devices.push(Device { id: id.into(), name: file.name(), platform: file.get("platform").into(), used });
            }
        }
        devices.sort_by(|a, b| b.used.cmp(&a.used).then_with(|| a.name.cmp(&b.name)).then_with(|| a.id.cmp(&b.id)));
        Self { own: Some(own.id.clone()), called: own.called(), devices, visitors, ..self.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn me() -> Me {
        let id = "a".repeat(64);
        Me { id, name: " Laptop\n".into(), platform: "windows".into(), version: "2".into(), machine: "m".into() }
    }

    fn file(id: &str, modified: &str, properties: &[(&str, &str)]) -> File {
        let mut all = vec![("id", id)];
        all.extend(properties);
        let properties = all.into_iter().map(|(key, value)| (key.to_string(), value.to_string())).collect();
        File { id: format!("file-{modified}"), properties, modified: modified.into() }
    }

    fn own() -> File {
        let properties = serde_json::from_value(describe(&me())).unwrap();
        File { id: "own".into(), properties, modified: "1".into() }
    }

    #[test]
    fn a_device_describes_itself_and_notices_when_that_is_out_of_date() {
        let mut own = own();
        assert_eq!((own.get("name"), own.device()), ("Laptop", Some(me().id.as_str())));
        assert!(own.describes(&me()));
        own.properties.insert("called".into(), "Office".into());
        assert!(own.describes(&me()), "a given name is not its own business");
        assert!(!own.describes(&Me { version: "3".into(), ..me() }));
        assert!(!file(&me().id, "1", &[]).describes(&me()));
    }

    #[test]
    fn the_list_has_every_other_device_once() {
        let (b, c) = ("b".repeat(64), "c".repeat(64));
        let used = Device { id: c.clone(), name: "?".into(), platform: "android".into(), used: Some(7) };
        let before = Saved { signed_in: true, email: Some("ann@example.com".into()), devices: vec![used], ..Saved::default() };
        let files = [
            own(),
            file(&b, "2", &[("name", "Old"), ("platform", "windows")]),
            file(&b, "3", &[("name", "New\u{7}"), ("called", " "), ("platform", "windows")]),
            file(&c, "1", &[("name", "Phone X"), ("called", "Mine"), ("platform", "android")]),
            file("nonsense", "4", &[("name", "Strange")]),
            file(&"D".repeat(64), "4", &[]),
        ];
        let after = before.after(&files, &me().id, &files[0], 0);
        let list: Vec<_> = after.devices.iter().map(|d| (d.id.as_str(), d.name.as_str(), d.used)).collect();
        assert_eq!(list, [(c.as_str(), "Mine", Some(7)), (b.as_str(), "New", None)]);
        assert_eq!((after.own.as_deref(), &after.called, &after.email), (Some("own"), &None, &before.email));
        // Without any name it is still called something.
        let files = [own(), file(&b, "2", &[("platform", "windows")]), file(&c, "2", &[])];
        let names: Vec<_> = before.after(&files, &me().id, &files[0], 0).devices.into_iter().map(|d| d.name).collect();
        assert_eq!(names, ["Phone", "PC"]);
    }

    #[test]
    fn a_browser_counts_for_an_hour_and_is_never_a_device() {
        let browser = |letter: &str, until: &str| {
            let properties = [("browser", letter.repeat(64)), ("until", until.into()), ("name", "Edge\n".into())];
            let properties = properties.map(|(key, value): (&str, String)| (key.to_string(), value)).into();
            File { id: "f".into(), properties, modified: "1".into() }
        };
        let files =
            [own(), browser("b", "5000"), browser("c", "1000"), browser("d", "9999"), browser("e", ""), browser("X", "5000")];
        let after = Saved::default().after(&files, &me().id, &files[0], 1000);
        assert_eq!(after.visitors, [Visitor { id: "b".repeat(64), name: "Edge".into(), until: 5000 }]);
        assert!(after.devices.is_empty());
        let one = &after.visitors[0];
        assert!(one.counts(4999) && !one.counts(5000) && !one.counts(5001) && !one.counts(1000 - 1));
    }

    #[test]
    fn long_names_fit_and_stay_whole_characters() {
        let long = tidy(&"ş".repeat(100));
        assert_eq!((long.len(), long.chars().all(|c| c == 'ş')), (64, true));
        let me = Me { name: "ş".repeat(100), version: "9".repeat(500), ..me() };
        for (key, value) in describe(&me).as_object().unwrap() {
            assert!(key.len() + value.as_str().unwrap().len() <= 124, "{key}");
        }
    }
}
