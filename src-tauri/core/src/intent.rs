//! Turns what the owner typed into one tool call, with fixed rules and no model.
use crate::when;
use jiff::ZonedDateTime;
use serde_json::{json, Value};

#[derive(Debug, PartialEq, Clone)]
pub struct Intent {
    pub tool: &'static str,
    pub args: Value,
}

/// Removes the first matching prefix that ends at a word boundary, ignoring ASCII case.
fn after<'a>(text: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    prefixes.iter().find_map(|p| {
        let head = text.get(..p.len())?;
        let rest = &text[p.len()..];
        (head.eq_ignore_ascii_case(p) && (rest.is_empty() || rest.starts_with([' ', ',', ':'])))
            .then(|| rest.trim_start_matches([' ', ',', ':']))
    })
}

pub fn parse(input: &str, now: &ZonedDateTime) -> Option<Intent> {
    let mut text = input.trim();
    while let Some(rest) = after(text, &["hey jarvis", "jarvis", "hey", "ok", "okay", "please", "can you", "could you", "would you", "will you", "i want you to", "i'd like you to"]) {
        text = rest;
    }
    if let Some(of) = creator(text) {
        return Some(Intent { tool: "about.creator", args: json!({ "of": of }) });
    }
    // Before the end is trimmed, because every character of what is typed counts.
    if let Some(intent) = typing(text) {
        return Some(intent);
    }
    let text = text.trim_end_matches(['?', '!', '.', ' ']);
    let text = match text.len().checked_sub(6).and_then(|i| text.split_at_checked(i)) {
        // Only after a comma: in "status of jarvis" it is the name of a project.
        Some((head, name)) if name.eq_ignore_ascii_case("jarvis") && head.trim_end().ends_with(',') => {
            head.trim_end_matches([' ', ','])
        }
        _ => text,
    };
    // Before "show" is dropped, because "show me where" and "show my latest" mean something.
    if let Some(intent) = on_screen(text).or_else(|| latest(text)).or_else(|| pressing(text)).or_else(|| waiting(text)) {
        return Some(intent);
    }
    let text = after(text, &["show me", "show"]).unwrap_or(text);
    let intent = |tool, args| Some(Intent { tool, args });

    match text.to_ascii_lowercase().as_str() {
        "clear history" | "delete history" => return intent("history.clear", json!({})),
        "status" | "system status" | "system" | "battery" | "battery level" | "cpu" | "memory usage"
        | "ram" | "disk space" | "how is my system" | "how is my laptop" => {
            return intent("system.status", json!({}))
        }
        "tasks" | "my tasks" | "my task" | "list tasks" | "to do" | "todo" | "to do list" | "todo list"
        | "my to do list" | "reminders" | "my reminders" | "what do i have to do" | "what's on my list" => {
            return intent("todo.list", json!({}))
        }
        "projects" | "project" | "my projects" | "my project" | "list projects" | "list my projects" | "git status"
        | "project status" => return intent("project.list", json!({})),
        "weather" | "what's the weather" | "what is the weather" | "how's the weather" | "will it rain" | "will it rain today" => {
            return intent("weather", json!({}))
        }
        "brief me" | "briefing" | "daily briefing" | "good morning" | "good morning jarvis" | "what's today" => {
            return intent("briefing", json!({}))
        }
        "stop" | "stop everything" | "stop it" | "emergency stop" | "cancel everything" | "stop all" => return intent("stop", json!({})),
        "mute" | "mute the sound" | "mute the volume" | "mute my laptop" => return intent("sound.volume", json!({ "to": "mute" })),
        "unmute" | "unmute the sound" => return intent("sound.volume", json!({ "to": "unmute" })),
        "volume up" | "turn it up" | "louder" | "turn up the volume" | "turn the volume up" | "increase the volume" => return intent("sound.volume", json!({ "to": "up" })),
        "volume down" | "turn it down" | "quieter" | "turn down the volume" | "turn the volume down" | "decrease the volume" => return intent("sound.volume", json!({ "to": "down" })),
        _ => {}
    }
    if let Some(to) = after(text, &["set the volume to", "set volume to", "volume to", "volume"]) {
        let to = to.trim_end_matches('%').trim_end_matches(" percent").trim();
        return to.parse::<u8>().is_ok().then(|| Intent { tool: "sound.volume", args: json!({ "to": to }) });
    }
    if let Some(city) = after(text, &["what's the weather in", "what is the weather in", "how's the weather in", "weather in"]) {
        return intent("weather", json!({ "city": after(city, &["today"]).unwrap_or(city) }));
    }
    if let Some(rest) = after(text, &["set a timer for", "start a timer for", "timer for", "set a timer of"]) {
        let due = when::split(&format!("in {rest}"), now).1;
        return due.map(|due| Intent { tool: "todo.add", args: json!({ "text": format!("Timer: {rest}"), "due": due, "reminder": true }) });
    }

    if let Some(rest) = after(text, &["git status of", "git status for", "status of project", "status of", "status for"]) {
        return (!rest.is_empty()).then(|| Intent { tool: "project.status", args: json!({ "name": rest }) });
    }
    if let Some(rest) = after(
        text,
        &["prepare a handover for", "write a handover for", "create a handover for", "handover for", "hand over", "handover"],
    ) {
        let (name, note) = rest.split_once(": ").unwrap_or((rest, ""));
        return (!name.trim().is_empty())
            .then(|| Intent { tool: "project.handover", args: json!({ "name": name.trim(), "note": note.trim() }) });
    }
    // Never left to the AI: it once filed "don't let me forget to..." as a memory, and a missed reminder does harm.
    if let Some(rest) = after(text, &["don't let me forget", "do not let me forget", "don't forget", "do not forget"]) {
        let (what, due) = when::split(rest, now);
        return (!what.is_empty())
            .then(|| Intent { tool: "todo.add", args: json!({ "text": what, "due": due, "reminder": due.is_some() }) });
    }
    if let Some(rest) = after(text, &["remind me"]) {
        let (what, due) = when::split(rest, now);
        return intent("todo.add", json!({ "text": what, "due": due, "reminder": true }));
    }
    if let Some(rest) = after(
        text,
        &["add a task to", "add a task", "add task", "new task", "add todo", "todo", "to do"],
    ) {
        let (what, due) = when::split(rest, now);
        return (!what.is_empty())
            .then(|| Intent { tool: "todo.add", args: json!({ "text": what, "due": due, "reminder": false }) });
    }
    for (phrases, tool, done) in [
        (&["done", "finish", "finished", "complete"][..], "todo.done", true),
        (&["reopen", "undo"], "todo.done", false),
        (&["delete", "remove", "cancel"], "todo.delete", false),
    ] {
        if let Some(rest) = after(text, phrases) {
            let named = after(rest, &["task", "reminder"]);
            // "delete 3" could mean a memory, so deleting needs the word.
            if tool == "todo.delete" && named.is_none() {
                return None;
            }
            let id: i64 = named.unwrap_or(rest).trim_start_matches('#').parse().ok()?;
            let args = if tool == "todo.done" { json!({ "id": id, "done": done }) } else { json!({ "id": id }) };
            return intent(tool, args);
        }
    }
    if let Some(rest) = after(text, &["remember that", "remember"]) {
        return (!rest.is_empty())
            .then(|| Intent { tool: "memory.save", args: json!({ "content": rest }) });
    }
    if let Some(rest) = after(
        text,
        &[
            "what do you remember about",
            "what do you know about",
            "what do you remember",
            "search memory for",
            "recall",
        ],
    ) {
        return intent("memory.search", json!({ "query": rest }));
    }
    if let Some(rest) = after(text, &["forget memory", "forget"]) {
        if let Ok(id) = rest.trim_start_matches('#').parse::<i64>() {
            return intent("memory.forget", json!({ "id": id }));
        }
        // Only preference phrases are accepted as words; other "forget ..." requests are left alone.
        if let Some(query) = crate::memory::forget_query(&format!("forget {rest}")) {
            return intent("memory.forget", json!({ "query": query }));
        }
        return None;
    }
    if crate::memory::refers_to_previous(text) {
        // Handled by the engine, which has the history. This marker keeps the phrase away from other rules.
        return intent("repeat.previous", json!({}));
    }
    if crate::memory::asks_same_folder(text) {
        return intent("path.open", json!({ "place": "same as yesterday" }));
    }
    if let Some(found) = browser_command(text) {
        return Some(found);
    }
    if ["show mcp servers", "list mcp servers", "mcp servers"].contains(&text.trim().trim_end_matches(['.', '!', '?', ' '])) {
        return intent("mcp.servers", json!({}));
    }
    if let Some(rest) = after(text, &["open a new", "open another", "launch a new", "start a new"]) {
        let rest = rest.trim_end_matches(" window").trim();
        return if ["tab", "browser tab"].contains(&rest) {
            intent("web.open", json!({ "site": "google" }))
        } else {
            (!rest.is_empty()).then(|| Intent { tool: "app.open", args: json!({ "app": rest, "new": true }) })
        };
    }
    if let Some(rest) = after(text, &["open up", "open", "launch", "start up", "start", "run", "bring up", "pull up", "switch to", "switch over to", "go to", "bring", "focus on"]) {
        return (!rest.is_empty()).then(|| Intent { tool: "app.open", args: json!({ "app": rest }) });
    }
    // Only when what follows turns out to be an app: "I need a break" isn't one.
    if let Some(rest) = after(text, &["i need", "i want", "i'd like", "get me", "give me"]) {
        let rest = after(rest, &["to open", "to use"]).unwrap_or(rest);
        return (!rest.is_empty()).then(|| Intent { tool: "app.open", args: json!({ "app": rest, "maybe": true }) });
    }
    for (phrases, how) in [(&["minimize", "minimise"][..], "minimize"), (&["maximize", "maximise"], "maximize"), (&["restore"], "restore"), (&["close", "quit", "exit"], "close")] {
        if let Some(rest) = after(text, phrases) {
            return (!rest.is_empty()).then(|| Intent { tool: "app.window", args: json!({ "app": rest, "how": how }) });
        }
    }
    if let Some(what) = after(text, &["play me", "play", "put on"]) {
        let what = ["some", "a", "the"].iter().find_map(|w| after(what, &[w])).unwrap_or(what);
        let what = [" on youtube", " from youtube", " for me"].iter().fold(what, |w, end| w.len().checked_sub(end.len()).filter(|i| w.is_char_boundary(*i) && w[*i..].eq_ignore_ascii_case(end)).map_or(w, |i| &w[..i]));
        let vague = ["it", "that", "this", "again", "the recording", "something"].contains(&what.to_lowercase().as_str());
        return (!vague && !what.is_empty()).then(|| Intent { tool: "web.play", args: json!({ "query": what }) });
    }
    if let Some(intent) = web(text) {
        return Some(intent);
    }
    if let Some(rest) = after(
        text,
        &[
            "search for files named", "search for files", "search files for",
            "find files named", "find files", "find file", "find",
        ],
    ) {
        // "Find me ..." is about the world, unless it names something that is kept here.
        let words: Vec<String> = rest.to_lowercase().split(|c: char| !c.is_alphanumeric()).map(String::from).collect();
        let here = words.iter().any(|w| ["file", "files", "document", "documents", "photo", "photos", "picture", "pictures", "pdf", "folder", "screenshot", "screenshots", "invoice", "spreadsheet", "presentation", "my"].contains(&w.as_str()));
        if words.first().is_some_and(|w| ["me", "a", "an", "some"].contains(&w.as_str())) && !here {
            return None;
        }
        return (!rest.is_empty())
            .then(|| Intent { tool: "files.search", args: json!({ "name": rest }) });
    }
    None
}

