//! A pretended AI service on this computer, for tests and for trying the helper at no cost.
//!
//! It speaks as Anthropic, OpenAI, Google and SkyCUA do, keeps conversations and objects to mistakes as the real ones do. What it answers comes from a script.
//! [`obey`] is one that does what the person writes: `click 500 300; type hello & key Return; ask Shall I go on?`

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread::{sleep, spawn};
use std::time::Duration;

use crate::{hold, Maker};

mod others;
mod skycua;

pub enum Answer {
    /// Blocks as the real service writes them. It waits for the PC if there is a call among them.
    Say(Vec<Value>),
    /// It does not want to.
    Refuse,
    /// Status, kind, words, and a code if there is one.
    Fail(u16, &'static str, &'static str, Option<&'static str>),
    /// Thinks for a while first.
    Slowly(Duration, Vec<Value>),
}

/// Gets the whole conversation.
type Script = dyn Fn(&[Value]) -> Answer + Send + Sync;

/// Runs until the program ends.
pub struct Server {
    port: u16,
    world: Arc<World>,
}

struct World {
    script: Box<Script>,
    asked: Mutex<Vec<Value>>,
    /// By the number of their last answer. Each can go on once.
    kept: Mutex<HashMap<String, Option<Vec<Value>>>>,
    /// It does not know this part of a question, and says so with this code.
    refused: Mutex<Option<(&'static str, Option<&'static str>)>>,
    /// So often it still says that it is starting, as an AI on a rented computer.
    dozes: Mutex<u32>,
}

type Reply = (u16, Value);

impl Server {
    /// With 0 the computer chooses a free port.
    pub fn start(port: u16, script: impl Fn(&[Value]) -> Answer + Send + Sync + 'static) -> std::io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        let port = listener.local_addr()?.port();
        let (asked, kept, refused, dozes) = Default::default();
        let world = Arc::new(World { script: Box::new(script), asked, kept, refused, dozes });
        let doors = world.clone();
        spawn(move || {
            for stream in listener.incoming().flatten() {
                let world = doors.clone();
                spawn(move || world.serve(stream));
            }
        });
        Ok(Self { port, world })
    }

    pub fn address(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// Everything that was asked so far, as it came in.
    pub fn asked(&self) -> Vec<Value> {
        hold(&self.world.asked).clone()
    }

    /// Does not accept questions with this part any more, as a service that has changed.
    pub fn refuse(&self, part: &'static str, code: Option<&'static str>) {
        *hold(&self.world.refused) = Some((part, code));
    }

    /// SkyCUA is asleep, and somebody has to look so often before it is awake.
    pub fn doze(&self, times: u32) {
        *hold(&self.world.dozes) = times;
    }

    /// Forgets every conversation, as the real service does after some minutes.
    pub fn forget(&self) {
        hold(&self.world.kept).clear();
    }
}

impl World {
    fn serve(&self, mut stream: TcpStream) -> Option<()> {
        let mut reader = BufReader::new(stream.try_clone().ok()?);
        let (mut head, mut length) = (vec![], 0);
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).ok().filter(|n| *n > 0)?;
            let line = line.trim_end().to_string();
            if line.is_empty() {
                break;
            }
            if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = n.trim().parse().ok()?;
            }
            head.push(line);
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).ok()?;
        let key = head.iter().find_map(|line| {
            let (name, value) = line.split_once(": ")?;
            if name.eq_ignore_ascii_case("x-goog-api-key") {
                return Some(value);
            }
            name.eq_ignore_ascii_case("authorization").then(|| value.strip_prefix("Bearer ")).flatten()
        });
        let path = head.first()?.split(' ').nth(1)?.split('?').next()?;
        let other = match path {
            "/v1/responses" => Some(Maker::OpenAi),
            _ if path.starts_with("/v1/models/gpt-") => Some(Maker::OpenAi),
            _ if path.starts_with("/v1beta/") => Some(Maker::Google),
            "/readyz" | "/v1/cua/act" => Some(Maker::SkyCua),
            _ => None,
        };
        let (status, body) = match path {
            _ if other == Some(Maker::SkyCua) => {
                if key.is_none_or(|key| key == "wrong") {
                    (401, json!({ "error": "missing credentials for proxy authorization" }))
                } else {
                    self.skycua(path == "/readyz", serde_json::from_slice(&body).unwrap_or_default())
                }
            }
            _ if other.is_some() => {
                let maker = other?;
                match path {
                    _ if key.is_none_or(|key| key == "wrong") => {
                        let code = if maker == Maker::OpenAi { "invalid_api_key" } else { "authentication" };
                        others::error(maker, 401, code, "This key is not right.")
                    }
                    "/v1/responses" | "/v1beta/interactions" => {
                        self.other(maker, serde_json::from_slice(&body).unwrap_or_default())
                    }
                    "/v1beta/models" | "/v1/models/gpt-6.2-sol" => (200, json!({})),
                    _ => others::error(maker, 404, "model_not_found", "nothing here"),
                }
            }
            _ if key.is_none_or(|key| key == "wrong") => error(401, "authentication_error", "invalid x-api-key", None),
            _ if key == Some("everywhere") => {
                let words = "This API key is not scoped to a workspace, so this request must include a header.";
                error(400, "invalid_request_error", words, None)
            }
            "/v1/messages" => self.message(serde_json::from_slice(&body).unwrap_or_default()),
            path => match path.strip_prefix("/v1/models/") {
                Some(id) if id.starts_with("claude-") => {
                    let made = "2026-12-01T00:00:00Z";
                    (200, json!({ "type": "model", "id": id, "display_name": id, "created_at": made }))
                }
                _ => error(404, "not_found_error", "nothing here", None),
            },
        };
        let body = body.to_string();
        let head = "Content-Type: application/json\r\nConnection: close\r\nRequest-Id: req_pretended";
        write!(stream, "HTTP/1.1 {status} Pretended\r\n{head}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).ok()?;
        stream.flush().ok()
    }

