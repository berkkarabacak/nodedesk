//! The pretended service in the languages of OpenAI and Google. The scripts stay the same: what comes in is turned
//! into the blocks that they know, and what they answer is turned back.

use super::{blocks, Answer, Reply};
use crate::Maker;
use serde_json::{json, Value};

/// What was asked, as a conversation of blocks, or what the real service would object to.
pub fn talk(maker: Maker, ask: &Value) -> Result<Vec<Value>, String> {
    let model = ask["model"].as_str().unwrap_or_default();
    if !crate::MODELS.iter().any(|known| known.maker == maker && known.id == model) {
        return Err(format!("there is no model {model}"));
    }
    if ask["store"] != false {
        return Err("this would be kept".into());
    }
    let items = ask["input"].as_array().ok_or("input is no list")?;
    if maker == Maker::OpenAi { openai(ask, items) } else { google(ask, items) }
}

/// Adds a block to the last message, or begins a new one if it is from somebody else.
fn add(talk: &mut Vec<Value>, role: &str, block: Value) {
    if talk.last().is_none_or(|message| message["role"] != role) {
        talk.push(json!({ "role": role, "content": [] }));
    }
    if let Some(content) = talk.last_mut().and_then(|message| message["content"].as_array_mut()) {
        content.push(block);
    }
}

fn jpeg(data: Option<&str>) -> Result<Value, String> {
    let good = data.is_some_and(|data| data.starts_with("/9j/"));
    good.then(|| json!({ "type": "image" })).ok_or_else(|| "a picture is no JPEG file".into())
}

fn words(part: &Value) -> Result<Value, String> {
    let text = part["text"].as_str().filter(|text| !text.is_empty()).ok_or("a text is empty")?;
    Ok(json!({ "type": "text", "text": text }))
}

/// Every call needs its answer before anything else happens.
fn settle(open: &mut Vec<Value>, id: &Value) -> Result<Value, String> {
    if open.is_empty() || open[0]["id"] != *id {
        return Err(format!("{id} answers no open call"));
    }
    Ok(open.remove(0))
}

fn result(id: &Value, agreed: bool, mut content: Vec<Value>) -> Value {
    if agreed {
        content.insert(0, json!({ "type": "text", "text": "agreed" }));
    }
    json!({ "type": "tool_result", "tool_use_id": id, "content": content })
}

fn openai(ask: &Value, items: &[Value]) -> Result<Vec<Value>, String> {
    if ask["tools"] != json!([{ "type": "computer" }]) || ask["include"] != json!(["reasoning.encrypted_content"]) {
        return Err("tools or include are wrong".into());
    }
    let Some((first, items)) = items.split_first().filter(|(first, _)| first["role"] == "developer") else {
        return Err("the instructions are missing".into());
    };
    if !first["content"].as_str().is_some_and(|text| text.contains("NodeDesk")) {
        return Err("the instructions are empty".into());
    }
    let picture = |url: &Value| jpeg(url.as_str().and_then(|url| url.strip_prefix("data:image/jpeg;base64,")));
    let (mut talk, mut open) = (vec![], Vec::<Value>::new());
    for item in items {
        match (item["type"].as_str(), item["role"].as_str()) {
            (Some("computer_call_output"), _) => {
                let call = settle(&mut open, &item["call_id"])?;
                if item["output"]["type"] != "computer_screenshot" {
                    return Err("only pictures are an answer".into());
                }
                let checks = &item["acknowledged_safety_checks"];
                if !checks.is_null() && *checks != call["checks"] {
                    return Err("nobody asked for this yes".into());
                }
                let content = vec![picture(&item["output"]["image_url"])?];
                add(&mut talk, "user", result(&item["call_id"], !checks.is_null(), content));
            }
            _ if !open.is_empty() && item["type"] != "computer_call" => return Err("a call has no answer".into()),
            (None, Some("user")) => {
                for part in blocks(item) {
                    let block = match part["type"].as_str() {
                        Some("input_text") => words(part)?,
                        Some("input_image") => picture(&part["image_url"])?,
                        _ => return Err("this is no part of a message".into()),
                    };
                    add(&mut talk, "user", block);
                }
            }
            (Some("reasoning"), _) if item["encrypted_content"] == "pretended" => add(&mut talk, "assistant", item.clone()),
            (Some("message"), Some("assistant")) if item["id"] == "msg_1" => add(&mut talk, "assistant", item.clone()),
            (Some("computer_call"), _) => {
                open.push(json!({ "id": item["call_id"], "checks": item["pending_safety_checks"] }));
                add(&mut talk, "assistant", item.clone());
            }
            _ => return Err(format!("this is no item: {}", item["type"])),
        }
    }
    if open.is_empty() { Ok(talk) } else { Err("a call has no answer".into()) }
}

