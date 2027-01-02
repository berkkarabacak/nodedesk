//! Gives the virtual screen of this PC the shape of a phone, as a visit from one does, and prints how long that takes.
//! The guard must be on, and no real screen may be lit. Nobody should be working at this PC meanwhile.

#[cfg(windows)]
fn main() {
    use nodedesk_host::desk::{only_waits, Desk, ThisPc, Wish};
    use std::time::{Duration, Instant};

    if only_waits() {
        return;
    }
    let folder = std::env::temp_dir().join("nodedesk-shape-trial");
    std::fs::create_dir_all(&folder).expect("a folder");
    let begun = Instant::now();
    let desk = ThisPc::new(&folder, std::env::temp_dir, || false, |_, _| {}).with_light(move |line| println!("  {:?}  {line}", begun.elapsed()));
    desk.light();
    let display = desk.displays().first().expect("a screen").id;
    println!("{:?}, unseen: {}", desk.displays(), desk.unseen(display));
    if !desk.unseen(display) {
        return;
    }
    let wish = |room, dots| Wish { who: "trial".into(), room, dots, size: None, scale: None };
    let mut fit = None;
    for (name, room, dots) in [("lying", (2712, 1220), 446), ("upright", (1220, 2712), 446), ("lying", (2712, 1220), 446), ("foldable", (2184, 1968), 367)] {
        let wish = wish(room, dots);
        let begun = Instant::now();
        desk.learn(display, &wish);
        let learned = begun.elapsed();
        let shape = match &fit {
            None => desk.fit(display, &wish).map(|(new, shape)| {
                fit = Some(new);
                shape
            }),
            Some(fit) => fit.change(&wish),
        };
        println!("{name}: learned in {learned:?}, {:?}", shape.map(|s| (s.size, s.scale, s.scales)));
        println!("  after {:?}: {:?}", begun.elapsed(), desk.displays());
        for turn in 0..2 {
            let opened = Instant::now();
            match desk.screen(display, (2712, 2712), 60, 16_000_000) {
                Ok(mut screen) => {
                    while screen.next(Duration::from_millis(100)).is_ok_and(|picture| picture.is_none()) {}
                    println!("  first picture {:?} later ({}): {}", opened.elapsed(), screen.steps(), screen.describe());
                }
                Err(error) => println!("  no picture {turn}: {error:?}"),
            }
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    if let Some(fit) = fit {
        fit.end();
    }
    std::thread::sleep(Duration::from_secs(3));
    println!("{:?}", desk.displays());
}

#[cfg(not(windows))]
fn main() {}
