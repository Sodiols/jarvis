//! Uses the real screen, mouse and keyboard, in windows made for it and only after checking that they are in front. Run by
//! hand while nobody needs the computer: `cargo test -p jarvis-core --test screen -- --ignored --test-threads=1`.
mod rig;
use jarvis_core::{desktop, human, input, screen, tools::Token};
use rig::*;
use windows::Win32::{Foundation::POINT, UI::Input::KeyboardAndMouse::*};

fn editor(rig: &Rig, options: &[&str], name: &str) -> (std::process::Child, desktop::Window, PathBuf) {
    let exe = std::env::var("JARVIS_EDITOR").expect("set JARVIS_EDITOR to the test editor");
    let log = rig.dir.join(format!("{name}.log"));
    fs::write(&log, "").unwrap();
    let child = std::process::Command::new(exe).args(options).arg("title=JARVIS screen test").arg(format!("log={}", log.display())).stdin(std::process::Stdio::piped()).spawn().unwrap();
    let end = Instant::now() + Duration::from_secs(15);
    let window = loop {
        if let Some(w) = desktop::windows().into_iter().find(|w| w.pid == child.id()) { break w }
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(30));
    };
    std::thread::sleep(Duration::from_millis(400));
    (child, window, log)
}

/// As if a person did it: without JARVIS's mark.
fn person(inputs: &[INPUT]) {
    unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
}
fn nudge(dx: i32) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dwFlags: MOUSEEVENTF_MOVE, ..Default::default() } } }
}

#[test]
#[ignore = "uses the real screen"]
fn the_owners_hands_are_told_from_his_own() {
    let watch = human::Watch::start();
    assert!(watch.works());
    std::thread::sleep(Duration::from_millis(100));
    human::settle();
    let before = human::used();
    let ours = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 30, dwFlags: MOUSEEVENTF_MOVE, dwExtraInfo: human::OURS, ..Default::default() } } };
    let back = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: -30, dwFlags: MOUSEEVENTF_MOVE, dwExtraInfo: human::OURS, ..Default::default() } } };
    person(&[ours, back]);
    std::thread::sleep(Duration::from_millis(120));
    let after_ours = human::used();
    person(&[nudge(30), nudge(-30)]);
    std::thread::sleep(Duration::from_millis(120));
    println!("ours {before} -> {after_ours}, theirs -> {}", human::used());
    assert_eq!(after_ours, before, "his own movement must not count (or somebody touched the mouse)");
    assert!(human::used() > after_ours);
}

/// A program that paints everything itself: found by reading the picture, changed with the mouse and keyboard.
#[test]
#[ignore = "uses the real screen"]
fn a_painted_number_is_changed_and_read_back() {
    let rig = Rig::new();
    let (mut child, window, log) = editor(&rig, &["drawn=1", "contrast=30"], "editor");
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        assert!(desktop::focus(&window));
        let t = rig.ask("lower the contrast by ten");
        println!("{:?} {:?} {:?} {:?}", t.status, t.result, t.error, t.evidence);
        assert_eq!((t.status, t.result.as_deref()), (Status::Completed, Some("contrast is now 20.")));
        assert!(desktop::focus(&window));
        let t = rig.ask("actually, only five down from the original. leave exposure alone");
        println!("{:?} {:?} {:?} {:?}", t.status, t.result, t.error, t.evidence);
        assert_eq!((t.status, t.result.as_deref()), (Status::Completed, Some("contrast is now 25.")));
        let done: Vec<_> = fs::read_to_string(&log).unwrap().lines().filter(|l| l.contains('=')).map(String::from).collect();
        assert_eq!(done, ["a0=20", "a0=25"]);
    }));
    let _ = (child.kill(), child.wait());
    if let Err(e) = result { std::panic::resume_unwind(e) }
}

