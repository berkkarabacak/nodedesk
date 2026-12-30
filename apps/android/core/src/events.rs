//! Passes events on to the app, one after the other.

use std::collections::BTreeMap;
use std::sync::mpsc::Receiver;

pub enum Order<L> {
    /// From now on events go to this listener.
    Listen(Option<L>),
    /// An event as JSON.
    Event(String),
}

pub fn is_account(json: &str) -> bool {
    json.starts_with(r#"{"e":"account","#)
}

/// Files that go to PCs without their screen.
fn is_post(json: &str) -> bool {
    json.starts_with(r#"{"e":"post","#)
}

pub fn is_link(json: &str) -> bool {
    json.starts_with(r#"{"e":"link","#)
}

pub fn is_end(json: &str) -> bool {
    json.starts_with(r#"{"e":"link","state":"ended""#)
}

/// Something was copied on a PC, and this is the text.
pub fn is_clipboard(json: &str) -> bool {
    json.starts_with(r#"{"e":"message","message":{"t":"clipboard","#)
}

/// Says which PC an event is about. Several can be open at the same time.
pub fn of(pc: &str, json: &str) -> String {
    let id = serde_json::Value::from(pc);
    format!(r#"{},"pc":{id}}}"#, json.strip_suffix('}').unwrap_or(json))
}

/// The PC that [`of`] has written there.
fn pc(json: &str) -> String {
    let event: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    event["pc"].as_str().unwrap_or_default().into()
}

/// Works until the sender of `orders` is dropped. Without a listener events are
/// lost, but a new listener first gets the newest state of the account, of every link and of the files.
pub fn run<L>(orders: &Receiver<Order<L>>, tell: impl Fn(&L, &str)) {
    let (mut listener, mut account, mut links, mut post) = (None, None::<String>, BTreeMap::new(), None::<String>);
    for order in orders {
        match order {
            Order::Listen(new) => {
                listener = new;
                if let Some(listener) = &listener {
                    account.iter().chain(links.values()).chain(&post).for_each(|json| tell(listener, json));
                }
            }
            Order::Event(json) => {
                if let Some(listener) = &listener {
                    tell(listener, &json);
                }
                if is_account(&json) {
                    account = Some(json);
                } else if is_link(&json) {
                    links.insert(pc(&json), json);
                } else if is_post(&json) {
                    post = Some(json);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nodedesk_account::{State as Signed, Status};
    use nodedesk_viewer::{Event, Overview, State, Why};
    use std::cell::RefCell;
    use std::sync::mpsc::channel;

    #[test]
    fn a_new_listener_first_gets_the_newest_states() {
        let json = |event| serde_json::to_string(&event).unwrap();
        let account = |state| {
            let account = Status { state, email: None, problem: None };
            json(Event::Account(Overview { account, name: "Phone".into(), devices: vec![], asking: false }))
        };
        let link = |state| of("a", &json(Event::Link { state, why: None }));
        let other = of("b", &json(Event::Link { state: State::Connected, why: None }));
        assert_eq!(other, r#"{"e":"link","state":"connected","pc":"b"}"#);
        let text = Event::Message { message: nodedesk_wire::ToViewer::Clipboard { text: "a}".into() } };
        assert!(is_clipboard(&of("a", &json(text))) && !is_clipboard(&other));
        let ended = of("a", &json(Event::Link { state: State::Ended, why: Some(Why::Closed) }));
        let stats = json(Event::Stats { fps: 1, ms: 1, direct: true, kbps: 1, detour: None });
        assert!(is_link(&ended) && is_end(&ended));
        assert!(is_link(&link(State::Connected)) && !is_end(&link(State::Connected)));
        assert!(!is_link(&stats) && !is_end(&stats) && !is_account(&stats));
        assert!(is_account(&account(Signed::Out)) && !is_link(&account(Signed::Out)));

        let post = |n| format!(r#"{{"e":"post","jobs":[],"past":[],"older":["{n}"]}}"#);
        assert!(is_post(&post(1)) && !is_link(&post(1)) && !is_account(&post(1)) && !is_post(&stats));

        let (sender, orders) = channel();
        for order in [
            Order::Event(account(Signed::Opening)),
            Order::Event(link(State::Connecting)),
            Order::Event(other.clone()),
            Order::Event(account(Signed::In)),
            Order::Event(link(State::Connected)),
            Order::Event(stats.clone()),
            Order::Listen(Some('a')),
            Order::Event(stats.clone()),
            Order::Listen(None),
            Order::Event(stats.clone()),
            Order::Event(ended.clone()),
            Order::Event(post(1)),
            Order::Event(post(2)),
            Order::Listen(Some('b')),
        ] {
            sender.send(order).unwrap();
        }
        drop(sender);
        let told = RefCell::new(vec![]);
        run(&orders, |listener, json| told.borrow_mut().push((*listener, json.to_string())));
        let signed_in = account(Signed::In);
        assert_eq!(
            told.into_inner(),
            [
                ('a', signed_in.clone()), ('a', link(State::Connected)), ('a', other.clone()), ('a', stats),
                ('b', signed_in), ('b', ended), ('b', other), ('b', post(2)),
            ]
        );
    }
}