    fn other(&self, maker: Maker, ask: Value) -> Reply {
        hold(&self.asked).push(ask.clone());
        let refused = hold(&self.refused).map(|(part, _)| part);
        if let Some(part) = refused.filter(|part| {
            let outputs = ask["input"].as_array().into_iter().flatten().map(|item| &item["output"]);
            outputs.chain([&ask["tools"][0]]).any(|place| place.get(part).is_some())
        }) {
            return others::error(maker, 400, "unknown_parameter", &format!("Unknown parameter: {part}"));
        }
        match others::talk(maker, &ask) {
            Err(words) => others::error(maker, 400, "invalid_request", &words),
            Ok(talk) => others::reply(maker, (self.script)(&talk)),
        }
    }

    fn skycua(&self, look: bool, ask: Value) -> Reply {
        let mut dozes = hold(&self.dozes);
        if *dozes > 0 {
            *dozes -= u32::from(look);
            let state = json!({ "ready": false, "status": "pending" });
            return (503, if look { state } else { json!({ "error": "not ready" }) });
        }
        drop(dozes);
        if look {
            return (200, json!({ "ready": true, "status": "ok", "backend": "pretended", "protocol_version": 1 }));
        }
        hold(&self.asked).push(ask.clone());
        match skycua::talk(&ask) {
            // The real one says no more than this.
            Err(words) => (422, json!({ "error": "invalid v1 request or image parts", "why": words })),
            Ok(talk) => skycua::reply(&ask, (self.script)(&talk)),
        }
    }

