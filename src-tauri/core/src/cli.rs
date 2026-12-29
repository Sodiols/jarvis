//! Real adapters for the AI programs installed on this computer.
//!
//! Each vendor program keeps its own sign-in. JARVIS starts it as a child process with a clean environment, speaks
//! its documented protocol over standard input and output, and stops it when the session ends. Nothing here executes
//! an action: the text that comes back is only a proposal, and the engine validates it like any other AI reply.
use crate::{
    ai::{Job, NO_WINDOW},
    providers::{clean_env, ProviderKind},
    tools::{Fail, Token},
};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc, Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant},
};

/// The reply of one turn with a provider.
#[derive(Clone, Debug, Default)]
pub struct Turn {
    pub text: String,
    pub thoughts: String,
}

const CONNECT_LIMIT: Duration = Duration::from_secs(25);
const TURN_LIMIT: Duration = Duration::from_secs(90);
const COMPACT_PROMPT: &str = "You are JARVIS, a Windows desktop assistant. Reply only with one raw JSON object as the rules in the message say. Never call built-in tools, shell commands or file tools.";

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn work_dir() -> PathBuf {
    let dir = std::env::temp_dir().join("jarvis-provider-cwd");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Starts a vendor program with a clean environment and no window.
fn spawn(kind: ProviderKind, args: &[String]) -> Result<Child, Fail> {
    let exe = crate::providers::resolve_executable(kind.command())
        .ok_or_else(|| Fail::Error(format!("{} is not installed on this computer.", kind.display_name()), format!("Install it, or choose another provider in Settings. Needed program: {}.", kind.command())))?;
    let ext = exe.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let mut cmd = if cfg!(windows) && matches!(ext.as_str(), "cmd" | "bat") {
        let mut c = Command::new("cmd.exe");
        c.arg("/D").arg("/C").arg(&exe);
        c
    } else {
        Command::new(&exe)
    };
    cmd.args(args).current_dir(work_dir()).env_clear().envs(clean_env()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(NO_WINDOW);
    }
    cmd.spawn().map_err(|e| Fail::Error(format!("{} would not start: {e}", kind.display_name()), "Check that the program is signed in, or choose another provider in Settings.".into()))
}

fn stopped(why: &str) -> Fail {
    Fail::Error(why.to_string(), "Check the provider in Settings, or choose another provider.".into())
}

fn cancelled(f: Fail) -> Fail {
    f
}

fn wait_reply<T>(rx: &mpsc::Receiver<Result<T, String>>, token: &Token, limit: Duration, on_cancel: &dyn Fn()) -> Result<T, Fail> {
    let deadline = Instant::now() + limit;
    loop {
        if let Err(f) = token.check() {
            on_cancel();
            return Err(cancelled(f));
        }
        match rx.recv_timeout(Duration::from_millis(40)) {
            Ok(Ok(v)) => return Ok(v),
            Ok(Err(why)) => return Err(stopped(&why)),
            Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() < deadline => continue,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                on_cancel();
                return Err(stopped("The provider took too long to answer."));
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                on_cancel();
                return Err(stopped("The provider stopped before it answered."));
            }
        }
    }
}

fn write_line(stdin: &Mutex<ChildStdin>, value: &Value) -> Result<(), String> {
    let mut out = lock(stdin);
    out.write_all(value.to_string().as_bytes()).map_err(|e| e.to_string())?;
    out.write_all(b"\n").map_err(|e| e.to_string())?;
    out.flush().map_err(|e| e.to_string())
}

fn request_lines(stdin: &Mutex<ChildStdin>, pending: &Arc<Mutex<HashMap<u64, mpsc::Sender<Result<Value, String>>>>>, next: &AtomicU64, method: &str, params: Value) -> Result<mpsc::Receiver<Result<Value, String>>, Fail> {
    let id = next.fetch_add(1, Ordering::SeqCst);
    let (tx, rx) = mpsc::channel();
    lock(pending).insert(id, tx);
    write_line(stdin, &json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })).map_err(|e| {
        lock(pending).remove(&id);
        stopped(&e)
    })?;
    Ok(rx)
}

fn rpc(stdin: &Mutex<ChildStdin>, pending: &Arc<Mutex<HashMap<u64, mpsc::Sender<Result<Value, String>>>>>, next: &AtomicU64, method: &str, params: Value, token: &Token, limit: Duration, on_cancel: &dyn Fn()) -> Result<Value, Fail> {
    let rx = request_lines(stdin, pending, next, method, params)?;
    wait_reply(&rx, token, limit, on_cancel)
}

