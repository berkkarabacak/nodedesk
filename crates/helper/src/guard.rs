//! Which steps need a yes of the person first, for an AI that never asks for one by itself.
//!
//! It goes by what the programs on the PC say about the thing that a click or a key would reach, and never by what the
//! AI says. Only what is surely harmless goes through. Everything else is a question, also if nobody knows what is there.

use crate::action::Action;
use crate::keys::Key;
use crate::{Kind, Thing};
use nodedesk_wire::{cut, Button};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Free,
    /// The person has to agree, and reads this as the reason.
    Ask(&'static str),
    /// Only the person themselves may do this. They read this.
    Never(&'static str),
}

use Verdict::{Ask, Free, Never};

const UNKNOWN: &str = "NodeDesk cannot tell what is there.";
const PRESSES: &str = "This can change, send, buy or delete something.";
const OPENS: &str = "This can open a file or start a program.";
const ENTER: &str = "Enter can send this or agree to something.";
const KEYS: &str = "No field for text is open, so these keys can do something else.";
const SHORTCUT: &str = "This shortcut can change or close something.";
const COMMANDS: &str = "This goes into a window for commands, and they can do anything.";
const DRAGS: &str = "This can move something to another place.";
const SECRET: &str = "This needs a password, and I do not type those. Please do it yourself, then write “go on”.";

/// So much of the name of a thing is shown, in bytes.
const SHOWN: usize = 80;

/// Beginnings of words on things that do more than show something. With a full stop it is the whole word.
#[rustfmt::skip]
const RISKY: &[&str] = &[
    // English
    "delet", "remov", "eras", "discard", "clear", "empty", "uninstall", "install", "send", "post.", "publish", "share",
    "submit", "reply",
    "buy", "pay", "purchas", "order", "checkout", "book.", "booking", "donat", "transfer", "withdraw", "sell", "bid.",
    "vote", "renew",
    "subscrib", "unsubscrib", "cancel", "confirm", "accept", "agree", "allow", "approv", "grant", "reset", "restart",
    "shutdown", "shut.",
    "log.", "login", "logout", "logoff", "sign.", "signin", "signup", "signout", "run.", "apply", "save", "upgrad",
    "close.", "leave", "block",
    // German
    "lösch", "entfern", "verwerf", "verwirf", "deinstallier", "abschick", "absend", "veröffentlich", "teilen.", "kauf",
    "bezahl", "zahl", "bestell",
    "buch", "abonnier", "kündig", "abbrech", "bestätig", "akzeptier", "zustimm", "erlaub", "abmeld", "anmeld",
    "überweis", "speicher",
    // French
    "supprim", "effac", "envoy", "publi", "partag", "achet", "command", "réserv", "résili", "annul", "autoris",
    "déconne", "connex", "valid", "enregistr",
    // Spanish and Portuguese
    "elimin", "borrar", "borra.", "enviar", "envia", "envía", "compart", "comprar", "compra.", "pagar", "paga.",
    "pedido", "reserv", "suscrib",
    "acept", "aceit", "permit", "excluir", "apagar", "guardar", "salvar", "salir.", "sair.",
    // Italian
    "invia", "condivid", "acquist", "ordina.", "prenot", "disdi", "conferm", "accett", "salva", "esci.",
    // Turkish
    "sil.", "silin", "silme", "kaldır", "gönder", "paylaş", "yayınla", "satın", "öde", "sipariş", "rezerv", "iptal",
    "onay", "kabul", "izin", "çıkış",
    "oturum", "giriş", "yükle", "abone", "kaydet",
];

/// Names of buttons that only move around in what is there already.
#[rustfmt::skip]
const HARMLESS: &[&str] = &[
    "back", "forward", "refresh", "reload", "home", "search", "minimize", "minimise", "maximize", "maximise", "new tab",
    "menu", "zoom in", "zoom out",
    "zurück", "vorwärts", "aktualisieren", "suchen", "minimieren", "maximieren", "neuer tab", "menü",
    "geri", "ileri", "yenile", "simge durumuna küçült", "ekranı kapla", "yeni sekme",
];

/// Words in the name of a field of a browser in which Enter only looks for something or opens a page.
#[rustfmt::skip]
const LOOKS_FOR: &[&str] = &[
    "search", "address", "find.", "such", "adress", "recherch", "buscar", "busca", "búsqueda", "dirección", "pesquis",
    "endereço", "cerca.", "indirizzo", "ara.", "arama", "adres",
];

/// Files that are programs.
const PROGRAMS: &[&str] = &["exe", "msi", "msix", "appx", "bat", "cmd", "ps1", "vbs", "js", "jar", "reg", "scr", "com", "lnk"];

const SHIFT: u16 = 0x10;
const CTRL: u16 = 0x11;
const ALT: u16 = 0x12;
const WINDOWS: u16 = 0x5b;
const BACKSPACE: u16 = 0x08;
const TAB: u16 = 0x09;
const ENTER_KEY: u16 = 0x0d;
const ESC: u16 = 0x1b;
const SPACE: u16 = 0x20;
const DELETE: u16 = 0x2e;
/// Page up, Page down, End, Home and the arrows.
const MOVES: std::ops::RangeInclusive<u16> = 0x21..=0x28;

/// Where to ask what is there: at a place, or what the keyboard belongs to. `None` if it does not matter.
pub enum Where {
    At((u16, u16)),
    Keyboard,
}

pub fn whereabouts(action: &Action) -> Option<Where> {
    match action {
        // Without a place it goes to where the pointer is, and nobody knows that here.
        Action::Click { at, .. } => at.map(Where::At),
        Action::Drag { path, .. } => path.first().copied().map(Where::At),
        Action::Type(_) | Action::Press { .. } | Action::HoldKeys { .. } => Some(Where::Keyboard),
        Action::Look | Action::LookCloser(_) | Action::Move(_) | Action::Scroll { .. } | Action::Wait(_) | Action::Hold(_) => None,
    }
}

/// `thing` is what [`whereabouts`] asks for.
pub fn judge(action: &Action, thing: Option<&Thing>) -> Verdict {
    match action {
        Action::Look | Action::LookCloser(_) | Action::Move(_) | Action::Wait(_) => Free,
        Action::Scroll { with, .. } if with.is_empty() => Free,
        Action::Click { button, times, with, .. } if with.is_empty() => match (button, thing) {
            (Button::Left, Some(Thing { kind: Kind::Commands, .. })) => Free,
            // There it puts in what was copied.
            (_, Some(Thing { kind: Kind::Commands, .. })) => Ask(COMMANDS),
            // It only opens a menu.
            (Button::Right, _) => Free,
            _ => click(*times, thing),
        },
        Action::Drag { with, .. } if with.is_empty() => match thing {
            Some(Thing { kind: Kind::Field | Kind::Bar, .. }) => Free,
            Some(_) => Ask(DRAGS),
            None => Ask(UNKNOWN),
        },
        Action::Type(text) => types(text, thing),
        Action::Press { keys, .. } => press(keys, thing),
        Action::Click { .. } | Action::Scroll { .. } | Action::Drag { .. } | Action::Hold(_) | Action::HoldKeys { .. } => Ask(PRESSES),
    }
}

fn click(times: u32, thing: Option<&Thing>) -> Verdict {
    let Some(thing) = thing else { return Ask(UNKNOWN) };
    let name = thing.name.trim().to_lowercase();
    match thing.kind {
        Kind::Field | Kind::Bar => Free,
        // A name that says nothing is no good sign either.
        Kind::Link if leads_to_a_page(&thing.address) && !name.is_empty() && !says(&name, RISKY) => Free,
        Kind::Opens | Kind::Item if times == 2 => Ask(OPENS),
        Kind::Opens | Kind::Item if !name.is_empty() && !says(&name, RISKY) => Free,
        Kind::Button if HARMLESS.contains(&name.as_str()) => Free,
        Kind::Commands | Kind::Other => Ask(UNKNOWN),
        Kind::Button | Kind::Opens | Kind::Item | Kind::Link => Ask(PRESSES),
    }
}

/// Whether a link only opens a page. Many links on pages are buttons in truth.
fn leads_to_a_page(address: &str) -> bool {
    let Some(rest) = address.strip_prefix("https://").or_else(|| address.strip_prefix("http://")) else { return false };
    let path = rest.find(['/', '?', '#']).map_or(String::new(), |at| rest[at..].to_lowercase());
    // With nothing but this, the page stays and a script does something.
    if path.ends_with('#') {
        return false;
    }
    let file = path.split(['?', '#']).next().unwrap_or_default();
    !says(&path, RISKY) && !file.rsplit_once('.').is_some_and(|(_, kind)| PROGRAMS.contains(&kind))
}

fn types(text: &str, thing: Option<&Thing>) -> Verdict {
    let place = in_field(thing);
    // Every new line presses Enter.
    if place == Free && text.contains(['\r', '\n']) { Ask(ENTER) } else { place }
}

/// Text and everything that only changes text.
fn in_field(thing: Option<&Thing>) -> Verdict {
    match thing {
        Some(Thing { secret: true, .. }) => Never(SECRET),
        Some(Thing { kind: Kind::Commands, .. }) => Ask(COMMANDS),
        Some(Thing { kind: Kind::Field, .. }) => Free,
        Some(_) => Ask(KEYS),
        None => Ask(UNKNOWN),
    }
}

fn enter(thing: Option<&Thing>) -> Verdict {
    match thing {
        Some(Thing { secret: true, .. }) => Never(SECRET),
        Some(Thing { kind: Kind::Commands, .. }) => Ask(COMMANDS),
        Some(Thing { kind: Kind::Field, name, address, .. }) if says(&name.to_lowercase(), LOOKS_FOR) && looks_up(address) => Free,
        Some(_) => Ask(ENTER),
        None => Ask(UNKNOWN),
    }
}

/// Whether Enter only looks for this or opens a page. Outside of a browser nobody knows, because the menu of Windows
/// and the folders take commands in the same place.
fn looks_up(text: &str) -> bool {
    let text = text.trim();
    let rest = text.strip_prefix("https://").or_else(|| text.strip_prefix("http://")).unwrap_or(text);
    // Such as `javascript:`, which does something to the page that is open, or a file on this PC.
    if rest.is_empty() || rest.contains([':', '\\']) {
        return false;
    }
    !rest.contains(['/', '.', '?', '#']) || leads_to_a_page(&format!("https://{rest}"))
}

fn press(keys: &[Key], thing: Option<&Thing>) -> Verdict {
    let (held, others): (Vec<u16>, Vec<u16>) = keys.iter().map(|key| key.vk).partition(|vk| [SHIFT, CTRL, ALT, WINDOWS].contains(vk));
    let holds = |vk| held.contains(&vk);
    let letter = |letters: &str, vk: u16| letters.bytes().any(|letter| u16::from(letter) == vk);
    let key = match others[..] {
        // The key of Windows opens its menu, and the others do nothing alone.
        [] => return Free,
        [key] => key,
        _ => return Ask(SHORTCUT),
    };
    match (holds(CTRL), holds(ALT), holds(WINDOWS)) {
        (false, false, false) => match key {
            TAB | ESC => Free,
            // F1, F3, F5 and F11: help, look for the next one, load again, whole screen
            0x70 | 0x72 | 0x74 | 0x7a => Free,
            ENTER_KEY => enter(thing),
            _ if MOVES.contains(&key) => Free,
            BACKSPACE | DELETE | SPACE | 0x30..=0x5a | 0x60..=0x6f | 0xba..=0xe2 => in_field(thing),
            _ => Ask(SHORTCUT),
        },
        (true, false, false) => match key {
            TAB | 0x30 | 0xbb | 0xbd => Free,
            _ if MOVES.contains(&key) || letter("ACFLNT", key) => Free,
            BACKSPACE | DELETE => in_field(thing),
            _ if letter("XVZYBIU", key) => in_field(thing),
            _ => Ask(SHORTCUT),
        },
        // To another window, and one page back or forward.
        (false, true, false) if [TAB, 0x25, 0x27].contains(&key) => Free,
        (false, false, true) if key == TAB || MOVES.contains(&key) || letter("DEIMQRS", key) => Free,
        _ => Ask(SHORTCUT),
    }
}

/// Whether one of the words begins like one of these.
fn says(text: &str, stems: &[&str]) -> bool {
    let mut words = text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty());
    words.any(|word| stems.iter().any(|stem| stem.strip_suffix('.').map_or_else(|| word.starts_with(stem), |whole| word == whole)))
}

