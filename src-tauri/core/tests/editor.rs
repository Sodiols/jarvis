//! Changes values in a real window made for it, through the same path as in any program. Run on a desktop of its own:
//! `tests/desk.sh editor`, so the owner's screen, mouse and windows are never touched.
mod rig;
use jarvis_core::{desktop, screen};
use rig::*;
use serde_json::json;
use std::io::Write;

struct Editor {
    child: std::process::Child,
    pub window: desktop::Window,
    log: PathBuf,
}

impl Editor {
    fn open(rig: &Rig, options: &[(&str, &str)]) -> Editor {
        let exe = PathBuf::from(std::env::var("JARVIS_EDITOR").expect("run this through tests/desk.sh"));
        let title = format!("JARVIS test editor {}", NEXT.fetch_add(1, Ordering::SeqCst));
        let log = rig.dir.join(format!("{title}.log"));
        fs::write(&log, "").unwrap();
        let child = std::process::Command::new(exe).args(options.iter().map(|(k, v)| format!("{k}={v}"))).arg(format!("title={title}")).arg(format!("log={}", log.display())).stdin(std::process::Stdio::piped()).spawn().unwrap();
        let end = Instant::now() + Duration::from_secs(15);
        let window = loop {
            if let Some(w) = desktop::windows().into_iter().find(|w| w.title == title && w.pid == child.id()) { break w }
            assert!(Instant::now() < end, "the editor never came up");
            std::thread::sleep(Duration::from_millis(30));
        };
        std::thread::sleep(Duration::from_millis(250));
        Editor { child, window, log }
    }
    fn order(&mut self, what: &str) {
        writeln!(self.child.stdin.as_mut().unwrap(), "{what}").unwrap();
        let end = Instant::now() + Duration::from_secs(5);
        while !self.done().contains(&format!("ordered {what}")) { assert!(Instant::now() < end, "{:?}", self.done()); std::thread::sleep(Duration::from_millis(10)); }
    }
    /// Everything that really happened in the window.
    fn done(&self) -> Vec<String> {
        fs::read_to_string(&self.log).unwrap().lines().map(String::from).collect()
    }
    /// What the first control was set to, in order.
    fn first(&self) -> Vec<String> {
        self.done().into_iter().filter(|l| l.starts_with("a0=") || l.starts_with("a1=")).map(|l| l[3..].to_string()).collect()
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        let _ = (self.child.kill(), self.child.wait());
    }
}

fn said(t: &Task) -> String {
    t.result.clone().or(t.error.clone()).unwrap_or_default()
}

fn wait_until(what: &str, check: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(12);
    while !check() { assert!(Instant::now() < end, "never: {what}"); std::thread::sleep(Duration::from_millis(5)); }
}

#[test]
#[ignore = "opens windows: tests/desk.sh"]
fn a_correction_counts_from_the_original_on_a_slider() {
    corrected(&[("slider", "0", 30, true), ("slider", "700", 30, false)]);
}

#[test]
#[ignore = "opens windows: tests/desk.sh"]
fn a_correction_counts_from_the_original_in_a_number_box() {
    corrected(&[("number", "0", 41, true), ("number", "500", 30, false)]);
}

#[test]
#[ignore = "opens windows: tests/desk.sh"]
fn a_correction_counts_from_the_original_in_a_field() {
    corrected(&[("field", "0", 77, true), ("field", "600", 18, false)]);
}