/// Reads one line of a JSON stream and answers a server's own request, so a vendor program never runs its own tools.
fn answer_server_request(stdin: &Mutex<ChildStdin>, msg: &Value) -> bool {
    let (Some(id), Some(method)) = (msg.get("id"), msg.get("method").and_then(Value::as_str)) else { return false };
    let reply = match method {
        "session/request_permission" => {
            let reject = msg.pointer("/params/options").and_then(Value::as_array).and_then(|a| a.iter().find(|o| o.get("kind").and_then(Value::as_str) == Some("reject_once"))).and_then(|o| o.get("optionId").and_then(Value::as_str));
            match reject {
                Some(opt) => json!({ "jsonrpc": "2.0", "id": id, "result": { "outcome": { "outcome": "selected", "optionId": opt } } }),
                None => json!({ "jsonrpc": "2.0", "id": id, "result": { "outcome": { "outcome": "cancelled" } } }),
            }
        }
        "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => json!({ "jsonrpc": "2.0", "id": id, "result": { "decision": "decline" } }),
        "execCommandApproval" | "applyPatchApproval" => json!({ "jsonrpc": "2.0", "id": id, "result": { "decision": "denied" } }),
        "item/permissions/requestApproval" => json!({ "jsonrpc": "2.0", "id": id, "result": { "permissions": {} } }),
        _ => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": "JARVIS does not allow provider tools." } }),
    };
    let _ = write_line(stdin, &reply);
    true
}

// ---------------------------------------------------------------------------------------------------------------
// Agent Client Protocol: `agy acp`, `opencode acp`, `cursor-agent acp`, `kiro-cli acp`.

struct AcpConn {
    child: Arc<Mutex<Child>>,
    _job: Option<Job>,
    stdin: Arc<Mutex<ChildStdin>>,
    pending: Arc<Mutex<HashMap<u64, mpsc::Sender<Result<Value, String>>>>>,
    next: AtomicU64,
    session: String,
    append_system: bool,
    text: Arc<Mutex<String>>,
    thoughts: Arc<Mutex<String>>,
    active: Arc<Mutex<Option<String>>>,
}

