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

pub(crate) const NO_WINDOW: u32 = 0x0800_0000;
/// The model gives its memory back after this long without use.
const IDLE: Duration = Duration::from_secs(5 * 60);
const LOAD_LIMIT: Duration = Duration::from_secs(60);
/// 16-bit mono sound at 16 kHz: about two minutes.
const LONGEST_SOUND: usize = 4_000_000;
const TOOLS: &str = include_str!("ai_tools.json");

/// Windows ends every program in the job when the handle closes, even if JARVIS crashes.
pub(crate) struct Job(HANDLE);
unsafe impl Send for Job {}

impl Job {
    pub(crate) fn holding(child: &Child) -> Option<Job> {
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
    /// Whether what it has read last begins with the rules, so that the next request goes on from there.
    knows_rules: bool,
    /// Whether a request has used it.
    asked: bool,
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
}

fn broken(why: impl std::fmt::Display) -> Fail {
    Fail::Error(format!("The AI on this computer had a problem: {why}"), "Try again. Typed commands still work without it.".into())
}

/// Asks the server something and returns its answer as JSON.
fn call(url: &str, key: &str, path: &str, body: Value) -> Option<Value> {
    let answer = ureq::post(format!("{url}{path}")).header("Authorization", &format!("Bearer {key}")).header("Content-Type", "application/json").send(body.to_string()).ok()?;
    serde_json::from_str(&answer.into_body().read_to_string().ok()?).ok()
}

impl Brain {
    /// Where the state after reading the rules is kept. Reading them takes about six seconds on a laptop, loading this a
    /// twentieth of one. It holds the rules only, nothing of the owner. Its name changes with the rules and the model.
    fn state(&self) -> Option<(PathBuf, String)> {
        use std::hash::{Hash, Hasher};
        let folder = self.folder.join("state");
        std::fs::create_dir_all(&folder).ok()?;
        let mut h = std::hash::DefaultHasher::new();
        rules().hash(&mut h);
        for file in [self.model(), self.program()] {
            let facts = std::fs::metadata(file).ok()?;
            (facts.len(), facts.modified().ok()).hash(&mut h);
        }
        Some((folder, format!("rules-{:016x}.bin", h.finish())))
    }

    /// Reads the rules ahead of the first request, once after an update, and gives the memory back at once.
    pub fn prepare(&self) {
        if !self.can_think() || self.state().is_none_or(|(folder, name)| folder.join(name).is_file()) || self.lock().is_some() {
            return;
        }
        if self.wake(&Token::new(Duration::from_secs(120))).is_ok() {
            let mut slot = self.lock();
            // Unless somebody has asked for something meanwhile.
            if slot.as_ref().is_some_and(|s| !s.asked) {
                *slot = None;
            }
        }
    }

