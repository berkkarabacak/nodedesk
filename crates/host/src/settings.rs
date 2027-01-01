//! What the person chose for this PC.

use nodedesk_wire::store::Store;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Older versions kept more in this file. That is ignored.
#[derive(Debug, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    access: bool,
    awake: bool,
}

impl Default for Saved {
    fn default() -> Self {
        Self { access: true, awake: true }
    }
}

pub struct Settings(Store<Saved>);

impl Settings {
    pub fn open(file: &Path) -> Self {
        Self(Store::open(file))
    }

    /// Without this, connections that were turned off while the disk was full
    /// would be back after a restart. True if everything is saved.
    pub fn settle(&self) -> bool {
        self.0.settle()
    }

    /// False as long as another program holds the file since the start. Until then connections seem to be on.
    pub fn is_read(&self) -> bool {
        self.0.is_read()
    }

    /// Other devices may connect.
    pub fn access(&self) -> bool {
        self.0.read().access
    }

    pub fn allow(&self, on: bool) {
        self.0.change(|saved| saved.access = on);
    }

    pub fn awake(&self) -> bool {
        self.0.read().awake
    }

    pub fn keep_awake(&self, on: bool) {
        // The app repeats this at every start. That must not replace a file that could not be read yet.
        if self.awake() != on {
            self.0.change(|saved| saved.awake = on);
        }
    }
}

/// The same without a running host, for a folder as in [`crate::Host::start`]. `None` if it cannot be read.
pub fn access(folder: &Path) -> Option<bool> {
    let settings = Settings::open(&folder.join("devices.json"));
    settings.is_read().then(|| settings.access())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    #[test]
    fn the_settings_survive_a_restart_and_a_newer_version() {
        let folder = std::env::temp_dir().join(format!("nodedesk-settings-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("devices.json");
        let settings = Settings::open(&file);
        assert!(settings.access() && settings.awake());
        settings.allow(false);
        settings.keep_awake(false);
        let again = Settings::open(&file);
        assert!(!again.access() && !again.awake());

        let old = json!({ "access": false, "devices": [{ "id": "a", "name": "Phone", "added": 7 }] });
        std::fs::write(&file, old.to_string()).unwrap();
        let settings = Settings::open(&file);
        assert!(!settings.access() && settings.awake());
        settings.allow(true);
        let new: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(new, json!({ "access": true, "awake": true }));

        std::fs::write(&file, b"[broken").unwrap();
        assert!(Settings::open(&file).awake());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