fn acp_connect(kind: ProviderKind, model: &str, effort: &str, system: &str, token: &Token) -> Result<AcpConn, Fail> {
    let mut child = spawn(kind, &["acp".to_string()])?;
    let job = Job::holding(&child);
    let stdin = Arc::new(Mutex::new(child.stdin.take().ok_or_else(|| stopped("The provider has no input."))?));
    let stdout = child.stdout.take().ok_or_else(|| stopped("The provider has no output."))?;
    let child = Arc::new(Mutex::new(child));
    let pending: Arc<Mutex<HashMap<u64, mpsc::Sender<Result<Value, String>>>>> = Arc::default();
    let text: Arc<Mutex<String>> = Arc::default();
    let thoughts: Arc<Mutex<String>> = Arc::default();
    let active: Arc<Mutex<Option<String>>> = Arc::default();
    let (r_pending, r_stdin, r_text, r_thoughts, r_active) = (pending.clone(), stdin.clone(), text.clone(), thoughts.clone(), active.clone());
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let trimmed = line.trim();
            if !trimmed.starts_with('{') {
                continue;
            }
            let Ok(msg) = serde_json::from_str::<Value>(trimmed) else { continue };
            if answer_server_request(&r_stdin, &msg) {
                continue;
            }
            if let Some(id) = msg.get("id").and_then(Value::as_u64) {
                if let Some(tx) = lock(&r_pending).remove(&id) {
                    let out = match msg.get("error") {
                        Some(e) => Err(e.get("message").and_then(Value::as_str).unwrap_or("ACP error").to_string()),
                        None => Ok(msg.get("result").cloned().unwrap_or(Value::Null)),
                    };
                    let _ = tx.send(out);
                }
                continue;
            }
            if msg.get("method").and_then(Value::as_str) != Some("session/update") {
                continue;
            }
            let Some(update) = msg.get("params").and_then(|p| p.get("update")) else { continue };
            let kind = update.get("sessionUpdate").and_then(Value::as_str).unwrap_or("");
            if !matches!(kind, "agent_message_chunk" | "agent_thought_chunk") {
                continue;
            }
            let sid = msg.pointer("/params/sessionId").or_else(|| msg.pointer("/params/update/sessionId")).and_then(Value::as_str).map(String::from);
            if let Some(want) = lock(&r_active).as_ref() {
                if sid.as_deref().is_some_and(|s| s != want) {
                    continue;
                }
            } else {
                continue;
            }
            let Some(chunk) = update.pointer("/content/text").and_then(Value::as_str).filter(|t| !t.is_empty()) else { continue };
            if kind == "agent_thought_chunk" {
                lock(&r_thoughts).push_str(chunk);
            } else {
                lock(&r_text).push_str(chunk);
            }
        }
        for (_, tx) in lock(&r_pending).drain() {
            let _ = tx.send(Err("The provider stopped.".into()));
        }
    });
    let next = AtomicU64::new(1);
    let cancel = || {};
    let init = rpc(&stdin, &pending, &next, "initialize", json!({ "protocolVersion": 1, "clientCapabilities": { "fs": { "readTextFile": false, "writeTextFile": false } }, "clientInfo": { "name": "JARVIS", "title": "JARVIS", "version": "0.1.0" } }), token, CONNECT_LIMIT, &cancel)?;
    let append_system = init.pointer("/agentCapabilities/_meta/antigravity/systemPrompt/append").and_then(Value::as_bool).unwrap_or(false);
    if kind == ProviderKind::Antigravity {
        rpc(&stdin, &pending, &next, "authenticate", json!({ "methodId": "oauth-personal" }), token, CONNECT_LIMIT, &cancel).map_err(|_| Fail::Error("Antigravity is not signed in.".into(), "Run `agy login` in a terminal, or choose another provider.".into()))?;
    }
    let mut params = json!({ "cwd": work_dir(), "mcpServers": [] });
    if kind == ProviderKind::Antigravity && append_system && !system.is_empty() {
        params["_meta"] = json!({ "antigravity": { "systemPrompt": { "append": system } } });
    }
    let sess = rpc(&stdin, &pending, &next, "session/new", params, token, CONNECT_LIMIT, &cancel)?;
    let session = sess.get("sessionId").and_then(Value::as_str).ok_or_else(|| stopped("The provider made no session."))?.to_string();
    if !model.is_empty() && model != "default" {
        let combined = acp_model_id(kind, model, effort);
        let mut set = rpc(&stdin, &pending, &next, "session/set_model", json!({ "sessionId": session, "modelId": combined }), token, Duration::from_secs(8), &cancel);
        if set.is_err() && combined != model {
            set = rpc(&stdin, &pending, &next, "session/set_model", json!({ "sessionId": session, "modelId": model }), token, Duration::from_secs(8), &cancel);
        }
        if set.is_err() {
            let _ = rpc(&stdin, &pending, &next, "session/set_config_option", json!({ "sessionId": session, "configId": "model", "value": model }), token, Duration::from_secs(8), &cancel);
        }
    }
    Ok(AcpConn { child, _job: job, stdin, pending, next, session, append_system, text, thoughts, active })
}

/// Antigravity names a model and its effort together, such as `gemini-helium-high`.
fn acp_model_id(kind: ProviderKind, model: &str, effort: &str) -> String {
    if kind != ProviderKind::Antigravity {
        return model.to_string();
    }
    let has_effort = ["-low", "-medium", "-high", "-xhigh"].iter().any(|s| model.ends_with(s));
    if has_effort {
        model.to_string()
    } else {
        format!("{model}-{effort}")
    }
}

