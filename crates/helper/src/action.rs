//! What an AI wants to do on the PC, whichever service it comes from.

use crate::keys::{self, Key};
use nodedesk_screen::Part;
use nodedesk_wire::{cut, Button, Input};
use serde::Deserialize;
use serde_json::Value;
use std::time::Duration;

/// A place on the shown screen, 0 to 65535 in both directions.
pub type Spot = (u16, u16);

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// A picture of the whole screen.
    Look,
    LookCloser(Part),
    Move(Spot),
    Click { at: Option<Spot>, button: Button, times: u32, with: Vec<Key> },
    /// Press the left button and keep it down, or let go of it.
    Hold(bool),
    /// Through all of these places, of which there are at least two.
    Drag { path: Vec<Spot>, with: Vec<Key> },
    /// So many notches to the right and up.
    Scroll { at: Option<Spot>, right: i32, up: i32, with: Vec<Key> },
    Type(String),
    Press { keys: Vec<Key>, times: u32 },
    HoldKeys { keys: Vec<Key>, time: Duration },
    Wait(Duration),
}

/// Somebody watches and waits. An AI may ask for more.
const LONGEST: Duration = Duration::from_secs(60);
/// More text than this is not typed in one go, so that the person can stop it quickly.
const PIECE: usize = 100;
/// So much of a text is shown to the person.
const SHOWN: usize = 200;
/// More places than this has no line that somebody draws.
const MOST: usize = 200;
/// Programs react to an action within this time, as a rule.
const SETTLE: Duration = Duration::from_millis(350);

/// Everything that an action can bring along.
#[derive(Deserialize)]
struct Details {
    coordinate: Option<[f64; 2]>,
    start_coordinate: Option<[f64; 2]>,
    region: Option<[f64; 4]>,
    text: Option<String>,
    scroll_direction: Option<String>,
    scroll_amount: Option<f64>,
    duration: Option<f64>,
    repeat: Option<f64>,
}

impl Action {
    /// Reads what an AI wrote. `picture` is the size of the picture that it saw. The error is for the AI.
    pub fn read(name: &str, details: &Value, picture: (u32, u32)) -> Result<Self, String> {
        let wrong = |error| format!("Error: The input of {name} cannot be read: {error}.");
        let details: Details = serde_json::from_value(details.clone()).map_err(wrong)?;
        let missing = |what: &str| format!("Error: {name} needs {what}.");
        let text = || details.text.as_deref().filter(|text| !text.is_empty()).ok_or_else(|| missing("text"));
        let at = details.coordinate.map(|at| spot(at, picture)).transpose()?;
        let with = || details.text.as_deref().filter(|text| !text.is_empty()).map_or(Ok(vec![]), keys::read);
        let time = || {
            let seconds = details.duration.filter(|time| *time >= 0.0).ok_or_else(|| missing("duration"))?;
            Ok::<_, String>(Duration::from_secs_f64(seconds.min(LONGEST.as_secs_f64())))
        };
        let click = |button, times| Ok(Self::Click { at, button, times, with: with()? });
        match name {
            "screenshot" => Ok(Self::Look),
            "zoom" => {
                let [left, top, right, bottom] = details.region.ok_or_else(|| missing("region"))?;
                Ok(Self::LookCloser(Part { from: spot([left, top], picture)?, to: spot([right, bottom], picture)? }))
            }
            "mouse_move" => at.map(Self::Move).ok_or_else(|| missing("coordinate")),
            "left_click" => click(Button::Left, 1),
            "double_click" => click(Button::Left, 2),
            "triple_click" => click(Button::Left, 3),
            "right_click" => click(Button::Right, 1),
            "middle_click" => click(Button::Middle, 1),
            "left_mouse_down" => Ok(Self::Hold(true)),
            "left_mouse_up" => Ok(Self::Hold(false)),
            "left_click_drag" => {
                let from = details.start_coordinate.ok_or_else(|| missing("start_coordinate"))?;
                let to = at.ok_or_else(|| missing("coordinate"))?;
                Ok(Self::Drag { path: vec![spot(from, picture)?, to], with: with()? })
            }
            "scroll" => {
                let amount = details.scroll_amount.unwrap_or(3.0).clamp(0.0, 100.0).round() as i32;
                let (right, up) = match details.scroll_direction.as_deref() {
                    Some("up") => (0, amount),
                    Some("down") => (0, -amount),
                    Some("left") => (-amount, 0),
                    Some("right") => (amount, 0),
                    _ => return Err(missing("scroll_direction: up, down, left or right")),
                };
                Ok(Self::Scroll { at, right, up, with: with()? })
            }
            "type" => Ok(Self::Type(text()?.into())),
            "key" => {
                let text = text()?;
                let times = details.repeat.unwrap_or(1.0).clamp(1.0, 100.0) as u32;
                let mut characters = text.chars();
                match (characters.next(), characters.next()) {
                    // A character that lies elsewhere on other keyboards.
                    (Some(only), None) if keys::plain(only).is_none() => {
                        Ok(Self::Type(text.repeat(times as usize)))
                    }
                    _ => Ok(Self::Press { keys: keys::read(text)?, times }),
                }
            }
            "hold_key" => Ok(Self::HoldKeys { keys: keys::read(text()?)?, time: time()? }),
            "wait" => Ok(Self::Wait(time()?)),
            _ => Err(format!("Error: {name} is not available here.")),
        }
    }

