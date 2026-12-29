//! JARVIS as an MCP client: connects to external MCP servers over stdio or streamable HTTP, discovers their tools,
//! resources and prompts, and calls tools through the normal approval and verification path.
//!
//! Server settings live in `mcp.json` in JARVIS's folder. Tokens never go there: they are kept in Windows Credential
//! Manager under `jarvis-mcp-<id>`.
use crate::secrets;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::Duration,
};

pub const PROTOCOL: &str = "2025-06-18";

fn yes() -> bool {
    true
}
fn default_timeout() -> u64 {
    30
}

/// One external MCP server, as saved in `mcp.json`.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Server {
    pub id: String,
    pub name: String,
    /// "stdio" or "http".
    pub transport: String,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub url: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default = "default_timeout")]
    pub timeout_seconds: u64,
    /// Per-tool permission: "allow" (runs after the owner's approval) or "block" (refused without asking).
    #[serde(default)]
    pub permissions: BTreeMap<String, String>,
    /// Which preset it came from, if any.
    #[serde(default)]
    pub preset: String,
}

impl Server {
    pub fn from_value(v: &Value) -> Result<Server, String> {
        let server: Server = serde_json::from_value(v.clone()).map_err(|e| format!("The server settings are not valid: {e}"))?;
        server.check()?;
        Ok(server)
    }
    pub fn check(&self) -> Result<(), String> {
        let id = self.id.trim();
        if id.is_empty() || id.len() > 48 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            return Err("A server id can only have letters, numbers, dashes and underscores, up to 48 characters.".into());
        }
        if self.name.trim().is_empty() {
            return Err("Give the server a name.".into());
        }
        match self.transport.as_str() {
            "stdio" => {
                if self.command.trim().is_empty() {
                    return Err("A stdio server needs a command, such as npx.".into());
                }
                if self.command.contains(['\n', '\r']) || self.args.iter().any(|a| a.contains(['\n', '\r'])) {
                    return Err("Commands and arguments cannot have line breaks.".into());
                }
            }
            "http" => {
                let url = self.url.trim();
                if !(url.starts_with("https://") || url.starts_with("http://127.0.0.1") || url.starts_with("http://localhost")) {
                    return Err("An HTTP server address must start with https:// (or be on localhost).".into());
                }
                if url.contains(char::is_whitespace) {
                    return Err("The server address cannot have spaces.".into());
                }
            }
            other => return Err(format!("Unknown transport \"{other}\". Use stdio or http.")),
        }
        if !(1..=600).contains(&self.timeout_seconds) {
            return Err("The timeout must be between 1 and 600 seconds.".into());
        }
        Ok(())
    }
}

pub fn token_name(folder: &Path, id: &str) -> String {
    // Namespace by data profile first, so two profiles with the same server id never share a credential.
    format!("jarvis-mcp-{}-{}", folder.display(), id)
}

pub fn config_path(folder: &Path) -> std::path::PathBuf {
    folder.join("mcp.json")
}

pub fn load(folder: &Path) -> Vec<Server> {
    let path = config_path(folder);
    let Ok(text) = fs::read_to_string(&path) else { return vec![] };
    let parsed: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let list = parsed.get("servers").cloned().unwrap_or_else(|| parsed.clone());
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| serde_json::from_value::<Server>(v.clone()).ok())
        .collect()
}

/// Every saved server as the window sees it: no secrets, only whether a token is stored and if it is enabled.
pub fn public_list(folder: &Path) -> Vec<Value> {
    load(folder)
        .into_iter()
        .map(|s| {
            let mut v = serde_json::to_value(&s).unwrap_or(Value::Null);
            v["has_token"] = json!(secrets::read(&token_name(folder, &s.id)).is_some());
            v["token_name"] = json!(token_name(folder, &s.id));
            v
        })
        .collect()
}