    fn message(&self, ask: Value) -> Reply {
        hold(&self.asked).push(ask.clone());
        let wrong = |words: &str| error(400, "invalid_request_error", words, None);
        if let Some((part, code)) = hold(&self.refused).filter(|(part, _)| ask.get(part).is_some()) {
            return error(400, "invalid_request_error", &format!("{part}: Extra inputs are not permitted"), code);
        }
        let Some(new) = ask["messages"].as_array() else { return wrong("messages: Field required") };
        let mut talk = match ask["thread"]["type"].as_str() {
            Some("continue") => {
                if ask.get("system").is_some() || ask.get("tools").is_some() {
                    return wrong("thread: system and tools belong to the first request");
                }
                let mut kept = hold(&self.kept);
                match kept.get_mut(ask["thread"]["previous_message_id"].as_str().unwrap_or_default()) {
                    None => return error(404, "not_found_error", "no such thread", Some("thread_not_found")),
                    Some(kept) => match kept.take() {
                        Some(talk) => talk,
                        None => {
                            let code = Some("thread_already_continued");
                            return error(400, "invalid_request_error", "continued before", code);
                        }
                    },
                }
            }
            _ if ask.get("system").is_none() || ask.get("tools").is_none() => return wrong("system and tools are missing"),
            _ => vec![],
        };
        talk.extend(new.iter().cloned());
        if let Some(words) = objection(&talk) {
            return wrong(&words);
        }
        let (blocks, reason) = match (self.script)(&talk) {
            Answer::Fail(status, kind, words, code) => return error(status, kind, words, code),
            Answer::Refuse => (vec![], "refusal"),
            Answer::Say(blocks) => (blocks, ""),
            Answer::Slowly(time, blocks) => {
                sleep(time);
                (blocks, "")
            }
        };
        let calls = blocks.iter().any(|block| block["type"] == "tool_use");
        let reason = match reason {
            "" if calls => "tool_use",
            "" => "end_turn",
            reason => reason,
        };
        let id = format!("msg_{}", hold(&self.asked).len());
        if ask.get("thread").is_some() && reason != "refusal" {
            talk.push(json!({ "role": "assistant", "content": blocks }));
            hold(&self.kept).insert(id.clone(), Some(talk));
        }
        let usage = json!({
            "input_tokens": 100, "output_tokens": 200,
            "cache_creation_input_tokens": 3000, "cache_read_input_tokens": 10_000,
        });
        let answer = json!({
            "id": id, "type": "message", "role": "assistant", "model": ask["model"], "content": blocks,
            "stop_reason": reason, "stop_sequence": null, "usage": usage,
        });
        (200, answer)
    }
}

fn error(status: u16, kind: &str, words: &str, code: Option<&str>) -> Reply {
    let mut error = json!({ "type": kind, "message": words });
    if let Some(code) = code {
        error["details"] = json!({ "error_code": code });
    }
    (status, json!({ "type": "error", "error": error, "request_id": "req_pretended" }))
}

fn blocks(message: &Value) -> &[Value] {
    message["content"].as_array().map_or(&[], Vec::as_slice)
}

/// What the real service would not accept.
fn objection(talk: &[Value]) -> Option<String> {
    for (n, message) in talk.iter().enumerate() {
        let person = message["role"] == "user";
        if n == 0 && !person {
            return Some("the first message must be from the user".into());
        }
        if blocks(message).is_empty() {
            return Some(format!("message {n} is empty"));
        }
        let calls = |message: &Value| -> Vec<Value> {
            blocks(message).iter().filter(|b| b["type"] == "tool_use").map(|b| b["id"].clone()).collect()
        };
        let results = blocks(message).iter().take_while(|block| block["type"] == "tool_result");
        let answered: Vec<_> = results.clone().map(|block| block["tool_use_id"].clone()).collect();
        let open = n.checked_sub(1).and_then(|before| talk.get(before)).map(calls).unwrap_or_default();
        if answered != open {
            return Some(format!("message {n} answers {answered:?} instead of {open:?}"));
        }
        if results.clone().any(|block| block["toolset_name"] != "computer") {
            return Some(format!("message {n} does not name the toolset"));
        }
        let pictures = blocks(message).iter().chain(results.flat_map(blocks)).filter(|block| block["type"] == "image");
        for picture in pictures {
            let source = &picture["source"];
            if source["media_type"] != "image/jpeg" || !source["data"].as_str().is_some_and(|data| data.starts_with("/9j/")) {
                return Some(format!("message {n} has a picture that is no JPEG file"));
            }
        }
        let empty = |block: &Value| block["type"] == "text" && block["text"].as_str().is_none_or(str::is_empty);
        if blocks(message).iter().any(empty) {
            return Some(format!("message {n} has an empty text"));
        }
    }
    None
}

/// What was asked at OpenAI, Google or SkyCUA, as the scripts get it.
pub fn talk(maker: Maker, ask: &Value) -> Vec<Value> {
    if maker == Maker::SkyCua { skycua::talk(ask) } else { others::talk(maker, ask) }.unwrap_or_default()
}