    /// Along a line of places.
    pub fn drag(path: &[[f64; 2]], keys: &str, picture: (u32, u32)) -> Result<Self, String> {
        if !(2..=MOST).contains(&path.len()) {
            return Err(format!("Error: drag needs a path with 2 to {MOST} places."));
        }
        let path = path.iter().map(|at| spot(*at, picture)).collect::<Result<_, _>>()?;
        Ok(Self::Drag { path, with: held(keys)? })
    }

    /// So many notches to the right and up.
    pub fn scroll(at: [f64; 2], right: f64, up: f64, keys: &str, picture: (u32, u32)) -> Result<Self, String> {
        let whole = |way: f64| way.clamp(-100.0, 100.0).round() as i32;
        Ok(Self::Scroll { at: Some(spot(at, picture)?), right: whole(right), up: whole(up), with: held(keys)? })
    }

    /// What the person reads about it.
    pub fn line(&self) -> Option<String> {
        let with = |what: &str, keys: &[Key]| match keys {
            [] => what.into(),
            _ => format!("{what} with {}", names(keys)),
        };
        Some(match self {
            Self::Look | Self::LookCloser(_) | Self::Move(_) => return None,
            Self::Click { button: Button::Left, times: 1, with: keys, .. } => with("Clicks", keys),
            Self::Click { button: Button::Left, times: 2, with: keys, .. } => with("Double-clicks", keys),
            Self::Click { button: Button::Left, with: keys, .. } => with("Triple-clicks", keys),
            Self::Click { button: Button::Right, with: keys, .. } => with("Right-clicks", keys),
            Self::Click { button: Button::Middle, with: keys, .. } => with("Middle-clicks", keys),
            Self::Hold(true) => "Holds the mouse button".into(),
            Self::Hold(false) => "Lets go of the mouse button".into(),
            Self::Drag { with: keys, .. } => with("Drags", keys),
            Self::Scroll { right, up, .. } => match (right.signum(), up.signum()) {
                (0, 1) => "Scrolls up".into(),
                (0, _) => "Scrolls down".into(),
                (1, _) => "Scrolls right".into(),
                _ => "Scrolls left".into(),
            },
            Self::Type(text) => {
                let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
                let short = cut(&line, SHOWN);
                format!("Types “{short}{}”", if short.len() < line.len() { "…" } else { "" })
            }
            Self::Press { keys, times: 1 } => format!("Presses {}", names(keys)),
            Self::Press { keys, times } => format!("Presses {} {times} times", names(keys)),
            Self::HoldKeys { keys, .. } => format!("Holds {}", names(keys)),
            Self::Wait(time) if time.as_secs() < 3 => return None,
            Self::Wait(time) => format!("Waits {} seconds", time.as_secs()),
        })
    }

    /// It belongs to a place in the picture.
    pub fn points(&self) -> bool {
        match self {
            Self::LookCloser(_) | Self::Move(_) | Self::Drag { .. } => true,
            Self::Click { at, .. } | Self::Scroll { at, .. } => at.is_some(),
            _ => false,
        }
    }