pub fn save(folder: &Path, servers: &[Server]) -> Result<(), String> {
    fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(&json!({ "servers": servers })).map_err(|e| e.to_string())?;
    fs::write(config_path(folder), text).map_err(|e| format!("Could not save MCP settings: {e}"))
}

pub fn add(folder: &Path, server: &Server) -> Result<Vec<Value>, String> {
    server.check()?;
    let mut all = load(folder);
    if all.iter().any(|s| s.id == server.id) {
        return Err(format!("A server with id \"{}\" already exists.", server.id));
    }
    all.push(server.clone());
    save(folder, &all)?;
    Ok(public_list(folder))
}

pub fn remove(folder: &Path, id: &str) -> Result<Vec<Value>, String> {
    let mut all = load(folder);
    let before = all.len();
    all.retain(|s| s.id != id);
    if all.len() == before {
        return Err(format!("There is no MCP server called \"{id}\"."));
    }
    save(folder, &all)?;
    let _ = secrets::forget(&token_name(folder, id));
    Ok(public_list(folder))
}

pub fn update(folder: &Path, id: &str, change: &Value) -> Result<Vec<Value>, String> {
    let mut all = load(folder);
    let Some(server) = all.iter_mut().find(|s| s.id == id) else {
        return Err(format!("There is no MCP server called \"{id}\"."));
    };
    if let Some(enabled) = change.get("enabled").and_then(Value::as_bool) {
        server.enabled = enabled;
    }
    if let Some(perms) = change.get("permissions").and_then(Value::as_object) {
        for (tool, value) in perms {
            let v = value.as_str().unwrap_or("").to_lowercase();
            if v == "block" || v == "deny" {
                server.permissions.insert(tool.clone(), "block".into());
            } else {
                server.permissions.remove(tool);
            }
        }
    }
    if let Some(name) = change.get("name").and_then(Value::as_str).filter(|n| !n.trim().is_empty()) {
        server.name = name.trim().to_string();
    }
    if let Some(url) = change.get("url").and_then(Value::as_str) {
        server.url = url.trim().to_string();
    }
    if let Some(timeout) = change.get("timeout_seconds").and_then(Value::as_u64) {
        server.timeout_seconds = timeout.clamp(1, 600);
    }
    server.check()?;
    save(folder, &all)?;
    Ok(public_list(folder))
}

pub fn set_token(folder: &Path, id: &str, token: Option<&str>) -> Result<bool, String> {
    if !load(folder).iter().any(|s| s.id == id) {
        return Err(format!("There is no MCP server called \"{id}\"."));
    }
    match token.map(str::trim).filter(|t| !t.is_empty()) {
        Some(token) => {
            secrets::save(&token_name(folder, id), token)?;
            Ok(true)
        }
        None => {
            secrets::forget(&token_name(folder, id))?;
            Ok(false)
        }
    }
}

/// Maps a known preset to the environment variable its server expects for its token.
pub fn preset_token_env(preset: &str) -> Option<&'static str> {
    match preset {
        "github" => Some("GITHUB_PERSONAL_ACCESS_TOKEN"),
        "figma" => Some("FIGMA_API_KEY"),
        "supabase" => Some("SUPABASE_ACCESS_TOKEN"),
        _ => None,
    }
}

