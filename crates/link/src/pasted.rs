//! Files and folders that were copied on one side and are pasted on the other, in either direction. Only their names go
//! over at first. What is in a file follows when somebody pastes it.

use crate::files::{give, head, take};
use crate::session::{Reader, Session};
use nodedesk_wire::files::{clean, Source, Target};
use nodedesk_wire::{Entry, News, Paste, Trouble, MAX_PASTED, PASTED};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::task::{spawn_blocking, JoinSet};

/// So many files go over at the same time.
const TOGETHER: usize = 16;
/// So many offers still count, because pasting may take longer than copying something else.
const OFFERS: usize = 4;
/// All names of an offer together, in bytes. They have to fit into one message.
const NAMES: usize = 1 << 20;

pub enum Order {
    /// This was copied here, or something else if there is nothing.
    Copied(Vec<PathBuf>),
    /// The person does not want to share any more what is copied here, also not what was copied before.
    Forget,
    /// Somebody pastes this file of the other side here.
    Wanted { offer: u32, file: u32, size: u64, target: Box<dyn Target> },
    /// What the other side says.
    Heard(Paste),
    /// A file from there, see [`PASTED`].
    Comes(Reader),
}

/// Brings what is in the file with this number of the offer into the place.
pub type Fetch = Box<dyn Fn(u32, Box<dyn Target>) + Send + Sync>;

/// What a program needs that pastes these files.
pub fn fetch(orders: UnboundedSender<Order>, offer: u32, files: Vec<Entry>) -> Fetch {
    Box::new(move |file, target| {
        if let Some(Entry { size, folder: false, .. }) = files.get(file as usize) {
            orders.send(Order::Wanted { offer, file, size: *size, target }).ok();
        }
    })
}

type Copied = Vec<(PathBuf, Entry)>;
type Wanted = Arc<Mutex<HashMap<u32, (u64, Box<dyn Target>)>>>;

/// Runs until the last sender of `orders` is gone. `say` leads to the other side. `offered` hears what can be pasted
/// here, with names that are safe, and nothing once that is over.
pub async fn share(
    session: Session,
    mut orders: UnboundedReceiver<Order>,
    say: impl Fn(Paste) + Clone + Send + Sync + 'static,
    offered: impl Fn(u32, Vec<Entry>) + Send,
) {
    let (found, mut looked) = unbounded_channel::<(u32, Copied)>();
    let (mut number, mut offers) = (0, VecDeque::<(u32, Copied)>::new());
    let mut giving = HashMap::<u32, UnboundedSender<News>>::new();
    let (mut last, wanted) = (0u32, Wanted::default());
    let mut moving = JoinSet::new();
    loop {
        let order = tokio::select! {
            order = orders.recv() => match order {
                Some(order) => order,
                None => return,
            },
            Some((which, files)) = looked.recv() => {
                let nothing = offers.back().is_none_or(|(_, before)| before.is_empty());
                // Perhaps something newer was copied in the meantime.
                if which == number && !(nothing && files.is_empty()) {
                    say(Paste::Offer { offer: number, files: files.iter().map(|(_, about)| about.clone()).collect() });
                    offers.push_back((number, files));
                    offers.drain(..offers.len().saturating_sub(OFFERS));
                }
                continue;
            }
            Some(done) = moving.join_next() => {
                if let Ok(Some(id)) = done {
                    giving.remove(&id);
                }
                continue;
            }
        };
        match order {
            Order::Copied(paths) => {
                number += 1;
                let (found, number) = (found.clone(), number);
                // May take long, for example when they are on another computer.
                spawn_blocking(move || found.send((number, look_at(paths).unwrap_or_default())).ok());
            }
            Order::Forget => {
                number += 1;
                if offers.drain(..).next_back().is_some_and(|(_, before)| !before.is_empty()) {
                    say(Paste::Offer { offer: number, files: vec![] });
                }
            }
            Order::Wanted { offer, file, size, target } => {
                last = last.wrapping_add(1);
                wanted.lock().unwrap_or_else(PoisonError::into_inner).insert(last, (size, target));
                say(Paste::Fetch { offer, file, id: last });
            }
            Order::Heard(Paste::Offer { offer, mut files }) => {
                files.truncate(MAX_PASTED);
                for file in &mut files {
                    file.name = file.name.split('/').map(clean).collect::<Vec<_>>().join("/");
                }
                offered(offer, files);
            }
            Order::Heard(Paste::Fetch { offer, file, id }) => {
                let copied = offers.iter().find(|(number, _)| *number == offer);
                let source = copied.and_then(|(_, files)| files.get(file as usize)).and_then(source);
                let Some(source) = source.filter(|_| giving.len() < TOGETHER && !giving.contains_key(&id)) else {
                    say(Paste::Not { id, why: Trouble::Gone });
                    continue;
                };
                let (hear, mut heard) = unbounded_channel();
                giving.insert(id, hear);
                let (session, say) = (session.clone(), say.clone());
                moving.spawn(async move {
                    if let Err(why) = give(&session, PASTED, id, source, &mut heard, |_| {}).await {
                        say(Paste::Not { id, why });
                    }
                    Some(id)
                });
            }
            Order::Heard(Paste::File { id, news }) => {
                if let Some(hear) = giving.get(&id) {
                    hear.send(news).ok();
                }
            }
            // Whoever waits for it hears that it breaks off. One that is on its way breaks off by itself.
            Order::Heard(Paste::Not { id, .. }) => _ = wanted.lock().unwrap_or_else(PoisonError::into_inner).remove(&id),
            Order::Heard(Paste::Unknown) => {}
            Order::Comes(stream) => {
                let (wanted, say) = (wanted.clone(), say.clone());
                moving.spawn(async move {
                    receive(stream, &wanted, say).await;
                    None
                });
            }
        }
    }
}