fn google(ask: &Value, items: &[Value]) -> Result<Vec<Value>, String> {
    let tool = &ask["tools"][0];
    if tool["type"] != "computer_use" || tool["environment"] != "desktop" {
        return Err("the tool is wrong".into());
    }
    if !ask["system_instruction"].as_str().is_some_and(|text| text.contains("NodeDesk")) {
        return Err("the instructions are missing".into());
    }
    let part = |part: &Value| match part["type"].as_str() {
        Some("text") => words(part),
        Some("image") if part["mime_type"] == "image/jpeg" => jpeg(part["data"].as_str()),
        _ => Err("this is no part of a message".into()),
    };
    let (mut talk, mut open) = (vec![], Vec::<Value>::new());
    for item in items {
        match item["type"].as_str() {
            Some("function_result") => {
                let call = settle(&mut open, &item["call_id"])?;
                if call["name"] != item["name"] {
                    return Err("this is the answer to something else".into());
                }
                let parts = item["result"].as_array().ok_or("there is no result")?;
                let said: Value = parts[0]["text"].as_str().and_then(|text| serde_json::from_str(text).ok()).ok_or("no words")?;
                let agreed = said["safety_acknowledgement"] == true;
                if agreed && !call["asked"].is_object() {
                    return Err("nobody asked for this yes".into());
                }
                let text = said["error"].as_str().or(said["status"].as_str()).ok_or("neither good nor bad")?;
                let mut content = vec![json!({ "type": "text", "text": text })];
                for picture in &parts[1..] {
                    content.push(part(picture)?);
                }
                add(&mut talk, "user", result(&item["call_id"], agreed, content));
            }
            Some("function_call") => {
                let asked = &item["arguments"]["safety_decision"];
                open.push(json!({ "id": item["id"], "name": item["name"], "asked": asked }));
                add(&mut talk, "assistant", item.clone());
            }
            _ if !open.is_empty() => return Err("a call has no answer".into()),
            Some("user_input") => {
                for piece in blocks(item) {
                    add(&mut talk, "user", part(piece)?);
                }
            }
            Some("thought") if item["signature"] == "pretended" => add(&mut talk, "assistant", item.clone()),
            Some("model_output") => add(&mut talk, "assistant", item.clone()),
            _ => return Err(format!("this is no step: {}", item["type"])),
        }
    }
    if open.is_empty() { Ok(talk) } else { Err("a call has no answer".into()) }
}

pub fn error(maker: Maker, status: u16, code: &str, words: &str) -> Reply {
    let mut error = json!({ "code": code, "message": words });
    if maker == Maker::OpenAi {
        (error["type"], error["param"]) = ("invalid_request_error".into(), Value::Null);
    }
    (status, json!({ "error": error }))
}

pub fn reply(maker: Maker, answer: Answer) -> Reply {
    let open = maker == Maker::OpenAi;
    let blocks = match answer {
        Answer::Say(blocks) => blocks,
        Answer::Slowly(time, blocks) => {
            std::thread::sleep(time);
            blocks
        }
        Answer::Refuse if open => {
            let part = json!({ "type": "refusal", "refusal": "No." });
            let item = json!({ "type": "message", "id": "msg_1", "role": "assistant", "content": [part] });
            return (200, json!({ "status": "completed", "output": [item], "usage": {} }));
        }
        Answer::Refuse => return error(maker, 400, "safety", "Blocked."),
        Answer::Fail(_, _, words, _) if words.contains("credit balance") => {
            let (status, code) = if open { (429, "credit_balance_exhausted") } else { (402, "payment_required") };
            return error(maker, status, code, words);
        }
        Answer::Fail(status, kind, words, _) => return error(maker, status, kind, words),
    };
    (200, if open { responses(&blocks) } else { interaction(&blocks) })
}