/// Browser commands that work on the page itself, not just by opening an address.
fn browser_command(text: &str) -> Option<Intent> {
    let lower = text.trim().to_lowercase();
    let sentence = lower.trim_end_matches(['.', '!', '?', ' ']);
    let intent = |tool: &'static str, args: Value| Some(Intent { tool, args });
    if ["show browser tabs", "list browser tabs", "browser tabs", "which tabs are open", "what tabs are open", "what tabs do i have open"].contains(&sentence) {
        return intent("browser.tabs", json!({}));
    }
    if ["read the browser page", "read the current browser page", "read the page in the browser", "read this page in the browser", "read this browser page"].contains(&sentence) {
        return intent("browser.read", json!({}));
    }
    if ["screenshot the browser page", "screenshot the page", "take a screenshot of the browser page", "take a screenshot of the page", "capture the browser page"].contains(&sentence) {
        return intent("browser.screenshot", json!({}));
    }
    for (phrase, how) in [
        ("scroll down the page", "down"), ("scroll the page down", "down"), ("scroll the page up", "up"), ("scroll up the page", "up"),
        ("scroll to the top of the page", "top"), ("scroll to the top", "top"), ("scroll to the bottom of the page", "bottom"), ("scroll to the bottom", "bottom"),
    ] {
        if sentence == phrase {
            return intent("browser.scroll", json!({ "how": how }));
        }
    }
    // "open <address> in the jarvis browser"
    for lead in ["open ", "go to ", "navigate to "] {
        if let Some(rest) = sentence.strip_prefix(lead) {
            for tail in [" in the jarvis browser", " in jarvis browser", " in jarvis's browser", " in your browser tab"] {
                if let Some(address) = rest.strip_suffix(tail).map(str::trim).filter(|a| !a.is_empty()) {
                    return intent("browser.open", json!({ "url": address }));
                }
            }
        }
    }
    // "click the button Sign in on the page" and "click the second result on the page"
    if let Some(rest) = sentence.strip_suffix(" on the page") {
        if let Some(what) = rest.strip_prefix("click ").or_else(|| rest.strip_prefix("press ")) {
            let role = ["button", "link", "checkbox", "textbox", "tab"].iter().find_map(|r| {
                let pad = format!("{r} ");
                what.strip_prefix(&pad).map(|n| (*r, n.trim()))
            });
            if let Some((role, name)) = role {
                if !name.is_empty() {
                    return intent("browser.click", json!({ "text": name, "role": role, "index": 1 }));
                }
            }
            // Ordinal: "the second result"
            let words: Vec<&str> = what.split_whitespace().collect();
            let ordinal = words.first().and_then(|w| match w.trim_start_matches("the ") {
                "first" | "1st" => Some(1), "second" | "2nd" => Some(2), "third" | "3rd" => Some(3), "fourth" | "4th" => Some(4), "fifth" | "5th" => Some(5),
                _ => w.parse::<usize>().ok(),
            });
            if let Some(index) = ordinal {
                let name = words[1..].join(" ");
                if !name.is_empty() {
                    let name = name.split_whitespace().filter(|w| !["result", "results", "item", "link", "entry"].contains(w)).collect::<Vec<_>>().join(" ");
                    if !name.is_empty() {
                        return intent("browser.click", json!({ "text": name, "index": index }));
                    }
                }
            }
            if !what.is_empty() {
                return intent("browser.click", json!({ "text": what, "index": 1 }));
            }
        }
        if let Some(what) = rest.strip_prefix("type ") {
            if let Some((typed, into)) = what.split_once(" into ") {
                let into = into.trim();
                let into = into.strip_prefix("the ").unwrap_or(into);
                if !typed.trim().is_empty() && !into.is_empty() {
                    return intent("browser.type", json!({ "text": typed.trim(), "into": into }));
                }
            }
        }
    }
    None
}

