//! How OpenAI wants to be spoken to: the Responses API with its tool for computers.

use crate::action::Action;
use crate::whole::{count, Answer, Call, Dialect, Outcome, LONGEST, PROMPT};
use crate::Problem;
use serde_json::{json, Value};

/// It scrolls in pixels.
const NOTCH: f64 = 100.0;
/// It never says how long it wants to wait.
const PAUSE: f64 = 2.0;

pub struct OpenAi;

fn address(jpeg: &str) -> String {
    format!("data:image/jpeg;base64,{jpeg}")
}

fn read_action(action: &Value, picture: (u32, u32)) -> Result<Action, String> {
    let at = json!([action["x"], action["y"]]);
    let keys: Vec<&str> = action["keys"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    // It writes `A` for the key, not for the capital letter.
    let keys = keys.join("+").to_lowercase();
    let read = |name: &str, details: Value| Action::read(name, &details, picture);
    let kind = action["type"].as_str().unwrap_or_default();
    match kind {
        "click" => match action["button"].as_str().unwrap_or("left") {
            "left" => read("left_click", json!({ "coordinate": at, "text": keys })),
            "right" => read("right_click", json!({ "coordinate": at, "text": keys })),
            "wheel" => read("middle_click", json!({ "coordinate": at, "text": keys })),
            other => Err(format!("Error: The mouse button {other} is not available here.")),
        },
        "double_click" => read("double_click", json!({ "coordinate": at, "text": keys })),
        "move" => read("mouse_move", json!({ "coordinate": at })),
        "drag" => {
            let points = action["path"].as_array().into_iter().flatten();
            let points: Option<Vec<_>> = points.map(|p| Some([p["x"].as_f64()?, p["y"].as_f64()?])).collect();
            Action::drag(&points.unwrap_or_default(), &keys, picture)
        }
        "scroll" => {
            let notches = |name: &str| {
                let way = action[name].as_f64().unwrap_or_default() / NOTCH;
                // Less than one notch is still meant as something.
                if way == 0.0 { 0.0 } else { way.abs().max(1.0).copysign(way) }
            };
            Action::scroll([count(&action["x"]), count(&action["y"])], notches("scroll_x"), -notches("scroll_y"), &keys, picture)
        }
        "keypress" => read("key", json!({ "text": keys })),
        "type" => read("type", json!({ "text": action["text"] })),
        "wait" => read("wait", json!({ "duration": PAUSE })),
        "screenshot" => Ok(Action::Look),
        _ => Err(format!("Error: {kind} is not available here.")),
    }
}

impl Dialect for OpenAi {
    const ADDRESS: &'static str = "https://api.openai.com";
    const ASK: &'static str = "/v1/responses";
    const HEADER: &'static str = "Authorization";
    const BEFORE: &'static str = "Bearer ";
    const ONLY_PICTURES: bool = true;

    fn check(model: &str) -> String {
        format!("/v1/models/{model}")
    }

    fn question(model: &str, mut items: Vec<Value>, plain: bool) -> Value {
        if plain {
            for item in items.iter_mut().filter(|item| item["type"] == "computer_call_output") {
                if let Some(output) = item["output"].as_object_mut() {
                    output.remove("detail");
                }
            }
        }
        // Its own place for instructions would cost more, because the service does not keep it.
        items.insert(0, json!({ "role": "developer", "content": PROMPT }));
        json!({
            "model": model, "input": items, "tools": [{ "type": "computer" }], "max_output_tokens": LONGEST,
            "store": false, "include": ["reasoning.encrypted_content"],
        })
    }

    fn text(text: &str) -> Value {
        json!({ "type": "input_text", "text": text })
    }

    fn picture(jpeg: &str) -> Value {
        json!({ "type": "input_image", "image_url": address(jpeg), "detail": "original" })
    }

    fn person(parts: Vec<Value>) -> Value {
        json!({ "role": "user", "content": parts })
    }

    fn result(call: &Call, outcome: Outcome) -> Value {
        let picture = address(outcome.picture.unwrap_or(outcome.latest));
        let mut result = json!({
            "type": "computer_call_output", "call_id": call.id,
            "output": { "type": "computer_screenshot", "image_url": picture, "detail": "original" },
        });
        if let Some((_, checks)) = call.risk.as_ref().filter(|_| outcome.agreed) {
            result["acknowledged_safety_checks"] = checks.clone();
        }
        result
    }

    fn read(mut answer: Value, picture: (u32, u32)) -> Result<Answer, Problem> {
        match answer["status"].as_str() {
            Some("completed") => {}
            Some("incomplete") if answer["incomplete_details"]["reason"] == "content_filter" => return Err(Problem::Refused),
            Some("incomplete") => return Err(Problem::Long),
            _ => {
                let error = &answer["error"];
                let words = |name: &str| error[name].as_str().unwrap_or_default();
                return Err(Self::problem(200, words("code"), words("message")));
            }
        }
        let Value::Array(items) = answer["output"].take() else { return Err(Problem::Other) };
        let (mut notes, mut calls) = (vec![], vec![]);
        for item in &items {
            match item["type"].as_str().unwrap_or_default() {
                "message" => {
                    for part in item["content"].as_array().into_iter().flatten() {
                        if part["type"] == "refusal" {
                            return Err(Problem::Refused);
                        }
                        let text = part["text"].as_str().unwrap_or_default().trim();
                        if !text.is_empty() {
                            notes.push(text.into());
                        }
                    }
                }
                "computer_call" => {
                    let several = item["actions"].as_array().filter(|actions| !actions.is_empty());
                    let actions = match several {
                        Some(actions) => actions.iter().map(|action| read_action(action, picture)).collect(),
                        None if item["action"].is_object() => vec![read_action(&item["action"], picture)],
                        None => vec![Ok(Action::Look)],
                    };
                    let checks = item["pending_safety_checks"].as_array().filter(|checks| !checks.is_empty());
                    let risk = checks.map(|checks| {
                        let words: Vec<_> = checks.iter().filter_map(|check| check["message"].as_str()).collect();
                        (words.join(" "), json!(checks))
                    });
                    let id = item["call_id"].as_str().ok_or(Problem::Other)?.into();
                    calls.push(Call { id, name: String::new(), actions, risk });
                }
                _ => {}
            }
        }
        let usage = &answer["usage"];
        let (all, details) = (count(&usage["input_tokens"]), &usage["input_tokens_details"]);
        let (kept, keeps) = (count(&details["cached_tokens"]), count(&details["cache_write_tokens"]));
        let usage = [(all - kept - keeps).max(0.0), keeps, kept, count(&usage["output_tokens"])];
        Ok(Answer { notes, calls, items, usage })
    }

    fn problem(status: u16, code: &str, words: &str) -> Problem {
        match (status, code) {
            (_, "credit_balance_exhausted" | "insufficient_quota") => Problem::Credit,
            (_, code) if code.ends_with("limit_exceeded") && code != "rate_limit_exceeded" => Problem::Limit,
            (_, "context_length_exceeded") | (413, _) => Problem::Long,
            (_, "invalid_prompt" | "content_policy_violation") if words.contains("policy") => Problem::Refused,
            (401, _) => Problem::Key,
            (403 | 404, _) => Problem::Model,
            (408 | 409 | 429 | 500.., _) | (_, "server_error" | "rate_limit_exceeded") => Problem::Busy,
            _ => Problem::Other,
        }
    }
}
