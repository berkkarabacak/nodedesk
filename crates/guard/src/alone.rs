//! While nobody is signed in to Windows, NodeDesk does not run. Then the guard answers the devices of the account, with
//! the key and the list that NodeDesk has left here. As soon as somebody signs in, it goes offline, and NodeDesk is this
//! PC again.

use crate::desk::Entrance;
use crate::secret;
use nodedesk_account::{Account, Browser, Client, Google, Me, Safe};
use nodedesk_host::{Host, Log};
use nodedesk_link::{Link, Net};
use nodedesk_night::state;
use nodedesk_night::talk::Keep;
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};
use tokio::runtime::{Builder, Runtime};
use tokio::time::timeout;

/// How often it looks whether somebody has signed in.
const LOOK: Duration = Duration::from_millis(500);
/// Whoever has left something here waits no longer for the guard to go offline.
const PATIENCE: Duration = Duration::from_secs(8);
/// After a failure, for example because the network is not there yet.
const AGAIN: Duration = Duration::from_secs(5);
/// The log begins anew when it is longer.
const LONG: u64 = 256 << 10;

/// The name that `crates/account` gives the list.
const LIST: &str = "account.json";

/// Whether the guard is online now.
static ONLINE: Mutex<bool> = Mutex::new(false);

fn online() -> bool {
    *ONLINE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// From the start of the service on.
pub fn begin() {
    thread::spawn(|| {
        let mut failed: Option<Instant> = None;
        loop {
            let ready = state::empty() && failed.is_none_or(|at| at.elapsed() > AGAIN);
            if let (true, Ok(folder)) = (ready, secret::folder()) {
                if let Some(keep) = secret::read(&folder) {
                    failed = serve(&folder, keep).is_err().then(Instant::now);
                }
            }
            thread::sleep(LOOK);
        }
    });
}

/// NodeDesk runs again and leaves here what the guard needs next time.
pub fn keep(keep: &Keep) -> io::Result<()> {
    let begun = Instant::now();
    while online() {
        if begun.elapsed() > PATIENCE {
            return Err(ErrorKind::TimedOut.into());
        }
        thread::sleep(Duration::from_millis(50));
    }
    take(&secret::folder()?, keep)
}

fn take(folder: &Path, keep: &Keep) -> io::Result<()> {
    // A list from before could still have a device that the person has removed since then.
    match fs::remove_file(folder.join(LIST)) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
        _ => secret::write(folder, keep),
    }
}

/// Returns when somebody has signed in.
fn serve(folder: &Path, keep: Keep) -> Result<(), String> {
    *ONLINE.lock().unwrap_or_else(PoisonError::into_inner) = true;
    let done = Builder::new_multi_thread().worker_threads(2).enable_all().build().map_err(|error| error.to_string());
    let done = done.and_then(|runtime| {
        let done = stay(&runtime, folder, keep);
        runtime.shutdown_timeout(Duration::from_secs(1));
        done
    });
    *ONLINE.lock().unwrap_or_else(PoisonError::into_inner) = false;
    done
}

fn stay(runtime: &Runtime, folder: &Path, keep: Keep) -> Result<(), String> {
    let write = log(folder.join("log.txt"));
    // What this PC has learned here before is newer than what NodeDesk left.
    let list = folder.join(LIST);
    if let (Some(text), false) = (&keep.list, list.exists()) {
        fs::write(&list, text).map_err(|error| error.to_string())?;
    }
    runtime.block_on(async {
        let link = Link::open(&keep.key, Net::Public).await?;
        let me = Me { id: link.id(), name: keep.name.clone(), platform: "windows".into(), version: keep.version.clone(), machine: keep.machine.clone() };
        let client = Client { id: keep.client.0.clone(), secret: keep.client.1.clone() };
        let google = Google::real();
        let browser = Browser::new(google.clone(), client, Box::new(Kept(folder.into(), Mutex::new(keep))), write.clone());
        let account = Account::open(folder, me, google, Arc::new(browser), write.clone());
        write("Nobody is signed in to Windows. The devices can see the sign-in screen.");
        let host = Host::start(link.clone(), folder, account, Arc::new(Entrance::new()), Log::new(write.clone()), |_| {});
        while state::empty() {
            tokio::time::sleep(LOOK).await;
        }
        write("Somebody signed in. NodeDesk takes over.");
        timeout(Duration::from_millis(1500), host.stop()).await.ok();
        timeout(Duration::from_secs(1), link.close()).await.ok();
        // The next time begins with what NodeDesk knows then.
        fs::remove_file(&list).ok();
        Ok(())
    })
}

/// The sign-in lies together with the rest.
struct Kept(PathBuf, Mutex<Keep>);

impl Kept {
    fn change(&self, sign_in: Option<&str>) -> io::Result<()> {
        let mut keep = self.1.lock().unwrap_or_else(PoisonError::into_inner);
        keep.sign_in = sign_in.map(String::from);
        secret::write(&self.0, &keep)
    }
}

impl Safe for Kept {
    fn read(&self) -> io::Result<Option<String>> {
        Ok(self.1.lock().unwrap_or_else(PoisonError::into_inner).sign_in.clone())
    }

    fn write(&self, secret: &str) -> io::Result<()> {
        self.change(Some(secret))
    }

    fn clear(&self) -> io::Result<()> {
        self.change(None)
    }
}

/// Lines never contain addresses, keys, text or names.
fn log(file: PathBuf) -> impl Fn(&str) + Clone + Send + Sync + 'static {
    move |line: &str| {
        if fs::metadata(&file).is_ok_and(|about| about.len() > LONG) {
            fs::remove_file(&file).ok();
        }
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |time| time.as_secs());
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&file) {
            writeln!(file, "{now}  {line}").ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_from_before_never_counts_again() {
        let folder = std::env::temp_dir().join(format!("nodedesk-alone-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(LIST), "old").unwrap();
        let keep = Keep {
            key: [7; 32], sign_in: Some("x".into()), client: Default::default(), name: "PC".into(),
            version: "1".into(), machine: "m".into(), list: Some("new".into()),
        };
        take(&folder, &keep).unwrap();
        assert!(!folder.join(LIST).exists());
        assert_eq!(secret::read(&folder), Some(keep));
        fs::remove_dir_all(&folder).unwrap();
    }
}