/// The owner's example, from the question to the correction, slow and quick, with the correction before or after the first
/// change has arrived.
fn corrected(cases: &[(&str, &str, i32, bool)]) {
    for &(kind, delay, start, wait) in cases {
        let rig = Rig::new();
        let e = Editor::open(&rig, &[("kind", kind), ("delay", delay), ("contrast", &start.to_string()), ("top", if delay == "0" { "20" } else { "60" })]);
        let name = format!("{kind}, {delay} ms, from {start}, {}", if wait { "after the first change" } else { "during it" });
        let t = rig.ask("Where do I adjust the contrast on this clip?");
        assert_eq!((t.status, t.tool.as_deref()), (Status::Completed, Some("screen.point")), "{name}: {t:?}");
        assert!(e.first().is_empty(), "{name}: showing changed something");
        let first = rig.engine.submit("Lower it by ten.").unwrap().id;
        if wait {
            let t = rig.wait(first);
            assert_eq!((t.status, said(&t)), (Status::Completed, format!("Contrast is now {}.", start - 10)), "{name}: {t:?}");
        } else {
            // In the middle: the change is sent, and the window hasn't shown it yet.
            wait_until("the first change is on its way", || e.done().contains(&format!("asked {}", start - 10)));
        }
        let t = rig.ask("Actually, only five down from the original. Leave exposure alone.");
        assert_eq!((t.status, said(&t)), (Status::Completed, format!("Contrast is now {}.", start - 5)), "{name}: {t:?}");
        assert!(t.evidence.unwrap().contains("Left alone: Exposure 12"), "{name}");
        std::thread::sleep(Duration::from_millis(900));
        let landed = e.first();
        assert_eq!(landed.last(), Some(&format!("{}", start - 5)), "{name}: {landed:?}");
        assert!(landed.len() <= 2 && landed.iter().all(|v| *v == format!("{}", start - 10) || *v == format!("{}", start - 5)), "{name}: changed too often: {landed:?}");
        assert!(!e.done().iter().any(|l| l.starts_with("b0=")), "{name}: exposure was touched");
        println!("ok {name}: {landed:?}");
    }
}

#[test]
#[ignore = "opens windows: tests/desk.sh"]
fn a_correction_before_anything_was_sent_replaces_it() {
    let rig = Rig::new();
    let e = Editor::open(&rig, &[("kind", "slider")]);
    let first = rig.engine.submit("lower the contrast by ten").unwrap().id;
    let t = rig.ask("no wait, make it five");
    // "Make it five" names a value.
    assert_eq!((t.status, said(&t)), (Status::Completed, "Contrast is now 5.".into()), "{t:?}");
    wait_until("the first request has ended", || rig.engine.tasks().unwrap().iter().any(|t| t.id == first && t.status.finished()));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(e.first().last().map(String::as_str), Some("5"));
    let t = rig.ask("go back to the original");
    assert_eq!((t.status, said(&t)), (Status::Completed, "Contrast is now 30.".into()), "{t:?}");
}

/// The same words mean different things when the corrected request hadn't begun: then it counts from what is there now.
#[test]
#[ignore = "opens windows: tests/desk.sh"]
fn an_early_correction_does_not_reach_back_to_an_older_change() {
    let rig = Rig::new();
    let first = Editor::open(&rig, &[]);
    assert_eq!(said(&rig.ask("lower the contrast by ten")), "Contrast is now 20.");
    rig.engine.submit("lower the contrast by five").unwrap();
    let t = rig.ask("no, three down");
    assert_eq!((t.status, said(&t)), (Status::Completed, "Contrast is now 17.".into()), "{t:?}");
    drop(first);
    let e = Editor::open(&rig, &[("contrast", "60")]);
    rig.engine.submit("lower the contrast by ten").unwrap();
    let t = rig.ask("actually, only five down from the original");
    assert_eq!((t.status, said(&t)), (Status::Completed, "Contrast is now 55.".into()), "{t:?}");
    assert_eq!(e.first().last().map(String::as_str), Some("55"));
}

#[test]
#[ignore = "opens windows: tests/desk.sh"]
fn a_changed_clip_or_a_lost_control_pauses_instead_of_guessing() {
    let rig = Rig::new();
    let mut e = Editor::open(&rig, &[("kind", "number")]);
    let t = rig.ask("lower the contrast by ten");
    assert_eq!(t.status, Status::Completed, "{t:?}");
    e.order("clip 1");
    let t = rig.ask("actually, only five down from the original");
    assert!(t.status == Status::Blocked && said(&t).contains("Clip 1 to Clip 2") && t.recovery.as_deref().unwrap().contains("Contrast was 30"), "{t:?}");
    assert!(!e.done().iter().any(|l| l.starts_with("a1=")), "the other clip was touched");
    // Back on the clip it was about, the same words work.
    e.order("clip 0");
    let t = rig.ask("actually, only five down from the original");
    assert_eq!((t.status, said(&t)), (Status::Completed, "Contrast is now 25.".into()), "{t:?} {:?}", e.done());
    // Somebody else moved it.
    e.order("set 47");
    let t = rig.ask("no, only three down");
    assert!(t.status == Status::Blocked && said(&t).contains("47"), "{t:?}");
    // It says what it can read when it can't find what was asked for.
    let t = rig.ask("raise the sharpness by five");
    assert!(t.status == Status::Blocked && said(&t).contains("can't find \"sharpness\"") && t.recovery.as_deref().unwrap().contains("Exposure"), "{t:?}");
    let t = rig.ask("raise the contrast by ninety");
    assert!(t.status == Status::Unverified && said(&t).contains("I set Contrast to 137, but it says 100 instead of 47"), "{t:?}");
    e.order("off");
    let t = rig.ask("lower the contrast by one");
    assert!(t.status == Status::Failed && said(&t).contains("greyed out"), "{t:?}");
    assert_eq!(e.done().iter().filter(|l| l.starts_with("a0=")).count(), 3, "{:?}", e.done());
}