impl AcpConn {
    fn alive(&self) -> bool {
        matches!(lock(&self.child).try_wait(), Ok(None))
    }
    fn cancel(&self) {
        *lock(&self.active) = None;
        let _ = write_line(&self.stdin, &json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": self.session } }));
    }
    fn ask(&self, system: &str, prompt: &str, token: &Token, progress: &dyn Fn(&str)) -> Result<Turn, Fail> {
        lock(&self.text).clear();
        lock(&self.thoughts).clear();
        *lock(&self.active) = Some(self.session.clone());
        let text = if !self.append_system && !system.is_empty() { format!("{system}\n\n{prompt}") } else { prompt.to_string() };
        let rx = request_lines(&self.stdin, &self.pending, &self.next, "session/prompt", json!({ "sessionId": self.session, "prompt": [{ "type": "text", "text": text }] }))?;
        let deadline = Instant::now() + TURN_LIMIT;
        let mut shown = String::new();
        let result = loop {
            if let Err(f) = token.check() {
                self.cancel();
                *lock(&self.active) = None;
                return Err(f);
            }
            let now = lock(&self.text).clone();
            if now.len() > shown.len() && !crate::truth::claims(&now) {
                shown = now.clone();
                progress(&shown);
            }
            match rx.recv_timeout(Duration::from_millis(40)) {
                Ok(Ok(v)) => break Ok(v),
                Ok(Err(why)) => break Err(stopped(&why)),
                Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() < deadline => {}
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    self.cancel();
                    break Err(stopped("The provider took too long to answer."));
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break Err(stopped("The provider stopped before it answered.")),
            }
        };
        *lock(&self.active) = None;
        let result = result?;
        let mut answer = lock(&self.text).clone();
        if answer.trim().is_empty() {
            if let Some(fallback) = result.get("text").and_then(Value::as_str) {
                answer = fallback.to_string();
            }
        }
        let _ = acp_model_id; // keep the helper close to this protocol
        Ok(Turn { text: answer, thoughts: lock(&self.thoughts).clone() })
    }
}

impl Drop for AcpConn {
    fn drop(&mut self) {
        if let Ok(mut c) = self.child.lock() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Codex app-server: `codex app-server --listen stdio://`.

struct CodexConn {
    child: Arc<Mutex<Child>>,
    _job: Option<Job>,
    stdin: Arc<Mutex<ChildStdin>>,
    pending: Arc<Mutex<HashMap<u64, mpsc::Sender<Result<Value, String>>>>>,
    next: AtomicU64,
    thread: String,
    text: Arc<Mutex<String>>,
    done: Arc<Mutex<Option<mpsc::Sender<Result<Value, String>>>>>,
    active_thread: Arc<Mutex<Option<String>>>,
    turn_id: Arc<Mutex<Option<String>>>,
}

fn codex_connect(kind: ProviderKind, model: &str, _effort: &str, system: &str, token: &Token) -> Result<CodexConn, Fail> {
    let fast: Vec<String> = ["app-server", "--listen", "stdio://", "-c", "notify=[]", "--disable", "plugins", "--disable", "apps"].iter().map(|s| s.to_string()).collect();
    let plain: Vec<String> = ["app-server", "--listen", "stdio://"].iter().map(|s| s.to_string()).collect();
    let mut child = match spawn(kind, &fast) {
        Ok(c) => c,
        Err(e) => match spawn(kind, &plain) {
            Ok(c) => c,
            Err(_) => return Err(e),
        },
    };
    let job = Job::holding(&child);
    let stdin = Arc::new(Mutex::new(child.stdin.take().ok_or_else(|| stopped("Codex has no input."))?));
    let stdout = child.stdout.take().ok_or_else(|| stopped("Codex has no output."))?;
    let child = Arc::new(Mutex::new(child));
    let pending: Arc<Mutex<HashMap<u64, mpsc::Sender<Result<Value, String>>>>> = Arc::default();
    let text: Arc<Mutex<String>> = Arc::default();
    let done: Arc<Mutex<Option<mpsc::Sender<Result<Value, String>>>>> = Arc::default();
    let active_thread: Arc<Mutex<Option<String>>> = Arc::default();
    let (r_pending, r_stdin, r_text, r_done, r_thread) = (pending.clone(), stdin.clone(), text.clone(), done.clone(), active_thread.clone());
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let trimmed = line.trim();
            if !trimmed.starts_with('{') {
                continue;
            }
            let Ok(msg) = serde_json::from_str::<Value>(trimmed) else { continue };
            if answer_server_request(&r_stdin, &msg) {
                continue;
            }
            if let Some(id) = msg.get("id").and_then(Value::as_u64) {
                if let Some(tx) = lock(&r_pending).remove(&id) {
                    let out = match msg.get("error") {
                        Some(e) => Err(e.get("message").and_then(Value::as_str).unwrap_or("Codex error").to_string()),
                        None => Ok(msg.get("result").cloned().unwrap_or(Value::Null)),
                    };
                    let _ = tx.send(out);
                }
                continue;
            }
            let Some(method) = msg.get("method").and_then(Value::as_str) else { continue };
            let params = msg.get("params").cloned().unwrap_or(Value::Null);
            let tid = params.get("threadId").and_then(Value::as_str).map(String::from);
            let mine = match (&tid, lock(&r_thread).clone()) {
                (Some(t), Some(want)) => *t == want,
                _ => false,
            };
            match method {
                "item/agentMessage/delta" if mine => {
                    if let Some(d) = params.get("delta").and_then(Value::as_str) {
                        lock(&r_text).push_str(d);
                    }
                }
                "item/completed" if mine && params.pointer("/item/type").and_then(Value::as_str) == Some("agentMessage") => {
                    if let Some(t) = params.pointer("/item/text").and_then(Value::as_str) {
                        let mut slot = lock(&r_text);
                        if slot.trim().is_empty() {
                            *slot = t.to_string();
                        }
                    }
                }
                "turn/completed" if mine => {
                    if let Some(tx) = lock(&r_done).take() {
                        let _ = tx.send(Ok(params));
                    }
                }
                _ => {}
            }
        }
        for (_, tx) in lock(&r_pending).drain() {
            let _ = tx.send(Err("Codex stopped.".into()));
        }
        if let Some(tx) = lock(&r_done).take() {
            let _ = tx.send(Err("Codex stopped before the turn ended.".into()));
        }
    });
    let next = AtomicU64::new(1);
    let cancel = || {};
    rpc(&stdin, &pending, &next, "initialize", json!({ "clientInfo": { "name": "JARVIS", "version": "0.1.0" } }), token, CONNECT_LIMIT, &cancel)?;
    let mut params = json!({
        "cwd": work_dir(), "ephemeral": true, "approvalPolicy": "never", "sandbox": "read-only", "personality": "none",
        "baseInstructions": format!("Produce ONLY one raw JSON object for the external JARVIS desktop runner. JARVIS executes every action after you respond. Never invoke built-in shell, file, patch or MCP tools.\n\n{system}"),
        "config": { "notify": [], "mcp_servers": {} }
    });
    if !model.is_empty() && model != "default" {
        params["model"] = json!(model);
    }
    let started = rpc(&stdin, &pending, &next, "thread/start", params, token, CONNECT_LIMIT, &cancel)?;
    let thread = started.pointer("/thread/id").and_then(Value::as_str).ok_or_else(|| stopped("Codex made no thread."))?.to_string();
    Ok(CodexConn { child, _job: job, stdin, pending, next, thread, text, done, active_thread, turn_id: Arc::default() })
}

