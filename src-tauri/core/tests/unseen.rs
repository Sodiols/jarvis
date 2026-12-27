//! Sentences nobody had in mind when the grammar was written. What is understood must be right, and what only sounds like
//! an order must be left alone.
use jarvis_core::{intent, session::{Edit, Heard, Item, Session}};
use serde_json::Value;
use std::time::Instant;

fn working() -> Session {
    let item = |c: &str, o: &str, b: &str, t: &str| Item { control: c.into(), original: o.into(), before: b.into(), target: t.into(), step: true, seen: Some(t.into()), sent: true };
    Session { edit: Some(Edit { window: 1, pid: 1, object: Some("Clip 1".into()), items: vec![item("Contrast", "30", "30", "20")], at: Instant::now() }), ..Session::default() }
}

/// What a sentence would do, as short as possible: "contrast by -10 from before", "video ...", or "-" for nothing.
fn meaning(s: &Session, text: &str) -> String {
    let one = |c: &Value| {
        let from = c["from"].as_str().map_or(String::new(), |f| format!(" from {f}"));
        let name = c["control"].as_str().unwrap_or("it").to_lowercase();
        if let Some(n) = c["times"].as_f64() { format!("{name} times {n}") } else if let Some(n) = c["by"].as_f64() { format!("{name} by {n}{from}") } else { format!("{name} to {}", c["to"].as_str().unwrap_or("?")) }
    };
    match s.read(text) {
        Some(Heard::Set(args, _)) => args["set"].as_array().unwrap().iter().map(one).chain(args["keep"].as_array().unwrap().iter().map(|k| format!("keep {}", k.as_str().unwrap()))).collect::<Vec<_>>().join(", "),
        Some(Heard::Find(mut args, _)) => { args.as_object_mut().unwrap().sort_keys(); format!("video {args}") }
        Some(other) => format!("{other:?}").to_lowercase(),
        None => "-".into(),
    }
}

#[test]
fn new_wordings_mean_what_they_say() {
    for (text, want) in [
        ("could you knock the brightness down to 40 please", "brightness to 40"), ("take 15 off the exposure", "exposure by -15"), ("add 12 to the warmth", "warmth by 12"), ("the opacity should be 80 percent", "opacity to 80"),
        ("halve the opacity", "opacity times 0.5"), ("double the font size", "font size times 2"), ("set brightness, contrast and saturation to zero", "brightness to 0, contrast to 0, saturation to 0"), ("bring shadows to minus twenty", "shadows to -20"),
        ("resize to 1920x1080", "width to 1920, height to 1080"), ("change the width to 1200 but keep the height", "width to 1200, keep height"), ("ease the sharpness down to 12", "sharpness to 12"), ("shave 3 off the blur", "blur by -3"), ("gamma needs to be 1.2", "gamma to 1.2"),
        ("find me a short clip about colour grading, nothing over 5 minutes", r#"video {"pick":"shortest","topic":"colour grading","under":300}"#), ("look for the newest tutorial on masking and play it", r#"video {"pick":"newest","topic":"masking tutorial"}"#),
        ("show me a tutorial on keyframes that's under ten minutes", r#"video {"pick":"first","topic":"keyframes tutorial","under":600}"#),
    ] {
        assert_eq!(meaning(&Session::default(), text), want, "{text}");
    }
    // Next to a change that is known: contrast went from 30 to 20, asked for as ten less.
    for (text, want) in [
        ("nah, 7 less than it was", "contrast by -7 from before"), ("hmm make that 25", "contrast to 25"), ("no, five", "contrast by -5 from before"), ("I said five", "contrast by -5 from before"), ("not ten, twelve", "contrast by -12 from before"), ("not ten but eight", "contrast by -8 from before"),
        ("sorry I meant exposure, not contrast", "contrast to 30, exposure by -10 from before"), ("same for exposure", "exposure by -10"), ("two more", "contrast by 2"), ("undo that", "contrast to 30"), ("put it back how it was", "contrast to 30"), ("down another three", "contrast by -3 from now"),
        ("rather make it 22", "contrast to 22"), ("leave the exposure alone", "contrast to 20, keep exposure"), ("hang on a second", "pause"), ("just a moment", "pause"), ("okay carry on", "resume"), ("never mind", "stop"),
    ] {
        assert_eq!(meaning(&working(), text), want, "{text}");
    }
}

/// Talk that only sounds like an order. Doing nothing is right: an AI hears it, or the owner is asked.
#[test]
fn what_only_sounds_like_an_order_changes_nothing() {
    let now = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::system());
    let acts = ["files.search", "input.press", "input.type", "input.key", "input.mouse", "app.window"];
    for text in [
        "What would happen if I lowered the contrast by ten?", "I lowered the contrast by ten yesterday", "why is the contrast 30", "is the contrast higher than 20", "did you set the contrast to 20?", "make it 9 by 16", "4 by 5 please",
        "I should be 80 kilos", "add 3 eggs to the list", "add 2 people to the group", "take 10 minutes off", "double check the title", "find a video about open source", "find me a cheap flight to Dubai", "don't open chrome", "never open links from strangers", "let's open with a joke", "how do I open the settings", "scroll until you see pricing", "pause for effect", "stop asking me that",
    ] {
        assert_eq!(meaning(&Session::default(), text), "-", "{text}");
        assert!(!intent::parse(text, &now).is_some_and(|p| acts.contains(&p.tool)), "{text}: {:?}", intent::parse(text, &now));
    }
    for text in ["it's still too dark", "that's perfect", "no thanks", "not now", "not bad", "not thirty, twelve", "too much, half of that", "same time tomorrow", "the same to you", "one more thing", "what was it before?", "wait, what did you change?", "actually do you like coffee", "I meant what I said, not less", "wait for the download to finish", "stop the music", "no no no"] {
        assert_eq!(meaning(&working(), text), "-", "{text}");
    }
    assert_eq!(meaning(&Session::default(), "double click the title"), "-");
}
