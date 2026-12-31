//! One PC looks into the folders of another one and gets things from there. "Both sides in one window" in
//! docs/one-app.md.

use super::*;
use nodedesk_files::Blind;
use nodedesk_wire::look::{Look, No, MOST};

fn path(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| part.to_string()).collect()
}

#[cfg(windows)]
fn windows(program: &str, words: &[&str]) {
    assert!(std::process::Command::new(program).args(words).output().unwrap().status.success(), "{program} {words:?}");
}

impl World {
    /// `b` shows a folder with some things in it, and `a` looks.
    async fn sides(&self) -> (App, App, PathBuf) {
        let (a, b) = self.apps().await;
        let root = self.folder.join("shown");
        for (name, size) in [("Trips/2025/lake.jpg", 3 * MIB), ("Trips/map.txt", 70), ("b.txt", 5), ("A.txt", 0), ("own/key", 9)] {
            let file = self.film(name, size);
            let at = root.join(name);
            fs::create_dir_all(at.parent().unwrap()).unwrap();
            fs::rename(file, at).unwrap();
        }
        *b.shelf.roots.lock().unwrap() = vec![Root { name: "documents".into(), path: root.clone() }];
        *b.shelf.own.lock().unwrap() = Some(root.join("own"));
        (a, b, root)
    }
}

impl App {
    async fn sees(&self, of: &App, parts: &[&str]) -> Result<Vec<String>, Blind> {
        let folder = timeout(LATE, self.files.folder_of(&of.id(), path(parts))).await.unwrap()?;
        Ok(folder.items.into_iter().map(|item| if item.folder { item.name + "/" } else { format!("{} {}", item.name, item.size) }).collect())
    }