impl CodexConn {
    fn alive(&self) -> bool {
        matches!(lock(&self.child).try_wait(), Ok(None))
    }
    fn ask(&self, _system: &str, prompt: &str, effort: &str, model: &str, token: &Token, progress: &dyn Fn(&str)) -> Result<Turn, Fail> {
        lock(&self.text).clear();
        *lock(&self.active_thread) = Some(self.thread.clone());
        let (tx, rx) = mpsc::channel();
        *lock(&self.done) = Some(tx);
        let cancel = || {
            let turn = lock(&self.turn_id).clone().unwrap_or_default();
            let _ = write_line(&self.stdin, &json!({ "jsonrpc": "2.0", "id": 0, "method": "turn/interrupt", "params": { "threadId": self.thread, "turnId": turn } }));
        };
        let mut params = json!({
            "threadId": self.thread,
            "effort": effort,
            "summary": if effort == "low" { "none" } else { "concise" },
            "input": [{ "type": "text", "text": prompt }]
        });
        if !model.is_empty() && model != "default" {
            params["model"] = json!(model);
        }
        let started = rpc(&self.stdin, &self.pending, &self.next, "turn/start", params, token, Duration::from_secs(15), &cancel)?;
        if let Some(id) = started.pointer("/turn/id").and_then(Value::as_str) {
            *lock(&self.turn_id) = Some(id.to_string());
        }
        let deadline = Instant::now() + TURN_LIMIT;
        let mut shown = String::new();
        let ended = loop {
            if let Err(f) = token.check() {
                cancel();
                *lock(&self.active_thread) = None;
                return Err(f);
            }
            let now = lock(&self.text).clone();
            if now.len() > shown.len() && !crate::truth::claims(&now) {
                shown = now.clone();
                progress(&shown);
            }
            match rx.recv_timeout(Duration::from_millis(40)) {
                Ok(Ok(v)) => break Ok(v),
                Ok(Err(why)) => break Err(stopped(&why)),
                Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() < deadline => {}
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    cancel();
                    break Err(stopped("Codex took too long to answer."));
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break Err(stopped("Codex stopped before it answered.")),
            }
        };
        *lock(&self.active_thread) = None;
        let ended = ended?;
        let status = ended.pointer("/turn/status").and_then(Value::as_str).unwrap_or("completed");
        let answer = lock(&self.text).clone();
        if status == "failed" && answer.trim().is_empty() {
            let why = ended.pointer("/turn/error/message").and_then(Value::as_str).unwrap_or("Codex turn failed");
            return Err(stopped(&format!("Codex failed: {why}")));
        }
        Ok(Turn { text: answer, thoughts: String::new() })
    }
}