/// What the person or this PC said last, in one line each.
pub fn heard(talk: &[Value]) -> Vec<String> {
    let line = |block: &Value| match block["type"].as_str().unwrap_or_default() {
        "text" => block["text"].as_str().unwrap_or_default().to_string(),
        "tool_result" => {
            let mut words: Vec<_> = blocks(block).iter().map(|part| {
                if part["type"] == "image" { "picture".to_string() } else { part["text"].as_str().unwrap_or_default().into() }
            }).collect();
            words.extend(block["content"].as_str().map(String::from));
            words.join(" and ")
        }
        "image" => "picture".into(),
        other => other.into(),
    };
    talk.last().map(|message| blocks(message).iter().map(line).collect()).unwrap_or_default()
}

/// A note for the person between two steps.
pub fn note(text: &str) -> Value {
    json!({ "type": "thinking", "thinking": text, "signature": "pretended" })
}

pub fn text(text: &str) -> Value {
    json!({ "type": "text", "text": text })
}

/// Something to do on the PC. Every `id` may come only once in a conversation.
pub fn call(id: &str, name: &str, input: Value) -> Value {
    json!({ "type": "tool_use", "id": id, "name": name, "input": input, "toolset_name": "computer" })
}

/// The service wants a yes of the person before this one, and says why. Anthropic does not do that.
pub fn risky(mut call: Value, why: &str) -> Value {
    call["check"] = why.into();
    call
}

/// Does what the person writes. Steps are divided by `;`, and actions that go together by `&`.
pub fn obey(talk: &[Value]) -> Answer {
    let words = |message: &Value| {
        let mut texts = blocks(message).iter().filter_map(|block| block["text"].as_str());
        // The helper itself writes these two.
        texts.rfind(|text| !text.starts_with('(') && !text.starts_with("Go on with")).map(String::from)
    };
    let Some((at, order)) = talk.iter().enumerate().rev().find_map(|(n, message)| {
        (message["role"] == "user").then(|| words(message)).flatten().map(|words| (n, words))
    }) else {
        return Answer::Say(vec![text("Hm?")]);
    };
    let step = talk[at..].iter().filter(|message| message["role"] == "assistant").count();
    let Some(step_text) = order.split(';').nth(step).map(str::trim) else {
        return Answer::Say(vec![text("Done.")]);
    };
    let mut answer = vec![note(&format!("Now: {step_text}"))];
    for (n, action) in step_text.split('&').map(str::trim).enumerate() {
        let risk = action.strip_prefix("risky ");
        let action = risk.unwrap_or(action);
        let (what, rest) = action.split_once(' ').unwrap_or((action, ""));
        let numbers: Vec<f64> = rest.split(' ').filter_map(|word| word.parse().ok()).collect();
        let two = |from: usize| numbers.get(from..from + 2).map_or(json!([0, 0]), |two| json!(two));
        // Phones begin with a capital letter.
        let (name, input) = match what.to_lowercase().as_str() {
            "click" => ("left_click", json!({ "coordinate": two(0) })),
            "double" => ("double_click", json!({ "coordinate": two(0) })),
            "right" => ("right_click", json!({ "coordinate": two(0) })),
            "move" => ("mouse_move", json!({ "coordinate": two(0) })),
            "drag" => ("left_click_drag", json!({ "start_coordinate": two(0), "coordinate": two(2) })),
            "scroll" => ("scroll", json!({ "scroll_direction": rest, "scroll_amount": 3 })),
            "type" => ("type", json!({ "text": rest })),
            "key" => ("key", json!({ "text": rest })),
            "wait" => ("wait", json!({ "duration": numbers.first().unwrap_or(&1.0) })),
            "zoom" => ("zoom", json!({ "region": numbers })),
            "look" => ("screenshot", json!({})),
            "ask" => return Answer::Say(vec![text(rest)]),
            "refuse" => return Answer::Refuse,
            "poor" => {
                return Answer::Fail(400, "invalid_request_error", "Your credit balance is too low to access the API.", None)
            }
            _ => return Answer::Say(vec![text(&format!("You said: {order}"))]),
        };
        let call = call(&format!("toolu_{}_{step}_{n}", talk.len()), name, input);
        answer.push(if risk.is_some() { risky(call, "This cannot be undone.") } else { call });
    }
    Answer::Slowly(Duration::from_millis(900), answer)
}
