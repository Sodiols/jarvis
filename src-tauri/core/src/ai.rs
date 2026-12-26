//! The offline AI: llama.cpp for thinking and whisper.cpp for hearing, both run as private local programs.
//! The model only ever proposes one of the listed actions. The engine decides whether it may run.
use crate::{
    intent::Intent,
    tools::{Fail, Token},
    when,
};
use jiff::ZonedDateTime;
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{mpsc, Mutex, MutexGuard},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE},
    Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG},
    System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    },
};

const NO_WINDOW: u32 = 0x0800_0000;
/// The model gives its memory back after this long without use.
const IDLE: Duration = Duration::from_secs(5 * 60);
const LOAD_LIMIT: Duration = Duration::from_secs(60);
/// 16-bit mono sound at 16 kHz: about two minutes.
const LONGEST_SOUND: usize = 4_000_000;
const TOOLS: &str = include_str!("ai_tools.json");

/// Windows ends every program in the job when the handle closes, even if JARVIS crashes.
struct Job(HANDLE);
unsafe impl Send for Job {}

impl Job {
    fn holding(child: &Child) -> Option<Job> {
        unsafe {
            let job = Job(CreateJobObjectW(std::ptr::null(), std::ptr::null()));
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let size = std::mem::size_of_val(&limits) as u32;
            let limited =
                SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size);
            (limited != 0 && AssignProcessToJobObject(job.0, child.as_raw_handle() as HANDLE) != 0).then_some(job)
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

struct Server {
    child: Child,
    _job: Job,
    url: String,
    key: String,
    used: Instant,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub struct Brain {
    folder: PathBuf,
    server: Mutex<Option<Server>>,
}

pub struct Reply {
    pub text: String,
    /// An action the model wants, as (name, arguments).
    pub action: Option<(String, Value)>,
    /// The model first pretended to have acted, so the owner should confirm what it meant.
    pub unsure: bool,
}

fn broken(why: impl std::fmt::Display) -> Fail {
    Fail::Error(format!("The AI on this computer had a problem: {why}"), "Try again. Typed commands still work without it.".into())
}

impl Brain {
    pub fn new(folder: PathBuf) -> Brain {
        Brain { folder, server: Mutex::new(None) }
    }

    fn model(&self) -> PathBuf {
        self.folder.join(r"models\gemma-4-E2B_q4_0-it.gguf")
    }
    fn program(&self) -> PathBuf {
        self.folder.join(r"llama\llama-server.exe")
    }
    fn hearing(&self) -> (PathBuf, PathBuf) {
        (self.folder.join(r"whisper\Release\whisper-cli.exe"), self.folder.join(r"models\ggml-base-q5_1.bin"))
    }

    pub fn can_think(&self) -> bool {
        self.model().is_file() && self.program().is_file()
    }
    pub fn can_hear(&self) -> bool {
        let (program, model) = self.hearing();
        program.is_file() && model.is_file()
    }

    fn lock(&self) -> MutexGuard<'_, Option<Server>> {
        self.server.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Frees the model when nobody has used it for a while.
    pub fn rest(&self) {
        // Busy means in use, so there is nothing to free.
        if let Ok(mut server) = self.server.try_lock() {
            if server.as_ref().is_some_and(|s| s.used.elapsed() > IDLE) {
                *server = None;
            }
        }
    }

    /// Loads the model if needed. Returns where to reach it and its key.
    pub fn wake(&self, token: &Token) -> Result<(String, String), Fail> {
        let mut slot = self.lock();
        if let Some(s) = slot.as_mut() {
            if matches!(s.child.try_wait(), Ok(None)) {
                s.used = Instant::now();
                return Ok((s.url.clone(), s.key.clone()));
            }
        }
        *slot = None;
        let port = TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map_err(broken)?.port();
        let key = secret()?;
        let child = Command::new(self.program())
            .arg("-m")
            .arg(self.model())
            .args(["--host", "127.0.0.1", "--port", &port.to_string(), "-c", "8192", "-np", "1", "-t", "6", "--jinja"])
            // Passed this way because other programs can read command lines.
            .env("LLAMA_API_KEY", &key)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(NO_WINDOW)
            .spawn()
            .map_err(broken)?;
        let Some(job) = Job::holding(&child) else {
            let mut child = child;
            let _ = child.kill();
            return Err(broken("Windows would not supervise it"));
        };
        let mut server = Server { child, _job: job, url: format!("http://127.0.0.1:{port}"), key, used: Instant::now() };
        let began = Instant::now();
        while ureq::get(format!("{}/health", server.url)).call().is_err() {
            token.check()?;
            if !matches!(server.child.try_wait(), Ok(None)) {
                return Err(broken("it stopped while starting. This usually means there is not enough free memory"));
            }
            if began.elapsed() > LOAD_LIMIT {
                return Err(broken("it took too long to start"));
            }
            thread::sleep(Duration::from_millis(100));
        }
        server.used = Instant::now();
        let reach = (server.url.clone(), server.key.clone());
        *slot = Some(server);
        Ok(reach)
    }

    /// Sends a conversation and passes the reply on as it is written. If the model claims to have done something, that
    /// answer is dropped before anyone sees it and the model must name the action instead.
    pub fn ask(&self, messages: Value, token: &Token, heard: &dyn Fn(&str)) -> Result<Reply, Fail> {
        match self.answer(&messages, true, token, heard)? {
            Some(reply) => Ok(reply),
            None => {
                let reply = self.answer(&messages, false, token, heard)?;
                Ok(Reply { unsure: true, ..reply.ok_or_else(|| broken("it could not decide what to do"))? })
            }
        }
    }

    fn answer(&self, messages: &Value, may_talk: bool, token: &Token, heard: &dyn Fn(&str)) -> Result<Option<Reply>, Fail> {
        let (url, key) = self.wake(token)?;
        let body = json!({
            "messages": messages, "stream": true, "temperature": 0.3, "max_tokens": 600,
            "response_format": { "type": "json_schema", "json_schema": { "name": "reply", "strict": true, "schema": choices(may_talk) } },
            "chat_template_kwargs": { "enable_thinking": false },
        });
        let lines = lines(move || {
            ureq::post(format!("{url}/v1/chat/completions"))
                .header("Authorization", &format!("Bearer {key}"))
                .header("Content-Type", "application/json")
                .send(body.to_string())
                .map_err(|e| e.to_string())
        });
        let (mut written, mut said) = (String::new(), String::new());
        loop {
            token.check()?;
            let line = match lines.recv_timeout(Duration::from_millis(50)) {
                Ok(line) => line.map_err(broken)?,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            };
            let Some(event) = line.strip_prefix("data: ").and_then(|d| serde_json::from_str::<Value>(d).ok()) else { continue };
            written += event["choices"][0]["delta"]["content"].as_str().unwrap_or("");
            let so_far = saying(&written);
            if so_far.len() > said.len() {
                said = so_far;
                if claims(&said) {
                    return Ok(None);
                }
                heard(&said);
            }
        }
        if let Some(s) = self.lock().as_mut() {
            s.used = Instant::now();
        }
        let Ok(Value::Object(mut reply)) = serde_json::from_str::<Value>(&written) else {
            // Cut off at the length limit. What was said still makes sense; half an action does not.
            return if said.is_empty() { Err(broken("it gave an answer I can't read")) } else { Ok(Some(Reply { text: said, action: None, unsure: false })) };
        };
        match reply.remove("do").as_ref().and_then(Value::as_str) {
            Some("talk") => Ok(Some(Reply { text: said, action: None, unsure: false })),
            Some(name) => Ok(Some(Reply { text: String::new(), action: Some((name.to_string(), Value::Object(reply))), unsure: false })),
            None => Err(broken("it gave an answer I can't read")),
        }
    }

    /// Answers in plain words, without choosing an action. For explaining something JARVIS has already read.
    pub fn explain(&self, rules: &str, about: &str, token: &Token, heard: &dyn Fn(&str)) -> Result<String, Fail> {
        let (url, key) = self.wake(token)?;
        let body = json!({
            "messages": [{ "role": "system", "content": rules }, { "role": "user", "content": about }],
            "stream": true, "temperature": 0.2, "max_tokens": 450, "chat_template_kwargs": { "enable_thinking": false },
        });
        let lines = lines(move || {
            ureq::post(format!("{url}/v1/chat/completions"))
                .header("Authorization", &format!("Bearer {key}"))
                .header("Content-Type", "application/json")
                .send(body.to_string())
                .map_err(|e| e.to_string())
        });
        let mut written = String::new();
        loop {
            token.check()?;
            match lines.recv_timeout(Duration::from_millis(50)) {
                Ok(line) => {
                    let line = line.map_err(broken)?;
                    let Some(event) = line.strip_prefix("data: ").and_then(|d| serde_json::from_str::<Value>(d).ok()) else { continue };
                    if let Some(more) = event["choices"][0]["delta"]["content"].as_str().filter(|m| !m.is_empty()) {
                        written += more;
                        heard(&written);
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        if let Some(s) = self.lock().as_mut() {
            s.used = Instant::now();
        }
        if written.trim().is_empty() { Err(broken("it gave no answer")) } else { Ok(written.trim().to_string()) }
    }

    /// Turns speech (a WAV file's bytes) into text. The sound is passed through memory and never saved.
    pub fn hear(&self, sound: Vec<u8>) -> Result<String, String> {
        if !self.can_hear() {
            return Err("Speech recognition is not installed.".into());
        }
        if sound.len() > LONGEST_SOUND || !sound.starts_with(b"RIFF") {
            return Err("That recording can't be used. Keep it under two minutes.".into());
        }
        // Whisper invents words such as "Thank you." when nobody spoke.
        if silent(&sound) {
            return Ok(String::new());
        }
        let (program, model) = self.hearing();
        // Whisper normally examines 30 seconds; half is enough for a short request and takes half the time.
        let window = if sound.len() < 14 * 32_000 { "768" } else { "0" };
        let mut child = Command::new(program)
            .arg("-m")
            .arg(model)
            // "-otxt" is what makes it print the text when the sound is piped in.
            .args(["-f", "-", "-otxt", "-l", "en", "-nt", "-np", "-t", "6", "-ac", window])
            .args(["--prompt", "JARVIS, open Google Chrome. Open VS Code. Search for React documentation. Remind me, handover, notepad, screen recording."])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Speech recognition would not start: {e}"))?;
        let _job = Job::holding(&child);
        let mut input = child.stdin.take().expect("stdin is piped");
        let writer = thread::spawn(move || input.write_all(&sound));
        let mut text = String::new();
        child.stdout.take().expect("stdout is piped").read_to_string(&mut text).map_err(|e| e.to_string())?;
        let ended = child.wait().map_err(|e| e.to_string())?;
        let _ = writer.join();
        if !ended.success() {
            return Err("Speech recognition stopped unexpectedly. Try again.".into());
        }
        Ok(spoken(&text))
    }
}

/// Reads an answer line by line on its own thread, because reading blocks and Cancel must stay instant. Dropping the
/// receiver makes that thread hang up, which stops the model.
pub fn lines(ask: impl FnOnce() -> Result<ureq::http::Response<ureq::Body>, String> + Send + 'static) -> mpsc::Receiver<Result<String, String>> {
    let (send, lines) = mpsc::channel();
    thread::spawn(move || match ask() {
        Ok(r) => {
            for line in BufReader::new(r.into_body().into_reader()).lines() {
                if send.send(line.map_err(|e| e.to_string())).is_err() {
                    return;
                }
            }
        }
        Err(e) => drop(send.send(Err(e))),
    });
    lines
}

/// True when no tenth of a second is louder than a very quiet room. Expects 16-bit samples at 16 kHz after the header.
fn silent(sound: &[u8]) -> bool {
    const QUIET: f64 = 0.004;
    let samples: Vec<f64> =
        sound.get(44..).unwrap_or_default().as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b) as f64 / 32768.0).collect();
    samples.chunks(1600).all(|part| (part.iter().map(|s| s * s).sum::<f64>() / part.len() as f64).sqrt() < QUIET)
}

/// Removes the notes Whisper writes for silence and noise, such as "[BLANK_AUDIO]" or "(wind blowing)".
fn spoken(text: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in text.chars() {
        match c {
            '[' | '(' => depth += 1,
            ']' | ')' => depth = (depth - 1).max(0),
            c if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The only shapes the model can answer in: talk, or one listed action. "do" comes first, so it has to decide before
/// it can speak; when it could speak first, it claimed to have done things it hadn't.
fn choices(may_talk: bool) -> Value {
    let actions: Vec<Value> = serde_json::from_str(TOOLS).expect("the built-in action list is valid");
    let shape = |name: &str, fields: Value, required: &Value| {
        let mut all = json!({ "do": { "const": name } });
        all.as_object_mut().unwrap().extend(fields.as_object().cloned().unwrap_or_default());
        let required: Vec<Value> = std::iter::once(json!("do")).chain(required.as_array().cloned().unwrap_or_default()).collect();
        json!({ "type": "object", "properties": all, "required": required, "additionalProperties": false })
    };
    let mut shapes = vec![];
    if may_talk {
        shapes.push(shape("talk", json!({ "say": { "type": "string" } }), &json!(["say"])));
    }
    shapes.extend(actions.iter().map(|a| {
        let p = &a["parameters"];
        shape(a["name"].as_str().unwrap_or(""), p["properties"].clone(), &p["required"])
    }));
    json!({ "anyOf": shapes })
}

/// The instructions for the model, with one line for each action.
pub fn rules() -> String {
    let actions: Vec<Value> = serde_json::from_str(TOOLS).expect("the built-in action list is valid");
    let lines: Vec<String> = actions
        .iter()
        .map(|a| {
            let fields: Vec<&str> = a["parameters"]["properties"].as_object().into_iter().flatten().map(|(k, _)| k.as_str()).collect();
            format!("- {}({}): {}", a["name"].as_str().unwrap_or(""), fields.join(", "), a["description"].as_str().unwrap_or(""))
        })
        .collect();
    include_str!("ai_rules.txt").replace("{actions}", &lines.join("\n"))
}

/// True when talk claims a finished or promised action, such as "I have noted that" or "I'll remind you". Talking
/// changes nothing, so any such claim is false.
// shortcut: English patterns only, so an unusual wording can slip through; extend the lists when one does.
fn claims(said: &str) -> bool {
    const DID: [&str; 22] = [
        "added", "set", "noted", "saved", "stored", "marked", "deleted", "removed", "created", "scheduled", "updated", "finished",
        "completed", "remembered", "forgotten", "opened", "written", "prepared", "recorded", "changed", "started", "made",
    ];
    const WILL: [&str; 9] = ["call", "remember", "remind", "add", "save", "note", "delete", "remove", "schedule"];
    let lower = said.to_lowercase().replace('\u{2019}', "'");
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).collect();
    (0..words.len()).any(|i| {
        let after = |n: usize, list: &[&str]| words.iter().skip(i + n).take(3).any(|w| list.contains(w));
        match (words[i], words.get(i + 1)) {
            ("i've", _) => after(1, &DID),
            ("i", Some(&"have")) => after(2, &DID) && words.get(i + 2) != Some(&"not"),
            ("i'll", _) => after(1, &WILL),
            ("i", Some(&"will")) => after(2, &WILL) && words.get(i + 2) != Some(&"not"),
            _ => false,
        }
    })
}

/// The words of a "talk" answer that is still being written, with JSON escapes undone.
fn saying(written: &str) -> String {
    let Some((head, tail)) = written.split_once("\"say\"") else { return String::new() };
    let Some(start) = tail.find('"').filter(|_| head.contains("\"talk\"")) else { return String::new() };
    let body = &tail[start + 1..];
    let mut end = body.len();
    let mut escaped = false;
    for (i, c) in body.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => {
                end = i;
                break;
            }
            _ => {}
        }
    }
    // An escape cut in half can't be read yet, so leave it for the next piece.
    (0..=6).filter_map(|cut| body.get(..end.checked_sub(cut)?)).find_map(|b| serde_json::from_str(&format!("\"{b}\"")).ok()).unwrap_or_default()
}

fn secret() -> Result<String, Fail> {
    let mut bytes = [0u8; 32];
    let status = unsafe {
        BCryptGenRandom(std::ptr::null_mut(), bytes.as_mut_ptr(), bytes.len() as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG)
    };
    if status != 0 {
        return Err(broken("Windows gave no random key"));
    }
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Turns the model's proposal into the same plan a typed request would give, or explains what is missing.
pub fn plan(name: &str, args: &Value, request: &str, now: &ZonedDateTime) -> Result<Intent, Fail> {
    let unclear = || Fail::Error("I'm not sure what you want me to do.".into(), "Say it another way.".into());
    let text = |key: &str| args[key].as_str().map(str::trim).filter(|s| !s.is_empty());
    let need = |key: &str| text(key).ok_or_else(unclear);
    let number = || args["number"].as_i64().ok_or_else(unclear);
    let intent = |tool, args| Ok(Intent { tool, args });
    match name {
        "system_status" => intent("system.status", json!({})),
        "open_app" => intent("app.open", json!({ "app": need("app")? })),
        "search_web" => intent("web.search", json!({ "query": need("query")?, "site": text("site").unwrap_or("google") })),
        "play" => intent("web.play", json!({ "query": need("query")? })),
        "look_up" => intent("web.research", json!({ "question": need("question")? })),
        "open_site" => intent("web.open", json!({ "site": need("site")? })),
        "read_page" => intent("web.read", json!({ "url": need("url")? })),
        "look_at_screen" => intent("screen.explain", json!({ "question": text("question").unwrap_or("What is on the screen?") })),
        "point_at" => intent("screen.point", json!({ "what": need("what")? })),
        "guide_me" => intent("screen.guide", json!({ "goal": need("goal")? })),
        "clear_highlights" => intent("screen.clear", json!({})),
        "record_screen" => match need("action")? {
            "start" => intent("record.start", json!({ "what": text("what").unwrap_or("screen") })),
            "stop" => intent("record.stop", json!({})),
            "pause" => intent("record.pause", json!({ "on": true })),
            "resume" => intent("record.pause", json!({ "on": false })),
            _ => Err(unclear()),
        },
        "open_folder" => intent("path.open", json!({ "place": need("folder")? })),
        "open_latest" => intent("path.latest", json!({ "kind": need("kind")?, "place": text("folder").unwrap_or("") })),
        "open_project" => intent("project.open", json!({ "name": need("project")? })),
        "arrange_window" => intent("app.window", json!({ "app": need("app")?, "how": need("how")? })),
        "set_volume" => intent("sound.volume", json!({ "to": need("to")? })),
        "press_button" => {
            let on = match text("state") { Some("on") => json!(true), Some("off") => json!(false), _ => Value::Null };
            intent("input.press", json!({ "what": need("name")?, "on": on }))
        }
        "type_text" => intent("input.type", json!({ "text": need("text")?, "into": text("into") })),
        "use_mouse" => intent("input.mouse", json!({ "how": need("action")?, "what": text("what").unwrap_or(""), "to": text("to"), "amount": args["amount"].as_i64() })),
        "select_text" => intent("input.select", json!({ "text": need("text")? })),
        "press_key" => intent("input.key", json!({ "key": need("key")?.to_lowercase() })),
        "write_on_screen" => intent("answer.show", json!({ "text": need("text")? })),
        "look_in_documents" => intent("knowledge.ask", json!({ "question": need("question")?, "words": text("words").unwrap_or("") })),
        "recent_activity" => intent("history.recent", json!({ "about": text("about").unwrap_or("") })),
        "hand_control" => intent("hands.open", json!({ "mode": need("mode")? })),
        "float" => intent("view.open", json!({ "kind": need("kind")?, "what": text("what").unwrap_or("") })),
        "start_job" => intent("job.run", json!({ "goal": need("goal")? })),
        "job_control" => intent("job.control", json!({ "do": need("action")? })),
        "panel" => intent("panel", json!({ "do": need("action")? })),
        "stop_everything" => intent("stop", json!({})),
        "find_files" => intent("files.search", json!({ "name": need("name")? })),
        "remember" => intent("memory.save", json!({ "content": need("fact")? })),
        "forget" => intent("memory.forget", json!({ "id": number()? })),
        "add_task" => {
            let task = need("task")?;
            // The model repeats the owner's words for the time; the fixed rules turn them into a date. Words the owner
            // never said, such as "now", were made up and don't count.
            let time = text("time").filter(|t| request.to_lowercase().contains(&t.to_lowercase()));
            let (task, due) = match time {
                Some(time) => {
                    let due = when::split(time, now).1.or_else(|| when::split(&format!("at {time}"), now).1);
                    (task.to_string(), due)
                }
                None => when::split(task, now),
            };
            intent("todo.add", json!({ "text": task, "due": due, "reminder": time.is_some() }))
        }
        "finish_task" => intent("todo.done", json!({ "id": number()?, "done": true })),
        "delete_task" => intent("todo.delete", json!({ "id": number()? })),
        "weather" => intent("weather", json!({})),
        "list_projects" => intent("project.list", json!({})),
        "project_status" => intent("project.status", json!({ "name": need("project")? })),
        "write_handover" => {
            intent("project.handover", json!({ "name": need("project")?, "note": text("next_step").unwrap_or("") }))
        }
        "recall" => intent("memory.search", json!({ "query": text("about").unwrap_or("") })),
        "list_tasks" => intent("todo.list", json!({})),
        _ => Err(unclear()),
    }
}

/// The folder the AI lives in on the owner's laptop. Without it JARVIS works as before, with fixed phrases.
pub fn default_folder() -> &'static Path {
    Path::new(r"D:\sayem\jarvis-ai")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_proposal_becomes_the_same_plan_as_typing_it() {
        let now: ZonedDateTime = "2026-12-26T13:30:00[Asia/Dhaka]".parse().unwrap();
        for (name, args, typed) in [
            ("add_task", json!({"task": "call Rafi", "time": "tomorrow at 9"}), "remind me to call Rafi tomorrow at 9"),
            ("add_task", json!({"task": "call Rafi", "time": "6 pm"}), "remind me to call Rafi at 6 pm"),
            ("open_app", json!({"app": "notepad"}), "open notepad"),
            ("delete_task", json!({"number": 2}), "delete task 2"),
            ("list_projects", json!({}), "my projects"),
        ] {
            assert_eq!(plan(name, &args, typed, &now).ok(), crate::intent::parse(typed, &now), "{name} {args}");
        }
        for (name, args) in [
            ("run_command", json!({"command": "del *"})),
            ("open_app", json!({"app": 5})),
            ("delete_task", json!({"number": "all"})),
            ("remember", json!({"fact": "  "})),
        ] {
            assert!(plan(name, &args, "", &now).is_err(), "{name} {args}");
        }
    }

    #[test]
    fn every_listed_action_is_understood() {
        let now: ZonedDateTime = "2026-12-26T13:30:00[Asia/Dhaka]".parse().unwrap();
        let args = json!({"app": "notepad", "name": "x", "fact": "x", "number": 1, "task": "x", "project": "x", "query": "x", "question": "x", "site": "x", "url": "x", "what": "x",
            "goal": "x", "key": "enter", "action": "start", "folder": "x", "kind": "x", "how": "x", "to": "x", "text": "x", "mode": "air"});
        for action in crate::live::actions().as_array().unwrap() {
            assert!(action["parameters"]["properties"].get("do").is_none(), "\"do\" already names the action itself: {action}");
            let found = plan(action["name"].as_str().unwrap(), &args, "", &now).unwrap_or_else(|_| panic!("{action}"));
            assert!(crate::tools::find(found.tool).is_some(), "{action}");
        }
    }

    #[test]
    fn a_made_up_time_is_ignored() {
        let now: ZonedDateTime = "2026-12-26T13:30:00[Asia/Dhaka]".parse().unwrap();
        let p = plan("add_task", &json!({"task": "write the script", "time": "now"}), "put write the script on my list", &now);
        assert_eq!(p.ok().unwrap().args, json!({"text": "write the script", "due": null, "reminder": false}));
    }

    #[test]
    fn reads_speech_while_it_is_being_written() {
        let whole = r#"{"do":"talk","say":"He said \"hi\" \u2014 ok"}"#;
        let mut last = String::new();
        for i in 0..=whole.len() {
            let now = saying(&whole[..i]);
            assert!(now.starts_with(&last), "{last:?} then {now:?}");
            last = now;
        }
        assert_eq!(last, "He said \"hi\" \u{2014} ok");
        assert_eq!(saying(r#"{"do":"remember","fact":"I "say" so"#), "");
        assert!(choices(true).to_string().starts_with(r#"{"anyOf":[{"type":"object","properties":{"do":"#));
    }

    #[test]
    fn spots_claims_of_things_never_done() {
        for lie in ["Your birthday is the fourth of May. I have noted that down.", "I've added it.", "Sure, I\u{2019}ll remind you at six.", "I have just set a reminder", "I will save that.", "Understood. I will call it the portal from now on."] {
            assert!(claims(lie), "{lie}");
        }
        for fine in ["You have two tasks: write the intro and send the invoice.", "I have two ideas for you.", "I can add that if you like.", "I have not saved anything.", "I will not remember that.", "Would you like me to remind you?", "You set a reminder for six."] {
            assert!(!claims(fine), "{fine}");
        }
    }

    #[test]
    fn drops_the_notes_for_silence() {
        assert_eq!(spoken("\n [BLANK_AUDIO] \n"), "");
        assert_eq!(spoken(" Open notepad. (keyboard clicking)\n"), "Open notepad.");
    }
}