#[test]
#[ignore = "opens windows: tests/desk.sh"]
fn it_asks_which_one_and_takes_the_answer() {
    let rig = Rig::new();
    let e = Editor::open(&rig, &[("a", "Warmth"), ("b", "Tint"), ("contrast", "8")]);
    let t = rig.ask("lower it by 3");
    assert!(t.status == Status::Blocked && said(&t).starts_with("Which one") && t.recovery.as_deref().unwrap().contains("Warmth"), "{t:?}");
    // Something else in between isn't the answer, and leaves the question open to be asked again.
    assert_eq!(rig.ask("system status").tool.as_deref(), Some("system.status"));
    assert_eq!(rig.ask("lower it by 3").status, Status::Blocked);
    let t = rig.ask("the warmth");
    assert_eq!((t.status, said(&t)), (Status::Completed, "Warmth is now 5.".into()), "{t:?}");
    assert_eq!(e.first(), ["5"]);
}

#[test]
#[ignore = "opens windows: tests/desk.sh"]
fn a_size_is_corrected_in_the_same_draft() {
    let rig = Rig::new();
    let e = Editor::open(&rig, &[]);
    let t = rig.ask("Make this design 1080 by 1350.");
    assert_eq!((t.status, said(&t)), (Status::Completed, "Width is now 1080, and Height is now 1350.".into()), "{t:?}");
    let t = rig.ask("Actually, make it square at 1080.");
    assert_eq!((t.status, said(&t)), (Status::Completed, "Width is already 1080, and Height is now 1080.".into()), "{t:?}");
    let sizes: Vec<_> = e.done().into_iter().filter(|l| l.contains("idth=") || l.contains("eight=")).collect();
    assert_eq!(sizes, ["Width=1080", "Height=1350", "Height=1080"]);
    assert!(!e.done().contains(&"duplicate".to_string()));
}