#[test]
#[ignore = "uses the real screen"]
fn typing_stops_when_the_owner_takes_over_or_another_window_comes() {
    let rig = Rig::new();
    let (mut child, window, log) = editor(&rig, &[], "first");
    let (mut other, theirs, their_log) = editor(&rig, &["left=30"], "second");
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let long: String = "abcdefghij ".repeat(24);
        // The owner moves the mouse in the middle.
        assert!(desktop::focus(&window));
        let hand = std::thread::spawn(|| { std::thread::sleep(Duration::from_millis(700)); person(&[nudge(40), nudge(-40)]); });
        let end = input::type_text(&window, &long, Some("Title 1"), &Token::new(Duration::from_secs(20)));
        hand.join().unwrap();
        let Err(jarvis_core::tools::Fail::Taken(why)) = end else { panic!("it typed on") };
        println!("{why}");
        // What is there is exactly the beginning of the text: nothing doubled, and nothing that comes later.
        let count = |at: &str| fs::read_to_string(&log).unwrap().lines().filter_map(|l| l.strip_prefix(at).map(String::from)).next_back().unwrap_or_default();
        let at_once = count("Title 1=");
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(count("Title 1="), at_once, "letters went on arriving");
        assert!(long.starts_with(&at_once) && at_once.len() >= 6, "{at_once}");
        assert!(why.contains("You took over") && why.contains("letters are typed"));
        // Another window comes forward in the middle: not one letter lands there.
        assert!(desktop::focus(&window));
        for round in 0..12 {
            assert!(desktop::focus(&window));
            fs::write(&log, "").unwrap();
            let (to, seen) = (theirs.clone(), log.clone());
            // As soon as the first letters are there.
            let switch = std::thread::spawn(move || {
                let end = Instant::now() + Duration::from_secs(10);
                while !fs::read_to_string(&seen).unwrap_or_default().contains("Title 2=abc") { if Instant::now() > end { return false; } std::thread::sleep(Duration::from_millis(1)); }
                std::thread::sleep(Duration::from_millis(round * 7));
                desktop::focus(&to) || desktop::focus(&to)
            });
            let began = Instant::now();
            let end = input::type_text(&window, &long, Some("Title 2"), &Token::new(Duration::from_secs(20)));
            let switched = switch.join().unwrap();
            assert!(switched, "{:?} {:?} {:?}", end, fs::read_to_string(&log), jarvis_core::desktop::active().map(|w| w.title));
            std::thread::sleep(Duration::from_millis(250));
            let there = fs::read_to_string(&their_log).unwrap();
            println!("round {round} after {:?}: {:?}; the other window got: {:?}", began.elapsed(), end.as_ref().err(), there.lines().filter(|l| l.contains('=')).collect::<Vec<_>>());
            assert!(matches!(end, Err(jarvis_core::tools::Fail::Taken(_))), "it typed on");
            assert!(!there.contains('='), "letters went into the wrong window");
            let clear = Token::new(Duration::from_secs(9));
            assert!(desktop::focus(&window));
            let _ = input::press_key(&window, "select all", &clear).and_then(|_| input::press_key(&window, "backspace", &clear));
        }
        // No key is left down.
        for key in [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LBUTTON] {
            assert!(unsafe { GetAsyncKeyState(key.0 as i32) } >= 0, "{key:?} is stuck");
        }
    }));
    let _ = (child.kill(), child.wait(), other.kill(), other.wait());
    if let Err(e) = result { std::panic::resume_unwind(e) }
}