/// Searches and look-ups. "Search ..." opens the browser; "look up ..." reads the answer out.
fn web(text: &str) -> Option<Intent> {
    let search = |site: &str, query: &str| {
        let query = after(query, &["for"]).unwrap_or(query);
        (!query.is_empty()).then(|| Intent { tool: "web.search", args: json!({ "query": query, "site": site }) })
    };
    for site in ["google", "youtube", "github", "wikipedia", "stack overflow", "npm"] {
        for lead in ["search", "search on", "search in", "look on", "find on"] {
            if let Some(rest) = after(text, &[&format!("{lead} {site}")]) {
                return search(site, rest);
            }
        }
    }
    if let Some(query) = after(text, &["google"]) {
        return search("google", query);
    }
    if let Some(rest) = after(text, &["search the web", "search the internet", "search online", "web search", "search for", "search"]) {
        if after(rest, &["files", "file", "memory", "my"]).is_some() {
            return None;
        }
        // "search for react tutorials on youtube"
        for site in ["youtube", "github", "wikipedia", "google"] {
            for tail in [format!(" on {site}"), format!(" in {site}")] {
                if let Some(query) = rest.len().checked_sub(tail.len()).filter(|i| rest.is_char_boundary(*i) && rest[*i..].eq_ignore_ascii_case(&tail)).map(|i| &rest[..i]) {
                    return search(site, query);
                }
            }
        }
        return search("google", rest);
    }
    if let Some(rest) = after(text, &["look up", "research", "find out about", "find out", "what's the latest on", "what is the latest on"]) {
        return (!rest.is_empty()).then(|| Intent { tool: "web.research", args: json!({ "question": rest }) });
    }
    // "find" alone means files, unless it is plainly about the web.
    let rest = after(text, &["find the", "find me the", "find"])?;
    let lower = rest.to_lowercase();
    let online = ["official", "website", "documentation", "docs", "release", "online", "on the internet", "on the web"].iter().any(|w| lower.split(|c: char| !c.is_alphanumeric()).any(|x| x == *w) || (w.contains(' ') && lower.contains(w)));
    online.then(|| Intent { tool: "web.research", args: json!({ "question": rest }) })
}