fn responses(blocks: &[Value]) -> Value {
    let mut items = vec![json!({ "type": "reasoning", "id": "rs_1", "summary": [], "encrypted_content": "pretended" })];
    for block in blocks {
        if block["type"] != "tool_use" {
            let text = if block["type"] == "text" { &block["text"] } else { &block["thinking"] };
            let part = json!({ "type": "output_text", "text": text, "annotations": [] });
            items.push(json!({ "type": "message", "id": "msg_1", "role": "assistant", "status": "completed", "content": [part] }));
            continue;
        }
        let action = action(block);
        if let Some(actions) = items.last_mut().and_then(|item| item["actions"].as_array_mut()) {
            actions.push(action);
        } else {
            items.push(json!({
                "type": "computer_call", "id": "cu_1", "call_id": block["id"], "status": "completed",
                "actions": [action], "pending_safety_checks": [],
            }));
        }
        if let (Some(item), Some(why)) = (items.last_mut(), block["check"].as_str()) {
            item["pending_safety_checks"] = json!([{ "id": "sc_1", "code": "pretended", "message": why }]);
        }
    }
    let details = json!({ "cached_tokens": 10_000, "cache_write_tokens": 3000 });
    let usage = json!({ "input_tokens": 13_100, "input_tokens_details": details, "output_tokens": 200 });
    json!({ "id": "resp_1", "object": "response", "status": "completed", "error": null, "output": items, "usage": usage })
}

fn action(block: &Value) -> Value {
    let input = &block["input"];
    let point = |at: &Value| json!({ "x": at[0], "y": at[1] });
    let at = &input["coordinate"];
    let click = |button: &str| json!({ "type": "click", "button": button, "x": at[0], "y": at[1] });
    match block["name"].as_str().unwrap_or_default() {
        "left_click" => click("left"),
        "right_click" => click("right"),
        "double_click" => json!({ "type": "double_click", "x": at[0], "y": at[1], "keys": null }),
        "mouse_move" => json!({ "type": "move", "x": at[0], "y": at[1] }),
        "left_click_drag" => json!({ "type": "drag", "path": [point(&input["start_coordinate"]), point(at)] }),
        "scroll" => {
            let way = if input["scroll_direction"] == "up" { -300 } else { 300 };
            json!({ "type": "scroll", "x": 5, "y": 5, "scroll_x": 0, "scroll_y": way })
        }
        "type" => json!({ "type": "type", "text": input["text"] }),
        "key" => {
            let keys: Vec<_> = input["text"].as_str().unwrap_or_default().split('+').map(str::to_uppercase).collect();
            json!({ "type": "keypress", "keys": keys })
        }
        "wait" => json!({ "type": "wait" }),
        "screenshot" => json!({ "type": "screenshot" }),
        other => json!({ "type": other }),
    }
}

fn interaction(blocks: &[Value]) -> Value {
    let mut steps = vec![json!({ "type": "thought", "signature": "pretended" })];
    let mut waits = false;
    for block in blocks {
        if block["type"] != "tool_use" {
            let text = if block["type"] == "text" { &block["text"] } else { &block["thinking"] };
            steps.push(json!({ "type": "model_output", "content": [{ "type": "text", "text": text }] }));
            continue;
        }
        waits = true;
        let (name, mut details) = function(block);
        details["intent"] = "Do it".into();
        if let Some(why) = block["check"].as_str() {
            details["safety_decision"] = json!({ "decision": "require_confirmation", "explanation": why });
        }
        steps.push(json!({ "type": "function_call", "id": block["id"], "name": name, "arguments": details }));
    }
    let usage = json!({
        "total_input_tokens": 13_100, "total_cached_tokens": 10_000, "total_output_tokens": 150, "total_thought_tokens": 50,
    });
    let status = if waits { "requires_action" } else { "completed" };
    json!({ "id": "v1_1", "object": "interaction", "status": status, "steps": steps, "usage": usage })
}

fn function(block: &Value) -> (&str, Value) {
    let input = &block["input"];
    let (at, from) = (&input["coordinate"], &input["start_coordinate"]);
    let point = json!({ "x": at[0], "y": at[1] });
    match block["name"].as_str().unwrap_or_default() {
        "left_click" => ("click", point),
        "mouse_move" => ("move", point),
        "left_click_drag" => ("drag_and_drop", json!({ "start_x": from[0], "start_y": from[1], "end_x": at[0], "end_y": at[1] })),
        "scroll" => ("scroll", json!({ "x": 5, "y": 5, "direction": input["scroll_direction"] })),
        "type" => ("type", json!({ "text": input["text"] })),
        "key" => {
            let keys: Vec<_> = input["text"].as_str().unwrap_or_default().split('+').collect();
            if keys.len() > 1 { ("hotkey", json!({ "keys": keys })) } else { ("press_key", json!({ "key": keys[0] })) }
        }
        "wait" => ("wait", json!({ "seconds": input["duration"] })),
        "screenshot" => ("take_screenshot", json!({})),
        other => (other, point),
    }
}
