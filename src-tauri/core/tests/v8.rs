//! V8: results the owner can trust, and one session for voice, typing and jobs.
mod rig;
use rig::*;
use serde_json::json;

/// Gives the pretend Google a script, asks, and returns the finished request.
fn with_google(rig: &Rig, script: Vec<(u16, String)>, ask: &str) -> (Task, Arc<Mutex<Vec<(String, serde_json::Value)>>>) {
    let asked = typed_google(script);
    rig.engine.set_google_key(Some("pretend-key-000000000080")).unwrap();
    let t = rig.ask(ask);
    rig.engine.set_google_key(None).unwrap();
    (t, asked)
}

#[test]
fn an_empty_answer_or_a_lost_connection_never_repeats_what_was_done() {
    let _alone = ONE_GOOGLE.lock().unwrap_or_else(|e| e.into_inner());
    jarvis_core::google::PATIENCE.store(20, Ordering::SeqCst);
    let add = || calls(&[("add_task", json!({"task": "buy flour"}))]);
    // What Google does right after the task was added.
    for (name, after) in [("empty", says(json!([{"text": " "}]))), ("nothing", (200, String::new())), ("busy", (503, "busy".into())), ("allowance", (429, "per day".into())), ("garbled", (400, "what".into()))] {
        let rig = Rig::new();
        let (t, asked) = with_google(&rig, vec![add(), after, add(), says(json!([{"text": "Added."}]))], "put flour on whatever list you keep");
        assert_eq!(rig.engine.todos().unwrap().len(), 1, "{name}: {t:?}");
        assert_eq!(asked.lock().unwrap().len(), 2, "{name}: the request was sent again");
        // The owner still hears what was really done.
        assert_eq!(t.status, if name == "empty" { Status::Completed } else { Status::Partial }, "{name}: {t:?}");
        assert!(t.result.unwrap().contains("Added"), "{name}");
    }
}

#[test]
fn google_cannot_claim_what_did_not_happen() {
    let _alone = ONE_GOOGLE.lock().unwrap_or_else(|e| e.into_inner());
    let rig = Rig::new();
    // Nothing was asked for at all.
    let (t, _) = with_google(&rig, vec![says(json!([{"text": "I've added flour to your list."}]))], "put flour on whatever list you keep");
    assert!(t.status != Status::Completed && !t.result.clone().unwrap_or_default().contains("I've added"), "{t:?}");
    // It failed, and Google says it worked.
    let (t, _) = with_google(&rig, vec![calls(&[("finish_task", json!({"number": 99}))]), says(json!([{"text": "Done. I've marked it as finished."}]))], "my list has a number ninety nine, get that one over with");
    let said = t.result.clone().or(t.error.clone()).unwrap();
    assert!(t.status != Status::Completed && said.contains("no task 99") && !said.contains("I've marked"), "{t:?}");
}