/// Ready-made settings for well-known MCP servers. None of them holds a secret.
pub fn presets(folder: &Path) -> Vec<Value> {
    let _ = folder;
    vec![
        json!({ "preset": "playwright", "name": "Playwright", "description": "Browser automation with accessibility snapshots and clicks.", "transport": "stdio", "command": "npx", "args": ["-y", "@playwright/mcp@latest"], "needs_token": false }),
        json!({ "preset": "github", "name": "GitHub", "description": "Repositories, issues and pull requests. Needs a GitHub token.", "transport": "stdio", "command": "npx", "args": ["-y", "@modelcontextprotocol/server-github"], "needs_token": true, "token_env": "GITHUB_PERSONAL_ACCESS_TOKEN" }),
        json!({ "preset": "blender", "name": "Blender", "description": "Scene, object and render control through the Blender MCP add-on.", "transport": "stdio", "command": "uvx", "args": ["blender-mcp"], "needs_token": false }),
        json!({ "preset": "figma", "name": "Figma", "description": "Read design files, frames and variables. Needs a Figma access token.", "transport": "stdio", "command": "npx", "args": ["-y", "figma-developer-mcp", "--stdio"], "needs_token": true, "token_env": "FIGMA_API_KEY" }),
        json!({ "preset": "supabase", "name": "Supabase", "description": "Inspect and query a Supabase project. Needs a Supabase personal access token.", "transport": "stdio", "command": "npx", "args": ["-y", "@supabase/mcp-server-supabase@latest", "--read-only"], "needs_token": true, "token_env": "SUPABASE_ACCESS_TOKEN" }),
        json!({ "preset": "filesystem", "name": "Filesystem", "description": "Read and manage files in one approved folder. Requires an explicitly selected workspace.", "transport": "stdio", "command": "npx", "args": ["-y", "@modelcontextprotocol/server-filesystem"], "needs_token": false, "needs_workspace": true }),
    ]
}

/// One connection, either a child process talking lines or an HTTP session.
enum Link {
    Stdio { child: Child, input: std::process::ChildStdin, lines: mpsc::Receiver<String> },
    Http { agent: ureq::Agent, url: String, session: Option<String>, token: Option<String> },
}

impl Drop for Link {
    fn drop(&mut self) {
        if let Link::Stdio { child, .. } = self {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

pub struct Conn {
    link: Link,
    next: i64,
    pub server_info: Value,
    pub instructions: String,
}

fn rpc_error(error: &Value) -> String {
    format!("The MCP server refused: {}", error["message"].as_str().unwrap_or("unknown error"))
}

fn parse_body(body: &str, id: i64) -> Result<Value, String> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Ok(Value::Null);
    }
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        let value: Value = serde_json::from_str(trimmed).map_err(|e| format!("The MCP server sent something unreadable: {e}"))?;
        return Ok(value);
    }
    // Server-sent events: each event has one or more data: lines and ends at a blank line.
    let mut best = Value::Null;
    let mut data: Vec<String> = vec![];
    let take = |data: &mut Vec<String>, best: &mut Value| {
        if data.is_empty() {
            return;
        }
        let joined = data.join("\n");
        data.clear();
        if let Ok(v) = serde_json::from_str::<Value>(&joined) {
            if v["id"].as_i64() == Some(id) {
                *best = v;
            } else if best.is_null() && v.get("result").is_some() {
                *best = v;
            }
        }
    };
    for line in body.lines() {
        let line = line.trim_end_matches('\r');
        if let Some(rest) = line.strip_prefix("data:") {
            data.push(rest.trim_start().to_string());
        } else if line.is_empty() {
            take(&mut data, &mut best);
        }
    }
    take(&mut data, &mut best);
    if best.is_null() {
        return Err("The MCP server sent no usable answer.".into());
    }
    Ok(best)
}