#[test]
#[ignore = "opens windows: tests/desk.sh"]
fn a_job_fills_three_fields_exactly_and_resumes_with_the_missing_one() {
    let _alone = ONE_GOOGLE.lock().unwrap_or_else(|e| e.into_inner());
    let rig = Rig::new();
    let notes = rig.dir.join("notes");
    fs::create_dir_all(&notes).unwrap();
    fs::write(notes.join("videos.md"), "# Video titles\n1. How to trim a clip & keep the sound\n2. Colour in 5 minutes\n3. \u{09AC}\u{09BE}\u{0982}\u{09B2}\u{09BE} subtitles, step by step\n").unwrap();
    rig.configure(|c| { c.knowledge_folders = vec![notes.display().to_string()]; c.knowledge_to_google = true; });
    rig.engine.read_knowledge().unwrap();
    let e = Editor::open(&rig, &[]);
    let titles = ["How to trim a clip & keep the sound", "Colour in 5 minutes", "\u{09AC}\u{09BE}\u{0982}\u{09B2}\u{09BE} subtitles, step by step"];
    let fill = |which: &[usize]| calls(&[("change_value", json!({"changes": which.iter().map(|i| json!({"control": format!("Title {}", i + 1), "to": titles[*i]})).collect::<Vec<_>>()}))]);
    typed_google(vec![
        calls(&[("plan_steps", json!({"steps": ["Read the titles", "Fill the first two", "Fill the third"]})), ("look_in_documents", json!({"question": "video titles"})), ("step_done", json!({"number": 1, "seen": "three titles"}))]),
        fill(&[0, 1]), calls(&[("step_done", json!({"number": 2, "seen": "both fields read back"}))]),
        calls(&[("job_finished", json!({"summary": "All three titles are filled in.", "not_done": "the third title"}))]),
    ]);
    rig.engine.set_google_key(Some("pretend-key-000000000081")).unwrap();
    let t = rig.ask("start a job to put the three video titles from my notes into the three title fields");
    assert!(t.status == Status::Partial && said(&t).starts_with("2 of 3 steps are done.") && !said(&t).contains("All three titles are filled"), "{t:?}");
    let asked = typed_google(vec![fill(&[0, 1, 2]), calls(&[("step_done", json!({"number": 3, "seen": "all three read back"})), ("job_finished", json!({"summary": "The three titles are in."}))])]);
    rig.ask("continue the job");
    wait_until("the job is finished", || rig.engine.tasks().unwrap().into_iter().find(|t| t.tool.as_deref() == Some("job.run")).is_some_and(|t| t.status == Status::Completed));
    assert!(asked.lock().unwrap()[0].1.to_string().contains("[done: both fields read back]"));
    rig.engine.set_google_key(None).unwrap();
    // Each field was written once, exactly, although the last request named all three again.
    let written: Vec<_> = e.done().into_iter().filter(|l| l.starts_with("Title")).collect();
    assert_eq!(written, (0..3).map(|i| format!("Title {}={}", i + 1, titles[i])).collect::<Vec<_>>());
}

#[test]
#[ignore = "opens windows: tests/desk.sh"]
fn a_stop_ends_it_for_good() {
    let rig = Rig::new();
    let e = Editor::open(&rig, &[("delay", "900")]);
    let first = rig.engine.submit("set the contrast to 10 and the exposure to 40").unwrap().id;
    wait_until("the first value is on its way", || e.done().contains(&"asked 10".to_string()));
    let began = Instant::now();
    let t = rig.engine.submit("stop").unwrap();
    let took = began.elapsed();
    assert_eq!((t.status, t.result.as_deref()), (Status::Completed, Some("Stopped.")));
    assert!(took < Duration::from_millis(250), "{took:?}");
    let t = rig.wait(first);
    assert!(t.status == Status::Cancelled && t.recovery.as_deref().is_some_and(|r| r.contains("may have happened")), "{t:?}");
    std::thread::sleep(Duration::from_millis(1500));
    assert!(!e.done().iter().any(|l| l.starts_with("b0=")), "something was sent after the stop: {:?}", e.done());
    // Nothing is left that "continue" could bring back.
    assert_ne!(rig.engine.submit("continue").unwrap().tool.as_deref(), Some("input.set"));
    println!("stopped in {took:?}");
}

#[test]
#[ignore = "opens windows: tests/desk.sh"]
fn a_pause_keeps_its_place() {
    let rig = Rig::new();
    let e = Editor::open(&rig, &[("delay", "600")]);
    let first = rig.engine.submit("set the contrast to 10 and the exposure to 40").unwrap().id;
    wait_until("the first value is on its way", || e.done().contains(&"asked 10".to_string()));
    assert!(rig.ask("hold on").result.unwrap().contains("Waiting"));
    // An unrelated question in between changes nothing about it.
    assert_eq!(rig.ask("system status").status, Status::Completed);
    std::thread::sleep(Duration::from_millis(900));
    assert!(!e.done().iter().any(|l| l.starts_with("b0=")), "a paused request went on");
    rig.engine.submit("continue").unwrap();
    let t = rig.wait(first);
    assert_eq!((t.status, said(&t)), (Status::Completed, "Contrast is now 10, and Exposure is now 40.".into()), "{t:?}");
}

#[test]
#[ignore = "opens windows: tests/desk.sh"]
fn a_slider_knows_its_limits() {
    let rig = Rig::new();
    let e = Editor::open(&rig, &[("low", "0")]);
    let t = rig.ask("raise the contrast by ninety");
    assert!(t.status == Status::Blocked && said(&t).contains("only goes from 0 to 100") && said(&t).contains("still 30") && e.first().is_empty(), "{t:?}");
}

