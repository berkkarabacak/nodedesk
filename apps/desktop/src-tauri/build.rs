use serde_json::Value;
use std::io::ErrorKind;

fn main() {
    // Without the file, which is not in the repository, this copy of NodeDesk cannot sign in.
    println!("cargo:rerun-if-changed=google");
    let file: Value = match std::fs::read_to_string("google/client.json") {
        Ok(text) => serde_json::from_str(&text).expect("google/client.json is damaged"),
        Err(error) if error.kind() == ErrorKind::NotFound => Value::Null,
        Err(error) => panic!("google/client.json cannot be read: {error}"),
    };
    let right = file.is_null() || file["installed"]["client_id"].as_str().is_some_and(|id| !id.is_empty());
    assert!(right, "google/client.json is not the file of a client for a desktop app");
    for (name, field) in [("GOOGLE_ID", "client_id"), ("GOOGLE_SECRET", "client_secret")] {
        println!("cargo:rustc-env={name}={}", file["installed"][field].as_str().unwrap_or_default());
    }
    tauri_build::build()
}