impl Conn {
    /// Connects, sends `initialize`, and remembers what the server says it is.
    pub fn open(server: &Server, folder: &Path) -> Result<Conn, String> {
        server.check()?;
        let timeout = Duration::from_secs(server.timeout_seconds.clamp(1, 600));
        let token = secrets::read(&token_name(folder, &server.id));
        let link = match server.transport.as_str() {
            "stdio" => {
                let mut cmd = Command::new(&server.command);
                cmd.args(&server.args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
                // Keep the child's environment free of unrelated secrets and vendor state.
                cmd.env_clear();
                cmd.envs(crate::providers::clean_env());
                if let Some(t) = &token {
                    cmd.env("MCP_TOKEN", t);
                    if let Some(env_name) = preset_token_env(&server.preset) {
                        cmd.env(env_name, t);
                    }
                }
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    cmd.creation_flags(0x0800_0000);
                }
                let mut child = cmd.spawn().map_err(|e| format!("{} would not start: {e}", server.command))?;
                let stdout = child.stdout.take().ok_or("The server has no output.")?;
                let (send, lines) = mpsc::channel();
                std::thread::spawn(move || {
                    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                        if send.send(line).is_err() {
                            break;
                        }
                    }
                });
                let input = child.stdin.take().ok_or("The server has no input.")?;
                Link::Stdio { child, input, lines }
            }
            "http" => {
                let config = ureq::Agent::config_builder()
                    .timeout_global(Some(timeout))
                    .timeout_connect(Some(Duration::from_secs(8)))
                    .http_status_as_error(false)
                    .build();
                Link::Http { agent: ureq::Agent::new_with_config(config), url: server.url.trim().to_string(), session: None, token }
            }
            other => return Err(format!("Unknown transport \"{other}\".")),
        };
        let _ = folder;
        let mut conn = Conn { link, next: 0, server_info: Value::Null, instructions: String::new() };
        let init = conn.send("initialize", json!({
            "protocolVersion": PROTOCOL,
            "capabilities": {},
            "clientInfo": { "name": "JARVIS", "version": env!("CARGO_PKG_VERSION") }
        }), timeout)?;
        conn.server_info = init.get("serverInfo").cloned().unwrap_or(init.clone());
        if let Some(text) = init["instructions"].as_str() {
            conn.instructions = text.chars().take(4000).collect();
        }
        conn.send("notifications/initialized", json!({}), timeout)?;
        Ok(conn)
    }

    fn send(&mut self, method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
        let notification = method.starts_with("notifications/");
        self.next += 1;
        let id = self.next;
        let mut message = json!({ "jsonrpc": "2.0", "method": method, "params": params });
        if !notification {
            message["id"] = json!(id);
        }
        match &mut self.link {
            Link::Stdio { input, lines, .. } => {
                input.write_all(format!("{}\n", message).as_bytes()).map_err(|e| format!("The MCP server stopped taking input: {e}"))?;
                input.flush().ok();
                if notification {
                    return Ok(Value::Null);
                }
                let began = std::time::Instant::now();
                loop {
                    let left = timeout.saturating_sub(began.elapsed());
                    if left.is_zero() {
                        return Err(format!("The MCP server did not answer {method} within {} seconds.", timeout.as_secs()));
                    }
                    let line = lines.recv_timeout(left).map_err(|_| format!("The MCP server did not answer {method} in time."))?;
                    let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
                    if v["id"].as_i64() != Some(id) {
                        continue;
                    }
                    if !v["error"].is_null() {
                        return Err(rpc_error(&v["error"]));
                    }
                    return Ok(v["result"].clone());
                }
            }
            Link::Http { agent, url, session, token } => {
                let mut request = agent.post(url.as_str()).header("Content-Type", "application/json").header("Accept", "application/json, text/event-stream");
                if let Some(s) = session.as_deref() {
                    request = request.header("Mcp-Session-Id", s);
                }
                if let Some(t) = token.as_deref() {
                    request = request.header("Authorization", &format!("Bearer {t}"));
                }
                let response = request.send(message.to_string()).map_err(|e| format!("The MCP server could not be reached: {e}"))?;
                let status = response.status().as_u16();
                if let Some(s) = response.headers().get("mcp-session-id").and_then(|v| v.to_str().ok()) {
                    *session = Some(s.to_string());
                }
                let body = response.into_body().read_to_string().map_err(|e| format!("The MCP server cut the answer short: {e}"))?;
                if status >= 400 {
                    return Err(if status == 401 || status == 403 {
                        format!("The MCP server refused the request ({status}). Check its token in MCP settings.")
                    } else {
                        format!("The MCP server answered with error {status}: {}", body.chars().take(200).collect::<String>())
                    });
                }
                if notification {
                    return Ok(Value::Null);
                }
                let reply = parse_body(&body, id)?;
                if !reply["error"].is_null() && reply.get("error").is_some() {
                    return Err(rpc_error(&reply["error"]));
                }
                Ok(reply.get("result").cloned().unwrap_or(reply))
            }
        }
    }

    pub fn request(&mut self, method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
        self.send(method, params, timeout)
    }
}