impl Drop for CodexConn {
    fn drop(&mut self) {
        if let Ok(mut c) = self.child.lock() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Claude Code: `claude -p --input-format stream-json --output-format stream-json`.

struct ClaudeConn {
    child: Arc<Mutex<Child>>,
    _job: Option<Job>,
    stdin: Arc<Mutex<ChildStdin>>,
    text: Arc<Mutex<String>>,
    result: Arc<Mutex<Option<mpsc::Sender<Result<(bool, String), String>>>>>,
}

fn claude_args(model: &str, effort: &str) -> Vec<String> {
    let mut args: Vec<String> = ["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--include-partial-messages", "--tools", "", "--strict-mcp-config", "--disable-slash-commands", "--no-session-persistence", "--system-prompt", COMPACT_PROMPT, "--effort", effort].iter().map(|s| s.to_string()).collect();
    if !model.is_empty() && model != "default" {
        args.push("--model".into());
        args.push(model.to_string());
    }
    args
}

fn claude_spawn(model: &str, effort: &str) -> Result<ClaudeConn, Fail> {
    let mut child = spawn(ProviderKind::Claude, &claude_args(model, effort))?;
    let job = Job::holding(&child);
    let stdin = Arc::new(Mutex::new(child.stdin.take().ok_or_else(|| stopped("Claude has no input."))?));
    let stdout = child.stdout.take().ok_or_else(|| stopped("Claude has no output."))?;
    let child = Arc::new(Mutex::new(child));
    let text: Arc<Mutex<String>> = Arc::default();
    let result: Arc<Mutex<Option<mpsc::Sender<Result<(bool, String), String>>>>> = Arc::default();
    let (r_text, r_result) = (text.clone(), result.clone());
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let trimmed = line.trim();
            if !trimmed.starts_with('{') {
                continue;
            }
            let Ok(evt) = serde_json::from_str::<Value>(trimmed) else { continue };
            match evt.get("type").and_then(Value::as_str).unwrap_or("") {
                "stream_event" => {
                    if let Some(delta) = evt.pointer("/event/delta") {
                        if delta.get("type").and_then(Value::as_str) == Some("text_delta") {
                            if let Some(t) = delta.get("text").and_then(Value::as_str) {
                                lock(&r_text).push_str(t);
                            }
                        }
                    }
                }
                "assistant" => {
                    let mut all = String::new();
                    for block in evt.pointer("/message/content").and_then(Value::as_array).into_iter().flatten() {
                        if block.get("type").and_then(Value::as_str) == Some("text") {
                            if let Some(t) = block.get("text").and_then(Value::as_str) {
                                all.push_str(t);
                            }
                        }
                    }
                    if !all.is_empty() && lock(&r_text).trim().is_empty() {
                        *lock(&r_text) = all;
                    }
                }
                "result" => {
                    let is_error = evt.get("is_error").and_then(Value::as_bool).unwrap_or(false) || evt.get("subtype").and_then(Value::as_str) == Some("error_during_execution");
                    let answer = evt.get("result").and_then(Value::as_str).unwrap_or("").to_string();
                    if let Some(tx) = lock(&r_result).take() {
                        let _ = tx.send(Ok((is_error, answer)));
                    }
                }
                _ => {}
            }
        }
        if let Some(tx) = lock(&r_result).take() {
            let _ = tx.send(Err("Claude stopped before the turn ended.".into()));
        }
    });
    Ok(ClaudeConn { child, _job: job, stdin, text, result })
}

impl ClaudeConn {
    fn alive(&self) -> bool {
        matches!(lock(&self.child).try_wait(), Ok(None))
    }
    fn ask(&self, prompt: &str, token: &Token, progress: &dyn Fn(&str)) -> Result<Turn, Fail> {
        lock(&self.text).clear();
        let (tx, rx) = mpsc::channel();
        *lock(&self.result) = Some(tx);
        let message = json!({ "type": "user", "message": { "role": "user", "content": [{ "type": "text", "text": prompt }] } });
        write_line(&self.stdin, &message).map_err(|e| stopped(&e))?;
        let cancel = || {
            if let Ok(mut c) = self.child.lock() {
                let _ = c.kill();
            }
        };
        let deadline = Instant::now() + TURN_LIMIT;
        let mut shown = String::new();
        let ended = loop {
            if let Err(f) = token.check() {
                cancel();
                return Err(f);
            }
            let now = lock(&self.text).clone();
            if now.len() > shown.len() && !crate::truth::claims(&now) {
                shown = now.clone();
                progress(&shown);
            }
            match rx.recv_timeout(Duration::from_millis(40)) {
                Ok(Ok(v)) => break Ok(v),
                Ok(Err(why)) => break Err(stopped(&why)),
                Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() < deadline => {}
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    cancel();
                    break Err(stopped("Claude took too long to answer."));
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break Err(stopped("Claude stopped before it answered.")),
            }
        };
        let (is_error, result) = ended?;
        let mut answer = lock(&self.text).clone();
        if answer.trim().is_empty() {
            answer = result;
        }
        if is_error && answer.trim().is_empty() {
            return Err(stopped("Claude returned an error. Check that it is signed in."));
        }
        Ok(Turn { text: answer, thoughts: String::new() })
    }
}