    /// What goes to Windows, and how long to wait after each part.
    pub fn touches(&self) -> Vec<(Vec<Input>, Duration)> {
        let short = Duration::from_millis;
        let hold = |down| Input::Button { button: Button::Left, down };
        let go = |(x, y): Spot| Input::Move { x, y };
        let mut all = vec![];
        let (at, with) = match self {
            Self::Click { at, with, .. } | Self::Scroll { at, with, .. } => (*at, with.as_slice()),
            Self::Move(at) => (Some(*at), &[][..]),
            Self::Drag { path, with } => (path.first().copied(), with.as_slice()),
            _ => (None, &[][..]),
        };
        // Many programs look first where the pointer is.
        all.extend(at.map(|at| (vec![go(at)], short(40))));
        if !with.is_empty() {
            all.push((pressed(with, true), short(30)));
        }
        match self {
            Self::Look | Self::LookCloser(_) => {}
            Self::Move(_) => all.push((vec![], short(150))),
            Self::Click { button, times, .. } => {
                for _ in 0..*times {
                    all.push((vec![Input::Button { button: *button, down: true }], short(40)));
                    all.push((vec![Input::Button { button: *button, down: false }], short(60)));
                }
            }
            Self::Hold(down) => all.push((vec![hold(*down)], short(100))),
            Self::Drag { path, .. } => {
                all.push((vec![hold(true)], short(100)));
                let steps = if path.len() > 2 { 3 } else { 12 };
                for (from, to) in path.iter().zip(&path[1..]) {
                    for step in 1..=steps {
                        let between = |a: u16, b: u16| (i32::from(a) + (i32::from(b) - i32::from(a)) * step / steps) as u16;
                        all.push((vec![go((between(from.0, to.0), between(from.1, to.1)))], short(20)));
                    }
                }
                all.push((vec![], short(100)));
                all.push((vec![hold(false)], short(30)));
            }
            Self::Scroll { right, up, .. } => {
                let notch = Input::Wheel { dx: right.signum() * 120, dy: up.signum() * 120 };
                all.extend((0..right.abs().max(up.abs())).map(|_| (vec![notch.clone()], short(15))));
            }
            Self::Type(text) => {
                let mut rest = text.as_str();
                while !rest.is_empty() {
                    let (piece, more) = rest.split_at(cut(rest, PIECE).len());
                    all.push((vec![Input::Text { text: piece.into() }], short(5)));
                    rest = more;
                }
            }
            Self::Press { keys, times } => {
                for _ in 0..*times {
                    all.push((pressed(keys, true), short(30)));
                    all.push((pressed(keys, false), short(30)));
                }
            }
            Self::HoldKeys { keys, time } => {
                all.push((pressed(keys, true), *time));
                all.push((pressed(keys, false), short(30)));
            }
            Self::Wait(time) => all.push((vec![], *time)),
        }
        if !with.is_empty() {
            all.push((pressed(with, false), short(30)));
        }
        if !matches!(self, Self::Look | Self::LookCloser(_) | Self::Move(_) | Self::Wait(_)) {
            all.push((vec![], SETTLE));
        }
        all
    }
}

/// Keys that are held during something else. There may be none.
fn held(keys: &str) -> Result<Vec<Key>, String> {
    if keys.is_empty() { Ok(vec![]) } else { keys::read(keys) }
}

fn names(keys: &[Key]) -> String {
    keys.iter().map(|key| key.name.as_str()).collect::<Vec<_>>().join("+")
}

/// All keys down in this order, or up in the opposite one.
fn pressed(keys: &[Key], down: bool) -> Vec<Input> {
    let mut inputs: Vec<_> = keys.iter().map(|key| Input::Key { vk: key.vk, down }).collect();
    if !down {
        inputs.reverse();
    }
    inputs
}