    async fn fetches(&self, of: &App, parts: &[&str], names: &[&str]) -> Result<(), Blind> {
        timeout(LATE, self.files.fetch(&of.id(), path(parts), path(names))).await.unwrap()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pc_sees_the_folders_of_another_one_and_gets_things_from_there() {
    let world = World::new().await;
    let (a, b, root) = world.sides().await;
    #[cfg(windows)]
    {
        fs::write(root.join("secret.txt"), "1").unwrap();
        windows("attrib", &["+h", root.join("secret.txt").to_str().unwrap()]);
        // The Explorer shows this one too.
        windows("attrib", &["+s", root.join("Trips").to_str().unwrap()]);
        windows("cmd", &["/c", "mklink", "/J", root.join("around").to_str().unwrap(), root.to_str().unwrap()]);
    }
    assert_eq!(a.sees(&b, &[]).await.unwrap(), ["documents/"]);
    assert_eq!(a.sees(&b, &["documents"]).await.unwrap(), ["Trips/", "A.txt 0", "b.txt 5"]);
    assert_eq!(a.sees(&b, &["documents", "Trips"]).await.unwrap(), ["2025/", "map.txt 70"]);
    // The other way round there is nothing to begin with.
    assert_eq!(b.sees(&a, &[]).await.unwrap(), Vec::<String>::new());

    a.fetches(&b, &["documents"], &["Trips", "b.txt"]).await.unwrap();
    let id = later("it is on its way", || {
        let now = a.files.now();
        now.past.first().map(|past| past.id.clone()).or(now.jobs.first().map(|job| job.id.clone()))
    })
    .await;
    let (got, sent) = (a.done(&id).await, b.done(&id).await);
    assert!(sent.out && !got.out && got.files == 3);
    assert_eq!(a.landed(), ["Trips", "b.txt"]);
    assert!(is_film(&a.at("Trips/2025/lake.jpg"), 3 * MIB) && is_film(&a.at("Trips/map.txt"), 70));
    // Everything is still where it was.
    assert!(is_film(&root.join("Trips/2025/lake.jpg"), 3 * MIB) && root.join("b.txt").exists());
    assert_eq!(b.says("looks into the folders"), 1, "all questions go through one connection");
    tells_nothing(&world, &[&a, &b]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pc_gets_what_is_marked_on_another_one() {
    let world = World::new().await;
    let (a, b, root) = world.sides().await;
    let marked = |paths: &[PathBuf]| *b.shelf.marked.lock().unwrap() = paths.to_vec();
    let get = async || timeout(LATE, a.files.fetch_marked(&b.id())).await.unwrap();
    let gone = Err(Blind::No(No::Gone));
    assert_eq!(get().await, gone);
    // What belongs to NodeDesk stays, and so does what is not there or not a thing in a folder.
    marked(&[root.join("own"), root.join("own/key"), root.join("nothing"), "b.txt".into(), root.ancestors().last().unwrap().into()]);
    assert_eq!(get().await, gone);
    marked(&[root.join("Trips"), root.join("b.txt"), root.join("own")]);
    b.pc.pretend.locked.store(true, SeqCst);
    assert_eq!(get().await, Err(Blind::No(No::Locked)));
    b.pc.pretend.locked.store(false, SeqCst);
    assert!(b.files.now().jobs.is_empty() && b.files.now().past.is_empty());

    get().await.unwrap();
    later("it is there", || a.shelf.over.lock().unwrap().first().map(|_| ())).await;
    assert_eq!(a.landed(), ["Trips", "b.txt"]);
    assert!(is_film(&a.at("Trips/2025/lake.jpg"), 3 * MIB) && root.join("b.txt").exists());
    tells_nothing(&world, &[&a, &b]);
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_gets_anywhere_else() {
    let world = World::new().await;
    let (a, b, root) = world.sides().await;
    fs::write(world.folder.join("beside.txt"), "1").unwrap();
    let gone = Blind::No(No::Gone);
    let mut bad = vec![
        vec!["music"], vec![""], vec![".."], vec!["C:"], vec!["documents", ".."], vec!["documents", "../shown"], vec!["documents", "..\\shown"],
        vec!["documents", "."], vec!["documents", ""], vec!["documents", "nothing"], vec!["documents", "b.txt"], vec!["documents", "own"],
        vec!["documents", "OWN"], vec!["documents", "Trips/2025"], vec!["documents", "Trips", "..", "Trips"], vec!["documents", "Trips::$DATA"],
    ];
    if cfg!(windows) {
        windows("cmd", &["/c", "mklink", "/J", root.join("around").to_str().unwrap(), root.to_str().unwrap()]);
        fs::create_dir(root.join("hidden")).unwrap();
        windows("attrib", &["+h", root.join("hidden").to_str().unwrap()]);
        bad.push(vec!["documents", "hidden"]);
        bad.push(vec!["documents", "around"]);
        bad.push(vec!["documents", "around", "Trips"]);
    }
    for parts in bad {
        assert_eq!(a.sees(&b, &parts).await, Err(gone), "{parts:?}");
        assert_eq!(a.fetches(&b, &parts, &["b.txt"]).await, Err(gone), "{parts:?}");
    }
    for name in ["..", "../beside.txt", "..\\beside.txt", "own", "nothing", "", "C:\\Windows", "b.txt:x"] {
        assert_eq!(a.fetches(&b, &["documents"], &[name]).await, Err(gone), "{name}");
        assert_eq!(a.fetches(&b, &["documents"], &["b.txt", name]).await, Err(gone), "{name}");
    }
    assert_eq!(a.fetches(&b, &[], &["documents"]).await, Err(gone));
    assert_eq!(a.fetches(&b, &["documents"], &[]).await, Err(gone));
    let deep: Vec<_> = std::iter::once("documents").chain(std::iter::repeat_n("Trips", 70)).collect();
    assert_eq!(a.sees(&b, &deep).await, Err(gone));
    assert!(b.files.now().jobs.is_empty() && b.files.now().past.is_empty());

    // The folder around it goes, but what belongs to NodeDesk stays.
    b.shelf.roots.lock().unwrap().push(Root { name: "C:".into(), path: world.folder.clone() });
    a.fetches(&b, &["C:"], &["shown"]).await.unwrap();
    later("it is there", || a.shelf.over.lock().unwrap().first().map(|_| ())).await;
    assert!(a.at("shown/Trips/map.txt").exists() && !a.at("shown/own").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pc_shows_nothing_while_it_is_locked_or_connections_are_off() {
    let world = World::new().await;
    let (a, b, _) = world.sides().await;
    a.sees(&b, &["documents"]).await.unwrap();
    b.pc.pretend.locked.store(true, SeqCst);
    let locked = Err(Blind::No(No::Locked));
    assert_eq!(a.sees(&b, &["documents"]).await, locked);
    assert_eq!(a.sees(&b, &[]).await, locked);
    assert_eq!(a.fetches(&b, &["documents"], &["b.txt"]).await, Err(Blind::No(No::Locked)));
    b.pc.pretend.locked.store(false, SeqCst);
    a.sees(&b, &["documents"]).await.unwrap();

    b.pc.host.allow(false);
    assert_eq!(a.sees(&b, &["documents"]).await, Err(Blind::Off));
    b.pc.host.allow(true);
    a.sees(&b, &["documents"]).await.unwrap();
    b.pc.account.remove(&a.id()).await.unwrap();
    assert_eq!(a.sees(&b, &["documents"]).await, Err(Blind::Removed));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stranger_and_an_older_pc_get_a_clear_answer() {
    let world = World::new().await;
    let old = older(&world, &new_key()).await;
    let (a, b, _) = world.sides().await;
    a.knows(&old.id().to_string()).await;
    assert_eq!(a.files.folder_of(&old.id().to_string(), vec![]).await, Err(Blind::Older));
    old.close().await;

    let stranger = Link::open(&new_key(), world.net.clone()).await.unwrap();
    let ended = match stranger.look(&b.id()).await {
        Ok((session, mut out, _inn)) => {
            out.send(&nodedesk_wire::frame(&Look::List { n: 1, path: vec![] })).await.ok();
            timeout(SOON, session.ended()).await.unwrap()
        }
        Err(nodedesk_link::PostError::Other(nodedesk_link::ConnectError::Refused(end))) => Some(end),
        Err(error) => panic!("{error:?}"),
    };
    assert_eq!(ended, Some(End::Removed));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_with_very_much_in_it_is_cut_off() {
    let world = World::new().await;
    let (a, b, root) = world.sides().await;
    fs::create_dir(root.join("full")).unwrap();
    for n in 0..MOST + 10 {
        fs::write(root.join(format!("full/{n:05}.txt")), "").unwrap();
    }
    let folder = a.files.folder_of(&b.id(), path(&["documents", "full"])).await.unwrap();
    assert!(folder.more && folder.items.len() == MOST && folder.items[0].name == "00000.txt");
}