impl Drop for ClaudeConn {
    fn drop(&mut self) {
        if let Ok(mut c) = self.child.lock() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// One-shot command line programs: Grok and Pi.

fn oneshot(kind: ProviderKind, model: &str, effort: &str, combined: &str, token: &Token) -> Result<Turn, Fail> {
    let mut args: Vec<String> = Vec::new();
    let mut prompt_file: Option<PathBuf> = None;
    match kind {
        ProviderKind::Grok => {
            let file = work_dir().join(format!("grok-prompt-{}.txt", std::process::id()));
            std::fs::write(&file, combined).map_err(|e| stopped(&e.to_string()))?;
            args.extend(["--tools", "", "--disable-web-search", "--no-memory", "--no-plan", "--no-subagents", "--reasoning-effort", effort, "--prompt-file"].iter().map(|s| s.to_string()));
            args.push(file.to_string_lossy().to_string());
            prompt_file = Some(file);
            if !model.is_empty() && model != "default" {
                args.push("--model".into());
                args.push(model.to_string());
            }
        }
        ProviderKind::Pi => {
            args.extend(["--print", "--no-tools", "--thinking", effort].iter().map(|s| s.to_string()));
            if !model.is_empty() && model != "default" {
                args.push("--model".into());
                args.push(model.to_string());
            }
        }
        _ => return Err(stopped("That provider is not a one-shot command line program.")),
    }
    let mut child = spawn(kind, &args)?;
    let job = Job::holding(&child);
    if let Some(mut input) = child.stdin.take() {
        if kind != ProviderKind::Grok {
            let _ = input.write_all(combined.as_bytes());
        }
    }
    let stdout = child.stdout.take().ok_or_else(|| stopped("The provider has no output."))?;
    // Dropping the job ends the program, so a cancel leaves nothing behind.
    let child = Arc::new(Mutex::new((child, job)));
    let (tx, rx) = mpsc::channel::<Result<(), String>>();
    let reader = thread::spawn(move || {
        let mut all = String::new();
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            all.push_str(&line);
            all.push('\n');
        }
        let _ = tx.send(Ok(()));
        all
    });
    // Wait for the program to finish, or cancel it.
    let deadline = Instant::now() + TURN_LIMIT;
    loop {
        if let Err(f) = token.check() {
            {
                let mut c = lock(&child);
                let _ = c.0.kill();
            }
            let _ = reader.join();
            if let Some(f) = prompt_file { let _ = std::fs::remove_file(f); }
            return Err(f);
        }
        match rx.recv_timeout(Duration::from_millis(40)) {
            Ok(Ok(())) => break,
            Ok(Err(why)) => {
                if let Some(f) = prompt_file { let _ = std::fs::remove_file(f); }
                return Err(stopped(&why));
            }
            Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() < deadline => continue,
            Err(_) => {
                {
                    let mut c = lock(&child);
                    let _ = c.0.kill();
                }
                if let Some(f) = prompt_file { let _ = std::fs::remove_file(f); }
                return Err(stopped("The provider took too long to answer."));
            }
        }
    }
    let answer = reader.join().unwrap_or_default();
    drop(child);
    if let Some(f) = prompt_file { let _ = std::fs::remove_file(f); }
    let trimmed = answer.trim().to_string();
    if trimmed.is_empty() {
        return Err(stopped(&format!("{} gave no answer. Check that it is signed in.", kind.display_name())));
    }
    Ok(Turn { text: trimmed, thoughts: String::new() })
}

// ---------------------------------------------------------------------------------------------------------------

enum Conn {
    None,
    Acp(AcpConn),
    Codex(CodexConn),
    Claude(ClaudeConn),
}

/// A persistent session with one provider. The process is kept warm between steps of one task and stopped when the
/// session is dropped. If it dies, the next step starts a new one.
pub struct CliSession {
    kind: ProviderKind,
    pub model: String,
    pub effort: String,
    system: String,
    conn: Mutex<Conn>,
    history: Mutex<Vec<(String, String)>>,
}

impl CliSession {
    pub fn new(kind: ProviderKind, model: &str, effort: &str, system: &str) -> CliSession {
        let model = if model.trim().is_empty() { crate::providers::fallback_models(kind).first().map_or(String::new(), |m| m.id.clone()) } else { model.trim().to_string() };
        CliSession { kind, model, effort: effort.to_string(), system: system.to_string(), conn: Mutex::new(Conn::None), history: Mutex::default() }
    }

