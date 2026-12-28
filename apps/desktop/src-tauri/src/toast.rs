//! Notifications of Windows.

use crate::remote::Remote;
use crate::{log, window};
use std::collections::VecDeque;
use std::fs::File;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;
use std::sync::{Mutex, PoisonError};
use tauri::{AppHandle, Manager};
use windows::core::{h, Result, HSTRING};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};

/// A click on a notification only works while somebody holds it. Nobody looks for older ones than these.
static LAST: Mutex<VecDeque<ToastNotification>> = Mutex::new(VecDeque::new());
const HELD: usize = 5;

/// A click opens the window. The person may have turned notifications off.
pub fn show(app: &AppHandle, title: &str, text: &str) {
    show_with(app, title, text, window::open);
}

/// The same, but a click does this.
pub fn show_with(app: &AppHandle, title: &str, text: &str, click: impl Fn(&AppHandle) + Send + 'static) {
    let home = &app.state::<Remote>().home;
    if home.test {
        // Whoever sits at this PC would think that it is about their own devices.
        let file = File::options().create(true).append(true).open(home.logs.join("notifications.txt"));
        file.and_then(|mut file| writeln!(file, "{title} | {text}")).ok();
        return;
    }
    match make(app, title, text, click) {
        Ok(toast) => {
            let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
            last.push_back(toast);
            if last.len() > HELD {
                last.pop_front();
            }
        }
        Err(error) => log::say(&format!("A notification could not be shown: {}", error.message())),
    }
}

fn make(
    app: &AppHandle, title: &str, text: &str, click: impl Fn(&AppHandle) + Send + 'static,
) -> Result<ToastNotification> {
    let toast = ToastNotification::CreateToastNotification(&page(title, text)?)?;
    toast.SetTag(&tag(title))?;
    let app_id = HSTRING::from(&app.config().identifier);
    let app = app.clone();
    toast.Activated(&TypedEventHandler::new(move |_, _| {
        click(&app);
        Ok(())
    }))?;
    ToastNotificationManager::CreateToastNotifierWithId(&app_id)?.Show(&toast)?;
    Ok(toast)
}

/// A notification with the same title takes the place of the older one. Otherwise the list
/// of Windows would fill up with every visit of the same phone.
fn tag(title: &str) -> HSTRING {
    let mut hasher = DefaultHasher::new();
    title.hash(&mut hasher);
    format!("{:x}", hasher.finish()).into()
}

fn page(title: &str, text: &str) -> Result<XmlDocument> {
    let page = XmlDocument::new()?;
    page.LoadXml(h!("<toast><visual><binding template='ToastGeneric'><text/><text/></binding></visual></toast>"))?;
    let lines = page.GetElementsByTagName(h!("text"))?;
    for (place, line) in (0..).zip([title, text]) {
        lines.Item(place)?.AppendChild(&page.CreateTextNode(&line.into())?)?;
    }
    Ok(page)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_title_has_a_short_tag_of_its_own() {
        assert_eq!(tag("Phone connected"), tag("Phone connected"));
        assert_ne!(tag("Phone connected"), tag("Tablet connected"));
        assert!(tag(&"long ".repeat(100)).len() <= 16);
    }

    #[test]
    fn names_of_devices_cannot_add_anything_to_a_notification() {
        let page = page("<b>\"Phone\" & Co</b> 🙂", "Second").unwrap();
        let xml = page.GetXml().unwrap().to_string();
        assert!(xml.contains("<text>&lt;b&gt;\"Phone\" &amp; Co&lt;/b&gt; 🙂</text><text>Second</text>"), "{xml}");
    }
}