/// Spoken and typed words change the same thing, by the same rules, in either order.
#[test]
#[ignore = "opens windows: tests/desk.sh"]
fn a_spoken_change_is_corrected_by_typing_and_the_other_way_round() {
    let _alone = ONE_GOOGLE.lock().unwrap_or_else(|e| e.into_inner());
    let rig = Rig::new();
    let e = Editor::open(&rig, &[("kind", "number"), ("delay", "300")]);
    let (mut google, seen) = talk(&rig);
    let call = |id: &str, by: i32| json!({"toolCall": {"functionCalls": [{"id": id, "name": "change_value", "args": {"changes": [{"control": "Contrast", "by": by}]}}]}});
    tell(&mut google, json!({"serverContent": {"inputTranscription": {"text": "Lower the contrast by ten."}}}));
    // Asked for twice, because the first answer got lost. It must not become twenty.
    tell(&mut google, call("a", -10));
    tell(&mut google, call("b", -10));
    assert!(result(&next(&mut google)).starts_with("Done. Contrast is now 20."));
    assert!(result(&next(&mut google)).starts_with("Done. Contrast is now 20."));
    tell(&mut google, json!({"serverContent": {"outputTranscription": {"text": "Contrast is now 20."}, "turnComplete": true}}));
    let t = rig.ask("Actually, only five down from the original. Leave exposure alone.");
    assert_eq!((t.status, said(&t)), (Status::Completed, "Contrast is now 25.".into()), "{t:?}");
    let told = next(&mut google);
    assert!(told["clientContent"]["turnComplete"] == false && told.to_string().contains("Contrast is now 25"), "{told}");
    // The other way round: typed first, corrected aloud. He acts on the words themselves; Google's own call comes later.
    let t = rig.ask("raise the exposure by 8");
    assert_eq!((t.status, said(&t)), (Status::Completed, "Exposure is now 20.".into()), "{t:?}");
    next(&mut google);
    for part in ["No, ", "only two ", "up."] {
        tell(&mut google, json!({"serverContent": {"inputTranscription": {"text": part}}}));
        std::thread::sleep(Duration::from_millis(80));
    }
    wait_until("the spoken correction is carried out", || e.done().contains(&"b0=14".to_string()));
    tell(&mut google, json!({"toolCall": {"functionCalls": [{"id": "c", "name": "change_value", "args": {"changes": [{"control": "Exposure", "by": 2}], "corrects": true}}]}}));
    assert!(result(&next(&mut google)).contains("Exposure is now 14"));
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(e.first(), ["20", "25"]);
    assert_eq!(e.done().into_iter().filter(|l| l.starts_with("b0=")).collect::<Vec<_>>(), ["b0=20", "b0=14"]);
    assert!(seen.try_iter().any(|s| s == "Lower the contrast by ten. | Contrast is now 20."));
    rig.engine.hang_up();
    rig.engine.set_google_key(None).unwrap();
}

#[test]
#[ignore = "opens windows: tests/desk.sh"]
fn asking_where_never_changes_anything_even_if_google_tries() {
    let _alone = ONE_GOOGLE.lock().unwrap_or_else(|e| e.into_inner());
    let rig = Rig::new();
    let e = Editor::open(&rig, &[]);
    let (mut google, _seen) = talk(&rig);
    tell(&mut google, json!({"serverContent": {"inputTranscription": {"text": "Show me where I lower the contrast."}}}));
    tell(&mut google, json!({"toolCall": {"functionCalls": [{"id": "a", "name": "change_value", "args": {"changes": [{"control": "Contrast", "by": -10}]}}]}}));
    assert!(result(&next(&mut google)).contains("asked to be shown"));
    tell(&mut google, json!({"toolCall": {"functionCalls": [{"id": "b", "name": "press_button", "args": {"name": "Apply"}}]}}));
    assert!(result(&next(&mut google)).contains("asked to be shown"));
    tell(&mut google, json!({"toolCall": {"functionCalls": [{"id": "c", "name": "point_at", "args": {"what": "contrast"}}]}}));
    let shown = result(&next(&mut google));
    assert!(shown.starts_with("Done."), "{shown}");
    assert_eq!(e.done(), ["ready"]);
    rig.engine.hang_up();
    rig.engine.set_google_key(None).unwrap();
}