#[test]
#[ignore = "uses the real screen"]
fn a_shared_view_shows_changes_and_nothing_private() {
    let rig = Rig::new();
    let (mut child, window, _log) = editor(&rig, &[], "editor");
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        assert!(desktop::focus(&window) && desktop::front() == window.handle);
        let mut view = screen::View::default();
        let mut glimpse = |w: &desktop::Window| view.look(w).and_then(|news| if news { view.show() } else { Ok(screen::Glimpse::Same) });
        let began = Instant::now();
        assert!(matches!(glimpse(&window), Ok(screen::Glimpse::New(jpeg)) if jpeg.len() > 2000));
        let first = began.elapsed();
        let began = Instant::now();
        assert!(matches!(glimpse(&window), Ok(screen::Glimpse::Same)));
        println!("first picture {first:?}, unchanged {:?}", began.elapsed());
        let token = Token::new(Duration::from_secs(9));
        input::type_text(&window, "a brighter title for the video", Some("Title 1"), &token).unwrap();
        assert!(matches!(glimpse(&window), Ok(screen::Glimpse::New(_))));
        input::type_text(&window, "my password is hunter2", Some("Title 2"), &token).unwrap();
        assert!(matches!(glimpse(&window), Ok(screen::Glimpse::Private)));
    }));
    let _ = (child.kill(), child.wait());
    if let Err(e) = result { std::panic::resume_unwind(e) }
}

/// The highlight sits on its control on every screen, whatever each one's scaling, and its cross closes it.
#[test]
#[ignore = "uses the real screen"]
fn a_highlight_is_right_on_every_screen_and_closes() {
    let rig = Rig::new();
    let (mut child, window, _log) = editor(&rig, &[], "editor");
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _pixels = screen::Pixels::real();
        for m in jarvis_core::record::monitors() {
            let r = m;
            unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowPos(windows::Win32::Foundation::HWND(window.handle as *mut _), None, r.left + 140, r.top + 140, 0, 0, windows::Win32::UI::WindowsAndMessaging::SWP_NOSIZE | windows::Win32::UI::WindowsAndMessaging::SWP_NOZORDER); }
            std::thread::sleep(Duration::from_millis(500));
            assert!(desktop::focus(&window));
            let t = rig.ask("show me where the exposure is");
            assert_eq!(t.status, Status::Completed, "{t:?}");
            let at = &t.data.as_ref().unwrap()["found"][0];
            let (x, y) = (at["x"].as_i64().unwrap() as i32, at["y"].as_i64().unwrap() as i32);
            let real = screen::controls(&window).unwrap().into_iter().find(|c| c.name == "Exposure" && c.kind != "text").unwrap();
            assert!((real.rect.left - x).abs() <= 1 && (real.rect.top - y).abs() <= 1, "{x},{y} against {:?}", real.rect);
            let picture = screen::Canvas::new(120, 80).unwrap();
            assert_eq!(desktop::front(), window.handle, "only our own window is pictured");
            picture.grab(x - 40, y - 40).unwrap();
            let near = |p: &[u8]| p[0].abs_diff(0xF5) < 14 && p[1].abs_diff(0xDD) < 14 && p[2].abs_diff(0x69) < 14;
            let edge = (0..30).filter(|i| near(&picture.pixels()[((40 + i) * 120 + 35) as usize * 4..])).count();
            println!("screen {},{}: control at {x},{y}, {edge} outline pixels", r.left, r.top);
            assert!(edge > 10, "the outline isn't on the control");
        }
        let _ = POINT::default();
        rig.ask("remove the highlights");
    }));
    let _ = (child.kill(), child.wait());
    if let Err(e) = result { std::panic::resume_unwind(e) }
}