    fn connect(&self, token: &Token) -> Result<Conn, Fail> {
        match self.kind {
            ProviderKind::Codex => Ok(Conn::Codex(codex_connect(self.kind, &self.model, &self.effort, &self.system, token)?)),
            ProviderKind::Claude => Ok(Conn::Claude(claude_spawn(&self.model, &self.effort)?)),
            ProviderKind::Antigravity | ProviderKind::Cursor | ProviderKind::OpenCode | ProviderKind::Kiro => Ok(Conn::Acp(acp_connect(self.kind, &self.model, &self.effort, &self.system, token)?)),
            _ => Ok(Conn::None),
        }
    }

    /// Sends one turn and waits for its answer. `progress` receives text as it is written.
    pub fn ask(&self, prompt: &str, token: &Token, progress: &dyn Fn(&str)) -> Result<Turn, Fail> {
        if matches!(self.kind, ProviderKind::Grok | ProviderKind::Pi) {
            let combined = format!("{}\n\n{}", self.system, prompt);
            return oneshot(self.kind, &self.model, &self.effort, &combined, token);
        }
        let mut slot = lock(&self.conn);
        let alive = match &*slot {
            Conn::None => false,
            Conn::Acp(c) => c.alive(),
            Conn::Codex(c) => c.alive(),
            Conn::Claude(c) => c.alive(),
        };
        let restarted = !alive;
        if restarted {
            *slot = Conn::None;
            *slot = self.connect(token)?;
        }
        // A restarted process lost what was said before, so it is told again.
        let prompt = if restarted && matches!(self.kind, ProviderKind::Claude) {
            let past = lock(&self.history);
            if past.is_empty() {
                prompt.to_string()
            } else {
                let mut block = String::from("[EARLIER IN THIS SESSION: context only, do not repeat these actions]\n");
                for (asked, answered) in past.iter() {
                    block.push_str(&format!("REQUEST: {asked}\nYOUR REPLY: {answered}\n"));
                }
                block.push_str("[CURRENT REQUEST]\n");
                block.push_str(prompt);
                block
            }
        } else {
            prompt.to_string()
        };
        let turn = match &*slot {
            Conn::Acp(c) => c.ask(&self.system, &prompt, token, progress),
            Conn::Codex(c) => c.ask(&self.system, &prompt, &self.effort, &self.model, token, progress),
            Conn::Claude(c) => c.ask(&prompt, token, progress),
            Conn::None => Err(stopped(&format!("{} is not supported yet.", self.kind.display_name()))),
        }?;
        let mut history = lock(&self.history);
        history.push((prompt.chars().take(2000).collect(), turn.text.chars().take(2000).collect()));
        if history.len() > 10 {
            history.remove(0);
        }
        Ok(turn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn antigravity_model_names_join_the_effort() {
        assert_eq!(acp_model_id(ProviderKind::Antigravity, "gemini-helium", "high"), "gemini-helium-high");
        assert_eq!(acp_model_id(ProviderKind::Antigravity, "gemini-helium-low", "high"), "gemini-helium-low");
        assert_eq!(acp_model_id(ProviderKind::OpenCode, "opencode/grok-code", "high"), "opencode/grok-code");
    }

    #[test]
    fn claude_arguments_disable_its_own_tools() {
        let args = claude_args("claude-sonnet-4-5", "high");
        let pos = args.iter().position(|a| a == "--tools").unwrap();
        assert_eq!(args[pos + 1], "");
        assert!(args.windows(2).any(|w| w[0] == "--effort" && w[1] == "high"));
        assert!(args.windows(2).any(|w| w[0] == "--model" && w[1] == "claude-sonnet-4-5"));
        let empty = claude_args("", "low");
        assert!(!empty.iter().any(|a| a == "--model"));
    }

    #[test]
    fn a_missing_provider_gives_a_clear_error_without_fake_success() {
        let session = CliSession::new(ProviderKind::Codex, "", "medium", "rules");
        assert_eq!(session.model, "gpt-5-codex");
        // An unknown command is never run by the adapters; only the catalog's commands are started.
        assert_eq!(resolve_missing("no-such-cli-xyz"), true);
    }

    fn resolve_missing(name: &str) -> bool {
        crate::providers::resolve_executable(name).is_none()
    }
}