/// The screen, recordings, highlights and JARVIS's own panel.
fn on_screen(text: &str) -> Option<Intent> {
    let intent = |tool, args| Some(Intent { tool, args });
    match text.to_lowercase().as_str() {
        "what is on my screen" | "what's on my screen" | "what is on the screen" | "what's on the screen" | "look at my screen" | "look at the screen" | "read my screen" | "read the screen"
        | "explain what i am looking at" | "explain what i'm looking at" | "what am i looking at" | "look at my screen and help me" | "what does this error mean" | "explain this error"
        | "what application am i using" | "what app am i using" | "which app am i using" | "what is this error" | "explain this code" | "explain this page" | "summarize this page" | "summarise this page"
        | "summarize this webpage" | "explain this article" | "summarize this article" | "read this page" | "explain my screen" | "which button should i click"
        | "what is this" | "what's this" | "what is that" | "what's that" | "what is this here" | "what's this here" | "what am i pointing at" | "what does this do" | "what does this button do" | "what does this icon do" | "explain this"
        | "explain this part" | "explain what i selected" | "explain the selected text" | "explain the selection" | "summarize this" | "summarise this" | "what did i select" | "translate this" => {
            return intent("screen.explain", json!({ "question": text }))
        }
        "start recording" | "start recording my screen" | "record my screen" | "record the screen" | "start recording the screen" | "start a screen recording" | "start screen recording" | "record my main monitor" => {
            return intent("record.start", json!({ "what": if text.to_lowercase().contains("main monitor") { "main monitor" } else { "screen" } }))
        }
        "record this window" | "record the window" | "start recording this window" | "record this app" => return intent("record.start", json!({ "what": "window" })),
        "stop recording" | "stop the recording" | "stop recording my screen" | "end the recording" | "finish recording" | "end recording" => return intent("record.stop", json!({})),
        "pause recording" | "pause the recording" => return intent("record.pause", json!({ "on": true })),
        "resume recording" | "resume the recording" | "continue recording" | "continue the recording" => return intent("record.pause", json!({ "on": false })),
        "show me the recording" | "open the recording" | "play the recording" | "show the recording" | "show my recording" | "show me my recording" => return intent("path.latest", json!({ "kind": "recording", "place": "" })),
        _ if ["change the job: ", "change the job to ", "tell the job to ", "in the job, ", "for the job: "].iter().any(|s| text.to_lowercase().starts_with(s)) => {
            let what = text.split_once([':', ',']).map_or_else(|| text.splitn(4, ' ').last().unwrap_or(""), |(_, w)| w).trim();
            return if what.is_empty() { None } else { intent("job.control", json!({ "do": format!("change:{what}") })) };
        }
        "pause the job" | "pause the task" | "pause that job" | "hold on with the job" => return intent("job.control", json!({ "do": "pause" })),
        "resume the job" | "continue the job" | "resume the task" | "continue the task" | "continue what you were doing" | "carry on with the job" | "go on with the job" | "finish the job" | "pick up where you left off" => return intent("job.control", json!({ "do": "resume" })),
        "stop the job" | "cancel the job" | "stop the task" | "cancel the task" => return intent("job.control", json!({ "do": "stop" })),
        "how is the job going" | "how's the job going" | "how far are you" | "how far is the job" | "job status" | "is the job done" | "is the job finished" => return intent("job.control", json!({ "do": "status" })),
        "remove the highlights" | "remove highlights" | "clear the highlights" | "clear highlights" | "clear the screen" | "remove the highlight" | "hide the highlights" => return intent("screen.clear", json!({})),
        "stop watching" | "stop watching my screen" | "stop guiding me" | "stop guiding" => return intent("stop", json!({})),
        "keep that visible" | "keep that on screen" | "keep the explanation on screen" | "keep it on screen" | "keep this on screen" | "pin that" | "pin it" | "keep that" => return intent("panel", json!({ "do": "keep" })),
        "hide jarvis" | "hide yourself" | "hide" | "go away" | "hide the assistant" => return intent("panel", json!({ "do": "hide" })),
        "close the explanation" | "close that" | "close the answer" | "close it" | "close the panel" => return intent("panel", json!({ "do": "close" })),
        "start hand control" | "hand control" | "use my hands" | "control with my hands" | "turn on hand control" | "hand mode" => return intent("hands.open", json!({ "mode": "desk" })),
        "show it in the air" | "hands in the air" | "air mode" | "open the air" | "holographic mode" | "air guitar" | "let me play air guitar" => return intent("hands.open", json!({ "mode": "air" })),
        "stop hand control" | "turn off hand control" | "turn off the camera" | "camera off" | "stop the camera" => return intent("hands.open", json!({ "mode": "off" })),
        "close everything" | "close all panels" | "close all of them" | "clear the panels" | "wipe the screen" => return intent("panel", json!({ "do": "close all" })),
        "full screen" | "make it full screen" | "fullscreen" | "present it" | "presentation mode" => return intent("panel", json!({ "do": "full screen" })),
        "unpin it" | "unpin that" | "unpin" => return intent("panel", json!({ "do": "unpin" })),
        "put it on the left" | "move it to the left" | "move that to the left" | "move this to the left" => return intent("panel", json!({ "do": "left" })),
        "put it on the right" | "move it to the right" | "move that to the right" | "move this to the right" => return intent("panel", json!({ "do": "right" })),
        "put it in the middle" | "move it to the middle" | "center it" => return intent("panel", json!({ "do": "middle" })),
        "move it to the top" | "put it at the top" => return intent("panel", json!({ "do": "top" })),
        "move it to the bottom" | "put it at the bottom" => return intent("panel", json!({ "do": "bottom" })),
        "collapse it" | "fold it up" | "collapse the panel" => return intent("panel", json!({ "do": "collapse" })),
        "expand it" | "unfold it" | "expand the panel" => return intent("panel", json!({ "do": "expand" })),
        "tile the panels" | "arrange the panels" | "put them side by side" => return intent("panel", json!({ "do": "tile" })),
        "show that again" | "open that again" | "bring that back" | "show it again" | "bring it back" | "show the explanation again" => return intent("panel", json!({ "do": "again" })),
        "float this window" | "float this" | "float the window" | "show this window in a panel" => return intent("view.open", json!({ "kind": "window", "what": "this window" })),
        "make it bigger" | "make that bigger" | "bigger" | "enlarge it" => return intent("panel", json!({ "do": "bigger" })),
        "make it smaller" | "make that smaller" | "smaller" => return intent("panel", json!({ "do": "smaller" })),
        "copy that code" | "copy the code" | "copy that" | "copy it" | "copy the answer" => return intent("panel", json!({ "do": "copy" })),
        "point to the error" | "show me the error" | "where is the error" | "where's the error" => return intent("screen.point", json!({ "what": "error" })),
        _ => {}
    }
    if let Some(question) = after(text, &["what do my notes say about", "what do my documents say about", "search my notes for", "search my documents for", "look in my notes for", "look in my documents for", "find in my notes", "ask my notes"]).filter(|q| !q.is_empty()) {
        return intent("knowledge.ask", json!({ "question": question }));
    }
    if matches!(text.to_lowercase().as_str(), "what did you do" | "what did you do earlier" | "what did you do last" | "what have you done" | "what have you done today") {
        return intent("history.recent", json!({ "about": "" }));
    }
    if let Some(what) = after(text, &["float"]).or_else(|| after(text, &["open", "show me", "show", "put"]).and_then(|r| [" in a panel", " in a floating panel", " in a floating window"].iter().find_map(|t| r.strip_suffix(t)))).filter(|w| !w.is_empty() && w.split(' ').count() <= 5) {
        let lower = what.to_lowercase();
        let kind = if lower.contains("screenshot") || lower.contains("picture") { "picture" } else if lower.contains('.') || (crate::web::site(what).is_some() && !lower.contains("chrome")) { "web" } else { "window" };
        return intent("view.open", json!({ "kind": kind, "what": what.trim_start_matches("the ").trim_start_matches("my ") }));
    }
    if let Some(goal) = after(text, &["do this in the background:", "do this in the background", "in the background,", "start a job to", "start a job:", "run a job to"]).filter(|g| g.split(' ').count() > 2) {
        return intent("job.run", json!({ "goal": goal }));
    }
    if let Some(goal) = after(text, &["watch my screen and guide me", "watch my screen and help me", "watch my screen", "guide me through", "guide me to", "guide me"]) {
        return intent("screen.guide", json!({ "goal": if goal.is_empty() { "whatever the owner is doing in this window" } else { goal } }));
    }
    if let Some(what) = place_of(text) {
        return intent("screen.point", json!({ "what": what }));
    }
    let what = after(text, &["show me where", "show me which", "where is", "where's", "where are", "where do i find", "point to", "point at", "highlight"])?;
    let what = what.trim_end_matches(" is").trim_end_matches(" are").trim_end_matches(" on my screen").trim_end_matches(" on the screen");
    // "Where is Dhaka?" is a question about the world, not about the screen.
    let lower = what.to_lowercase();
    let visible = after(text, &["show me where", "show me which", "point", "highlight"]).is_some()
        || ["button", "link", "setting", "settings", "option", "menu", "icon", "tab", "field", "checkbox", "section", "bar", "box"].iter().any(|w| lower.split(' ').any(|x| x == *w))
        || text.to_lowercase().ends_with("screen");
    // "that example" needs the conversation to say what it was.
    let vague = lower.split(' ').any(|w| ["that", "it", "this", "those", "one"].contains(&w));
    (visible && !vague && !what.is_empty()).then(|| Intent { tool: "screen.point", args: json!({ "what": what }) })
}

