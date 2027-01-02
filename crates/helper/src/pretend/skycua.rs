//! The pretended service in the language of SkyCUA. The scripts stay the same. It objects to everything that
//! `wire.py` of SkyCUA objects to, as it was at its first release (commit 41490cd).

use super::{call, text, Answer, Reply};
use serde_json::{json, Value};

const PARTS: [&str; 16] = [
    "task", "domain", "observation", "mode", "request_id", "episode_id", "step", "history", "history_frames", "context", "routing",
    "capabilities", "profile", "max_new_tokens", "version", "return_token_ids",
];
const ROUTING: [&str; 8] = [
    "escalations_used", "sticky_remaining", "stall_detected", "stall_count", "repeat_action_count", "same_frame_count",
    "verify_before_finish", "max_slow_steps_per_ep",
];

fn only(value: &Value, known: &[&str]) -> Result<(), String> {
    let all = value.as_object().ok_or("this is no object")?;
    all.keys().find(|key| !known.contains(&key.as_str())).map_or(Ok(()), |key| Err(format!("nobody knows {key}")))
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn frame(frame: &Value) -> Result<(), String> {
    only(frame, &["width", "height", "encoding", "data", "channels", "dtype", "stride", "pixel_sha256"])?;
    let side = |name: &str| frame[name].as_u64().filter(|side| *side > 0).ok_or("a picture has no size");
    if side("width")? * side("height")? > 16_777_216 {
        return Err("a picture is too large".into());
    }
    // Every JPEG file begins like this.
    let good = frame["encoding"] == "jpeg" && frame["data"].as_str().is_some_and(|data| data.starts_with("/9"));
    good.then_some(()).ok_or_else(|| "a picture is no JPEG file".into())
}

fn step(past: &Value) -> Result<(), String> {
    only(past, &["step", "accepted_route", "plan", "feedback", "native_response", "frame_ref"])?;
    let (route, plan) = (past["accepted_route"].as_str().unwrap_or_default(), &past["plan"]);
    only(plan, &["actions", "terminal", "terminal_message", "raw_text", "coordinate_protocol"])?;
    if !past["step"].is_u64() || !["fast", "native"].contains(&route) || !past["feedback"].is_string() {
        return Err("a step is wrong".into());
    }
    if plan["coordinate_protocol"] != "normalized_0_1" {
        return Err("history must use normalized coordinates".into());
    }
    for action in list(&plan["actions"]) {
        for point in [&action["point"], &action["end_point"]] {
            if list(point).iter().any(|part| !part.as_f64().is_some_and(|part| (0.0..=1.0).contains(&part))) {
                return Err("a place is not on the screen".into());
            }
        }
    }
    let told = past["native_response"].as_str().or(plan["raw_text"].as_str()).is_some_and(|text| !text.is_empty());
    match (route, list(&plan["actions"]).len()) {
        ("native", _) if told => Ok(()),
        ("fast", 1) if past["native_response"].is_null() => Ok(()),
        _ => Err("missing native response for multi-action history".into()),
    }
}

/// What was asked, as a conversation of blocks, or what the real one would object to.
pub fn talk(ask: &Value) -> Result<Vec<Value>, String> {
    only(ask, &PARTS)?;
    let word = |name: &str| ask[name].as_str().ok_or(format!("{name} is missing"));
    let (task, ..) = (word("task")?, word("request_id")?, word("episode_id")?);
    if task.trim().is_empty() || ask["version"] != 1 || word("mode")? != "skycua_dual" || word("domain")? != "desktop" {
        return Err("invalid v1 task, domain, mode or version".into());
    }
    frame(&ask["observation"])?;
    let (history, frames) = (list(&ask["history"]), list(&ask["history_frames"]));
    if frames.len() > 9 || frames.len() > history.len() || ask["step"] != history.len() {
        return Err("expected up to nine prior screenshots aligned to history".into());
    }
    frames.iter().try_for_each(frame)?;
    history.iter().try_for_each(step)?;
    only(&ask["routing"], &ROUTING)?;
    for (name, value) in ask["routing"].as_object().into_iter().flatten() {
        let flag = ["stall_detected", "verify_before_finish"].contains(&name.as_str());
        if value.is_boolean() != flag || !flag && !value.is_u64() {
            return Err(format!("invalid routing.{name}"));
        }
    }
    let context = &ask["context"];
    let flags = ["preserve_thinking", "slow_plan_handoff", "screen_unchanged"];
    if flags.iter().any(|name| !context[*name].is_boolean()) || list(&context["notes"]).iter().any(|note| !note.is_string()) {
        return Err("invalid context".into());
    }
    if !context["feedback"].is_null() && !context["feedback"].is_string() || list(&ask["capabilities"]).iter().any(|one| !one.is_string()) {
        return Err("invalid feedback or capabilities".into());
    }

    // The newest words of the person are the last line of the task, without what stands before them.
    let words = task.split("\n\nDo only this.").next().unwrap_or_default().lines().last().unwrap_or_default();
    let words = words.strip_prefix("The person then said: ").unwrap_or(words);
    let picture = || json!({ "type": "image" });
    let mut talk = vec![json!({ "role": "user", "content": [text(words), picture()] })];
    for (n, past) in history.iter().enumerate() {
        let calls: Vec<Value> = list(&past["plan"]["actions"]).iter().enumerate()
            .map(|(m, action)| call(&format!("sky_{n}_{m}"), action["kind"].as_str().unwrap_or_default(), json!({}))).collect();
        let results: Vec<Value> = calls.iter().map(|call| json!({ "type": "tool_result", "tool_use_id": call["id"], "content": [picture()] })).collect();
        talk.push(json!({ "role": "assistant", "content": calls }));
        talk.push(json!({ "role": "user", "content": results }));
    }
    let hints = list(&context["notes"]).iter().filter_map(Value::as_str).chain(context["feedback"].as_str());
    let hints: Vec<Value> = hints.map(|hint| text(&format!("({hint})"))).collect();
    if let Some(content) = talk.last_mut().and_then(|message| message["content"].as_array_mut()) {
        content.extend(hints);
    }
    Ok(talk)
}

fn result(ask: &Value, quick: bool, plan: Value, failure: Option<&str>) -> Reply {
    let (route, attempted) = if quick { ("fast", json!(["fast"])) } else { ("native", json!(["fast", "native"])) };
    (200, json!({
        "version": 1, "request_id": ask["request_id"], "status": if failure.is_some() { "error" } else { "ok" }, "plan": plan,
        "route": { "attempted": attempted, "accepted": route, "reason": "pretended", "fallback": false, "entropy": 0.1, "uncertainty": 0.1 },
        "profile_id": "default", "failure_kind": failure, "error_message": failure, "raw_model_output": null, "finish_reason": "completed",
    }))
}

fn plan(actions: Vec<Value>, terminal: Option<&str>, words: &str) -> Value {
    json!({
        "actions": actions, "terminal": terminal, "terminal_message": words, "raw_text": "<think>\npretended\n</think>",
        "coordinate_protocol": "normalized_0_1",
    })
}

pub fn reply(ask: &Value, answer: Answer) -> Reply {
    let said = match answer {
        Answer::Say(said) => said,
        Answer::Slowly(time, said) => {
            std::thread::sleep(time);
            said
        }
        Answer::Refuse => return result(ask, false, plan(vec![], Some("infeasible"), ""), None),
        // It does not say more.
        Answer::Fail(status, _, words, _) => return (status, json!({ "error": words })),
    };
    let calls: Vec<&Value> = said.iter().filter(|block| block["type"] == "tool_use").collect();
    if calls.is_empty() {
        let words = said.iter().rev().find_map(|block| block["text"].as_str()).unwrap_or_default();
        let kind = if words.ends_with('?') { "needs_user" } else { "finished" };
        return result(ask, false, plan(vec![], Some(kind), words), None);
    }
    let actions: Vec<Value> = calls.into_iter().map(|call| action(call, &ask["observation"])).collect();
    let can = |action: &Value| ask["capabilities"].as_array().is_none_or(|all| all.contains(&action["kind"]));
    if !actions.iter().all(can) {
        return result(ask, false, plan(vec![], None, ""), Some("unsupported_action"));
    }
    result(ask, actions.len() == 1, plan(actions, None, ""), None)
}

/// An action as the real one writes it, with everything that it leaves empty.
fn action(block: &Value, picture: &Value) -> Value {
    let input = &block["input"];
    let part = |at: &Value, n: usize, side: &str| at[n].as_f64().unwrap_or_default() / picture[side].as_f64().unwrap_or(1.0);
    let point = |at: &Value| if at.is_null() { Value::Null } else { json!([part(at, 0, "width"), part(at, 1, "height")]) };
    let mut action = json!({
        "kind": "", "point": point(&input["coordinate"]), "end_point": null, "text": null, "key": null, "keys": [], "direction": null,
        "amount": null, "repeat": 1, "duration_ms": null, "enter": false, "clear": false, "select": false, "app": null, "url": null,
        "index": null, "button": null, "raw_args": {},
    });
    let name = block["name"].as_str().unwrap_or_default();
    action["kind"] = match name {
        "left_click" => "click",
        "mouse_move" => "hover",
        "left_click_drag" => {
            (action["point"], action["end_point"]) = (point(&input["start_coordinate"]), point(&input["coordinate"]));
            "drag"
        }
        "scroll" => {
            (action["direction"], action["amount"]) = (input["scroll_direction"].clone(), 3.into());
            name
        }
        "type" => {
            action["text"] = input["text"].clone();
            name
        }
        "key" => {
            let keys: Vec<&str> = input["text"].as_str().unwrap_or_default().split('+').collect();
            if keys.len() == 1 {
                action["key"] = keys[0].into();
                "key"
            } else {
                action["keys"] = json!(keys);
                "hotkey"
            }
        }
        "wait" => {
            action["duration_ms"] = ((input["duration"].as_f64().unwrap_or(1.0) * 1000.0) as u64).into();
            name
        }
        other => other,
    }.into();
    action
}

#[cfg(test)]
mod tests {
    use super::super::blocks;
    use super::*;

    #[test]
    fn it_objects_as_the_real_one_does() {
        let good = json!({
            "version": 1, "task": "Open it", "mode": "skycua_dual", "domain": "desktop", "request_id": "1", "episode_id": "a", "step": 0,
            "history": [], "history_frames": [], "observation": { "width": 9, "height": 9, "encoding": "jpeg", "data": "/9j/" },
            "context": { "preserve_thinking": false, "slow_plan_handoff": true, "screen_unchanged": false, "notes": [] },
            "routing": { "verify_before_finish": true }, "capabilities": ["click"],
        });
        assert_eq!(blocks(&talk(&good).unwrap()[0])[0], text("Open it"));
        for (place, value) in [
            ("/task", json!(" ")), ("/version", json!(2)), ("/step", json!(1)), ("/history_frames", json!([good["observation"]])),
            ("/observation/data", json!("iVBO")), ("/observation/width", json!(0)), ("/routing/verify_before_finish", json!(1)),
            ("/context/notes", json!([1])), ("/capabilities", json!([1])), ("/mode", json!("fast")),
        ] {
            let mut bad = good.clone();
            *bad.pointer_mut(place).unwrap() = value;
            assert!(talk(&bad).is_err(), "{place}");
        }
        let mut bad = good.clone();
        bad["more"] = 1.into();
        assert!(talk(&bad).is_err());
    }
}
