//! A PC that only opens its door, to watch how a browser comes in: `cargo run --example browser_door`.

use nodedesk_link::{Link, Net};
use std::time::{Duration, Instant};

#[tokio::main]
async fn main() {
    let begun = Instant::now();
    let say = move |what: &str| println!("PC {:.1} {what}", begun.elapsed().as_secs_f64());
    let pc = Link::open(&nodedesk_link::new_key(), Net::Public).await.unwrap();
    while !pc.has_internet() {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    println!("id {}", pc.id());
    say("online");
    while let Some(arrival) = pc.accept().await {
        say("somebody is at the door");
        tokio::spawn(async move {
            let Some(knock) = arrival.knock().await else { return say("no key") };
            say("key known");
            let Ok((_session, _out, mut inn)) = knock.welcome().await else { return say("gone") };
            while inn.next().await.is_ok() {
                say("heard something");
            }
            say("ended");
        });
    }
}