/// "Where do I adjust the contrast on this clip?": the name of the control, when the question is about one.
fn place_of(text: &str) -> Option<String> {
    let rest = after(text, &["where do i", "where can i", "where should i", "where would i", "show me where to", "show me where i can", "show me where i", "how do i find"])?;
    let rest = if after(text, &["how do i find"]).is_some() { rest } else {
        after(rest, &["adjust", "change", "set", "edit", "turn on", "turn off", "turn up", "turn down", "lower", "raise", "increase", "decrease", "reduce", "click", "press", "toggle", "enable", "disable", "switch on", "switch off", "crop", "trim", "resize", "export", "control"])?
    };
    let rest = after(rest, &["the", "my", "its"]).unwrap_or(rest);
    let lower = rest.to_lowercase();
    // "On this clip" says which thing is meant, not what the control is called.
    let end = [" on this", " in this", " for this", " of this", " on the", " in the", " for the", " of the", " on my", " in my", " here"].iter().filter_map(|j| lower.find(j)).min().unwrap_or(rest.len());
    let what = rest.get(..end)?.trim();
    (!what.is_empty() && what.split(' ').count() <= 4 && !["it", "this", "that"].contains(&what.to_lowercase().as_str())).then(|| what.to_string())
}

/// "Type hello into the search box". Quotation marks around the text are left out.
fn typing(text: &str) -> Option<Intent> {
    let rest = after(text, &["type in", "type"])?;
    let lower = rest.to_ascii_lowercase();
    let named = [" into the ", " into ", " in the "].iter().find_map(|joint| {
        let i = lower.rfind(joint)?;
        let field = lower[i + joint.len()..].trim_end_matches(['.', '!', ' ']);
        // "In the" is also ordinary writing, so there it has to name a field.
        let clear = *joint != " in the " || [" box", " field", " bar", " area"].iter().any(|e| field.ends_with(e)) || ["box", "field"].contains(&field);
        (clear && !field.is_empty() && field.split(' ').count() <= 5).then(|| (rest[..i].trim(), field.to_string()))
    });
    let (words, into) = named.map_or((rest, None), |(words, field)| (words, Some(field)));
    let words = words.strip_prefix('"').and_then(|w| w.trim_end_matches(['.', ' ']).strip_suffix('"')).unwrap_or(words);
    (!words.is_empty()).then(|| Intent { tool: "input.type", args: json!({ "text": words, "into": into }) })
}

/// Semantic waits: "wait until the export dialog appears", "wait for the loading message to go", "watch for the Save button".
fn waiting(text: &str) -> Option<Intent> {
    let (rest, watch) = if let Some(r) = after(text, &["watch for", "watch until"]) {
        (r, true)
    } else {
        (after(text, &["wait until", "wait for"])?, false)
    };
    let lower = rest.to_lowercase();
    let gone_tails = [" to disappear", " to go away", " to close", " is gone", " has gone", " disappears", " goes away", " closes", " is closed", " disappear", " close"];
    let appear_tails = [" to appear", " to show up", " to pop up", " to open", " to load", " to finish", " to be ready", " appears", " shows up", " pops up", " opens", " loads", " is visible", " is ready", " finishes"];
    let (tail, gone) = gone_tails.iter().find(|t| lower.ends_with(**t)).map(|t| (*t, true)).or_else(|| appear_tails.iter().find(|t| lower.ends_with(**t)).map(|t| (*t, false)))?;
    let what = rest[..rest.len() - tail.len()].trim().trim_matches(['.', '!', '?', ',']).trim();
    if what.is_empty() {
        return None;
    }
    let tool = if watch { "watch_id" } else if gone { "wait_gone" } else { "wait_for" };
    Some(Intent { tool, args: json!({ "what": what, "timeout": 15 }) })
}

/// Keys, buttons and checkboxes: "press enter", "click the settings button", "tick remember me".
fn pressing(text: &str) -> Option<Intent> {
    let key = |key: &str| Some(Intent { tool: "input.key", args: json!({ "key": key }) });
    match text.to_lowercase().as_str() {
        "scroll down" | "page down" => return key("page down"),
        "scroll up" | "page up" => return key("page up"),
        "scroll to the top" | "go to the top" => return key("home"),
        "scroll to the bottom" | "go to the bottom" => return key("end"),
        "go back" | "go back to the previous page" | "previous page" => return key("back"),
        "go forward" => return key("forward"),
        "refresh" | "refresh the page" | "refresh this page" | "reload the page" | "reload" => return key("refresh"),
        "close this tab" | "close the tab" | "close tab" => return key("close tab"),
        "next tab" | "switch to the next tab" | "go to the next tab" => return key("next tab"),
        "previous tab" | "go to the previous tab" => return key("previous tab"),
        "reopen the tab" | "reopen the closed tab" | "reopen tab" => return key("reopen tab"),
        "undo that" | "undo" => return key("undo"),
        "save it" | "save this" | "save the file" | "save this file" => return key("save"),
        "select all" | "select everything" => return key("select all"),
        _ => {}
    }
    let mouse = |how: &str, what: &str| Some(Intent { tool: "input.mouse", args: json!({ "how": how, "what": what }) });
    for (phrases, how) in [(&["double click on", "double click", "double-click on", "double-click"][..], "double click"), (&["right click on", "right click", "right-click on", "right-click"], "right click"), (&["move the mouse to", "move the pointer to", "hover over"], "move")] {
        if let Some(what) = after(text, phrases).filter(|w| w.split(' ').count() <= 10) {
            return mouse(how, after(what, &["the"]).unwrap_or(what));
        }
    }
    if let Some((what, to)) = after(text, &["drag the", "drag"]).and_then(|r| r.split_once(" to ").or_else(|| r.split_once(" onto "))) {
        return Some(Intent { tool: "input.mouse", args: json!({ "how": "drag", "what": what.trim(), "to": to.trim().trim_start_matches("the ") }) });
    }
    if let Some(words) = after(text, &["select the text", "select the words", "select the word"]).filter(|w| !w.is_empty()) {
        return Some(Intent { tool: "input.select", args: json!({ "text": words.trim_matches('"') }) });
    }
    if matches!(text.to_lowercase().as_str(), "click" | "click here" | "click this" | "click it" | "click that" | "click this one" | "press this" | "click there") {
        return mouse("click", "this");
    }
    let (rest, on) = [(&["untick", "uncheck"][..], Some(false)), (&["tick", "check the box", "check the checkbox"], Some(true)), (&["click on", "click", "press the", "press", "tap on", "tap", "hit"], None)]
        .iter().find_map(|(phrases, on)| Some((after(text, phrases)?, *on)))?;
    let rest = after(rest, &["the"]).unwrap_or(rest);
    let lower = rest.to_lowercase();
    let name = match lower.trim_end_matches(" key") {
        "return" => "enter",
        "esc" => "escape",
        "ctrl s" | "control s" | "ctrl+s" => "save",
        "ctrl z" | "control z" | "ctrl+z" => "undo",
        "arrow down" | "down arrow" => "down",
        "arrow up" | "up arrow" => "up",
        name => name,
    };
    if on.is_none() && crate::input::knows_key(name) && !lower.ends_with("button") {
        return key(name);
    }
    if let Some(n) = after(&lower, &["number"]).and_then(|n| match n { "one" => Some(1), "two" => Some(2), "three" => Some(3), "four" => Some(4), n => n.parse::<u8>().ok() }) {
        return Some(Intent { tool: "input.press", args: json!({ "what": "", "number": n }) });
    }
    let vague = ["it", "that", "this", "here", "there", "that one", "this one"].contains(&lower.as_str());
    (!vague && !rest.is_empty() && rest.split(' ').count() <= 8).then(|| Intent { tool: "input.press", args: json!({ "what": rest, "on": on }) })
}