#[test]
fn a_job_without_proof_is_not_finished() {
    let _alone = ONE_GOOGLE.lock().unwrap_or_else(|e| e.into_inner());
    // Ends in words, without a plan.
    let rig = Rig::new();
    let (t, _) = with_google(&rig, vec![says(json!([{"text": "All done!"}])), says(json!([{"text": "Everything is finished."}]))], "start a job to tidy my list completely");
    assert!(t.status != Status::Completed, "{t:?}");
    // Marks a step without having looked at or done anything.
    let rig = Rig::new();
    let (t, asked) = with_google(&rig, vec![
        calls(&[("plan_steps", json!({"steps": ["Add tea"]})), ("step_done", json!({"number": 1, "seen": "tea is on the list"}))]),
        calls(&[("job_finished", json!({"summary": "Tea is on the list."}))]),
        calls(&[("job_finished", json!({"summary": "Tea is on the list.", "not_done": ""}))]),
    ], "start a job to add tea to my list");
    assert_eq!(t.status, Status::Partial, "{t:?}");
    let told = asked.lock().unwrap()[1].1.to_string();
    assert!(told.contains("Not done. Nothing you did or looked at"), "{told}");
    // It can be picked up from the first open step.
    typed_google(vec![calls(&[("add_task", json!({"task": "tea"})), ("step_done", json!({"number": 1, "seen": "tea was added"})), ("job_finished", json!({"summary": "Tea is on the list."}))])]);
    rig.engine.set_google_key(Some("pretend-key-000000000080")).unwrap();
    rig.ask("continue the job");
    let end = Instant::now() + Duration::from_secs(10);
    let t = loop {
        let t = rig.engine.tasks().unwrap().into_iter().find(|t| t.tool.as_deref() == Some("job.run")).unwrap();
        if t.status == Status::Completed { break t }
        assert!(Instant::now() < end, "{t:?}");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(t.result.unwrap().contains("Tea is on the list"));
    rig.engine.set_google_key(None).unwrap();
}

#[test]
fn a_known_command_does_not_swallow_the_rest_of_the_sentence() {
    let rig = Rig::new();
    for text in ["search Google for CapCut and tell me which result is official", "open Chrome then do whatever it takes to book a table", "play calm music and lower the lights"] {
        let t = rig.engine.submit(text).unwrap();
        assert_eq!(t.status, Status::Blocked, "{text}: {t:?}");
    }
    assert!(rig.pages.lock().unwrap().is_empty());
}

fn heard(text: &str) -> serde_json::Value {
    json!({"serverContent": {"inputTranscription": {"text": text}}})
}
fn sound() -> serde_json::Value {
    json!({"serverContent": {"modelTurn": {"parts": [{"inlineData": {"mimeType": "audio/pcm", "data": "BQYHCA=="}}]}}})
}
fn speech(text: &str) -> serde_json::Value {
    json!({"serverContent": {"outputTranscription": {"text": text}}})
}
fn over() -> serde_json::Value {
    json!({"serverContent": {"turnComplete": true}})
}

/// Everything the owner heard and saw until the exchange was over.
fn exchange(google: &mut Google, seen: &mpsc::Receiver<String>, events: Vec<serde_json::Value>) -> Vec<String> {
    let _ = seen.try_iter().count();
    for e in events {
        tell(google, e);
    }
    std::thread::sleep(Duration::from_millis(250));
    seen.try_iter().collect()
}

#[test]
fn he_never_says_aloud_what_did_not_happen() {
    let _alone = ONE_GOOGLE.lock().unwrap_or_else(|e| e.into_inner());
    let rig = Rig::new();
    let (mut google, seen) = talk(&rig);
    // Ordinary talk isn't held up: it is heard before the turn is over.
    let got = exchange(&mut google, &seen, vec![heard("Why is the sky blue?"), sound(), speech("Because of how light scatters.")]);
    assert!(got.contains(&"sound 4".to_string()) && !got.iter().any(|s| s.starts_with("instead")), "{got:?}");
    exchange(&mut google, &seen, vec![over()]);

    // Asked to do something, he claims it without having done anything. The sound even comes before the owner's words do.
    let got = exchange(&mut google, &seen, vec![sound(), heard("Lower the contrast by ten."), sound(), speech("Done. The contrast is lower now."), over()]);
    assert!(!got.iter().any(|s| s.starts_with("sound")) && got.iter().any(|s| s.starts_with("instead I haven't done that")), "{got:?}");
    assert!(!got.iter().any(|s| s.contains("lower now")), "it must not be written either: {got:?}");

    // It was tried, and nobody could tell whether it worked.
    exchange(&mut google, &seen, vec![heard("Open react.dev"), json!({"toolCall": {"functionCalls": [{"id": "a", "name": "open_site", "args": {"site": "react.dev"}}]}})]);
    let told = result(&next(&mut google));
    assert!(told.starts_with("Not confirmed. I asked your browser to open react.dev"), "{told}");
    let got = exchange(&mut google, &seen, vec![sound(), speech("It's open now."), over()]);
    assert!(!got.iter().any(|s| s.starts_with("sound")) && got.iter().any(|s| s.starts_with("instead I asked your browser")), "{got:?}");

    // When he admits it himself, it is his own voice that is heard.
    exchange(&mut google, &seen, vec![heard("Open vuejs.org"), json!({"toolCall": {"functionCalls": [{"id": "a2", "name": "open_site", "args": {"site": "vuejs.org"}}]}})]);
    result(&next(&mut google));
    let got = exchange(&mut google, &seen, vec![sound(), speech("I tried, but I can't confirm that it opened."), over()]);
    assert!(got.contains(&"sound 4".to_string()) && !got.iter().any(|s| s.starts_with("instead")), "{got:?}");

    // It was done, so his own voice may say so.
    exchange(&mut google, &seen, vec![heard("Add tea to my list"), json!({"toolCall": {"functionCalls": [{"id": "b", "name": "add_task", "args": {"task": "tea"}}]}})]);
    assert!(result(&next(&mut google)).starts_with("Done."));
    let got = exchange(&mut google, &seen, vec![sound(), speech("I've added tea."), over()]);
    assert!(got.contains(&"sound 4".to_string()) && got.contains(&"Add tea to my list | I've added tea.".to_string()), "{got:?}");

    // In ordinary talk a sudden claim is cut off where it is.
    let got = exchange(&mut google, &seen, vec![heard("My birthday is in May."), sound(), speech("Lovely. "), sound(), speech("I've saved it for you."), sound(), over()]);
    assert!(got.contains(&"interrupted".to_string()) && got.iter().any(|s| s.starts_with("instead")) && got.iter().filter(|s| s.starts_with("sound")).count() <= 2, "{got:?}");
    let kept = format!("{:?}", rig.engine.tasks().unwrap());
    assert!(!kept.contains("lower now") && !kept.contains("I've saved it"), "the history tells the same: {kept}");
    rig.engine.hang_up();
    rig.engine.set_google_key(None).unwrap();
}

#[test]
fn a_lost_connection_after_an_action_never_does_it_twice() {
    let _alone = ONE_GOOGLE.lock().unwrap_or_else(|e| e.into_inner());
    let rig = Rig::new();
    rig.engine.set_google_key(Some("pretend-key-000000000083")).unwrap();
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    std::env::set_var("JARVIS_LIVE_ADDRESS", format!("ws://{}/live", server.local_addr().unwrap()));
    rig.engine.go_live(|_| (), |_| ()).unwrap();
    let mut google = answer(&server);
    let call = |id: &str| json!({"toolCall": {"functionCalls": [{"id": id, "name": "add_task", "args": {"task": "milk"}}]}});
    tell(&mut google, json!({"sessionResumptionUpdate": {"resumable": true, "newHandle": "x"}}));
    tell(&mut google, heard("Put milk on my list"));
    tell(&mut google, call("a"));
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(rig.engine.todos().unwrap().len(), 1);
    drop(google);
    // It comes back and asks again, once with the same number and once with a new one.
    let mut google = answer(&server);
    for id in ["a", "z"] {
        tell(&mut google, call(id));
        assert!(result(&next(&mut google)).starts_with("Done. Added."));
    }
    assert_eq!(rig.engine.todos().unwrap().len(), 1, "added again after the connection broke");
    // A new wish with the same words is a new action.
    tell(&mut google, over());
    tell(&mut google, heard("And milk once more"));
    tell(&mut google, call("n"));
    next(&mut google);
    assert_eq!(rig.engine.todos().unwrap().len(), 2);
    rig.engine.hang_up();
    rig.engine.set_google_key(None).unwrap();
}

#[test]
fn the_shortest_video_that_fits_and_only_in_bangla() {
    use std::io::{BufRead, BufReader, Write};
    let rig = Rig::new();
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    std::env::set_var("JARVIS_YOUTUBE_ADDRESS", format!("http://{}", server.local_addr().unwrap()));
    let video = |id: &str, title: &str, length: &str| format!(r#""videoRenderer":{{"videoId":"{id}","title":{{"runs":[{{"text":"{title}"}}]}},"lengthText":{{"simpleText":"{length}"}}}}"#);
    let page = [video("aaaaaaaaaaa", "CapCut tutorial, complete", "24:10"), video("bbbbbbbbbbb", "CapCut trick", "0:25"), video("ccccccccccc", "CapCut tutorial: colour", "3:40"), video("ddddddddddd", "CapCut Bangla tutorial", "7:15")].join(",");
    let asked = Arc::new(Mutex::new(vec![]));
    let kept = asked.clone();
    std::thread::spawn(move || for stream in server.incoming() {
        let (mut stream, page, kept) = (stream.unwrap(), page.clone(), kept.clone());
        std::thread::spawn(move || {
            let mut line = String::new();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            reader.read_line(&mut line).unwrap();
            let mut rest = String::new();
            while reader.read_line(&mut rest).is_ok() && rest != "\r\n" { rest.clear(); }
            kept.lock().unwrap().push(line.clone());
            // Slow, so that a correction can come in the middle.
            std::thread::sleep(Duration::from_millis(400));
            let body = if line.contains("watch?v=ddd") { r#""captionTracks":[{"baseUrl":"x","languageCode":"bn","kind":"asr"}]"#.to_string() } else if line.contains("watch") { r#""captionTracks":[{"baseUrl":"x","languageCode":"en","kind":"asr"}]"#.to_string() } else { page };
            let _ = write!(stream, "HTTP/1.1 200 X\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        });
    });
    let opened = || std::mem::take(&mut *rig.pages.lock().unwrap());
    let t = rig.ask("Search YouTube for CapCut tutorials, choose the shortest useful one under ten minutes and play it");
    // No browser here, so whether it plays can't be known, and he says so.
    assert_eq!(t.status, Status::Unverified, "{t:?}");
    assert!(t.result.as_deref().unwrap().contains("colour\", 3 minutes 40 seconds long, but I couldn't confirm"), "{t:?}");
    assert_eq!(opened(), ["https://www.youtube.com/watch?v=ccccccccccc"]);
    assert!(asked.lock().unwrap()[0].contains("search_query=capcut+tutorials&"), "the instructions are not part of the search: {:?}", asked.lock().unwrap());

    // Corrected while it is still searching: the first choice never opens.
    let first = rig.engine.submit("search youtube for capcut tutorials and pick the shortest one under 10 minutes").unwrap().id;
    std::thread::sleep(Duration::from_millis(120));
    let t = rig.ask("Actually, only Bangla tutorials");
    assert!(t.status == Status::Unverified && t.result.as_deref().unwrap().contains("CapCut Bangla tutorial") && t.result.as_deref().unwrap().contains("captions say it is in Bangla"), "{t:?}");
    assert_eq!((t.args["topic"].as_str(), t.args["under"].as_i64()), (Some("capcut tutorials"), Some(600)), "the topic and the length still count");
    assert_eq!(opened(), ["https://www.youtube.com/watch?v=ddddddddddd"]);
    let old = rig.engine.tasks().unwrap().into_iter().find(|t| t.id == first).unwrap();
    assert_eq!((old.status, old.error.as_deref()), (Status::Cancelled, Some("Replaced by what you said after it.")));
}

#[test]
fn an_interrupted_job_looks_before_it_repeats_anything() {
    let _alone = ONE_GOOGLE.lock().unwrap_or_else(|e| e.into_inner());
    let rig = Rig::new();
    // The power went out in the middle of a press, so nobody knows whether it happened.
    let state = json!({"goal": "tidy up", "steps": [{"text": "Press save", "seen": ""}], "doing": ["press_button", {"name": "Save"}], "used": 1});
    let db = rusqlite::Connection::open(rig.dir.join("jarvis.db")).unwrap();
    db.execute("INSERT INTO tasks(request,tool,args,status,data,error,created_at,updated_at,completed_at) VALUES('x','job.run','{}','FAILED',?1,'JARVIS closed',1,1,1)", [state.to_string()]).unwrap();
    let asked = typed_google(vec![calls(&[("press_button", json!({"name": "Save"}))]), calls(&[("job_finished", json!({"summary": "Saved.", "not_done": "I don't know whether it was saved"}))])]);
    rig.engine.set_google_key(Some("pretend-key-000000000084")).unwrap();
    rig.ask("continue the job");
    let end = Instant::now() + Duration::from_secs(10);
    while asked.lock().unwrap().len() < 2 { assert!(Instant::now() < end); std::thread::sleep(Duration::from_millis(20)); }
    let asked = asked.lock().unwrap();
    assert!(asked[0].1.to_string().contains("in the middle of: pressing Save"), "{}", asked[0].1);
    assert!(asked[1].1.to_string().contains("it may have worked. Look at the screen first"), "{}", asked[1].1);
    rig.engine.set_google_key(None).unwrap();
}

#[test]
fn a_correction_reaches_a_plan_that_is_being_made() {
    let _alone = ONE_GOOGLE.lock().unwrap_or_else(|e| e.into_inner());
    let rig = Rig::new();
    // Google answers slowly, and what it wanted next is out of date by then.
    let (_, asked) = slow_google(vec![(0, calls(&[("add_task", json!({"task": "milk"}))])), (900, calls(&[("add_task", json!({"task": "butter"}))])), (0, calls(&[("add_task", json!({"task": "jam"}))])), (0, says(json!([{"text": "Milk and jam are on the list."}])))]);
    rig.engine.set_google_key(Some("pretend-key-000000000085")).unwrap();
    let id = rig.engine.submit("get everything for breakfast onto my list, milk and butter").unwrap().id;
    let end = Instant::now() + Duration::from_secs(10);
    while asked.lock().unwrap().len() < 2 { assert!(Instant::now() < end); std::thread::sleep(Duration::from_millis(10)); }
    std::thread::sleep(Duration::from_millis(150));
    let t = rig.engine.submit("actually, jam instead of butter").unwrap();
    assert_eq!((t.tool.as_deref(), t.status), (Some("work.control"), Status::Completed));
    // A question in between is answered by itself and changes nothing about it.
    assert_eq!(rig.engine.submit("system status").unwrap().tool.as_deref(), Some("system.status"));
    let t = rig.wait(id);
    assert_eq!(t.status, Status::Completed, "{t:?}");
    assert_eq!(rig.engine.todos().unwrap().iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["milk", "jam"]);
    assert!(asked.lock().unwrap()[2].1.to_string().contains("jam instead of butter"));

    rig.engine.set_google_key(None).unwrap();
}

#[test]
fn google_sees_the_window_only_while_it_is_shared() {
    let _alone = ONE_GOOGLE.lock().unwrap_or_else(|e| e.into_inner());
    let rig = Rig::new();
    let looked = Arc::new(AtomicU32::new(0));
    let count = looked.clone();
    rig.engine.see_through(Some(Box::new(move || { count.fetch_add(1, Ordering::SeqCst); Some(vec![1, 2, 3]) })));
    let (mut google, _seen) = talk(&rig);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(looked.load(Ordering::SeqCst), 0, "nothing is even looked at before the owner shares it");
    rig.configure(|c| c.screen_live = true);
    // At most one picture a second, in the shape Google documents for video.
    let began = Instant::now();
    let frames: Vec<_> = (0..3).map(|_| next(&mut google)).collect();
    assert!(began.elapsed() > Duration::from_millis(1900), "{:?}", began.elapsed());
    assert_eq!(frames[0]["realtimeInput"]["video"], json!({"data": "AQID", "mimeType": "image/jpeg"}));
    // Taken back in the middle: nothing more is looked at or sent.
    rig.configure(|c| c.screen_live = false);
    let at = looked.load(Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(1600));
    assert_eq!(looked.load(Ordering::SeqCst), at);
    // What is typed that isn't about work goes into the conversation, and arrives there as the next thing.
    assert!(rig.engine.typed("what do you think of the colour").unwrap().is_none());
    assert_eq!(next(&mut google)["realtimeInput"]["text"], "what do you think of the colour");
    // A command is carried out here, by the same rules as always.
    assert_eq!(rig.engine.typed("system status").unwrap().unwrap().tool.as_deref(), Some("system.status"));
    assert!(rig.engine.typed("my password is hunter2").is_err());
    // Stopping the work doesn't end the conversation; the emergency stop does.
    rig.engine.stop_now();
    assert!(rig.engine.live_sound(vec![0, 0]));
    rig.configure(|c| c.screen_live = true);
    rig.engine.set_paused(true).unwrap();
    std::thread::sleep(Duration::from_millis(400));
    assert!(!rig.engine.live_sound(vec![0, 0]));
    let at = looked.load(Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(1300));
    assert_eq!(looked.load(Ordering::SeqCst), at, "a paused JARVIS sees nothing");
    let _ = google.close(None);
    rig.engine.set_paused(false).unwrap();
    rig.engine.set_google_key(None).unwrap();
}