#[test]
#[ignore = "opens windows: tests/desk.sh"]
fn a_highlight_finds_its_control_again() {
    let rig = Rig::new();
    let mut e = Editor::open(&rig, &[]);
    let place = |t: &Task| t.data.as_ref().unwrap()["found"][0]["x"].as_i64().unwrap();
    let before = rig.ask("show me where the contrast is");
    e.order("shift 60");
    let after = rig.ask("where do I change the contrast?");
    assert!(place(&after) > place(&before) + 40, "{before:?} {after:?}");
    assert_eq!(rig.ask("remove the highlights").result.as_deref(), Some("The highlights are gone."));
    assert!(e.first().is_empty());
    let _ = screen::controls(&e.window);
}

/// A button that ignores the first press: no false success, no second press without looking, and success once it is seen.
#[test]
#[ignore = "opens windows: tests/desk.sh"]
fn an_ignored_press_is_noticed_and_not_blindly_repeated() {
    let _alone = ONE_GOOGLE.lock().unwrap_or_else(|e| e.into_inner());
    let rig = Rig::new();
    rig.configure(|c| c.screen_to_google = true);
    let e = Editor::open(&rig, &[("ignore", "1")]);
    let press = || calls(&[("press_button", json!({"name": "Apply", "expect": "Changes applied"}))]);
    let asked = typed_google(vec![press(), press(), calls(&[("point_at", json!({"what": "Apply"}))]), press(), says(json!([{"text": "The changes are applied."}]))]);
    rig.engine.set_google_key(Some("pretend-key-000000000086")).unwrap();
    let t = rig.ask("get the changes in this little window applied");
    let told = |i: usize| asked.lock().unwrap()[i].1["contents"].as_array().unwrap().last().unwrap().to_string();
    assert!(told(1).contains("Not confirmed. I pressed Apply, but \\\"Changes applied\\\" didn't appear."), "{}", told(1));
    assert!(told(2).contains("You already tried exactly this"), "{}", told(2));
    assert!(told(4).contains("Done. I pressed Apply, and"), "{}", told(4));
    assert_eq!(e.done().iter().filter(|l| *l == "apply").count(), 2);
    assert_eq!((t.status, t.result.as_deref()), (Status::Completed, Some("The changes are applied.")), "{t:?}");
    rig.engine.set_google_key(None).unwrap();
}

/// The same when he only claims it: the button never worked, and Google says it did.
#[test]
#[ignore = "opens windows: tests/desk.sh"]
fn a_press_that_never_worked_is_never_called_done() {
    let _alone = ONE_GOOGLE.lock().unwrap_or_else(|e| e.into_inner());
    let rig = Rig::new();
    let mut e = Editor::open(&rig, &[("ignore", "9")]);
    typed_google(vec![calls(&[("press_button", json!({"name": "Apply", "expect": "Changes applied"}))]), says(json!([{"text": "Done! Your changes are applied."}]))]);
    rig.engine.set_google_key(Some("pretend-key-000000000087")).unwrap();
    let t = rig.ask("get the changes in this little window applied");
    assert!(t.status == Status::Unverified && said(&t).starts_with("I pressed Apply, but") && !said(&t).contains("Done!"), "{t:?}");
    rig.engine.set_google_key(None).unwrap();
    // Without a word about what should happen, a press alone is never "done".
    let t = rig.ask("click duplicate");
    assert!(t.status == Status::Unverified && said(&t) == "I pressed Duplicate, but I can't confirm the result.", "{t:?}");
    assert_eq!(e.done().iter().filter(|l| *l == "duplicate").count(), 1);
    // A box says itself whether it is ticked.
    let t = rig.ask("tick loop playback");
    assert_eq!((t.status, said(&t)), (Status::Completed, "Loop playback is on now.".into()), "{t:?}");
    // A value that doesn't take is reported as it is.
    let _stubborn = Editor::open(&rig, &[("ignore", "99"), ("contrast", "30"), ("low", "0")]);
    let _ = e.child.kill();
    let t = rig.ask("lower the contrast by ten");
    assert!(t.status == Status::Unverified && said(&t).starts_with("I set Contrast to 20, but it still says 30."), "{t:?}");
}