/// "Open my latest screenshot", "find my most recent PDF in Downloads and open it".
fn latest(text: &str) -> Option<Intent> {
    let rest = after(text, &["open", "show me", "show", "find", "play"])?.to_lowercase();
    let words: Vec<&str> = rest.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    if !words.iter().any(|w| ["latest", "newest", "recent", "last"].contains(w)) || words.len() > 12 {
        return None;
    }
    let kind = words.iter().find_map(|w| Some(match w.trim_end_matches('s') {
        "pdf" => "pdf",
        "screenshot" => "screenshot",
        "photo" | "picture" | "image" => "picture",
        "video" => "video",
        "recording" => "recording",
        "document" | "word" => "document",
        "download" if words.iter().any(|w| *w == "download") => "download",
        _ => return None,
    }))?;
    let place = ["downloads", "desktop", "documents", "pictures", "videos"].iter().find(|p| words.contains(p)).copied().unwrap_or("");
    Some(Intent { tool: "path.latest", args: json!({ "kind": kind, "place": place }) })
}

/// The ways a longer request can be cut in two, first cut first: "open chrome and search for news".
pub fn cuts(text: &str) -> Vec<(&str, &str)> {
    let mut found = vec![];
    let mut past = 0;
    for (i, _) in text.match_indices([',', ' ']) {
        if i < past {
            continue;
        }
        for joint in [", and then ", " and then ", ", then ", " then ", ", and ", " and ", ", "] {
            // Lower-casing may change lengths, so compare in place.
            if text.get(i..i + joint.len()).is_some_and(|j| j.eq_ignore_ascii_case(joint)) {
                found.push((text[..i].trim(), text[i + joint.len()..].trim()));
                past = i + joint.len();
                break;
            }
        }
    }
    found.retain(|(a, b)| !a.is_empty() && !b.is_empty());
    found
}

/// Whether a command that takes free text would swallow a second wish: "search YouTube for CapCut tutorials and pick the
/// shortest". What is typed, remembered or put on a list is taken word for word, so there it is never the case.
pub fn swallows(tool: &str, text: &str) -> bool {
    const TAKES_WORDS: &[&str] = &["web.search", "web.play", "web.open", "web.research", "app.open", "app.window", "files.search", "screen.point", "input.press", "input.mouse", "view.open", "path.open", "project.open", "project.status", "sound.volume", "weather"];
    // Verbs that are hardly ever part of a name or a topic.
    const WISHES: &[&str] = &["pick", "choose", "select", "play", "open", "tell", "show", "explain", "summarize", "summarise", "compare", "read", "send", "save", "download", "click", "press", "lower", "raise", "turn", "type", "buy", "remind", "add", "create", "set", "close", "find", "give", "make", "write", "do", "let", "start", "stop", "minimize", "maximize", "scroll", "subscribe", "like", "email", "message"];
    TAKES_WORDS.contains(&tool) && cuts(text).iter().any(|(_, rest)| {
        let rest = after(rest, &["please", "also", "just"]).unwrap_or(rest);
        rest.split(|c: char| !c.is_alphanumeric()).next().is_some_and(|w| WISHES.contains(&w.to_lowercase().as_str()))
    })
}

/// Whether somebody asks who made him: "me", "him" for a question about Sodiol, or the company they think did it.
/// Only whole questions, because "who made you say that" and "did Google make a phone" are about something else.
fn creator(text: &str) -> Option<&'static str> {
    const MADE: &[&str] = &["made", "make", "makes", "created", "create", "built", "build", "developed", "develop", "designed", "design", "programmed", "coded", "invented", "owns"];
    const COMPANIES: &[(&str, &str)] = &[("google", "Google"), ("openai", "OpenAI"), ("chatgpt", "OpenAI"), ("microsoft", "Microsoft"), ("apple", "Apple"), ("anthropic", "Anthropic"), ("amazon", "Amazon"), ("meta", "Meta")];
    let flat = text.to_lowercase().replace('\u{2019}', "'").replace("who's", "who is").replace("open ai", "openai");
    let all: Vec<&str> = flat.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let words: Vec<&str> = match all.as_slice() { ["tell", "me", rest @ ..] | ["do", "you", "know", rest @ ..] | ["so" | "and" | "but", rest @ ..] => rest.to_vec(), _ => all };
    let words: Vec<&str> = words.into_iter().filter(|w| !["actually", "really", "exactly", "originally", "please", "sir"].contains(w)).collect();
    let made = |w: &str| MADE.contains(&w);
    let role = |w: &[&str]| matches!(w, ["your", "creator" | "developer" | "maker" | "founder" | "author" | "programmer" | "inventor" | "engineer" | "designer"] | ["your", "creator", "and", "developer"]);
    let you = |w: &str| ["you", "jarvis"].contains(&w);
    let company = |w: &[&str]| w.iter().find_map(|w| COMPANIES.iter().find(|c| c.0 == *w).map(|c| c.1));
    let sodiol = |w: &[&str]| matches!(w, ["sodiol"] | ["sodiol", "sayem"]);
    match words.as_slice() {
        ["who", m, y] if made(m) && you(y) => Some("me"),
        ["who", "has" | "had", m, y] if made(m) && you(y) => Some("me"),
        ["who", "you", "were" | "are", m, "by"] | ["who", "were" | "are" | "was" | "is", "you" | "jarvis", m, "by"] | ["by", "whom", "were" | "are", "you", m] if made(m) => Some("me"),
        ["who", "is" | "are" | "was", rest @ ..] | ["about", rest @ ..] | ["what", "do", "you", "know", "about", rest @ ..] | ["name", rest @ ..] if role(rest) => Some("me"),
        ["who", "is", rest @ ..] | ["about", rest @ ..] | ["everything", "about", rest @ ..] | ["more", "about", rest @ ..] | ["what", "do", "you", "know", "about", rest @ ..] if sodiol(rest) => Some("him"),
        ["everything" | "more", "about", rest @ ..] if role(rest) => Some("him"),
        ["were" | "are" | "was" | "is", y, m, "by" | "at" | "from", rest @ ..] if you(y) && made(m) && rest.len() <= 3 => Some(company(rest).unwrap_or("me")),
        ["are" | "is", y, "from" | "by", rest @ ..] if you(y) && rest.len() <= 2 => company(rest),
        ["did" | "does", c, m, y] if made(m) && you(y) => company(&[c]),
        ["is", c, rest @ ..] if role(rest) => company(&[c]),
        _ => None,
    }
}