fn secs(server: &Server) -> Duration {
    Duration::from_secs(server.timeout_seconds.clamp(1, 600))
}

/// Tools, resources and prompts the server offers. Missing capabilities give empty lists.
pub fn discover(server: &Server, folder: &Path) -> Result<Value, String> {
    let timeout = secs(server);
    let mut conn = Conn::open(server, folder)?;
    let init = conn.server_info.clone();
    let tools = conn.request("tools/list", json!({}), timeout).map(|r| r["tools"].clone()).unwrap_or_else(|_| json!([]));
    let resources = conn.request("resources/list", json!({}), timeout).map(|r| r["resources"].clone()).unwrap_or_else(|_| json!([]));
    let prompts = conn.request("prompts/list", json!({}), timeout).map(|r| r["prompts"].clone()).unwrap_or_else(|_| json!([]));
    Ok(json!({ "server": server.id, "server_info": init, "tools": tools, "resources": resources, "prompts": prompts, "protocol": PROTOCOL }))
}

/// One tool call, with the owner's approval already given. Returns the server's result untouched.
pub fn call_tool(server: &Server, folder: &Path, tool: &str, arguments: Value, timeout: Duration) -> Result<Value, String> {
    let mut conn = Conn::open(server, folder)?;
    conn.request("tools/call", json!({ "name": tool, "arguments": arguments }), timeout)
}

/// Finds a server by id or by name, ignoring case.
pub fn find(folder: &Path, about: &str) -> Option<Server> {
    let lower = about.trim().to_lowercase();
    load(folder).into_iter().find(|s| s.id.eq_ignore_ascii_case(&lower) || s.name.to_lowercase() == lower)
}

/// The text parts of a tool result, joined, for showing to the owner.
pub fn result_text(result: &Value) -> String {
    let parts: Vec<String> = result["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| match c["type"].as_str() {
            Some("text") => c["text"].as_str().map(String::from),
            Some("resource") => c["resource"]["text"].as_str().map(String::from),
            _ => None,
        })
        .collect();
    if parts.is_empty() {
        result.to_string()
    } else {
        parts.join("\n")
    }
}