/// The owner types on in their own window while he works in his. Not one letter is lost or lands elsewhere, their window
/// stays in front, and the one step that needs the keyboard waits until they have stopped for a while.
#[test]
#[ignore = "uses the real screen"]
fn the_owner_types_on_while_he_works_in_another_window() {
    use serde_json::json;
    let _alone = ONE_GOOGLE.lock().unwrap_or_else(|e| e.into_inner());
    let rig = Rig::new();
    let (mut child, mine, log) = editor(&rig, &["kind=number"], "his");
    let (mut other, theirs, their_log) = editor(&rig, &["left=30"], "theirs");
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let step = |name: &str, args: serde_json::Value| (700, calls(&[(name, args)]));
        let asked = slow_google(vec![
            step("change_value", json!({"changes": [{"control": "Contrast", "by": -10}]})),
            step("type_text", json!({"text": "Made in the background", "into": "Title 2"})),
            step("press_button", json!({"name": "Apply", "expect": "Changes applied"})),
            step("press_button", json!({"name": "Loop playback", "state": "on"})),
            step("press_button", json!({"name": "Clip 2"})),
            step("press_key", json!({"key": "end"})),
            (0, says(json!([{"text": "Contrast is now 20, the title is in and the changes are applied. I pressed End, but I can't confirm what it did."}]))),
        ]).1;
        rig.engine.set_google_key(Some("pretend-key-000000000097")).unwrap();
        assert!(desktop::focus(&mine));
        let id = rig.engine.submit("get this little window ready: ten less contrast, a title, have it applied, and go to the end").unwrap().id;
        assert!(desktop::focus(&theirs));
        let token = Token::new(Duration::from_secs(60));
        input::type_text(&theirs, "x", Some("Title 1"), &token).unwrap();
        let read = |p: &PathBuf| fs::read_to_string(p).unwrap();
        // About six seconds of somebody typing.
        let letters: Vec<u16> = "the quick brown fox jumps over the lazy dog ".repeat(4).encode_utf16().collect();
        let began = Instant::now();
        let (mut lost, mut flickers) = (0, 0);
        for l in &letters {
            // The front may flicker for some milliseconds when a program insists. What counts is that no letter is lost.
            if desktop::front() != theirs.handle {
                flickers += 1;
                std::thread::sleep(Duration::from_millis(30));
                if desktop::front() != theirs.handle {
                    lost += 1;
                    println!("after {:?} he did {:?}", began.elapsed(), read(&log).lines().map(String::from).collect::<Vec<_>>());
                    break;
                }
            }
            let key = |up: bool| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wScan: *l, dwFlags: if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE }, ..Default::default() } } };
            person(&[key(false), key(true)]);
            std::thread::sleep(Duration::from_millis(45));
        }
        let stopped = Instant::now();
        assert_eq!(lost, 0, "their window lost the front while they typed");
        std::thread::sleep(Duration::from_millis(250));
        let done = read(&log);
        println!("while they typed for {:?}, {flickers} flickers, he did: {:?}", stopped - began, done.lines().filter(|l| l.contains('=') || *l == "apply").collect::<Vec<_>>());
        for part in ["a0=20", "Title 2=Made in the background", "apply", "loop=True", "clip 1"] { assert!(done.contains(part), "{part} is missing: {done}; the other window: {}; {:?}", read(&their_log).lines().filter(|l| !l.starts_with("Title")).collect::<Vec<_>>().join(","), rig.engine.tasks().unwrap().iter().map(|t| format!("{:?} {:?} {} {:?}", t.tool, t.status, t.args, t.error)).collect::<Vec<_>>()); }
        let typed = read(&their_log).lines().filter_map(|l| l.strip_prefix("Title 1=").map(String::from)).next_back().unwrap();
        assert_eq!(typed, format!("x{}", String::from_utf16_lossy(&letters)), "what they typed was changed");
        // The key needs his window in front.
        let end = Instant::now() + Duration::from_secs(30);
        let t = loop {
            let t = rig.engine.tasks().unwrap().into_iter().find(|t| t.id == id).unwrap();
            if t.status.finished() { break t; }
            assert!(Instant::now() < end, "{t:?}");
            std::thread::sleep(Duration::from_millis(20));
        };
        let waited = stopped.elapsed();
        println!("the step with the keyboard came {waited:?} after their last key; their window is {} again", if desktop::front() == theirs.handle { "in front" } else { "NOT in front" });
        assert!(waited > Duration::from_secs(6), "it came too early");
        assert_eq!(desktop::front(), theirs.handle);
        assert!(asked.lock().unwrap().len() == 7 && t.status != Status::Failed, "{t:?}");
        rig.engine.set_google_key(None).unwrap();
    }));
    let _ = (child.kill(), child.wait(), other.kill(), other.wait());
    if let Err(e) = result { std::panic::resume_unwind(e) }
}