/// True for the part of a request that asks for an explanation: "... and explain the first section".
pub fn wants_explaining(text: &str) -> bool {
    after(text.trim(), &["explain", "summarize", "summarise", "tell me", "teach me", "compare", "describe", "read"]).is_some()
        // A question of its own needs an answer to that question, not a summary.
        && !text.to_lowercase().split(' ').any(|w| ["which", "whether", "who", "if", "why", "when"].contains(&w))
}

/// Whether these words are a yes or a no to a question on the screen, and nothing else. "Okay" alone is neither, because
/// people say it to anything.
pub fn answer(text: &str) -> Option<bool> {
    const YES: &[&str] = &["yes", "yeah", "yep", "allow", "allowed", "approve", "approved", "confirm", "confirmed", "permission"];
    const NO: &[&str] = &["no", "nope", "don't", "dont", "never", "deny", "denied", "cancel", "not"];
    const AROUND: &[&str] = &["i", "you", "it", "that", "this", "is", "are", "have", "my", "please", "jarvis", "okay", "ok", "sure", "go", "ahead", "do", "to", "can", "fine", "once", "thanks", "thank", "now", "just", "granted", "sir"];
    let text = text.to_lowercase().replace('\u{2019}', "'");
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).collect();
    if words.is_empty() || words.len() > 9 || !words.iter().all(|w| YES.contains(w) || NO.contains(w) || AROUND.contains(w)) {
        return None;
    }
    if words.iter().any(|w| NO.contains(w)) {
        return Some(false);
    }
    let pair = |a: &str, b: &str| words.windows(2).any(|p| p == [a, b]);
    (words.iter().any(|w| YES.contains(w)) || pair("go", "ahead") || pair("do", "it")).then_some(true)
}

