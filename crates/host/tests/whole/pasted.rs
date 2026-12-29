//! Files that were copied on one side and are pasted on the other, in both directions.

use super::*;
use std::fs;
use tokio::sync::oneshot;

/// Where a program puts what it pastes. Says in the end what it got, or nothing if it broke off.
struct Tray(Vec<u8>, Option<oneshot::Sender<Vec<u8>>>);

impl Target for Tray {
    fn write(&mut self, data: &[u8]) -> std::io::Result<()> {
        self.0.extend_from_slice(data);
        Ok(())
    }

    fn finish(mut self: Box<Self>) -> std::io::Result<String> {
        let all = std::mem::take(&mut self.0);
        self.1.take().unwrap().send(all).ok();
        Ok(String::new())
    }
}

async fn paste(fetch: &Fetch, file: u32) -> Option<Vec<u8>> {
    let (tell, told) = oneshot::channel();
    fetch(file, Box::new(Tray(vec![], Some(tell))));
    timeout(SOON, told).await.expect("it neither comes nor breaks off").ok()
}

fn names(files: &[Entry]) -> Vec<(&str, u64, bool)> {
    files.iter().map(|file| (file.name.as_str(), file.size, file.folder)).collect()
}

/// A folder with a file in it, and another file.
fn copied(world: &World) -> (Vec<PathBuf>, Vec<u8>) {
    let trip = world.folder.join("Trip");
    let large: Vec<u8> = (0..700_000u32).map(|n| (n / 5) as u8).collect();
    fs::create_dir_all(trip.join("Day 1")).unwrap();
    fs::write(trip.join("Day 1/Ünal.jpg"), &large).unwrap();
    fs::write(world.folder.join("plan.txt"), "a plan").unwrap();
    (vec![world.folder.join("plan.txt"), trip], large)
}

const LIST: [(&str, u64, bool); 4] = [("plan.txt", 6, false), ("Trip", 0, true), ("Trip/Day 1", 0, true), ("Trip/Day 1/Ünal.jpg", 700_000, false)];

impl Phone {
    async fn promised(&mut self) -> (Vec<Entry>, Fetch) {
        let search = async {
            loop {
                if let Seen::Offered(files, Later(fetch)) = self.seen.recv().await.unwrap() {
                    return (files, fetch);
                }
            }
        };
        timeout(SOON, search).await.expect("nothing to paste")
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_copied_on_the_pc_can_be_pasted_at_the_viewer() {
    let world = World::new().await;
    let (pc, mut laptop) = world.both().await;
    let (paths, large) = copied(&world);
    laptop.connect(&pc);
    laptop.link("connected").await;
    *pc.pretend.files.lock().unwrap() = Some(paths);
    let (files, fetch) = laptop.promised().await;
    assert_eq!(names(&files), LIST);
    let (photo, plan) = tokio::join!(paste(&fetch, 3), paste(&fetch, 0));
    assert!(photo == Some(large), "the photo is another one");
    assert_eq!(plan.as_deref(), Some(&b"a plan"[..]));

    // Something else is copied. What is being pasted goes on, but nothing new can be.
    *pc.pretend.files.lock().unwrap() = Some(vec![]);
    let (files, _) = laptop.promised().await;
    assert_eq!(names(&files), []);
    assert_eq!(paste(&fetch, 0).await.as_deref(), Some(&b"a plan"[..]));
    // A file that is different by now would not be what was copied.
    fs::write(world.folder.join("plan.txt"), "another plan").unwrap();
    assert_eq!(paste(&fetch, 0).await, None);
    fs::write(world.folder.join("plan.txt"), "a plan").unwrap();
    // Folders have nothing in them that could be sent, and nobody can ask for more than there is.
    assert_eq!((paste(&fetch, 1).await, paste(&fetch, 4).await), (None, None));

    // Whoever turns the shared clipboard off gives nothing any more, also not what was copied before.
    pc.pretend.apart.store(true, SeqCst);
    assert_eq!(laptop.message("share").await["on"], false);
    assert_eq!(paste(&fetch, 0).await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_copied_at_the_viewer_can_be_pasted_on_the_pc() {
    let world = World::new().await;
    let (pc, mut laptop) = world.both().await;
    let (paths, large) = copied(&world);
    laptop.connect(&pc);
    laptop.link("connected").await;
    laptop.viewer.offer(Some(paths.clone()));
    let promised = || pc.pretend.promised.lock().unwrap().take();
    let (files, fetch) = until("the files", promised).await;
    assert_eq!(names(&files), LIST);
    let (photo, plan) = tokio::join!(paste(&fetch, 3), paste(&fetch, 0));
    assert!(photo == Some(large), "the photo is another one");
    assert_eq!(plan.as_deref(), Some(&b"a plan"[..]));

    laptop.viewer.offer(Some(paths.clone()));
    until("they are there again", || pc.pretend.promised.lock().unwrap().is_some().then_some(())).await;
    laptop.viewer.offer(None);
    until("they are gone", || pc.pretend.promised.lock().unwrap().is_none().then_some(())).await;
    assert_eq!(paste(&fetch, 0).await, None, "the person does not share it any more");

    // A PC with the shared clipboard turned off takes nothing.
    pc.pretend.apart.store(true, SeqCst);
    assert_eq!(laptop.message("share").await["on"], false);
    laptop.viewer.offer(Some(paths.clone()));
    sleep(Duration::from_millis(500)).await;
    assert!(pc.pretend.promised.lock().unwrap().is_none());

    // Nothing stays when the connection is over.
    pc.pretend.apart.store(false, SeqCst);
    assert_eq!(laptop.message("share").await["on"], true);
    laptop.viewer.offer(Some(paths));
    until("they are there", || pc.pretend.promised.lock().unwrap().is_some().then_some(())).await;
    laptop.viewer.disconnect();
    until("they went with the connection", || pc.pretend.promised.lock().unwrap().is_none().then_some(())).await;
    assert_eq!(paste(&fetch, 0).await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn names_from_the_other_side_stay_in_the_folder() {
    let world = World::new().await;
    let (pc, phone) = world.both().await;
    let mut bare = phone.greet(&pc, false).await;
    assert!(bare.welcomed().await);
    let entry = |name: &str| Entry { name: name.into(), size: 1, folder: false };
    let files = vec![entry("../../up.exe"), entry("C:\\Windows\\x.dll"), entry("a/../b"), entry("con/d")];
    bare.out.send(&frame(&ToHost::Paste { what: Paste::Offer { offer: 1, files } })).await.unwrap();
    let (files, fetch) = until("the files", || pc.pretend.promised.lock().unwrap().take()).await;
    let names: Vec<_> = files.iter().map(|file| file.name.as_str()).collect();
    assert_eq!(names, ["file/file/up.exe", "x.dll", "a/file/b", "_con/d"]);
    // The viewer never said that files can be pasted there, so it hears of none.
    let asked = paste(&fetch, 0);
    let answers = async {
        loop {
            match bare.hear().await {
                ToViewer::Paste { what: Paste::Fetch { offer: 1, file: 0, id } } => {
                    let no = ToHost::Paste { what: Paste::Not { id, why: Trouble::Gone } };
                    return bare.out.send(&frame(&no)).await.unwrap();
                }
                ToViewer::Paste { what } => panic!("{what:?}"),
                _ => {}
            }
        }
    };
    assert_eq!(tokio::join!(asked, answers).0, None);
}