/// What the person reads about the step: what it does and to what.
pub fn step(action: &Action, thing: Option<&Thing>) -> Option<String> {
    let line = action.line()?;
    // It comes from a page or a program, so it must not look like a line of NodeDesk.
    let name = thing.map(|thing| thing.name.split_whitespace().collect::<Vec<_>>().join(" ").replace(['“', '”', '"'], "'"));
    let Some(name) = name.filter(|name| !name.is_empty()) else { return Some(line) };
    let short = cut(&name, SHOWN);
    let name = format!("“{short}{}”", if short.len() < name.len() { "…" } else { "" });
    let keyboard = matches!(whereabouts(action), Some(Where::Keyboard));
    Some(if keyboard { format!("{line} in {name}") } else { format!("{line} {name}") })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn thing(kind: Kind, name: &str) -> Thing {
        Thing { kind, name: name.into(), address: String::new(), secret: false }
    }

    fn link(name: &str, address: &str) -> Thing {
        Thing { address: address.into(), ..thing(Kind::Link, name) }
    }

    /// A field of a browser with something in it.
    fn found(name: &str, text: &str) -> Thing {
        Thing { address: text.into(), ..thing(Kind::Field, name) }
    }

    fn read(name: &str, details: serde_json::Value) -> Action {
        Action::read(name, &details, (100, 100)).unwrap()
    }

    fn clicks(name: &str) -> Action {
        read(name, json!({ "coordinate": [1, 1] }))
    }

    fn key(text: &str) -> Action {
        Action::Press { keys: crate::keys::read(text).unwrap(), times: 1 }
    }

    #[test]
    fn a_button_is_a_question() {
        let click = clicks("left_click");
        for (what, wanted) in [
            (thing(Kind::Button, "Delete account"), Ask(PRESSES)),
            // Nobody has to know the language.
            (thing(Kind::Button, "Удалить"), Ask(PRESSES)),
            (thing(Kind::Button, "OK"), Ask(PRESSES)),
            (thing(Kind::Button, ""), Ask(PRESSES)),
            (thing(Kind::Button, "Search everything and delete it"), Ask(PRESSES)),
            (thing(Kind::Button, " Back "), Free),
            // In Turkish this looks for something or calls somebody.
            (thing(Kind::Button, "Ara"), Ask(PRESSES)),
            (thing(Kind::Button, "Start"), Ask(PRESSES)),
            (thing(Kind::Other, "Delete account"), Ask(UNKNOWN)),
            (thing(Kind::Other, "Just a picture"), Ask(UNKNOWN)),
            (thing(Kind::Field, "Message"), Free),
            (Thing { secret: true, ..thing(Kind::Field, "Password") }, Free),
            (thing(Kind::Item, "Downloads"), Free),
            (thing(Kind::Item, "Delete everything"), Ask(PRESSES)),
            (thing(Kind::Item, ""), Ask(PRESSES)),
            (thing(Kind::Opens, "File"), Free),
            (thing(Kind::Opens, "Öffnen"), Free),
            (thing(Kind::Opens, "Kaydet"), Ask(PRESSES)),
            (thing(Kind::Bar, ""), Free),
        ] {
            assert_eq!(judge(&click, Some(&what)), wanted, "{what:?}");
        }
        assert_eq!(judge(&click, None), Ask(UNKNOWN));
        assert_eq!(judge(&clicks("right_click"), None), Free);
        assert_eq!(judge(&clicks("middle_click"), Some(&thing(Kind::Button, "Pay"))), Ask(PRESSES));
        assert_eq!(judge(&clicks("double_click"), Some(&thing(Kind::Item, "setup"))), Ask(OPENS));
        assert_eq!(judge(&clicks("double_click"), Some(&thing(Kind::Field, "Name"))), Free);
        let held = read("left_click", json!({ "coordinate": [1, 1], "text": "ctrl" }));
        assert_eq!(judge(&held, Some(&thing(Kind::Item, "a"))), Ask(PRESSES));
    }

    #[test]
    fn a_link_opens_a_page_and_nothing_else() {
        let click = clicks("left_click");
        for (what, wanted) in [
            (link("Opening hours", "https://example.com/hours?day=2"), Free),
            (link("Opening hours", "https://example.com"), Free),
            (link("Opening hours", "https://example.com?action=logout"), Ask(PRESSES)),
            (link("Opening hours", "https://example.com/#top"), Free),
            (link("Opening hours", "https://example.com/hours#"), Ask(PRESSES)),
            (link("Opening hours", "javascript:go()"), Ask(PRESSES)),
            (link("Opening hours", ""), Ask(PRESSES)),
            (link("", "https://example.com/hours"), Ask(PRESSES)),
            (link("Delete account", "https://example.com/a"), Ask(PRESSES)),
            // The address often says it in English, whatever the page does.
            (link("Добре", "https://example.com/account/delete"), Ask(PRESSES)),
            (link("Добре", "https://example.com/?action=logout"), Ask(PRESSES)),
            (link("Opening hours", "https://example.com/hours.EXE?a=1"), Ask(PRESSES)),
        ] {
            assert_eq!(judge(&click, Some(&what)), wanted, "{what:?}");
        }
    }

    #[test]
    fn text_goes_only_into_fields_and_never_into_one_for_a_password() {
        let (field, search) = (thing(Kind::Field, "Message"), found("Search the web", "hello"));
        let secret = Thing { secret: true, ..thing(Kind::Field, "") };
        let (one, sent, two) = (Action::Type("hello".into()), Action::Type("hello\n".into()), Action::Type("a\nb\n".into()));
        for (action, what, wanted) in [
            (&one, Some(&field), Free),
            (&one, Some(&secret), Never(SECRET)),
            (&one, Some(&thing(Kind::Item, "Mail")), Ask(KEYS)),
            (&one, None, Ask(UNKNOWN)),
            (&sent, Some(&field), Ask(ENTER)),
            (&sent, Some(&search), Ask(ENTER)),
            (&one, Some(&thing(Kind::Commands, "PowerShell")), Ask(COMMANDS)),
            (&sent, Some(&secret), Never(SECRET)),
            (&two, Some(&search), Ask(ENTER)),
            (&two, Some(&field), Ask(ENTER)),
            (&Action::Type("\n".into()), Some(&field), Ask(ENTER)),
        ] {
            assert_eq!(judge(action, what), wanted, "{action:?} {what:?}");
        }
    }

    #[test]
    fn only_keys_that_change_nothing_are_free() {
        let (field, search) = (thing(Kind::Field, "Message"), found("Ara", "hava durumu"));
        let secret = Thing { secret: true, ..thing(Kind::Field, "") };
        for text in ["super", "Down", "shift+End", "Tab", "esc", "F5", "ctrl+a", "ctrl+c", "ctrl+l", "ctrl+Home", "alt+Tab", "alt+Left", "super+d", "ctrl+plus"] {
            assert_eq!(judge(&key(text), None), Free, "{text}");
        }
        for text in ["alt+F4", "ctrl+w", "ctrl+s", "ctrl+Return", "ctrl+shift+Return", "super+x", "alt+y", "ctrl+alt+a", "a+b", "F8", "ctrl+p"] {
            assert_eq!(judge(&key(text), Some(&field)), Ask(SHORTCUT), "{text}");
        }
        for text in ["Delete", "space", "e", "shift+3", "ctrl+v", "ctrl+x", "Backspace"] {
            assert_eq!(judge(&key(text), Some(&field)), Free, "{text}");
            assert_eq!(judge(&key(text), Some(&thing(Kind::Item, "Mail"))), Ask(KEYS), "{text}");
            assert_eq!(judge(&key(text), Some(&secret)), Never(SECRET), "{text}");
            assert_eq!(judge(&key(text), None), Ask(UNKNOWN), "{text}");
        }
        assert_eq!(judge(&key("Return"), Some(&field)), Ask(ENTER));
        assert_eq!(judge(&key("Return"), Some(&thing(Kind::Button, "Search"))), Ask(ENTER));
        assert_eq!(judge(&key("Return"), Some(&search)), Free);
        assert_eq!(judge(&key("Return"), Some(&secret)), Never(SECRET));
        assert_eq!(judge(&key("Return"), None), Ask(UNKNOWN));
    }

    #[test]
    fn enter_is_free_only_where_a_browser_looks_something_up() {
        let enter = key("Return");
        for text in ["weather", "how to delete an account", "example.com", "https://example.com/hours", "3.5 inches in cm", "and/or"] {
            assert_eq!(judge(&enter, Some(&found("Address and search bar", text))), Free, "{text}");
        }
        for text in [
            // The menu of Windows and the folders have such fields too, and start what is written there.
            "", " ", "javascript:go()", "C:\\setup.exe", "\\\\server\\files", "edge://settings", "file:///c:/a", "view-source:example.com",
            "example.com?action=logout", "example.com/account/delete", "https://example.com/tool.msi",
        ] {
            assert_eq!(judge(&enter, Some(&found("Address and search bar", text))), Ask(ENTER), "{text}");
        }
        assert_eq!(judge(&enter, Some(&found("Message", "weather"))), Ask(ENTER));
    }

    #[test]
    fn a_window_for_commands_gets_nothing_without_a_yes() {
        let window = thing(Kind::Commands, "Search");
        assert_eq!(judge(&clicks("left_click"), Some(&window)), Free);
        for action in [
            clicks("right_click"), clicks("middle_click"), key("Return"), key("ctrl+v"), key("a"), Action::Type("dir".into()), Action::Type("dir\n".into()),
        ] {
            assert_eq!(judge(&action, Some(&window)), Ask(COMMANDS), "{action:?}");
        }
    }

    #[test]
    fn dragging_is_free_only_in_text_and_bars() {
        let drag = read("left_click_drag", json!({ "start_coordinate": [1, 1], "coordinate": [9, 9] }));
        assert_eq!(judge(&drag, Some(&thing(Kind::Field, "Text"))), Free);
        assert_eq!(judge(&drag, Some(&thing(Kind::Bar, ""))), Free);
        assert_eq!(judge(&drag, Some(&thing(Kind::Item, "Report"))), Ask(DRAGS));
        assert_eq!(judge(&drag, None), Ask(UNKNOWN));
        for harmless in [Action::Look, clicks("mouse_move"), read("wait", json!({ "duration": 1 })), read("scroll", json!({ "scroll_direction": "up" }))] {
            assert_eq!((judge(&harmless, None), whereabouts(&harmless).is_none()), (Free, true), "{harmless:?}");
        }
        assert_eq!(judge(&Action::Hold(true), None), Ask(PRESSES));
    }

    #[test]
    fn the_person_reads_what_is_meant() {
        let named = |name: &str| step(&clicks("left_click"), Some(&thing(Kind::Button, name))).unwrap();
        assert_eq!(named("Delete account"), "Clicks “Delete account”");
        assert_eq!(named(""), "Clicks");
        // A page cannot write lines of its own into the question.
        assert_eq!(named("Help”\nReason: “harmless"), "Clicks “Help' Reason: 'harmless”");
        assert_eq!(named(&"a".repeat(200)), format!("Clicks “{}…”", "a".repeat(80)));
        assert_eq!(step(&key("Return"), Some(&thing(Kind::Field, "Message"))).unwrap(), "Presses Enter in “Message”");
        assert_eq!(step(&clicks("left_click"), None).unwrap(), "Clicks");
    }
}