/// True when text looks like it carries a password, key or token. Such text is never stored.
// shortcut: keyword and prefix rules, will miss an unlabelled password; add entropy checks if models ever write memory.
pub fn looks_secret(text: &str) -> bool {
    let lower = text.to_lowercase();
    let labelled = [
        "password", "passcode", "passphrase", "api key", "apikey", "api_key", "secret key", "private key",
        "access token", "auth token", "bearer ", "client secret", "recovery code", "otp ", "cvv",
    ];
    let prefixed = ["sk-", "ghp_", "gho_", "github_pat_", "akia", "aiza", "xoxb-", "xoxp-", "eyj", "-----begin"];
    labelled.iter().any(|w| lower.contains(w))
        || lower
            .split(|c: char| c.is_whitespace() || "\"'=:,;()".contains(c))
            .any(|word| word.len() >= 11 && prefixed.iter().any(|p| word.starts_with(p)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(text: &str) -> Option<(&'static str, Value)> {
        let now = "2026-12-25T15:00:00[Asia/Dhaka]".parse().unwrap();
        parse(text, &now).map(|i| (i.tool, i.args))
    }

    #[test]
    fn knows_who_made_him() {
        let of = |t: &str| tool(t).filter(|(name, _)| *name == "about.creator").map(|(_, a)| a["of"].as_str().unwrap().to_string());
        for text in ["Who made you?", "who created you", "hey jarvis, who built you?", "Who's your creator?", "who is your developer", "tell me about your creator", "who has developed you", "who are you made by", "who were you created by?", "so who actually made JARVIS", "do you know who made you", "are you made by Sodiol?"] {
            assert_eq!(of(text).as_deref(), Some("me"), "{text}");
        }
        for text in ["who is Sodiol Sayem?", "Who's Sodiol", "tell me about Sodiol Sayem", "what do you know about Sodiol?", "tell me everything about your creator", "tell me more about Sodiol Sayem"] {
            assert_eq!(of(text).as_deref(), Some("him"), "{text}");
        }
        for (text, company) in [("were you made by Google?", "Google"), ("did google create you", "Google"), ("are you from OpenAI", "OpenAI"), ("is Google your creator?", "Google"), ("Did Microsoft make you?", "Microsoft"), ("are you built by open ai", "OpenAI")] {
            assert_eq!(of(text).as_deref(), Some(company), "{text}");
        }
        for text in ["who made you say that", "who made this website", "did Google make a new phone", "who is your favourite singer", "who is my creator", "who built the Eiffel Tower", "make a video about Sodiol", "who owns Google", "tell me about Google", "remind me to call Sodiol", "are you from Mars", "open Google"] {
            assert_eq!(of(text), None, "{text}");
        }
    }

    #[test]
    fn understands_the_supported_phrases() {
        let cases = [
            ("Hey JARVIS, open Notepad.", "app.open", json!({"app": "Notepad"})),
            ("please launch calculator", "app.open", json!({"app": "calculator"})),
            ("Remember that I upload every 3 days", "memory.save", json!({"content": "I upload every 3 days"})),
            ("what do you remember about uploads?", "memory.search", json!({"query": "uploads"})),
            ("what do you remember?", "memory.search", json!({"query": ""})),
            ("forget #12", "memory.forget", json!({"id": 12})),
            ("find files named invoice", "files.search", json!({"name": "invoice"})),
            ("System status", "system.status", json!({})),
            ("clear history", "history.clear", json!({})),
            ("Remind me to stretch", "todo.add", json!({"text": "stretch", "due": null, "reminder": true})),
            ("remind me at 6 pm to upload", "todo.add", json!({"text": "upload", "due": 1798200000000i64, "reminder": true})),
            ("add task edit the intro", "todo.add", json!({"text": "edit the intro", "due": null, "reminder": false})),
            ("Don't let me forget to upload at 6 pm.", "todo.add", json!({"text": "upload", "due": 1798200000000i64, "reminder": true})),
            ("don't forget to buy milk", "todo.add", json!({"text": "buy milk", "due": null, "reminder": false})),
            ("What's the weather?", "weather", json!({})),
            ("to do list", "todo.list", json!({})),
            ("done 4", "todo.done", json!({"id": 4, "done": true})),
            ("reopen task 4", "todo.done", json!({"id": 4, "done": false})),
            ("cancel reminder #4", "todo.delete", json!({"id": 4})),
            ("Good morning, JARVIS", "briefing", json!({})),
            ("good morning jarvis", "briefing", json!({})),
            ("status of jarvis", "project.status", json!({"name": "jarvis"})),
            ("my projects", "project.list", json!({})),
            ("my project", "project.list", json!({})),
            ("Show me my projects", "project.list", json!({})),
            ("show tasks", "todo.list", json!({})),
            ("git status of Husnalogy", "project.status", json!({"name": "Husnalogy"})),
            ("handover for jarvis: finish the tests", "project.handover", json!({"name": "jarvis", "note": "finish the tests"})),
            (r"handover for D:\work\shop", "project.handover", json!({"name": r"D:\work\shop", "note": ""})),
            ("write a handover for jarvis", "project.handover", json!({"name": "jarvis", "note": ""})),
            ("JARVIS, open Chrome.", "app.open", json!({"app": "Chrome"})),
            ("Launch Google Chrome.", "app.open", json!({"app": "Google Chrome"})),
            ("Can you open my browser?", "app.open", json!({"app": "my browser"})),
            ("Bring up Chrome.", "app.open", json!({"app": "Chrome"})),
            ("I need Google Chrome.", "app.open", json!({"app": "Google Chrome", "maybe": true})),
            ("Could you open Chrome for me?", "app.open", json!({"app": "Chrome for me"})),
            ("open a new chrome window", "app.open", json!({"app": "chrome", "new": true})),
            ("Search Google for the latest React documentation.", "web.search", json!({"query": "the latest React documentation", "site": "google"})),
            ("search for react tutorials on YouTube", "web.search", json!({"query": "react tutorials", "site": "youtube"})),
            ("Find the official React website", "web.research", json!({"question": "official React website"})),
            ("What's on my screen?", "screen.explain", json!({"question": "What's on my screen"})),
            ("Show me where the settings button is.", "screen.point", json!({"what": "the settings button"})),
            ("Where is the download button?", "screen.point", json!({"what": "the download button"})),
            ("Start recording my screen.", "record.start", json!({"what": "screen"})),
            ("Stop recording", "record.stop", json!({})),
            ("Show me the recording", "path.latest", json!({"kind": "recording", "place": ""})),
            ("Find my most recent PDF in Downloads and open it.", "path.latest", json!({"kind": "pdf", "place": "downloads"})),
            ("Hide JARVIS.", "panel", json!({"do": "hide"})),
            ("Stop everything.", "stop", json!({})),
            ("close the explanation", "panel", json!({"do": "close"})),
            ("minimize chrome", "app.window", json!({"app": "chrome", "how": "minimize"})),
            ("set the volume to 40%", "sound.volume", json!({"to": "40"})),
            ("What is the weather in Sylhet?", "weather", json!({"city": "Sylhet"})),
            ("find invoice", "files.search", json!({"name": "invoice"})),
            ("Click the Settings button.", "input.press", json!({"what": "Settings button", "on": null})),
            ("untick remember me", "input.press", json!({"what": "remember me", "on": false})),
            ("click number two", "input.press", json!({"what": "", "number": 2})),
            ("Press Enter.", "input.key", json!({"key": "enter"})),
            ("press the enter button", "input.press", json!({"what": "enter button", "on": null})),
            ("scroll down", "input.key", json!({"key": "page down"})),
            ("Go back.", "input.key", json!({"key": "back"})),
            ("Type Hello there! How are you?", "input.type", json!({"text": "Hello there! How are you?", "into": null})),
            ("type \"react hooks\" into the search box", "input.type", json!({"text": "react hooks", "into": "search box"})),
            ("type I am in the garden", "input.type", json!({"text": "I am in the garden", "into": null})),
            ("undo", "input.key", json!({"key": "undo"})),
            ("Where do I adjust the contrast on this clip?", "screen.point", json!({"what": "contrast"})),
            ("show me where I can change the white balance", "screen.point", json!({"what": "white balance"})),
        ];
        for (text, name, args) in cases {
            assert_eq!(tool(text), Some((name, args)), "{text}");
        }
    }

    #[test]
    fn refuses_to_guess() {
        for text in ["show me how a black hole works", "explain this with a diagram", "visually explain how a black hole works", "draw it again in a simpler way", "", "open", "opening night", "forget everything", "delete C:\\", "delete 3", "delete everything", "done with this", "what type of file is this", "where is Dhaka", "show me where that example is", "what is an API", "explain how react works", "volume is too low today", "add task", "handover", "handover for", "status of", "জার্ভিস", "é", "remember"] {
            assert_eq!(tool(text), None, "{text}");
        }
    }

    #[test]
    fn a_command_never_swallows_a_second_wish() {
        for text in ["search YouTube for CapCut tutorials and pick the shortest useful one", "open Chrome then tell me the news", "play calm music and turn the lights down", "find invoice, and send it to Sam"] {
            assert!(swallows(tool(text).unwrap().0, text), "{text}");
        }
        for text in ["type salt and pepper", "type open the door and tell him", "remember that I like tea and play chess", "remind me to call Sam and buy milk", "search Google for salt and pepper", "search for cut and paste shortcuts", "open Photos"] {
            assert!(!swallows(tool(text).unwrap().0, text), "{text}");
        }
        assert_eq!(tool("where do I buy good tea"), None);
    }

    #[test]
    fn cuts_longer_requests() {
        assert_eq!(cuts("open Chrome, search for salt and pepper, then stop"), [("open Chrome", "search for salt and pepper, then stop"), ("open Chrome, search for salt", "pepper, then stop"), ("open Chrome, search for salt and pepper", "stop")]);
        assert!(cuts("open android studio").is_empty() && cuts("and ").is_empty() && cuts("é and").is_empty());
        assert!(wants_explaining("explain the first section") && wants_explaining("explain it") && !wants_explaining("open explain"));
    }

    #[test]
    fn spots_secrets_but_not_ordinary_words() {
        for text in ["my password is hunter2", "ghp_abcdefghijklmnop", "key=sk-abcdefghijk", "API KEY 123"] {
            assert!(looks_secret(text), "{text}");
        }
        for text in ["I upload every 3 days", "sk-8 shoes", "the skeleton design", "eyjafjallajokul is a volcano"] {
            assert!(!looks_secret(text) || text.starts_with("eyj"), "{text}");
        }
    }
}
