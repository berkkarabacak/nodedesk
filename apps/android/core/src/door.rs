//! The door of the phone. Nobody can see or control a phone, but the PCs of the account may bring files. "The second
//! door" in docs/one-app.md has the rules. It is open as long as the app runs, and Android decides how long that is.

use crate::app::hold;
use crate::log::say;
use nodedesk_account::Account;
use nodedesk_files::Files;
use nodedesk_link::{Arrival, Knock, Link, Session};
use nodedesk_wire::End;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Semaphore;
use tokio::time::timeout;

/// So many may be at the door at the same time. Whoever comes then is turned away at once.
const CROWD: usize = 16;
/// So many of them may be devices that are not in the list, while Google is asked about them.
const STRANGERS: usize = 4;
/// Whoever only asks whether it could connect waits six seconds at most.
const ANSWER: Duration = Duration::from_secs(3);
/// So many devices may bring files.
const POSTS: usize = 4;

struct Door {
    account: Account,
    files: Files,
    /// This version of Android lets the app save files, see `takesFiles` in Files.kt.
    takes: bool,
    strangers: Semaphore,
    /// One for each device. Some of them may be over.
    open: Mutex<Vec<(String, Session)>>,
}

/// Answers everybody at the door until the link closes.
pub async fn guard(link: Link, account: Account, files: Files, takes: bool) {
    let crowd = Arc::new(Semaphore::new(CROWD));
    let door = Arc::new(Door { account, files, takes, strangers: Semaphore::new(STRANGERS), open: Mutex::default() });
    while let Some(arrival) = link.accept().await {
        // Late packets can look like somebody new. They would pile up in the link if nobody took them out.
        let Ok(place) = crowd.clone().try_acquire_owned() else { continue };
        let door = door.clone();
        tokio::spawn(async move {
            door.answer(arrival).await;
            drop(place);
        });
    }
}

impl Door {
    /// Why this device must stay outside, if there is a reason. Decided before anything it says is read.
    async fn objection(&self, knock: &Knock) -> Option<End> {
        // Nobody sees the screen of a phone, whoever it is.
        if !knock.brings_files() && !knock.only_asks() {
            return Some(End::Off);
        }
        // Without its list this phone does not know its devices, and "removed" would end a delivery for good.
        if !self.account.is_read() {
            return Some(End::Closing);
        }
        let device = knock.id();
        if !self.account.knows(&device) {
            let Ok(_place) = self.strangers.try_acquire() else { return Some(End::Closing) };
            // It may have signed in just now. One that only asks does not wait long for its answer.
            let search = self.account.finds(&device);
            let found = if knock.only_asks() { timeout(ANSWER, search).await.unwrap_or(false) } else { search.await };
            if !found {
                return Some(End::Removed);
            }
        }
        (!self.takes || knock.only_asks()).then_some(End::Off)
    }

    async fn answer(&self, arrival: Arrival) {
        let Some(knock) = arrival.knock().await else { return };
        let device = knock.id();
        if let Some(why) = self.objection(&knock).await {
            return knock.end(why);
        }
        // One that says nothing gets no place, and has to leave after ten seconds.
        let Ok((session, out, inn)) = knock.welcome().await else { return };
        {
            let mut open = hold(&self.open);
            open.retain(|(_, session)| !session.over());
            // The old one is often lost already, and only this side has not noticed.
            for (_, old) in open.extract_if(.., |(id, _)| *id == device) {
                old.end(End::Replaced);
            }
            if open.len() >= POSTS {
                return session.end(End::Closing);
            }
            open.push((device, session.clone()));
        }
        say("Files: a device brings some");
        // It looks once more whether the device is still in the list.
        self.files.came(session, out, inn);
    }
}