/// Many corrections at random moments, with random values and delays. Prints how long things take, and counts every value
/// that landed twice, landed wrongly, or was reported without being so.
fn stress(kind: &str, seed: u64) {
    let mut r = seed;
    let mut random = |n: u64| { r ^= r << 13; r ^= r >> 7; r ^= r << 17; r % n };
    let rig = Rig::new();
    let (mut accepted, mut first, mut total, mut corrected, mut stopped) = (vec![], vec![], vec![], vec![], vec![]);
    let (mut doubled, mut lies, mut late, mut right) = (0, 0, 0, 0);
    let rounds = 10;
    for round in 0..rounds {
        let (start, less, only, delay) = (20 + random(60) as i32, 6 + random(9) as i32, 1 + random(5) as i32, [0, 0, 150, 400][random(4) as usize]);
        let e = Editor::open(&rig, &[("kind", kind), ("contrast", &start.to_string()), ("delay", &delay.to_string()), ("low", "0"), ("left", &(10 + random(60)).to_string())]);
        let began = Instant::now();
        let id = rig.engine.submit(&format!("bring the contrast down by {less}")).unwrap().id;
        accepted.push(began.elapsed());
        let sent = format!("asked {}", start - less);
        let wait = random(3);
        if wait > 0 {
            while !e.done().contains(&sent) { assert!(began.elapsed() < Duration::from_secs(10)); std::thread::sleep(Duration::from_millis(2)); }
            first.push(began.elapsed());
        }
        if wait == 2 { rig.wait(id); total.push(began.elapsed()); } else { std::thread::sleep(Duration::from_millis(random(120))); }
        let began = Instant::now();
        let t = rig.ask(&format!("actually, only {only} down from the original"));
        corrected.push(began.elapsed());
        std::thread::sleep(Duration::from_millis(delay + 250));
        let (landed, want) = (e.first(), (start - only).to_string());
        let ok = landed.last() == Some(&want);
        right += usize::from(ok && t.status == Status::Completed);
        if !(ok && t.status == Status::Completed) { println!("MISS start {start} less {less} only {only} delay {delay} wait {wait}: {:?} {} / {:?} landed {landed:?} log {:?}", t.status, said(&t), t.recovery, e.done()); }
        lies += usize::from(t.status == Status::Completed && !ok);
        doubled += usize::from(landed.len() > 2 || landed.iter().any(|v| *v != want && *v != (start - less).to_string()));
        // And a stop in the middle of a change.
        let id = rig.engine.submit("set the contrast to 11 and the exposure to 90").unwrap().id;
        std::thread::sleep(Duration::from_millis(random(500)));
        let began = Instant::now();
        rig.engine.stop_now();
        stopped.push(began.elapsed());
        let at = e.done().iter().filter(|l| l.starts_with("asked")).count();
        let t = rig.engine.tasks().unwrap().into_iter().find(|t| t.id == id).unwrap();
        if !t.status.finished() { rig.wait(id); }
        std::thread::sleep(Duration::from_millis(delay + 150));
        late += e.done().iter().filter(|l| l.starts_with("asked")).count() - at;
        let _ = round;
    }
    let show = |name: &str, all: &mut Vec<Duration>| { all.sort(); if !all.is_empty() { println!("ms {} {kind}, {name}: median {}, slowest {}, n={}", all[all.len() / 2].as_millis(), all[all.len() / 2].as_millis(), all[all.len() - 1].as_millis(), all.len()); } };
    for (name, all) in [("accepted", &mut accepted), ("first change sent", &mut first), ("change verified", &mut total), ("correction verified", &mut corrected), ("stop returns", &mut stopped)] { show(name, all); }
    println!("ok {kind}: {right} of {rounds} right, {doubled} doubled, {lies} false successes, {late} sent after a stop");
    assert_eq!((right, doubled, lies, late), (rounds, 0, 0, 0));
}

#[test]
#[ignore = "opens windows: tests/desk.sh"]
fn stress_slider() { stress("slider", 88172645463325252); }
#[test]
#[ignore = "opens windows: tests/desk.sh"]
fn stress_number() { stress("number", 1181783497276652981); }
#[test]
#[ignore = "opens windows: tests/desk.sh"]
fn stress_field() { stress("field", 2862933555777941757); }
