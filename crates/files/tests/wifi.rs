//! How much of a network files really use. The networks are pretended, so it is known what they can carry.

#[path = "../../host/tests/bad/air.rs"]
#[allow(dead_code)]
mod air;

use air::{Air, Weather};
use iroh::address_lookup::memory::MemoryLookup;
use nodedesk_account::pretend::Server;
use nodedesk_account::{Account, Me};
use nodedesk_files::{Files, Past, Place, Thing};
use nodedesk_link::{id_of, new_key, Link, Net};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::time::sleep;

struct Shelf(PathBuf);

impl Place for Shelf {
    fn downloads(&self) -> Option<PathBuf> {
        Some(self.0.clone())
    }
    fn free(&self, _: &Path) -> Option<u64> {
        Some(1 << 40)
    }
    fn hide(&self, _: &Path) {}
    fn busy(&self, _: bool) {}
    fn alone(&self) -> bool {
        true
    }
    fn changed(&self) {}
    fn over(&self, _: &Past) {}
}

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// A network, and how often and for how long nothing moves in it.
struct Home {
    name: &'static str,
    weather: Weather,
    pauses: Option<(Duration, Duration)>,
    /// When nothing at all gets through, counted from the beginning, and for how long.
    breaks: &'static [(u64, u64)],
}

fn homes() -> Vec<Home> {
    let home = |name, megabits: f64, delay, loss, queue, pauses| Home {
        name, weather: Weather { rate: megabits * 1e6, delay: Duration::from_micros(delay), loss, queue: ms(queue) }, pauses, breaks: &[],
    };
    vec![
        home("Wi-Fi, 500", 500.0, 1500, 0.0, 150, None),
        home("Wi-Fi, 500, little room", 500.0, 1500, 0.0, 20, None),
        home("Wi-Fi, 500, pauses", 500.0, 1500, 0.0, 100, Some((ms(150), ms(25)))),
        home("Wi-Fi, 500, loses 1 %", 500.0, 1500, 0.01, 100, None),
        home("Wi-Fi, 800, pauses, loses", 800.0, 1500, 0.002, 60, Some((ms(200), ms(30)))),
        home("cable, 940", 940.0, 250, 0.0, 10, None),
        home("no limit", 20_000.0, 50, 0.0, 200, None),
    ]
}

struct Pc {
    id: String,
    account: Account,
    files: Files,
    log: Arc<Mutex<Vec<String>>>,
}

async fn pc(folder: &Path, name: &'static str, google: &Server, air: &Air, list: &MemoryLookup, weather: Weather) -> Pc {
    let (key, data, downloads) = (new_key(), folder.join(name), folder.join(name).join("Downloads"));
    fs::create_dir_all(&downloads).unwrap();
    let id = id_of(&key);
    let line = air.device(&id, weather, 7);
    let link = Link::open(&key, Net::Through(list.clone(), line, None)).await.unwrap();
    list.set_endpoint_info(air.address(&id));
    let me = Me { id: id.clone(), name: name.into(), platform: "windows".into(), version: "2".into(), machine: Me::machine(name) };
    let account = google.sign_in(&data, me, "ann@example.com").await;
    let log = Arc::<Mutex<Vec<String>>>::default();
    let lines = log.clone();
    let files = Files::start(link.clone(), account.clone(), &data, Arc::new(Shelf(downloads)), move |line| {
        lines.lock().unwrap().push(line.into());
    });
    let (knows, taker) = (account.clone(), files.clone());
    tokio::spawn(async move {
        while let Some(arrival) = link.accept().await {
            let Some(knock) = arrival.knock().await else { continue };
            if knows.knows(&knock.id()) || knows.finds(&knock.id()).await {
                if let Ok((session, out, inn)) = knock.welcome().await {
                    taker.came(session, out, inn);
                }
            }
        }
    });
    Pc { id, account, files, log }
}