    /// Makes the server know the rules: from the kept state, or by reading them once and keeping it.
    fn learn(&self, url: &str, key: &str) -> bool {
        let Some((folder, name)) = self.state() else { return false };
        if folder.join(&name).is_file() && call(url, key, "/slots/0?action=restore", json!({ "filename": name })).is_some_and(|a| a["n_restored"].as_u64().unwrap_or(0) > 0) {
            return true;
        }
        const HERE: &str = "@@HERE@@";
        let messages = json!([{ "role": "system", "content": rules() }, { "role": "user", "content": HERE }]);
        let whole = call(url, key, "/apply-template", json!({ "messages": messages, "chat_template_kwargs": { "enable_thinking": false } }));
        let Some(start) = whole.as_ref().and_then(|w| w["prompt"].as_str()).and_then(|p| p.split(HERE).next()) else { return false };
        if call(url, key, "/completion", json!({ "prompt": start, "n_predict": 0, "cache_prompt": true })).is_none() {
            return false;
        }
        if call(url, key, "/slots/0?action=save", json!({ "filename": name })).is_some_and(|a| a["n_saved"].as_u64().unwrap_or(0) > 0) {
            // The states of older rules are of no use any more.
            for old in std::fs::read_dir(&folder).into_iter().flatten().flatten().filter(|f| f.file_name().to_str().is_some_and(|n| n.starts_with("rules-") && n.ends_with(".bin") && n != name)) {
                let _ = std::fs::remove_file(old.path());
            }
        }
        true
    }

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
        let mut command = Command::new(self.program());
        if let Some((folder, _)) = self.state() {
            command.arg("--slot-save-path").arg(folder);
        }
        let child = command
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
        let mut server = Server { child, _job: job, url: format!("http://127.0.0.1:{port}"), key, used: Instant::now(), knows_rules: false, asked: false };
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
        server.knows_rules = self.learn(&server.url, &server.key);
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
            None => self.answer(&messages, false, token, heard)?.ok_or_else(|| broken("it could not decide what to do")),
        }
    }

    fn answer(&self, messages: &Value, may_talk: bool, token: &Token, heard: &dyn Fn(&str)) -> Result<Option<Reply>, Fail> {
        let (url, key) = self.wake(token)?;
        // After explaining something it has other words in mind.
        if let Some(s) = self.lock().as_mut() { s.asked = true; }
        if self.lock().as_ref().is_some_and(|s| !s.knows_rules) {
            let knows = self.learn(&url, &key);
            if let Some(s) = self.lock().as_mut() { s.knows_rules = knows; }
        }
        let body = json!({
            "messages": messages, "stream": true, "temperature": 0.3, "max_tokens": 600,
            "grammar": choices(may_talk),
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
                if crate::truth::claims(&said) {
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
            return if said.is_empty() { Err(broken("it gave an answer I can't read")) } else { Ok(Some(Reply { text: said, action: None })) };
        };
        match reply.remove("do").as_ref().and_then(Value::as_str) {
            Some("talk") => Ok(Some(Reply { text: said, action: None })),
            Some(name) => Ok(Some(Reply { text: String::new(), action: Some((name.to_string(), Value::Object(reply))) })),
            None => Err(broken("it gave an answer I can't read")),
        }
    }

    /// Answers in plain words, without choosing an action. For explaining something JARVIS has already read.
    pub fn explain(&self, rules: &str, about: &str, token: &Token, heard: &dyn Fn(&str)) -> Result<String, Fail> {
        let (url, key) = self.wake(token)?;
        if let Some(s) = self.lock().as_mut() { s.knows_rules = false; s.asked = true; }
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
    pub fn hear(&self, sound: Vec<u8>, words: &[String], careful: bool) -> Result<String, String> {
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
        let (program, mut model) = self.hearing();
        let larger = model.with_file_name("ggml-small-q5_1.bin");
        if careful && larger.is_file() {
            model = larger;
        }
        // Whisper normally examines 30 seconds; half is enough for a short request and takes half the time.
        let window = if sound.len() < 14 * 32_000 { "768" } else { "0" };
        let mut child = Command::new(program)
            .arg("-m")
            .arg(model)
            // "-otxt" is what makes it print the text when the sound is piped in.
            .args(["-f", "-", "-otxt", "-l", "en", "-nt", "-np", "-t", "6", "-ac", window])
            // Written like something that was just said, because it goes on in the same style. Its memory is short, so the
            // owner's own words come first and the rest is cut.
            .arg("--prompt").arg(format!("JARVIS, open Google Chrome. Search for React documentation. Remind me, handover, screen recording. {}.", words.iter().take(40).cloned().collect::<Vec<_>>().join(", ")))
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

/// The only answers the AI on this computer can write: talking, or one of the actions with its fields. "do" comes first, so
/// it has to decide before it can speak; when it could speak first, it claimed to have done things it hadn't. A grammar instead of
/// a JSON schema, because a schema lets it write spaces and line breaks, and each of them costs a tenth of a second.
fn choices(may_talk: bool) -> String {
    let actions: Vec<Value> = serde_json::from_str(TOOLS).expect("the built-in action list is valid");
    let quoted = |t: &str| json!(t).to_string();
    let mut shapes = vec![];
    if may_talk {
        shapes.push(format!("{} text \"}}\"", quoted("{\"do\":\"talk\",\"say\":")));
    }
    for a in &actions {
        let (fields, required) = (&a["parameters"]["properties"], a["parameters"]["required"].as_array().cloned().unwrap_or_default());
        let mut shape = quoted(&format!("{{\"do\":{}", a["name"]));
        for (name, field) in fields.as_object().into_iter().flatten() {
            let value = match (field["enum"].as_array(), field["type"].as_str()) {
                (Some(all), _) => format!("({})", all.iter().map(|v| quoted(&v.to_string())).collect::<Vec<_>>().join(" | ")),
                (None, Some("integer")) => "number".to_string(),
                _ => "text".to_string(),
            };
            let one = format!("{} {value}", quoted(&format!(",{}:", json!(name))));
            shape += &if required.contains(&json!(name)) { format!(" {one}") } else { format!(" ({one})?") };
        }
        shapes.push(format!("{shape} \"}}\""));
    }
    format!("root ::= {}\nnumber ::= [0-9]{{1,9}}\ntext ::= \"\\\"\" letter* \"\\\"\"\nletter ::= [^\"\\\\\\x7F\\x00-\\x1F] | \"\\\\\" ([\"\\\\bfnrt/] | \"u\" [0-9a-fA-F]{{4}})\n", shapes.join(" | "))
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
    include_str!("ai_rules.txt").replace("{creator}", crate::tools::CREATOR.trim()).replace("{actions}", &lines.join("\n"))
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
        "ask_provider" => intent("chat", json!({ "question": need("question")? })),
        "open_site" => intent("web.open", json!({ "site": need("site")? })),
        "read_page" => intent("web.read", json!({ "url": need("url")? })),
        "look_at_screen" => intent("screen.explain", json!({ "question": text("question").unwrap_or("What is on the screen?") })),
        "point_at" => intent("screen.point", json!({ "what": need("what")?, "shape": text("shape"), "note": text("note") })),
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
            intent("input.press", json!({ "what": need("name")?, "on": on, "expect": text("expect") }))
        }
        "change_value" => {
            let set: Vec<Value> = args["changes"].as_array().ok_or_else(unclear)?.iter().map(|c| {
                let to = c["to"].as_str().map(String::from).or(c["to"].as_f64().map(crate::session::trim));
                let mut one = json!({ "control": c["control"].as_str().filter(|n| !n.trim().is_empty()) });
                if let Some(to) = to { one["to"] = json!(to); } else { one["by"] = c["by"].clone(); one["from"] = c["from"].clone(); }
                one
            }).collect();
            if set.is_empty() || set.len() > 12 || set.iter().any(|c| c["to"].is_null() && !c["by"].is_number()) {
                return Err(unclear());
            }
            intent("input.set", json!({ "set": set, "keep": args["keep"].as_array().cloned().unwrap_or_default(), "correct": args["corrects"] == true }))
        }
        "choose_video" => {
            let mut out = json!({ "topic": need("topic")?, "pick": text("pick").unwrap_or("first") });
            for (from, to) in [("under_minutes", "under"), ("over_minutes", "over")] {
                if let Some(n) = args[from].as_f64().filter(|n| *n > 0.0) { out[to] = json!((n * 60.0) as i64); }
            }
            if let Some(l) = text("language") { out["language"] = json!(l); }
            intent("video.find", out)
        }
        "type_text" => intent("input.type", json!({ "text": need("text")?, "into": text("into") })),
        "use_mouse" => intent("input.mouse", json!({ "how": need("action")?, "what": text("what").unwrap_or(""), "to": text("to"), "amount": args["amount"].as_i64(), "expect": text("expect") })),
        "select_text" => intent("input.select", json!({ "text": need("text")? })),
        "press_key" => intent("input.key", json!({ "key": need("key")?.to_lowercase(), "expect": text("expect") })),
        "write_on_screen" => intent("answer.show", json!({ "text": need("text")? })),
        "look_in_documents" => intent("knowledge.ask", json!({ "question": need("question")?, "words": text("words").unwrap_or("") })),
        "recent_activity" => intent("history.recent", json!({ "about": text("about").unwrap_or("") })),
        "hand_control" => intent("hands.open", json!({ "mode": need("mode")? })),
        "float" => intent("view.open", json!({ "kind": need("kind")?, "what": text("what").unwrap_or("") })),
        "start_job" => intent("job.run", json!({ "goal": need("goal")? })),
        "job_control" => intent("job.control", json!({ "do": if args["action"] == "change" { format!("change:{}", need("to")?) } else { need("action")?.to_string() } })),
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
        "browser_tabs" => intent("browser.tabs", json!({})),
        "browser_navigate" => {
            let mut out = json!({ "url": need("url")? });
            if let Some(tab) = text("tab") { out["tab"] = json!(tab); }
            intent("browser.open", out)
        }
        "browser_read" => {
            let mut out = json!({});
            if let Some(tab) = text("tab") { out["tab"] = json!(tab); }
            intent("browser.read", out)
        }
        "browser_click" => {
            let mut out = json!({ "text": need("what")?, "index": number().or_else(|_| text("index").and_then(|i| i.parse().ok()).ok_or_else(unclear)).unwrap_or(1) });
            if let Some(role) = text("role") { out["role"] = json!(role); }
            if let Some(tab) = text("tab") { out["tab"] = json!(tab); }
            intent("browser.click", out)
        }
        "browser_type" => {
            let mut out = json!({ "text": need("text")?, "into": text("into").unwrap_or("") });
            if let Some(tab) = text("tab") { out["tab"] = json!(tab); }
            intent("browser.type", out)
        }
        "browser_scroll" => {
            let mut out = json!({ "how": need("how")? });
            if let Some(n) = args["amount"].as_i64() { out["amount"] = json!(n); }
            if let Some(tab) = text("tab") { out["tab"] = json!(tab); }
            intent("browser.scroll", out)
        }
        "browser_screenshot" => {
            let mut out = json!({});
            if let Some(tab) = text("tab") { out["tab"] = json!(tab); }
            intent("browser.screenshot", out)
        }
        "mcp_list_servers" => intent("mcp.servers", json!({})),
        "mcp_call" => {
            let arguments = match &args["arguments"] {
                Value::Object(_) => args["arguments"].clone(),
                Value::String(text) if !text.trim().is_empty() => serde_json::from_str(text).unwrap_or(json!({})),
                _ => json!({}),
            };
            intent("mcp.call", json!({ "server": need("server")?, "tool": need("tool")?, "arguments": arguments }))
        }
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
            "goal": "x", "changes": [{"control": "x", "to": "1"}], "topic": "x", "key": "enter", "action": "start", "folder": "x", "kind": "x", "how": "down", "to": "x", "text": "x", "mode": "air",
            "into": "x", "role": "button", "tab": "x", "server": "x", "tool": "x", "arguments": {}});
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
        let all = choices(true);
        assert!(all.starts_with(r#"root ::= "{\"do\":\"talk\",\"say\":" text "}" | "#) && !choices(false).contains("talk"));
        // A field that isn't needed may be left out, and a choice has only its own values.
        assert!(all.contains(r#""{\"do\":\"add_task\"" ",\"task\":" text (",\"time\":" text)? "}""#), "{all}");
        assert!(all.contains(r#"(",\"site\":" ("\"google\"" | "\"youtube\"""#), "{all}");
    }

    #[test]
    fn drops_the_notes_for_silence() {
        assert_eq!(spoken("\n [BLANK_AUDIO] \n"), "");
        assert_eq!(spoken(" Open notepad. (keyboard clicking)\n"), "Open notepad.");
    }
}