/// Where a pixel of the picture is on the screen.
fn spot([x, y]: [f64; 2], (width, height): (u32, u32)) -> Result<Spot, String> {
    let (w, h) = (f64::from(width), f64::from(height));
    if !(0.0..=w).contains(&x) || !(0.0..=h).contains(&y) {
        return Err(format!("Error: ({x}, {y}) is outside of the screenshot, which is {width} x {height}."));
    }
    let step = |at: f64, size: f64| ((at + 0.5).min(size) / size * 65_535.0) as u16;
    Ok((step(x, w), step(y, h)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SIZE: (u32, u32) = (1000, 500);

    fn read(name: &str, details: Value) -> Action {
        Action::read(name, &details, SIZE).unwrap()
    }

    /// Everything that goes to Windows, one after the other.
    fn inputs(action: &Action) -> Vec<Input> {
        action.touches().into_iter().flat_map(|(inputs, _)| inputs).collect()
    }

    fn key(vk: u16, down: bool) -> Input {
        Input::Key { vk, down }
    }

    fn button(button: Button, down: bool) -> Input {
        Input::Button { button, down }
    }

    #[test]
    fn places_in_the_picture_are_places_on_the_screen() {
        assert_eq!(read("mouse_move", json!({ "coordinate": [0, 0] })), Action::Move((32, 65)));
        assert_eq!(read("mouse_move", json!({ "coordinate": [500, 250] })), Action::Move((32_800, 32_833)));
        // One behind the last pixel is a usual mistake and does no harm.
        assert_eq!(read("mouse_move", json!({ "coordinate": [1000, 500] })), Action::Move((65_535, 65_535)));
        let outside = Action::read("left_click", &json!({ "coordinate": [1200, 40] }), SIZE);
        assert_eq!(outside.unwrap_err(), "Error: (1200, 40) is outside of the screenshot, which is 1000 x 500.");
        let zoom = read("zoom", json!({ "region": [0, 0, 1000, 250] }));
        assert_eq!(zoom, Action::LookCloser(Part { from: (32, 65), to: (65_535, 32_833) }));
    }

    #[test]
    fn a_click_goes_to_its_place_with_its_keys() {
        let click = read("left_click", json!({ "coordinate": [0, 0], "text": "ctrl" }));
        assert_eq!(
            inputs(&click),
            [
                Input::Move { x: 32, y: 65 },
                key(0x11, true),
                button(Button::Left, true),
                button(Button::Left, false),
                key(0x11, false),
            ]
        );
        assert_eq!((click.line().as_deref(), click.points()), (Some("Clicks with Ctrl"), true));
        let here = read("double_click", json!({}));
        assert_eq!(inputs(&here).len(), 4);
        assert_eq!((here.line().as_deref(), here.points()), (Some("Double-clicks"), false));
        assert_eq!(read("right_click", json!({ "coordinate": [5, 5] })).line().as_deref(), Some("Right-clicks"));
    }

    #[test]
    fn a_drag_moves_in_small_steps() {
        let drag = read("left_click_drag", json!({ "start_coordinate": [0, 0], "coordinate": [1000, 0] }));
        let all = inputs(&drag);
        assert_eq!(all[..2], [Input::Move { x: 32, y: 65 }, button(Button::Left, true)]);
        assert_eq!(all[all.len() - 2..], [Input::Move { x: 65_535, y: 65 }, button(Button::Left, false)]);
        assert_eq!(all.len(), 15);
    }

    #[test]
    fn scrolling_uses_single_notches() {
        let down = read("scroll", json!({ "coordinate": [1, 1], "scroll_direction": "down", "scroll_amount": 3 }));
        assert_eq!(inputs(&down)[1..], [const { Input::Wheel { dx: 0, dy: -120 } }; 3]);
        assert_eq!(down.line().as_deref(), Some("Scrolls down"));
        let left = read("scroll", json!({ "scroll_direction": "left", "scroll_amount": 1 }));
        assert_eq!((inputs(&left), left.line().as_deref()), (vec![Input::Wheel { dx: -120, dy: 0 }], Some("Scrolls left")));
        assert!(Action::read("scroll", &json!({ "scroll_amount": 3 }), SIZE).is_err());
    }

    #[test]
    fn long_texts_are_typed_in_pieces() {
        let text = "ä".repeat(120);
        let typed = inputs(&read("type", json!({ "text": text })));
        assert_eq!(typed.len(), 3);
        let whole: String = typed.iter().map(|input| if let Input::Text { text } = input { text } else { "" }).collect();
        assert_eq!(whole, text);
        let line = |text: &str| Action::Type(text.into()).line().unwrap();
        assert_eq!(line("Dear Ann,\n\nyes!"), "Types “Dear Ann, yes!”");
        assert_eq!(line(&"a".repeat(300)), format!("Types “{}…”", "a".repeat(200)));
    }

    #[test]
    fn keys_go_down_and_up_again() {
        let save = read("key", json!({ "text": "ctrl+s" }));
        assert_eq!(inputs(&save), [key(0x11, true), key(0x53, true), key(0x53, false), key(0x11, false)]);
        assert_eq!(save.line().as_deref(), Some("Presses Ctrl+S"));
        let down = read("key", json!({ "text": "Down", "repeat": 3 }));
        assert_eq!((inputs(&down).len(), down.line().as_deref()), (6, Some("Presses Down 3 times")));
        // These lie elsewhere on other keyboards.
        assert_eq!(read("key", json!({ "text": "?" })), Action::Type("?".into()));
        assert_eq!(read("key", json!({ "text": "A" })), Action::Type("A".into()));
        assert!(matches!(read("key", json!({ "text": "a" })), Action::Press { .. }));
        assert!(Action::read("key", &json!({ "text": "super+l" }), SIZE).is_err());
        let hold = read("hold_key", json!({ "text": "shift", "duration": 500 }));
        assert_eq!(hold.touches()[0], (vec![key(0x10, true)], LONGEST));
    }

    #[test]
    fn only_long_waiting_is_worth_a_line() {
        assert_eq!(read("wait", json!({ "duration": 1 })).line(), None);
        assert_eq!(read("wait", json!({ "duration": 5.5 })).line().as_deref(), Some("Waits 5 seconds"));
        assert!(Action::read("wait", &json!({ "duration": -1 }), SIZE).is_err());
        assert_eq!(read("screenshot", json!({})), Action::Look);
    }

    #[test]
    fn what_makes_no_sense_is_answered() {
        for (name, details) in [
            ("dance", json!({})),
            ("type", json!({})),
            ("type", json!({ "text": "" })),
            ("mouse_move", json!({})),
            ("left_click", json!({ "coordinate": "here" })),
            ("zoom", json!({ "region": [1, 2, 3] })),
            ("left_click", json!(null)),
        ] {
            assert!(Action::read(name, &details, SIZE).unwrap_err().starts_with("Error: "), "{name}");
        }
    }
}
