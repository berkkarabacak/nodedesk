//! Opens the way to the program with more rights, as NodeDesk does when a device connects, and moves the pointer a
//! little with it. The test of the setup file uses this.

#[cfg(windows)]
fn main() {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEINPUT};
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

    let pointer = || {
        let mut at = POINT::default();
        // SAFETY: fills in the place.
        unsafe { GetCursorPos(&mut at) }.expect("a pointer");
        at
    };
    let begun = std::time::Instant::now();
    let mut door = nodedesk_admin::Door::open().expect("the program with more rights");
    println!("Open after {:?}", begun.elapsed());
    let before = pointer();
    // Away from the edge that is nearer.
    let step = |at: i32| if at < 100 { 40 } else { -40 };
    let mi = MOUSEINPUT { dx: step(before.x), dy: step(before.y), dwFlags: MOUSEEVENTF_MOVE, ..Default::default() };
    assert!(door.send(&[INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }]).expect("an answer"));
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert_ne!(pointer(), before, "the pointer has moved");
    println!("The pointer moved from {before:?} to {:?}", pointer());
}

#[cfg(not(windows))]
fn main() {}
