//! How Google wants to be spoken to: the Interactions API of Gemini with its tool for computers.

use crate::action::Action;
use crate::whole::{count, Answer, Call, Dialect, Outcome, LONGEST, PROMPT};
use crate::Problem;
use serde_json::{json, Value};

/// Places are in thousandths of the picture, whatever its size is.
const GRID: (u32, u32) = (1000, 1000);
/// It scrolls in the same measure.
const NOTCH: f64 = 100.0;
/// A key that stays down when the connection breaks would be in the way of the person.
const WITHOUT: [&str; 2] = ["key_down", "key_up"];

pub struct Google;

/// One call can mean several actions.
fn read_call(name: &str, details: &Value) -> Vec<Result<Action, String>> {
    let at = |x: &str, y: &str| json!([details[x], details[y]]);
    let read = |name: &str, details: Value| Action::read(name, &details, GRID);
    let point = |name: &str| vec![read(name, json!({ "coordinate": at("x", "y") }))];
    match name {
        "click" => point("left_click"),
        "double_click" | "triple_click" | "middle_click" | "right_click" => point(name),
        "move" => point("mouse_move"),
        "mouse_down" => vec![point("mouse_move").remove(0), Ok(Action::Hold(true))],
        "mouse_up" => vec![point("mouse_move").remove(0), Ok(Action::Hold(false))],
        "drag_and_drop" => {
            let ends = json!({ "start_coordinate": at("start_x", "start_y"), "coordinate": at("end_x", "end_y") });
            vec![read("left_click_drag", ends)]
        }
        "scroll" => {
            let way = details["magnitude_in_pixels"].as_f64().unwrap_or(300.0);
            let amount = (way / NOTCH).max(1.0);
            vec![read("scroll", json!({
                "coordinate": at("x", "y"), "scroll_direction": details["direction"], "scroll_amount": amount,
            }))]
        }
        "type" => {
            let mut all = vec![read("type", json!({ "text": details["text"] }))];
            if details["press_enter"] == true {
                all.push(read("key", json!({ "text": "enter" })));
            }
            all
        }
        "press_key" => vec![read("key", json!({ "text": details["key"] }))],
        "hotkey" => {
            let keys: Vec<_> = details["keys"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            vec![read("key", json!({ "text": keys.join("+") }))]
        }
        "wait" => vec![read("wait", json!({ "duration": details["seconds"].as_f64().unwrap_or(1.0) }))],
        "take_screenshot" => vec![Ok(Action::Look)],
        _ => vec![Err(format!("Error: {name} is not available here."))],
    }
}

impl Dialect for Google {
    const ADDRESS: &'static str = "https://generativelanguage.googleapis.com";
    const ASK: &'static str = "/v1beta/interactions";
    const HEADER: &'static str = "x-goog-api-key";
    const BEFORE: &'static str = "";
    const ONLY_PICTURES: bool = false;

    fn check(_: &str) -> String {
        "/v1beta/models?pageSize=1".into()
    }

    fn question(model: &str, items: Vec<Value>, plain: bool) -> Value {
        let mut tool = json!({ "type": "computer_use", "environment": "desktop", "excluded_predefined_functions": WITHOUT });
        let mut settings = json!({ "max_output_tokens": LONGEST });
        if !plain {
            tool["enable_prompt_injection_detection"] = true.into();
            settings["thinking_level"] = "medium".into();
        }
        json!({
            "model": model, "store": false, "system_instruction": PROMPT, "input": items, "tools": [tool],
            "generation_config": settings,
        })
    }

    fn text(text: &str) -> Value {
        json!({ "type": "text", "text": text })
    }

    fn picture(jpeg: &str) -> Value {
        json!({ "type": "image", "data": jpeg, "mime_type": "image/jpeg" })
    }

    fn person(parts: Vec<Value>) -> Value {
        json!({ "type": "user_input", "content": parts })
    }

    fn result(call: &Call, outcome: Outcome) -> Value {
        let mut words = match outcome.error {
            Some(error) => json!({ "error": error }),
            None => json!({ "status": "OK" }),
        };
        if call.risk.is_some() && outcome.agreed {
            words["safety_acknowledgement"] = true.into();
        }
        let mut parts = vec![Self::text(&words.to_string())];
        parts.extend(outcome.picture.map(Self::picture));
        json!({ "type": "function_result", "name": call.name, "call_id": call.id, "result": parts })
    }

    fn read(mut answer: Value, _: (u32, u32)) -> Result<Answer, Problem> {
        match answer["status"].as_str() {
            Some("completed" | "requires_action") => {}
            Some("incomplete") => return Err(Problem::Long),
            _ => {
                let error = &answer["errors"][0];
                let words = |name: &str| error[name].as_str().unwrap_or_default();
                return Err(Self::problem(200, words("code"), words("message")));
            }
        }
        let Value::Array(items) = answer["steps"].take() else { return Err(Problem::Other) };
        let (mut notes, mut calls) = (Vec::<String>::new(), vec![]);
        for item in &items {
            match item["type"].as_str().unwrap_or_default() {
                "model_output" => {
                    let parts = item["content"].as_array().into_iter().flatten();
                    let texts = parts.filter_map(|part| part["text"].as_str()).map(str::trim);
                    notes.extend(texts.filter(|text| !text.is_empty()).map(String::from));
                }
                "function_call" => {
                    let details = &item["arguments"];
                    let name = item["name"].as_str().unwrap_or_default();
                    let decision = &details["safety_decision"];
                    // Every decision that this version does not know needs a person too.
                    let safe = matches!(decision["decision"].as_str(), Some("allowed" | "regular"));
                    let why = decision["explanation"].as_str().unwrap_or_default().to_string();
                    calls.push(Call {
                        id: item["id"].as_str().ok_or(Problem::Other)?.into(),
                        name: name.into(),
                        actions: read_call(name, details),
                        risk: (!decision.is_null() && !safe).then_some((why, Value::Null)),
                    });
                }
                _ => {}
            }
        }
        if notes.is_empty() {
            let intents = items.iter().filter_map(|item| item["arguments"]["intent"].as_str()).map(str::trim);
            notes.extend(intents.filter(|text| !text.is_empty()).take(1).map(String::from));
        }
        let usage = &answer["usage"];
        let kept = count(&usage["total_cached_tokens"]);
        let written = count(&usage["total_output_tokens"]) + count(&usage["total_thought_tokens"]);
        let usage = [(count(&usage["total_input_tokens"]) - kept).max(0.0), 0.0, kept, written];
        Ok(Answer { notes, calls, items, usage })
    }

    fn problem(status: u16, code: &str, words: &str) -> Problem {
        let refused = ["safety", "prohibited_content", "blocklist", "spii", "recitation", "content_blocked", "language"];
        match (status, code) {
            (401, _) | (_, "authentication") => Problem::Key,
            (400, _) if words.to_lowercase().contains("api key") => Problem::Key,
            (402, _) | (_, "payment_required" | "failed_precondition") => Problem::Credit,
            (_, "quota_exceeded") => Problem::Limit,
            (_, code) if refused.contains(&code) || code.starts_with("image_") => Problem::Refused,
            (413, _) => Problem::Long,
            (403 | 404, _) => Problem::Model,
            (408 | 409 | 429 | 499.., _) => Problem::Busy,
            _ => Problem::Other,
        }
    }
}