/// Returns the part of the network that was used while the file travelled.
async fn use_of(home: &Home, bytes: usize) -> f64 {
    let folder = std::env::temp_dir().join(format!("nodedesk-wifi-{}-{}", std::process::id(), home.name.len()));
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("film.bin");
    fs::write(&path, (0..bytes / 8).flat_map(|n| (n as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15).to_le_bytes()).collect::<Vec<_>>()).unwrap();
    let (google, air, list) = (Server::start(0).await.unwrap(), Air::default(), MemoryLookup::new());
    let a = pc(&folder, "giver", &google, &air, &list, home.weather).await;
    let b = pc(&folder, "taker", &google, &air, &list, home.weather).await;
    for (one, other) in [(&a, &b), (&b, &a)] {
        one.account.refresh();
        while !one.account.knows(&other.id) {
            sleep(ms(5)).await;
        }
    }
    let wind = home.pauses.map(|(every, long)| {
        let air = air.clone();
        tokio::spawn(async move {
            loop {
                sleep(every).await;
                air.holds(long);
            }
        })
    });
    a.files.send(&b.id, vec![Thing::At(path.clone())]).unwrap();
    let storm = tokio::spawn({
        let (air, breaks, begun) = (air.clone(), home.breaks, Instant::now());
        async move {
            for (at, long) in breaks {
                sleep(ms(*at).saturating_sub(begun.elapsed())).await;
                air.stops(ms(*long));
            }
        }
    });
    // When how much had arrived.
    let mut steps: Vec<(Instant, u64)> = vec![];
    let started = Instant::now();
    while !a.log.lock().unwrap().iter().any(|line| line.contains("Files: out, done")) {
        assert!(started.elapsed() < Duration::from_secs(240), "{}: {:?}", home.name, a.log.lock().unwrap());
        let there = a.files.now().jobs.first().map_or(0, |job| job.bytes);
        if there > steps.last().map_or(0, |(_, before)| *before) {
            steps.push((Instant::now(), there));
        }
        sleep(ms(5)).await;
    }
    assert!(!steps.is_empty(), "{:?} {:?}", a.log.lock().unwrap(), b.log.lock().unwrap());
    let ((t0, b0), (t1, b1)) = (steps[0], steps[steps.len() - 1]);
    let speed = (b1 - b0) as f64 / (t1 - t0).as_secs_f64();
    let still = home.pauses.map_or(0.0, |(every, long)| long.as_secs_f64() / (every + long).as_secs_f64());
    let can = home.weather.rate / 8.0 * (1.0 - home.weather.loss) * (1.0 - still);
    let (sent, lost) = air.count(&b.id);
    println!("{:28} {:6.1} MB/s of {:6.1} = {:3.0} %, lost {lost} of {sent}, first byte after {:.0} ms, all {:.1} s", home.name, speed / 1e6, can / 1e6, speed / can * 100.0, (t0 - started).as_millis(), started.elapsed().as_secs_f64());
    let quarter = |n: u64| steps.iter().take_while(|(at, _)| *at <= t0 + ms(250 * n)).last().map_or(0, |(_, bytes)| *bytes);
    println!("    each quarter of a second: {:?}", (1..40).map(|n| (quarter(n) - quarter(n - 1)) / 250_000).take_while(|n| *n > 0).collect::<Vec<_>>());
    println!("    {}", a.log.lock().unwrap().join(" | "));
    storm.abort();
    let came = folder.join("taker").join("Downloads").join("film.bin");
    assert!(fs::read(&path).unwrap() == fs::read(came).unwrap(), "{}: the file is not the same", home.name);
    if let Some(wind) = wind {
        wind.abort();
    }
    a.files.stop().await;
    b.files.stop().await;
    fs::remove_dir_all(&folder).ok();
    speed / can
}

/// A build for tests is slow, so the network is too. Without the cure it was a fifth.
#[tokio::test(flavor = "multi_thread")]
async fn a_network_that_loses_packets_is_used_anyway() {
    let weather = Weather { rate: 80e6, delay: ms(8), loss: 0.01, queue: ms(100) };
    let used = use_of(&Home { name: "loses 1 %", weather, pauses: None, breaks: &[] }, 40_000_000).await;
    assert!(used > 0.6, "only {:.0} %", used * 100.0);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "measures the speed, for a release build"]
async fn how_much_of_a_network_files_use() {
    let only = std::env::var("HOME_NETWORK").unwrap_or_default();
    for home in homes().iter().filter(|home| home.name.contains(&only)) {
        use_of(home, 300_000_000).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "takes a minute, for a release build"]
async fn a_large_file_gets_through_when_the_network_breaks_off() {
    let weather = Weather { rate: 800e6, delay: ms(2), loss: 0.002, queue: ms(60) };
    let breaks = &[(4_000, 2_000), (12_000, 15_000), (34_000, 6_000), (44_000, 20_000)];
    use_of(&Home { name: "breaks off", weather, pauses: Some((ms(200), ms(30))), breaks }, 2_000_000_000).await;
}