/// True when the server says the tool call failed.
pub fn result_failed(result: &Value) -> bool {
    result["isError"] == true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn temp(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("jarvis-mcp-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn settings_are_validated_saved_and_tokens_stay_out_of_the_file() {
        let folder = temp("settings");
        assert!(Server::from_value(&json!({"id":"bad id","name":"x","transport":"stdio","command":"npx"})).is_err());
        assert!(Server::from_value(&json!({"id":"x","name":"x","transport":"http","url":"http://example.com"})).is_err(), "plain http outside localhost is refused");
        let server = Server::from_value(&json!({"id":"demo","name":"Demo","transport":"stdio","command":"node","args":["server.js"]})).unwrap();
        let list = add(&folder, &server).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0]["has_token"], false);
        set_token(&folder, "demo", Some("pretend-token-0123456789")).unwrap();
        let list = public_list(&folder);
        assert_eq!(list[0]["has_token"], true, "token is stored in Credential Manager");
        let raw = fs::read_to_string(config_path(&folder)).unwrap();
        assert!(!raw.contains("pretend-token"), "the token must never be written to mcp.json");
        update(&folder, "demo", &json!({"enabled": false, "permissions": {"write_file": "block"}})).unwrap();
        let s = load(&folder);
        assert!(!s[0].enabled);
        assert_eq!(s[0].permissions["write_file"], "block");
        remove(&folder, "demo").unwrap();
        assert_eq!(secrets::read(&token_name(&folder, "demo")), None, "removing a server removes its token");
        assert!(folder.join("mcp.json").is_file());
        let _ = fs::remove_dir_all(&folder);
        assert!(presets(Path::new("C:/x")).iter().any(|p| p["preset"] == "playwright"));
    }

    #[test]
    fn sse_and_json_answers_are_both_read() {
        let id = 2;
        assert_eq!(parse_body(r#"{"jsonrpc":"2.0","id":2,"result":{"ok":1}}"#, id).unwrap()["result"]["ok"], 1);
        let sse = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\",\"params\":{}}\n\ndata: {\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"ok\":2}}\n\n";
        assert_eq!(parse_body(sse, id).unwrap()["result"]["ok"], 2);
        assert!(parse_body("data: not json\n\n", id).is_err());
    }

    #[test]
    fn a_real_stdio_mcp_server_is_discovered_and_called() {
        let folder = temp("stdio");
        let script = folder.join("server.mjs");
        fs::write(&script, r#"
import readline from 'node:readline';
const rl = readline.createInterface({ input: process.stdin });
const send = (o) => process.stdout.write(JSON.stringify(o) + '\n');
rl.on('line', (line) => {
  let m; try { m = JSON.parse(line); } catch { return; }
  if (m.id === undefined) return; // notification
  if (m.method === 'initialize') return send({ jsonrpc: '2.0', id: m.id, result: { protocolVersion: '2025-06-18', capabilities: { tools: {} }, serverInfo: { name: 'fake', version: '1.0' } } });
  if (m.method === 'tools/list') return send({ jsonrpc: '2.0', id: m.id, result: { tools: [{ name: 'echo', description: 'Say it back', inputSchema: { type: 'object', properties: { text: { type: 'string' } } } }, { name: 'fail', description: 'Fails', inputSchema: { type: 'object' } }] } });
  if (m.method === 'resources/list') return send({ jsonrpc: '2.0', id: m.id, result: { resources: [{ uri: 'file:///note.txt', name: 'Note' }] } });
  if (m.method === 'prompts/list') return send({ jsonrpc: '2.0', id: m.id, result: { prompts: [{ name: 'greet', description: 'Greet' }] } });
  if (m.method === 'tools/call') {
    if (m.params.name === 'echo') return send({ jsonrpc: '2.0', id: m.id, result: { content: [{ type: 'text', text: 'echo: ' + (m.params.arguments.text || '') }], isError: false } });
    return send({ jsonrpc: '2.0', id: m.id, result: { content: [{ type: 'text', text: 'it broke' }], isError: true } });
  }
  send({ jsonrpc: '2.0', id: m.id, error: { code: -32601, message: 'no such method' } });
});
"#).unwrap();
        let server = Server::from_value(&json!({"id": format!("fake-{}", std::process::id()), "name": "Fake", "transport": "stdio", "command": "node", "args": [script.display().to_string()], "timeout_seconds": 10})).unwrap();
        // A blocked tool is refused before the server is even contacted; allowed ones run after approval.
        let found = discover(&server, &folder).expect("discover");
        assert_eq!(found["server_info"]["name"], "fake");
        assert_eq!(found["tools"].as_array().unwrap().len(), 2);
        assert_eq!(found["resources"][0]["name"], "Note");
        assert_eq!(found["prompts"][0]["name"], "greet");
        let result = call_tool(&server, &folder, "echo", json!({"text": "hello"}), Duration::from_secs(10)).expect("call");
        assert_eq!(result_text(&result), "echo: hello");
        assert!(!result_failed(&result));
        let bad = call_tool(&server, &folder, "fail", json!({}), Duration::from_secs(10)).expect("call returns result");
        assert!(result_failed(&bad));
        // A missing program gives a clear error, not a hang.
        let missing = Server::from_value(&json!({"id":"none","name":"None","transport":"stdio","command":"jarvis-no-such-program-xyz", "timeout_seconds": 2})).unwrap();
        assert!(discover(&missing, &folder).is_err());
        // A server that never answers times out within its limit.
        let silent = folder.join("silent.mjs");
        fs::write(&silent, "process.stdin.on('data', () => {}); setInterval(() => {}, 1000);").unwrap();
        let slow = Server::from_value(&json!({"id":"slow","name":"Slow","transport":"stdio","command":"node","args":[silent.display().to_string()], "timeout_seconds": 1})).unwrap();
        let began = std::time::Instant::now();
        assert!(discover(&slow, &folder).is_err());
        assert!(began.elapsed() < Duration::from_secs(8), "timeout respected: {:?}", began.elapsed());
        let _ = fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_real_streamable_http_mcp_server_is_discovered_and_called() {
        let folder = temp("http");
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                let mut buf = Vec::new();
                let mut byte = [0u8; 1];
                while let Ok(1) = stream.read(&mut byte) {
                    buf.push(byte[0]);
                    if buf.ends_with(b"\r\n\r\n") {
                        break;
                    }
                }
                let head = String::from_utf8_lossy(&buf).to_string();
                let len: usize = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length:").and_then(|v| v.trim().parse().ok())).unwrap_or(0);
                let mut body = vec![0u8; len];
                stream.read_exact(&mut body).ok();
                let req: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
                let auth_ok = head.to_lowercase().contains("authorization: bearer pretend-http-token-123456");
                let (status, extra, payload) = if !auth_ok {
                    ("401 Unauthorized", "", "{\"error\":\"no token\"}".to_string())
                } else if req["method"] == "initialize" {
                    ("200 OK", "Mcp-Session-Id: sess-1\r\n", json!({"jsonrpc":"2.0","id":req["id"],"result":{"protocolVersion":"2025-06-18","capabilities":{},"serverInfo":{"name":"http-fake","version":"1"}}}).to_string())
                } else if req["id"].is_null() {
                    ("202 Accepted", "", String::new())
                } else if !head.to_lowercase().contains("mcp-session-id: sess-1") {
                    ("400 Bad Request", "", "{\"error\":\"no session\"}".to_string())
                } else if req["method"] == "tools/list" {
                    // Answer as a server-sent event stream, as streamable HTTP allows.
                    let event = format!("event: message\ndata: {}\n\n", json!({"jsonrpc":"2.0","id":req["id"],"result":{"tools":[{"name":"ping","description":"Ping","inputSchema":{"type":"object"}}]}}));
                    ("200 OK", "Content-Type: text/event-stream\r\n", event)
                } else if req["method"] == "tools/call" {
                    ("200 OK", "Content-Type: application/json\r\n", json!({"jsonrpc":"2.0","id":req["id"],"result":{"content":[{"type":"text","text":"pong"}]}}).to_string())
                } else {
                    ("200 OK", "", json!({"jsonrpc":"2.0","id":req["id"],"result":{}}).to_string())
                };
                let reply = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{extra}Connection: close\r\n\r\n{payload}", payload.len());
                let _ = stream.write_all(reply.as_bytes());
            }
        });
        let id = format!("http-{}", std::process::id());
        let server = Server::from_value(&json!({"id": id, "name": "HTTP fake", "transport": "http", "url": format!("http://127.0.0.1:{port}/mcp"), "timeout_seconds": 8})).unwrap();
        secrets::save(&token_name(&folder, &id), "pretend-http-token-123456").unwrap();
        let found = discover(&server, &folder).expect("http discover");
        assert_eq!(found["tools"][0]["name"], "ping");
        let result = call_tool(&server, &folder, "ping", json!({}), Duration::from_secs(8)).expect("http call");
        assert_eq!(result_text(&result), "pong");
        secrets::save(&token_name(&folder, &id), "wrong-token-0123456789012345").unwrap();
        let refused = discover(&server, &folder).unwrap_err().to_lowercase();
        assert!(refused.contains("token") || refused.contains("401"), "auth failure is clear: {refused}");
        let _ = secrets::forget(&token_name(&folder, &id));
        let _ = fs::remove_dir_all(&folder);
    }
}