async fn receive(mut stream: Reader, wanted: &Wanted, say: impl Fn(Paste) + Send + Sync) {
    let Some(head) = head(&mut stream).await else { return };
    let Some((size, target)) = wanted.lock().unwrap_or_else(PoisonError::into_inner).remove(&head.id) else { return };
    let tell = |news| say(Paste::File { id: head.id, news });
    // The program that pastes was told another size.
    let taken = if head.size == size { take(&mut stream, size, target, tell).await } else { Err(Trouble::Changed) };
    tell(taken.map_or_else(|why| News::Failed { why }, |_| News::Done));
}

/// Everything that is in the folders too. `None` if it is too much.
fn look_at(paths: Vec<PathBuf>) -> Option<Copied> {
    let mut all = vec![];
    let mut names = 0;
    let mut waiting: VecDeque<_> = paths
        .into_iter()
        .map(|path| Some((path.clone(), path.file_name()?.to_string_lossy().into_owned())))
        .collect::<Option<_>>()?;
    while let Some((path, name)) = waiting.pop_front() {
        // It may be gone, or nobody may read it.
        let Ok(about) = fs::metadata(&path) else { continue };
        names += name.len();
        if all.len() + waiting.len() >= MAX_PASTED || names > NAMES {
            return None;
        }
        if about.is_dir() {
            // A link to a folder may lead back to where it is.
            if fs::symlink_metadata(&path).map_or(true, |about| about.is_symlink()) {
                continue;
            }
            for inside in fs::read_dir(&path).into_iter().flatten().flatten().take(MAX_PASTED + 1) {
                waiting.push_back((inside.path(), format!("{name}/{}", inside.file_name().to_string_lossy())));
            }
            all.push((path, Entry { name, size: 0, folder: true }));
        } else if about.is_file() {
            all.push((path, Entry { name, size: about.len(), folder: false }));
        }
    }
    Some(all)
}

fn source((path, about): &(PathBuf, Entry)) -> Option<Source> {
    let (path, size) = (path.clone(), about.size);
    let open = move || {
        let source = Source::at(&path)?;
        if source.size == size { (source.open)() } else { Err(ErrorKind::InvalidData.into()) }
    };
    (!about.folder).then(|| Source { name: String::new(), size, open: Box::new(open) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_come_before_what_is_in_them_and_too_much_is_nothing() {
        let place = std::env::temp_dir().join(format!("nodedesk-pasted-{}", std::process::id()));
        fs::create_dir_all(place.join("Trip/Day 1")).unwrap();
        fs::write(place.join("Trip/Day 1/a.txt"), "abc").unwrap();
        fs::write(place.join("b.txt"), "").unwrap();
        let found = look_at(vec![place.join("b.txt"), place.join("Trip"), place.join("gone")]).unwrap();
        let found: Vec<_> = found.into_iter().map(|(_, Entry { name, size, folder })| (name, size, folder)).collect();
        let is = |name: &str, size, folder| (name.to_string(), size, folder);
        assert_eq!(found, [is("b.txt", 0, false), is("Trip", 0, true), is("Trip/Day 1", 0, true), is("Trip/Day 1/a.txt", 3, false)]);
        assert!(look_at(vec![place.join("b.txt"); MAX_PASTED + 1]).is_none());
        fs::remove_dir_all(&place).unwrap();
        assert_eq!(look_at(vec![]).unwrap().len(), 0);
    }
}
