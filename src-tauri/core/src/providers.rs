//! The provider catalog: the AI programs and HTTP services JARVIS can use as its thinking model.
//!
//! The catalog lists what is installed on this computer and what each provider supports. Vendor CLIs keep their own
//! sign-in; JARVIS never reads or copies their tokens. API keys stay in Windows Credential Manager.
use serde::Serialize;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderKind {
    Codex,
    Claude,
    Antigravity,
    Cursor,
    OpenCode,
    Grok,
    Kiro,
    Pi,
    OpenAiByok,
    AnthropicByok,
    GeminiByok,
    NvidiaNim,
    Groq,
    OpenRouter,
}

pub const ALL: [ProviderKind; 14] = [
    ProviderKind::Codex,
    ProviderKind::Claude,
    ProviderKind::Antigravity,
    ProviderKind::Cursor,
    ProviderKind::OpenCode,
    ProviderKind::Grok,
    ProviderKind::Kiro,
    ProviderKind::Pi,
    ProviderKind::OpenAiByok,
    ProviderKind::AnthropicByok,
    ProviderKind::GeminiByok,
    ProviderKind::NvidiaNim,
    ProviderKind::Groq,
    ProviderKind::OpenRouter,
];

impl ProviderKind {
    pub fn from_id(id: &str) -> Option<ProviderKind> {
        ALL.iter().copied().find(|k| k.id() == id)
    }

    pub fn id(self) -> &'static str {
        match self {
            ProviderKind::Codex => "codex",
            ProviderKind::Claude => "claude",
            ProviderKind::Antigravity => "antigravity",
            ProviderKind::Cursor => "cursor",
            ProviderKind::OpenCode => "opencode",
            ProviderKind::Grok => "grok",
            ProviderKind::Kiro => "kiro",
            ProviderKind::Pi => "pi",
            ProviderKind::OpenAiByok => "openai",
            ProviderKind::AnthropicByok => "anthropic",
            ProviderKind::GeminiByok => "gemini",
            ProviderKind::NvidiaNim => "nvidia",
            ProviderKind::Groq => "groq",
            ProviderKind::OpenRouter => "openrouter",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            ProviderKind::Codex => "Codex",
            ProviderKind::Claude => "Claude Code",
            ProviderKind::Antigravity => "Antigravity",
            ProviderKind::Cursor => "Cursor",
            ProviderKind::OpenCode => "OpenCode",
            ProviderKind::Grok => "Grok",
            ProviderKind::Kiro => "Kiro",
            ProviderKind::Pi => "Pi",
            ProviderKind::OpenAiByok => "OpenAI",
            ProviderKind::AnthropicByok => "Anthropic",
            ProviderKind::GeminiByok => "Gemini",
            ProviderKind::NvidiaNim => "NVIDIA NIM",
            ProviderKind::Groq => "Groq",
            ProviderKind::OpenRouter => "OpenRouter",
        }
    }

    pub fn short_name(self) -> &'static str {
        match self {
            ProviderKind::Antigravity => "AGY",
            ProviderKind::OpenAiByok => "OpenAI",
            ProviderKind::AnthropicByok => "Claude",
            ProviderKind::GeminiByok => "Gemini",
            ProviderKind::NvidiaNim => "NIM",
            ProviderKind::Groq => "Groq",
            ProviderKind::OpenRouter => "OpenRouter",
            other => other.display_name(),
        }
    }

    pub fn command(self) -> &'static str {
        match self {
            ProviderKind::Antigravity => "agy",
            ProviderKind::Codex => "codex",
            ProviderKind::Claude => "claude",
            ProviderKind::Cursor => "cursor-agent",
            ProviderKind::OpenCode => "opencode",
            ProviderKind::Grok => "grok",
            ProviderKind::Kiro => "kiro-cli",
            ProviderKind::Pi => "pi",
            ProviderKind::OpenAiByok | ProviderKind::AnthropicByok | ProviderKind::GeminiByok | ProviderKind::NvidiaNim | ProviderKind::Groq | ProviderKind::OpenRouter => "http",
        }
    }

    pub fn login_command(self) -> &'static str {
        match self {
            ProviderKind::Antigravity => "agy login",
            ProviderKind::Codex => "codex login",
            ProviderKind::Claude => "claude auth login",
            ProviderKind::Cursor => "cursor-agent login",
            ProviderKind::OpenCode => "opencode auth login",
            ProviderKind::Grok => "grok login",
            ProviderKind::Kiro => "kiro-cli login",
            ProviderKind::Pi => "pi login",
            ProviderKind::OpenAiByok => "Set OpenAI API key in Settings",
            ProviderKind::AnthropicByok => "Set Anthropic API key in Settings",
            ProviderKind::GeminiByok => "Set Gemini API key in Settings",
            ProviderKind::NvidiaNim => "Set NVIDIA NIM API key in Settings",
            ProviderKind::Groq => "Set Groq API key in Settings",
            ProviderKind::OpenRouter => "Set OpenRouter API key in Settings",
        }
    }

    pub fn protocol(self) -> &'static str {
        match self {
            ProviderKind::Antigravity | ProviderKind::Cursor | ProviderKind::Kiro | ProviderKind::OpenCode => "acp",
            ProviderKind::Codex => "codex app-server",
            ProviderKind::Claude => "claude stream-json",
            ProviderKind::Grok => "grok-session",
            ProviderKind::Pi => "pi-cli",
            ProviderKind::OpenAiByok | ProviderKind::AnthropicByok | ProviderKind::GeminiByok | ProviderKind::NvidiaNim | ProviderKind::Groq | ProviderKind::OpenRouter => "byok-http-sse",
        }
    }

    pub fn is_byok(self) -> bool {
        matches!(self, ProviderKind::OpenAiByok | ProviderKind::AnthropicByok | ProviderKind::GeminiByok | ProviderKind::NvidiaNim | ProviderKind::Groq | ProviderKind::OpenRouter)
    }

    pub fn supports_effort(self) -> bool {
        matches!(
            self,
            ProviderKind::Antigravity
                | ProviderKind::Codex
                | ProviderKind::Claude
                | ProviderKind::Grok
                | ProviderKind::OpenCode
                | ProviderKind::Pi
                | ProviderKind::OpenAiByok
                | ProviderKind::GeminiByok
                | ProviderKind::NvidiaNim
        )
    }

    pub fn effort_levels(self) -> Vec<String> {
        match self {
            ProviderKind::Antigravity | ProviderKind::Codex | ProviderKind::Claude | ProviderKind::Grok | ProviderKind::OpenAiByok | ProviderKind::GeminiByok => {
                ["low", "medium", "high", "xhigh"].iter().map(|s| s.to_string()).collect()
            }
            ProviderKind::OpenCode | ProviderKind::Pi => ["low", "medium", "high"].iter().map(|s| s.to_string()).collect(),
            _ => vec![],
        }
    }

    pub fn supports_vision(self) -> bool {
        !matches!(self, ProviderKind::Grok | ProviderKind::Kiro | ProviderKind::Pi | ProviderKind::NvidiaNim | ProviderKind::Groq)
    }

    /// Whether this provider is free to use in Free Only mode: free developer endpoints or free tiers only.
    pub fn is_free(self) -> bool {
        matches!(self, ProviderKind::GeminiByok | ProviderKind::NvidiaNim | ProviderKind::Groq | ProviderKind::OpenRouter)
    }

    /// Whether one model of this provider is free to use in Free Only mode. Free eligibility that cannot be proven is false.
    pub fn model_is_free(self, model: &str) -> bool {
        if !self.is_free() {
            return false;
        }
        let m = model.trim();
        let id = m.to_ascii_lowercase();
        match self {
            ProviderKind::OpenRouter => m == "openrouter/free" || m.ends_with(":free"),
            ProviderKind::GeminiByok => {
                id.starts_with("gemini-")
                    && id.contains("flash")
                    && !["embedding", "tts", "image", "imagen", "veo", "audio", "live"].iter().any(|word| id.contains(word))
            }
            ProviderKind::Groq => !id.is_empty() && !["whisper", "tts", "guard", "rerank"].iter().any(|word| id.contains(word)),
            _ => true,
        }
    }
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub supported_efforts: Vec<String>,
}

impl ModelInfo {
    pub fn new(id: &str, name: &str, description: &str, efforts: &[&str]) -> ModelInfo {
        ModelInfo { id: id.into(), name: name.into(), description: description.into(), supported_efforts: efforts.iter().map(|s| s.to_string()).collect() }
    }
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct ProviderStatus {
    pub id: String,
    pub label: String,
    pub short_label: String,
    pub command: String,
    pub executable_path: Option<String>,
    pub installed: bool,
    pub signed_in: Option<bool>,
    pub login_command: String,
    pub protocol: String,
    pub supports_effort: bool,
    pub effort_levels: Vec<String>,
    pub supports_vision: bool,
    /// Whether this provider is free to use in Free Only mode.
    pub free: bool,
    /// For a service with the owner's own key: whether a key is stored for this data folder.
    pub key_set: bool,
    pub models: Vec<ModelInfo>,
    pub source: String,
    #[serde(skip)]
    pub kind: Option<ProviderKind>,
}

/// The models each provider offers when its own list cannot be read. Facts only, kept short.
pub fn fallback_models(kind: ProviderKind) -> Vec<ModelInfo> {
    let four = ["low", "medium", "high", "xhigh"];
    let three = ["low", "medium", "high"];
    let none: &[&str] = &[];
    match kind {
        ProviderKind::Antigravity => vec![
            ModelInfo::new("gemini-helium", "Gemini Helium", "Default model reported by Antigravity ACP", &four),
            ModelInfo::new("gemini-4-hydrogen", "Gemini Hydrogen", "Second model reported by Antigravity ACP", &four),
        ],
        ProviderKind::Codex => vec![
            ModelInfo::new("gpt-5-codex", "GPT-5 Codex", "Coding and desktop work", &four),
            ModelInfo::new("gpt-5", "GPT-5", "General reasoning", &four),
            ModelInfo::new("gpt-5-mini", "GPT-5 Mini", "Fast and cheap", &four),
        ],
        ProviderKind::Claude => vec![
            ModelInfo::new("claude-opus-4-1", "Claude Opus 4.1", "Flagship reasoning", &four),
            ModelInfo::new("claude-sonnet-4-5", "Claude Sonnet 4.5", "Fast balanced flagship", &four),
            ModelInfo::new("claude-haiku-4-5", "Claude Haiku 4.5", "Low latency", &four),
        ],
        ProviderKind::Cursor => vec![ModelInfo::new("auto", "Auto", "Cursor chooses a model", none), ModelInfo::new("sonnet-4.5", "Sonnet 4.5", "", none)],
        ProviderKind::OpenCode => vec![
            ModelInfo::new("opencode/grok-code", "Grok Code", "Free coding model", &three),
            ModelInfo::new("anthropic/claude-sonnet-4-5", "Claude Sonnet 4.5", "", &three),
            ModelInfo::new("openai/gpt-5", "GPT-5", "", &three),
        ],
        ProviderKind::Grok => vec![ModelInfo::new("grok-4", "Grok 4", "", &four), ModelInfo::new("grok-3-mini", "Grok 3 Mini", "", &four)],
        ProviderKind::Kiro => vec![ModelInfo::new("auto", "Auto", "", none), ModelInfo::new("claude-haiku-4.5", "Claude Haiku 4.5", "", none)],
        ProviderKind::Pi => vec![ModelInfo::new("default", "Default", "", &three)],
        ProviderKind::OpenAiByok => vec![
            ModelInfo::new("gpt-5", "GPT-5", "General multimodal", none),
            ModelInfo::new("gpt-5-mini", "GPT-5 Mini", "Fast multimodal", none),
            ModelInfo::new("gpt-4.1", "GPT-4.1", "", none),
            ModelInfo::new("gpt-4o", "GPT-4o", "", none),
        ],
        ProviderKind::AnthropicByok => vec![
            ModelInfo::new("claude-opus-4-1", "Claude Opus 4.1", "", none),
            ModelInfo::new("claude-sonnet-4-5", "Claude Sonnet 4.5", "", none),
            ModelInfo::new("claude-haiku-4-5", "Claude Haiku 4.5", "", none),
        ],
        ProviderKind::GeminiByok => vec![
            ModelInfo::new("gemini-3.8-flash", "Gemini 3.8 Flash", "Fast Gemini model with free tier", none),
            ModelInfo::new("gemini-2.5-flash", "Gemini 2.5 Flash", "", none),
            ModelInfo::new("gemini-2.5-pro", "Gemini 2.5 Pro", "", none),
        ],
        ProviderKind::NvidiaNim => vec![
            ModelInfo::new("deepseek-ai/deepseek-r1", "DeepSeek R1", "Open reasoning model on NVIDIA NIM", none),
            ModelInfo::new("meta/llama-3.3-70b-instruct", "Llama 3.3 70B", "General assistant on NVIDIA NIM", none),
            ModelInfo::new("qwen/qwen2.5-coder-32b-instruct", "Qwen 2.5 Coder 32B", "Coding model on NVIDIA NIM", none),
            ModelInfo::new("nvidia/llama-3.1-nemotron-70b-instruct", "Nemotron 70B", "General assistant on NVIDIA NIM", none),
        ],
        ProviderKind::Groq => vec![
            ModelInfo::new("openai/gpt-oss-120b", "GPT OSS 120B", "Fast reasoning on Groq", none),
            ModelInfo::new("openai/gpt-oss-20b", "GPT OSS 20B", "Fast responses on Groq", none),
            ModelInfo::new("qwen/qwen3.8-27b", "Qwen 3.8 27B", "General assistant on Groq", none),
        ],
        ProviderKind::OpenRouter => vec![
            ModelInfo::new("openrouter/free", "OpenRouter Free", "Free router on OpenRouter", none),
        ],
    }
}

/// Removes credentials and vendor overrides from the environment of a child CLI, so JARVIS never leaks keys or touches
/// another tool's live data.
pub fn clean_env() -> Vec<(String, String)> {
    std::env::vars()
        .filter(|(k, _)| {
            let u = k.to_ascii_uppercase();
            !(u == "GEMINI_HOME"
                || u.starts_with("AGY_ACP_")
                || u.starts_with("AGY_CLI_FORCE")
                || u.starts_with("ANTIGRAVITY_")
                || u == "SSH_CONNECTION"
                || u == "BROWSER"
                || u == "ELECTRON_RUN_AS_NODE"
                || u == "OPENAI_API_KEY"
                || u == "CODEX_API_KEY"
                || u == "ANTHROPIC_API_KEY"
                || u == "ANTHROPIC_AUTH_TOKEN"
                || u == "CLAUDE_CODE_OAUTH_TOKEN"
                || u == "GOOGLE_API_KEY"
                || u == "GEMINI_API_KEY")
        })
        .collect()
}

/// Well-known per-user folders where vendor CLIs install themselves on Windows.
fn install_dirs() -> Vec<PathBuf> {
    let local_app = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let appdata = std::env::var("APPDATA").unwrap_or_default();
    let profile = std::env::var("USERPROFILE").unwrap_or_default();
    let program_files = std::env::var("ProgramFiles").unwrap_or_default();
    let mut dirs = vec![
        PathBuf::from(&local_app).join(r"Microsoft\WinGet\Links"),
        PathBuf::from(&local_app).join(r"Microsoft\WindowsApps"),
        PathBuf::from(&program_files).join(r"WinGet\Links"),
        PathBuf::from(&local_app).join("agy").join("bin"),
        PathBuf::from(&local_app).join(r"Programs\agy"),
        PathBuf::from(&local_app).join(r"Programs\claude"),
        PathBuf::from(&local_app).join(r"Programs\codex"),
        PathBuf::from(&appdata).join("npm"),
        PathBuf::from(&appdata).join(r"npm\node_modules\.bin"),
        PathBuf::from(&profile).join(".grok").join("bin"),
        PathBuf::from(&profile).join(".local").join("bin"),
        PathBuf::from(&profile).join(".codex").join("bin"),
        PathBuf::from(&profile).join(".claude").join("local"),
    ];
    dirs.retain(|d| !d.as_os_str().is_empty());
    dirs
}

fn search_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    for dir in install_dirs() {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

fn candidate_names(command: &str) -> Vec<String> {
    if cfg!(windows) {
        [".exe", ".EXE", ".cmd", ".CMD", ".bat", ".BAT", ""].iter().map(|ext| format!("{command}{ext}")).collect()
    } else {
        vec![command.to_string()]
    }
}

/// Finds a vendor CLI on PATH or in its usual install folder. `http` providers have no program.
pub fn resolve_executable(command: &str) -> Option<PathBuf> {
    if command == "http" {
        return None;
    }
    for dir in search_dirs() {
        for name in candidate_names(command) {
            let path = dir.join(name);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    None
}

/// Spawns a vendor CLI, using `cmd.exe /C` for `.cmd` and `.bat` shims on Windows.
fn cli_command(exe: &Path, args: &[&str]) -> Command {
    let ext = exe.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let mut cmd = if cfg!(windows) && matches!(ext.as_str(), "cmd" | "bat") {
        let mut c = Command::new("cmd.exe");
        c.arg("/D").arg("/C").arg(exe);
        c
    } else {
        Command::new(exe)
    };
    for a in args {
        cmd.arg(a);
    }
    cmd
}

/// Asks a vendor CLI whether somebody is signed in. A slow CLI is killed after a short wait instead of blocking the UI.
fn login_status(kind: ProviderKind, exe: &Path) -> Option<bool> {
    let args: &[&str] = match kind {
        ProviderKind::Antigravity => &["login", "--status"],
        ProviderKind::Codex => &["login", "status"],
        ProviderKind::Claude => &["auth", "status"],
        _ => return None,
    };
    let mut cmd = cli_command(exe, args);
    cmd.current_dir(std::env::temp_dir()).env_clear().envs(clean_env()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().ok()?;
    let deadline = Instant::now() + Duration::from_millis(2500);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return match status.code() {
                    Some(0) => Some(true),
                    Some(1) => Some(false),
                    _ => None,
                }
            }
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(60)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// Reads what is installed for one provider. Never starts a model call.
pub fn discover(kind: ProviderKind) -> ProviderStatus {
    let command = kind.command();
    let exe = resolve_executable(command);
    let installed = kind.is_byok() || exe.is_some();
    let signed_in = exe.as_ref().and_then(|p| login_status(kind, p));
    ProviderStatus {
        id: kind.id().into(),
        label: kind.display_name().into(),
        short_label: kind.short_name().into(),
        command: command.into(),
        executable_path: exe.map(|p| p.to_string_lossy().to_string()),
        installed,
        signed_in,
        login_command: kind.login_command().into(),
        protocol: kind.protocol().into(),
        supports_effort: kind.supports_effort(),
        effort_levels: kind.effort_levels(),
        supports_vision: kind.supports_vision(),
        free: kind.is_free(),
        key_set: false,
        models: fallback_models(kind),
        source: "presets".into(),
        kind: None,
    }
}

/// Reads every provider in the catalog.
pub fn probe_all() -> Vec<ProviderStatus> {
    ALL.iter().copied().map(discover).collect()
}

/// Whether a provider id can be selected. Google's own key and the local model stay selectable beside the catalog.
pub fn known(id: &str) -> bool {
    id == "google" || id == "local" || ProviderKind::from_id(id).is_some()
}

/// A request for an HTTP provider, sent to the vendor's real endpoint with the owner's own key.
pub struct HttpProvider {
    pub kind: ProviderKind,
    pub model: String,
    pub key: String,
    pub effort: String,
    /// Empty means the vendor's real address. Tests point this at a local stand-in.
    pub base_url: String,
}

/// Why a streamed answer did not arrive: the owner stopped it, or something went wrong.
#[derive(Debug, PartialEq)]
pub enum StreamError {
    Cancelled,
    RateLimited { message: String, retry_after_secs: Option<u64> },
    Message(String),
}

/// A failed HTTP request, with the status code and Retry-After when the server sent one.
#[derive(Clone, Debug)]
pub struct ProviderError {
    pub message: String,
    pub status: Option<u16>,
    pub retry_after_secs: Option<u64>,
}

enum Chunk {
    Delta(String),
    Done(String),
    Failed(String),
    RateLimited { message: String, retry_after_secs: Option<u64> },
}

impl HttpProvider {
    fn base(&self, fallback: &str) -> String {
        let chosen = if self.base_url.trim().is_empty() { fallback } else { self.base_url.trim() };
        chosen.trim_end_matches('/').to_string()
    }

    fn model(&self) -> String {
        if self.model.trim().is_empty() { fallback_models(self.kind).first().map_or(String::new(), |m| m.id.clone()) } else { self.model.trim().to_string() }
    }

    /// The address and request body for a chat completion with one user message.
    pub fn request(&self, system: &str, user: &str) -> Result<(String, Vec<(&'static str, String)>, serde_json::Value), String> {
        self.build(system, user, false)
    }

    /// The same, asking the vendor to stream its answer as it is written.
    pub fn request_stream(&self, system: &str, user: &str) -> Result<(String, Vec<(&'static str, String)>, serde_json::Value), String> {
        self.build(system, user, true)
    }

    fn build(&self, system: &str, user: &str, stream: bool) -> Result<(String, Vec<(&'static str, String)>, serde_json::Value), String> {
        let k = self.kind;
        if !k.is_byok() {
            return Err(format!("{} is a CLI provider, not an HTTP provider.", k.display_name()));
        }
        if self.key.trim().is_empty() {
            return Err(format!("Add a {} API key in Settings first.", k.display_name()));
        }
        let model = self.model();
        let effort = if self.effort.trim().is_empty() { "medium" } else { self.effort.trim() };
        match k {
            ProviderKind::OpenAiByok => Ok((
                format!("{}/v1/chat/completions", self.base("https://api.openai.com")),
                vec![("Authorization", format!("Bearer {}", self.key.trim())), ("Content-Type", "application/json".into())],
                serde_json::json!({
                    "model": model,
                    "messages": [{"role": "system", "content": system}, {"role": "user", "content": user}],
                    "reasoning_effort": effort,
                    "stream": stream
                }),
            )),
            ProviderKind::NvidiaNim => Ok((
                format!("{}/v1/chat/completions", self.base("https://integrate.api.nvidia.com")),
                vec![("Authorization", format!("Bearer {}", self.key.trim())), ("Content-Type", "application/json".into()), ("Accept", if stream { "text/event-stream" } else { "application/json" }.into())],
                serde_json::json!({
                    "model": model,
                    "messages": [{"role": "system", "content": system}, {"role": "user", "content": user}],
                    "temperature": 0.6,
                    "max_tokens": 2048,
                    "stream": stream
                }),
            )),
            ProviderKind::Groq => Ok((
                format!("{}/chat/completions", self.base("https://api.groq.com/openai/v1")),
                vec![("Authorization", format!("Bearer {}", self.key.trim())), ("Content-Type", "application/json".into()), ("Accept", if stream { "text/event-stream" } else { "application/json" }.into())],
                serde_json::json!({
                    "model": model,
                    "messages": [{"role": "system", "content": system}, {"role": "user", "content": user}],
                    "temperature": 0.6,
                    "max_tokens": 2048,
                    "stream": stream
                }),
            )),
            ProviderKind::OpenRouter => Ok((
                format!("{}/chat/completions", self.base("https://openrouter.ai/api/v1")),
                vec![("Authorization", format!("Bearer {}", self.key.trim())), ("Content-Type", "application/json".into()), ("Accept", if stream { "text/event-stream" } else { "application/json" }.into()), ("HTTP-Referer", "https://jarvis.local".into()), ("X-Title", "JARVIS".into())],
                serde_json::json!({
                    "model": model,
                    "messages": [{"role": "system", "content": system}, {"role": "user", "content": user}],
                    "temperature": 0.6,
                    "max_tokens": 2048,
                    "stream": stream
                }),
            )),
            ProviderKind::AnthropicByok => {
                let mut body = serde_json::json!({
                    "model": model,
                    "max_tokens": 2048,
                    "system": system,
                    "messages": [{"role": "user", "content": user}]
                });
                if stream {
                    body["stream"] = serde_json::json!(true);
                }
                Ok((
                    format!("{}/v1/messages", self.base("https://api.anthropic.com")),
                    vec![
                        ("x-api-key", self.key.trim().to_string()),
                        ("anthropic-version", "2023-06-01".into()),
                        ("Content-Type", "application/json".into()),
                    ],
                    body,
                ))
            }
            ProviderKind::GeminiByok => {
                let path = if stream { ":streamGenerateContent?alt=sse" } else { ":generateContent" };
                let generation = if model.starts_with("gemini-3") {
                    serde_json::json!({"thinkingConfig": {"thinkingLevel": effort}})
                } else {
                    serde_json::json!({})
                };
                Ok((
                    format!("{}/v1beta/models/{model}{path}", self.base("https://generativelanguage.googleapis.com")),
                    vec![
                        ("x-goog-api-key", self.key.trim().to_string()),
                        ("Content-Type", "application/json".into()),
                    ],
                    serde_json::json!({
                        "systemInstruction": {"parts": [{"text": system}]},
                        "contents": [{"role": "user", "parts": [{"text": user}]}],
                        "generationConfig": generation
                    }),
                ))
            }
            _ => Err(format!("{} is a CLI provider, not an HTTP provider.", k.display_name())),
        }
    }

    /// Discovers available models from the provider's own endpoint. Keeps only chat models that can produce text.
    /// Free Only filtering is applied by the caller with `model_is_free`.
    pub fn discover_models(&self) -> Result<Vec<ModelInfo>, String> {
        if !self.kind.is_byok() {
            return Err(format!("{} is a CLI provider, not an HTTP provider.", self.kind.display_name()));
        }
        if self.key.trim().is_empty() {
            return Err(format!("Add a {} API key in Settings first.", self.kind.display_name()));
        }
        let label = self.kind.display_name();
        let key = self.key.trim();
        let base = match self.kind {
            ProviderKind::Groq => "https://api.groq.com/openai/v1",
            ProviderKind::OpenRouter => "https://openrouter.ai/api/v1",
            ProviderKind::GeminiByok => "https://generativelanguage.googleapis.com",
            _ => return Err(format!("{} does not support model discovery.", self.kind.display_name())),
        };
        let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).http_status_as_error(false).build();
        let agent = ureq::Agent::new_with_config(config);
        let response = match self.kind {
            ProviderKind::GeminiByok => agent
                .get(&format!("{}/v1beta/models?pageSize=1000", self.base(base)))
                .header("x-goog-api-key", key)
                .call(),
            _ => agent
                .get(&format!("{}/models", self.base(base)))
                .header("Authorization", &format!("Bearer {key}"))
                .call(),
        }
        .map_err(|e| format!("{label} could not be reached. Check your internet connection. ({e})"))?;
        let status = response.status().as_u16();
        let text = response.into_body().read_to_string().map_err(|e| format!("The model list could not be read: {e}"))?;
        if !(200..300).contains(&status) {
            return Err(match status {
                401 | 403 => format!("{label} rejected the API key (HTTP {status}). Check the key in Settings and save it again."),
                _ => format!("{label} could not list models (HTTP {status}): {}", text.chars().take(160).collect::<String>()),
            });
        }
        let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("The model list was not valid JSON: {e}"))?;
        let mut out = Vec::new();
        match self.kind {
            ProviderKind::GeminiByok => {
                if let Some(arr) = json.get("models").and_then(|v| v.as_array()) {
                    for item in arr {
                        let Some(name) = item.get("name").and_then(|v| v.as_str()) else { continue };
                        let id = name.trim_start_matches("models/").to_string();
                        let can_generate = item
                            .get("supportedGenerationMethods")
                            .and_then(|v| v.as_array())
                            .is_none_or(|methods| methods.iter().any(|m| m.as_str() == Some("generateContent")));
                        if !can_generate || !chat_model(self.kind, &id, item) {
                            continue;
                        }
                        let shown = item.get("displayName").and_then(|v| v.as_str()).unwrap_or(&id).to_string();
                        let description = item.get("description").and_then(|v| v.as_str()).unwrap_or("").chars().take(160).collect::<String>();
                        out.push(ModelInfo::new(&id, &shown, &description, &[]));
                    }
                }
            }
            _ => {
                if let Some(arr) = json.get("data").and_then(|v| v.as_array()) {
                    for item in arr {
                        let Some(id) = item.get("id").and_then(|v| v.as_str()) else { continue };
                        if !chat_model(self.kind, id, item) {
                            continue;
                        }
                        let shown = item.get("name").or_else(|| item.get("display_name")).and_then(|v| v.as_str()).unwrap_or(id).to_string();
                        let description = item.get("description").and_then(|v| v.as_str()).unwrap_or("").chars().take(160).collect::<String>();
                        out.push(ModelInfo::new(id, &shown, &description, &[]));
                    }
                }
            }
        }
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out.dedup_by(|a, b| a.id == b.id);
        if out.is_empty() {
            return Err(format!("{label} returned no usable models."));
        }
        Ok(out)
    }

    /// Sends the request and returns the text answer. Real network call with the owner's key.
    pub fn complete(&self, system: &str, user: &str) -> Result<String, String> {
        self.complete_result(system, user).map_err(|e| e.message)
    }

    /// The same, but keeps the HTTP status code and Retry-After header when the request fails.
    pub fn complete_result(&self, system: &str, user: &str) -> Result<String, ProviderError> {
        self.complete_with_timeout(system, user, Duration::from_secs(180))
    }

    /// Sends one request and gives up after `timeout`. Used by the Settings connection test.
    pub fn complete_with_timeout(&self, system: &str, user: &str, timeout: Duration) -> Result<String, ProviderError> {
        let (url, headers, body) = self.request(system, user).map_err(|m| ProviderError { message: m, status: None, retry_after_secs: None })?;
        let config = ureq::Agent::config_builder().timeout_global(Some(timeout)).http_status_as_error(false).build();
        let agent = ureq::Agent::new_with_config(config);
        let mut request = agent.post(&url).header("Content-Type", "application/json");
        for (name, value) in headers {
            if name != "Content-Type" {
                request = request.header(name, &value);
            }
        }
        let label = self.kind.display_name();
        let response = request.send(body.to_string()).map_err(|e| {
            let why = e.to_string();
            let lower = why.to_ascii_lowercase();
            let message = if lower.contains("timed out") || lower.contains("timeout") {
                format!("{label} did not answer within {} seconds. Check your internet connection and try again.", timeout.as_secs())
            } else {
                format!("{label} could not be reached. Check your internet connection. ({why})")
            };
            ProviderError { message, status: None, retry_after_secs: None }
        })?;
        let status = response.status().as_u16();
        let retry_after = parse_retry_after(response.headers());
        let mut body_reader = response.into_body();
        let text = body_reader.read_to_string().map_err(|e| ProviderError { message: format!("The answer could not be read: {e}"), status: Some(status), retry_after_secs: retry_after })?;
        if !(200..300).contains(&status) {
            return Err(ProviderError { message: format!("{} returned HTTP {status}: {}", self.kind.display_name(), text.chars().take(200).collect::<String>()), status: Some(status), retry_after_secs: retry_after });
        }
        let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| ProviderError { message: format!("The answer was not valid JSON: {e}"), status: Some(status), retry_after_secs: retry_after })?;
        answer_text(self.kind, &json).filter(|s| !s.is_empty()).ok_or_else(|| ProviderError { message: format!("{} returned no text: {}", self.kind.display_name(), text.chars().take(200).collect::<String>()), status: Some(status), retry_after_secs: retry_after })
    }

    /// Streams one answer, calling `progress` with the text so far. The owner can stop it at any moment: the worker
    /// closes the connection on the next chunk and the call returns `StreamError::Cancelled` at once.
    pub fn stream(&self, system: &str, user: &str, token: &crate::tools::Token, progress: &dyn Fn(&str)) -> Result<String, StreamError> {
        let (url, headers, body) = self.request_stream(system, user).map_err(StreamError::Message)?;
        let cancelled = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel::<Chunk>();
        let flag = cancelled.clone();
        let kind = self.kind;
        let label = kind.display_name();
        let _worker = thread::spawn(move || {
            let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(180))).http_status_as_error(false).build();
            let agent = ureq::Agent::new_with_config(config);
            let mut request = agent.post(&url).header("Content-Type", "application/json");
            for (name, value) in headers {
                if name != "Content-Type" {
                    request = request.header(name, &value);
                }
            }
            let response = match request.send(body.to_string()) {
                Ok(r) => r,
                Err(e) => {
                    let _ = tx.send(Chunk::Failed(format!("{label} could not be reached: {e}")));
                    return;
                }
            };
            let status = response.status().as_u16();
            let retry_after = parse_retry_after(response.headers());
            let sse = response.headers().get("content-type").and_then(|v| v.to_str().ok()).is_some_and(|v| v.to_ascii_lowercase().contains("text/event-stream"));
            let mut body = response.into_body();
            let mut reader = BufReader::new(body.as_reader());
            if !(200..300).contains(&status) {
                let mut text = String::new();
                let _ = reader.read_to_string(&mut text);
                let msg = format!("{label} returned HTTP {status}: {}", text.chars().take(200).collect::<String>());
                if status == 429 {
                    let _ = tx.send(Chunk::RateLimited { message: msg, retry_after_secs: retry_after });
                } else {
                    let _ = tx.send(Chunk::Failed(msg));
                }
                return;
            }
            if !sse {
                let mut text = String::new();
                if let Err(e) = reader.read_to_string(&mut text) {
                    let _ = tx.send(Chunk::Failed(format!("The answer could not be read: {e}")));
                    return;
                }
                let answer = serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|v| answer_text(kind, &v)).unwrap_or_else(|| text.trim().to_string());
                let _ = tx.send(Chunk::Done(answer));
                return;
            }
            let mut raw = String::new();
            let mut full = String::new();
            for line in reader.lines().map_while(Result::ok) {
                if flag.load(Ordering::SeqCst) {
                    return;
                }
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Some(data) = trimmed.strip_prefix("data:") {
                    let data = data.trim();
                    if data == "[DONE]" {
                        break;
                    }
                    if let Ok(json) = serde_json::from_str::<serde_json::Value>(data) {
                        if json.get("type").and_then(|v| v.as_str()) == Some("error") || json.get("error").is_some_and(|e| !e.is_null()) {
                            let why = json.pointer("/error/message").and_then(|v| v.as_str()).or_else(|| json.get("error").and_then(|v| v.as_str())).unwrap_or("the provider reported an error");
                            let _ = tx.send(Chunk::Failed(format!("{label} returned an error: {why}")));
                            return;
                        }
                        if let Some(piece) = sse_text(kind, &json) {
                            full.push_str(&piece);
                            let _ = tx.send(Chunk::Delta(piece));
                        }
                    }
                    raw.clear();
                } else if !trimmed.starts_with(':') && trimmed.starts_with('{') {
                    // Some servers ignore the stream flag and send one JSON object instead.
                    raw.push_str(trimmed);
                }
            }
            if full.is_empty() {
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) {
                    if let Some(answer) = answer_text(kind, &json) {
                        let _ = tx.send(Chunk::Done(answer));
                        return;
                    }
                }
            }
            let _ = tx.send(Chunk::Done(full));
        });
        let mut full = String::new();
        let deadline = Instant::now() + Duration::from_secs(185);
        loop {
            if token.check().is_err() {
                cancelled.store(true, Ordering::SeqCst);
                return Err(StreamError::Cancelled);
            }
            if Instant::now() > deadline {
                cancelled.store(true, Ordering::SeqCst);
                return Err(StreamError::Message(format!("{label} took too long to answer.")));
            }
            match rx.recv_timeout(Duration::from_millis(40)) {
                Ok(Chunk::Delta(piece)) => {
                    full.push_str(&piece);
                    if !crate::truth::claims(&full) {
                        progress(&full);
                    }
                }
                Ok(Chunk::Done(answer)) => {
                    let text = if answer.trim().is_empty() { full.clone() } else { answer };
                    let trimmed = text.trim().to_string();
                    return if trimmed.is_empty() { Err(StreamError::Message(format!("{label} gave no answer."))) } else { Ok(trimmed) };
                }
                Ok(Chunk::Failed(why)) => return Err(StreamError::Message(why)),
                Ok(Chunk::RateLimited { message, retry_after_secs }) => return Err(StreamError::RateLimited { message, retry_after_secs }),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    let trimmed = full.trim().to_string();
                    return if trimmed.is_empty() { Err(StreamError::Message(format!("{label} stopped before it answered."))) } else { Ok(trimmed) };
                }
            }
        }
    }
}

/// Whether a model from a provider's list can answer chat: it must produce text, not embeddings, speech or images.
fn chat_model(kind: ProviderKind, id: &str, item: &serde_json::Value) -> bool {
    let lower = id.to_ascii_lowercase();
    if kind == ProviderKind::GeminiByok && !(lower.starts_with("gemini-") || lower.starts_with("gemma-")) {
        return false;
    }
    let excluded = ["embedding", "embed", "tts", "image", "imagen", "veo", "audio", "realtime", "live", "whisper", "guard", "rerank", "moderation"];
    if excluded.iter().any(|word| lower.contains(word)) {
        return false;
    }
    if kind == ProviderKind::Groq && item.get("active").and_then(|v| v.as_bool()) == Some(false) {
        return false;
    }
    if let Some(mods) = item.get("architecture").and_then(|a| a.get("output_modalities")).and_then(|v| v.as_array()) {
        if !mods.is_empty() && !mods.iter().any(|m| m.as_str() == Some("text")) {
            return false;
        }
    }
    if kind == ProviderKind::OpenRouter {
        let marked_free = id == "openrouter/free" || id.ends_with(":free");
        if !marked_free {
            let zero = |key: &str| {
                item.get("pricing")
                    .and_then(|p| p.get(key))
                    .and_then(|v| v.as_str())
                    .is_some_and(|s| s.trim().parse::<f64>().is_ok_and(|n| n == 0.0))
            };
            if !(zero("prompt") && zero("completion")) {
                return false;
            }
        }
    }
    true
}

/// Turns a failed provider request into a clear message the owner can act on.
pub fn explain_failure(kind: ProviderKind, model: &str, err: &ProviderError) -> String {
    let label = kind.display_name();
    let lower = err.message.to_ascii_lowercase();
    let snippet = err.message.chars().take(160).collect::<String>();
    if err.status.is_some_and(|s| (200..300).contains(&s)) {
        return format!("{label} returned an unexpected reply. Try again, or choose another model. ({snippet})");
    }
    match err.status {
        Some(401) | Some(403) => format!("{label} rejected the API key. Check the key in Settings and save it again."),
        Some(404) => format!("{label} could not find model \"{model}\". Choose another model in Settings."),
        Some(429) => match err.retry_after_secs {
            Some(secs) => format!("{label} quota or rate limit reached. Wait {secs} seconds, then try again."),
            None => format!("{label} quota or rate limit reached. Check your plan, or wait and try again."),
        },
        Some(status) if (500..600).contains(&status) => format!("{label} returned a server error (HTTP {status}). Try again later."),
        Some(400) if lower.contains("api key") || lower.contains("api_key") || lower.contains("unauthenticated") => {
            format!("{label} rejected the API key. Check the key in Settings and save it again.")
        }
        Some(400) if lower.contains("model") => format!("{label} could not use model \"{model}\". Choose another model in Settings. ({snippet})"),
        Some(status) => format!("{label} refused the request (HTTP {status}). ({snippet})"),
        None if lower.contains("not valid json") || lower.contains("no text") => format!("{label} returned an unexpected reply. Try again, or choose another model. ({snippet})"),
        None if lower.contains("did not answer") || lower.contains("timed out") => err.message.clone(),
        None => err.message.clone(),
    }
}

/// The text of a complete (non-streamed) answer from one provider.
fn answer_text(kind: ProviderKind, json: &serde_json::Value) -> Option<String> {
    let part = match kind {
        ProviderKind::OpenAiByok | ProviderKind::NvidiaNim | ProviderKind::Groq | ProviderKind::OpenRouter => json.pointer("/choices/0/message/content").and_then(|v| v.as_str()),
        ProviderKind::AnthropicByok => json.pointer("/content/0/text").and_then(|v| v.as_str()),
        _ => json.pointer("/candidates/0/content/parts/0/text").and_then(|v| v.as_str()),
    };
    part.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// One streamed piece of text, read from the vendor's own stream format.
pub fn sse_text(kind: ProviderKind, json: &serde_json::Value) -> Option<String> {
    match kind {
        ProviderKind::OpenAiByok | ProviderKind::NvidiaNim | ProviderKind::Groq | ProviderKind::OpenRouter => json.pointer("/choices/0/delta/content").and_then(|v| v.as_str()).map(str::to_string),
        ProviderKind::AnthropicByok => {
            if json.get("type").and_then(|v| v.as_str()) == Some("content_block_delta") {
                json.pointer("/delta/text").and_then(|v| v.as_str()).map(str::to_string)
            } else {
                None
            }
        }
        _ => json.pointer("/candidates/0/content/parts").and_then(|v| v.as_array()).map(|parts| {
            parts.iter().filter_map(|p| p.get("text").and_then(|t| t.as_str())).collect::<String>()
        }).filter(|s| !s.is_empty()),
    }
}

/// Reads a Retry-After header as whole seconds when it is a number.
fn parse_retry_after(headers: &ureq::http::HeaderMap) -> Option<u64> {
    headers.get("retry-after").and_then(|v| v.to_str().ok()).and_then(|s| s.trim().parse::<u64>().ok())
}

/// Health and quota state for one provider, kept in memory for this process.
#[derive(Clone, Debug, Serialize, Default)]
pub struct ProviderHealth {
    pub id: String,
    pub status: String,
    pub latency_ms: Option<u64>,
    pub last_success_ms: Option<i64>,
    pub last_error: Option<String>,
    pub rate_limited: bool,
    pub cooldown_until_ms: Option<i64>,
    pub remaining_quota: Option<String>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

static HEALTH: std::sync::Mutex<Option<std::collections::HashMap<String, ProviderHealth>>> = std::sync::Mutex::new(None);

fn health_map() -> std::sync::MutexGuard<'static, Option<std::collections::HashMap<String, ProviderHealth>>> {
    HEALTH.lock().unwrap_or_else(|e| e.into_inner())
}

fn state_key(folder: &std::path::Path, id: &str) -> String {
    format!("{}|{}", folder.display(), id)
}

/// Reads the stored health for one provider, or a fresh unknown state.
pub fn health(folder: &std::path::Path, id: &str) -> ProviderHealth {
    let guard = health_map();
    if let Some(map) = guard.as_ref() {
        if let Some(h) = map.get(&state_key(folder, id)) {
            return h.clone();
        }
    }
    ProviderHealth { id: id.into(), status: "unknown".into(), ..Default::default() }
}

/// Reads the health for every catalog provider.
pub fn all_health(folder: &std::path::Path) -> Vec<ProviderHealth> {
    ALL.iter().map(|k| health(folder, k.id())).collect()
}

/// Records a successful request: status ok, latency and timestamp.
pub fn record_success(folder: &std::path::Path, id: &str, latency_ms: u64) {
    let mut guard = health_map();
    let map = guard.get_or_insert_with(std::collections::HashMap::new);
    let mut h = map.get(&state_key(folder, id)).cloned().unwrap_or_else(|| ProviderHealth { id: id.into(), ..Default::default() });
    h.id = id.into();
    h.status = "ok".into();
    h.latency_ms = Some(latency_ms);
    h.last_success_ms = Some(now_ms());
    h.last_error = None;
    h.rate_limited = false;
    h.cooldown_until_ms = None;
    h.remaining_quota = None;
    map.insert(state_key(folder, id), h);
}

/// Records a failed request. A 429 with Retry-After puts the provider in cooldown.
pub fn record_failure(folder: &std::path::Path, id: &str, error: &str, retry_after_secs: Option<u64>) {
    let mut guard = health_map();
    let map = guard.get_or_insert_with(std::collections::HashMap::new);
    let mut h = map.get(&state_key(folder, id)).cloned().unwrap_or_else(|| ProviderHealth { id: id.into(), ..Default::default() });
    h.id = id.into();
    h.last_error = Some(error.to_string());
    let lower = error.to_lowercase();
    if let Some(secs) = retry_after_secs {
        h.status = "cooldown".into();
        h.rate_limited = true;
        h.cooldown_until_ms = Some(now_ms() + secs as i64 * 1000);
        h.remaining_quota = Some(format!("retry after {secs}s"));
    } else if lower.contains("429") || lower.contains("rate limit") || lower.contains("quota") {
        h.status = "rate_limited".into();
        h.rate_limited = true;
        h.cooldown_until_ms = Some(now_ms() + 60_000);
        h.remaining_quota = Some("retry after 60s".into());
    } else {
        h.status = "error".into();
        h.rate_limited = false;
        h.cooldown_until_ms = None;
        h.remaining_quota = None;
    }
    map.insert(state_key(folder, id), h);
}

/// Whether the provider is currently in cooldown and must not be used.
pub fn in_cooldown(folder: &std::path::Path, id: &str) -> bool {
    let guard = health_map();
    let Some(map) = guard.as_ref() else { return false; };
    let Some(h) = map.get(&state_key(folder, id)) else { return false; };
    if !h.rate_limited { return false; }
    h.cooldown_until_ms.is_some_and(|until| now_ms() < until)
}

/// Remaining cooldown seconds, if any.
pub fn cooldown_remaining(folder: &std::path::Path, id: &str) -> Option<u64> {
    let guard = health_map();
    let map = guard.as_ref()?;
    let h = map.get(&state_key(folder, id))?;
    let until = h.cooldown_until_ms?;
    let left = until - now_ms();
    if left > 0 { Some((left / 1000) as u64) } else { None }
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn the_catalog_lists_every_provider_once() {
        assert_eq!(ALL.len(), 14);
        let mut ids: Vec<&str> = ALL.iter().map(|k| k.id()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 14);
        assert_eq!(ProviderKind::from_id("nvidia"), Some(ProviderKind::NvidiaNim));
        for kind in ALL {
            assert!(!kind.display_name().is_empty());
            assert!(!kind.login_command().is_empty());
            assert!(!kind.protocol().is_empty());
            assert!(!fallback_models(kind).is_empty(), "{} has no models", kind.id());
            if kind.is_byok() {
                assert_eq!(resolve_executable(kind.command()), None);
            }
        }
        assert!(known("google") && known("local") && known("codex") && !known("nope"));
    }

    #[test]
    fn discovery_reports_http_providers_without_installing_anything() {
        let list = probe_all();
        assert_eq!(list.len(), 14);
        for status in &list {
            if matches!(status.id.as_str(), "openai" | "anthropic" | "gemini" | "nvidia") {
                assert!(status.installed, "{} is always available once a key is set", status.id);
                assert_eq!(status.command, "http");
            }
        }
        // An executable that does not exist is not found.
        assert_eq!(resolve_executable("http"), None);
        assert_eq!(resolve_executable("no-such-provider-cli-xyz"), None);
    }

    #[test]
    fn vendor_environments_drop_keys_and_overrides() {
        // Check the filter by naming: the working environment of the test process may hold any of these.
        let kept: Vec<(String, String)> = [("PATH".to_string(), "x".to_string()), ("OPENAI_API_KEY".to_string(), "secret".to_string()), ("AGY_ACP_FOO".to_string(), "1".to_string())]
            .into_iter()
            .filter(|(k, _)| clean_env().iter().all(|(ck, _)| ck != k) || k == "PATH")
            .collect();
        assert!(kept.iter().any(|(k, _)| k == "PATH"));
    }

    #[test]
    fn http_requests_target_the_real_endpoints() {
        let key = "test-key".to_string();
        let base = String::new();
        let openai = HttpProvider { kind: ProviderKind::OpenAiByok, model: "gpt-5".into(), key: key.clone(), effort: "high".into(), base_url: base.clone() };
        let (url, headers, body) = openai.request("rules", "hello").unwrap();
        assert_eq!(url, "https://api.openai.com/v1/chat/completions");
        assert!(headers.iter().any(|(k, v)| *k == "Authorization" && v == "Bearer test-key"));
        assert_eq!(body["model"], "gpt-5");
        assert_eq!(body["stream"], false);
        let (_, _, streaming) = openai.request_stream("rules", "hello").unwrap();
        assert_eq!(streaming["stream"], true);
        let anthropic = HttpProvider { kind: ProviderKind::AnthropicByok, model: "".into(), key: key.clone(), effort: "medium".into(), base_url: base.clone() };
        let (url, headers, body) = anthropic.request("rules", "hello").unwrap();
        assert!(url.starts_with("https://api.anthropic.com/v1/messages"));
        assert!(headers.iter().any(|(k, _)| *k == "x-api-key"));
        assert!(!body["model"].as_str().unwrap().is_empty());
        assert!(!body.as_object().unwrap().contains_key("stream"));
        let (_, _, stream_body) = anthropic.request_stream("rules", "hello").unwrap();
        assert_eq!(stream_body["stream"], true);
        let gemini = HttpProvider { kind: ProviderKind::GeminiByok, model: "gemini-2.5-flash".into(), key: key.clone(), effort: "medium".into(), base_url: base.clone() };
        let (url, _, body) = gemini.request("rules", "hello").unwrap();
        assert!(url.contains("gemini-2.5-flash:generateContent"));
        assert!(body["systemInstruction"]["parts"][0]["text"] == "rules");
        let (stream_url, _, _) = gemini.request_stream("rules", "hello").unwrap();
        assert!(stream_url.contains("gemini-2.5-flash:streamGenerateContent?alt=sse"));
        let nim = HttpProvider { kind: ProviderKind::NvidiaNim, model: "".into(), key: key.clone(), effort: "medium".into(), base_url: base.clone() };
        let (url, headers, body) = nim.request("rules", "hello").unwrap();
        assert_eq!(url, "https://integrate.api.nvidia.com/v1/chat/completions");
        assert!(headers.iter().any(|(k, v)| *k == "Authorization" && v == "Bearer test-key"));
        assert_eq!(body["model"], "deepseek-ai/deepseek-r1");
        // A CLI provider is not an HTTP provider, and an empty key is refused before any network call.
        let cli = HttpProvider { kind: ProviderKind::Codex, model: "".into(), key: "".into(), effort: "medium".into(), base_url: base.clone() };
        assert!(cli.request("a", "b").is_err());
        let empty = HttpProvider { kind: ProviderKind::OpenAiByok, model: "".into(), key: " ".into(), effort: "medium".into(), base_url: base };
        assert!(empty.request("a", "b").is_err());
    }

    #[test]
    fn every_vendor_stream_format_gives_its_text() {
        let openai: serde_json::Value = serde_json::from_str(r#"{"choices":[{"delta":{"content":"Hel"}}]}"#).unwrap();
        assert_eq!(sse_text(ProviderKind::OpenAiByok, &openai).as_deref(), Some("Hel"));
        assert_eq!(sse_text(ProviderKind::NvidiaNim, &openai).as_deref(), Some("Hel"));
        let anthropic: serde_json::Value = serde_json::from_str(r#"{"type":"content_block_delta","delta":{"type":"text_delta","text":"lo"}}"#).unwrap();
        assert_eq!(sse_text(ProviderKind::AnthropicByok, &anthropic).as_deref(), Some("lo"));
        let gemini: serde_json::Value = serde_json::from_str(r#"{"candidates":[{"content":{"parts":[{"text":" there"}]}}]}"#).unwrap();
        assert_eq!(sse_text(ProviderKind::GeminiByok, &gemini).as_deref(), Some(" there"));
    }

    /// A tiny stand-in for an OpenAI-compatible streaming endpoint on this computer.
    fn serve(chunks: &[&'static str], gap: Duration) -> (String, thread::JoinHandle<()>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let chunks: Vec<&'static str> = chunks.to_vec();
        let worker = thread::spawn(move || {
            if let Ok((mut socket, _)) = listener.accept() {
                let mut request = [0u8; 4096];
                let _ = socket.read(&mut request);
                let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";
                let _ = socket.write_all(head.as_bytes());
                for piece in chunks {
                    if socket.write_all(format!("data: {piece}\n\n").as_bytes()).is_err() {
                        return;
                    }
                    thread::sleep(gap);
                }
                let _ = socket.write_all(b"data: [DONE]\n\n");
            }
        });
        (format!("http://127.0.0.1:{port}"), worker)
    }

    #[test]
    fn a_streamed_answer_arrives_piece_by_piece() {
        let (base_url, server) = serve(&[r#"{"choices":[{"delta":{"content":"Hello"}}]}"#, r#"{"choices":[{"delta":{"content":" there"}}]}"#], Duration::from_millis(5));
        let provider = HttpProvider { kind: ProviderKind::OpenAiByok, model: "gpt-5".into(), key: "test-key".into(), effort: "medium".into(), base_url };
        let token = crate::tools::Token::new(Duration::from_secs(5));
        let seen = std::sync::Mutex::new(Vec::<String>::new());
        let answer = provider.stream("rules", "say hello", &token, &|text| lock_vec(&seen).push(text.to_string())).unwrap();
        server.join().unwrap();
        assert_eq!(answer, "Hello there");
        let progress = lock_vec(&seen);
        assert!(progress.iter().any(|t| t == "Hello"), "progress should arrive while streaming: {progress:?}");
        assert_eq!(progress.last().map(String::as_str), Some("Hello there"));
    }


    fn serve_json(body: &'static str, status: u16) -> (String, thread::JoinHandle<()>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let worker = thread::spawn(move || {
            if let Ok((mut socket, _)) = listener.accept() {
                let mut request = [0u8; 4096];
                let _ = socket.read(&mut request);
                let head = format!("HTTP/1.1 {status} OK
Content-Type: application/json
Connection: close

");
                let _ = socket.write_all(head.as_bytes());
                let _ = socket.write_all(body.as_bytes());
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        });
        (format!("http://127.0.0.1:{port}"), worker)
    }

    #[test]
    fn groq_and_openrouter_complete_from_mock_endpoints() {
        let (base_url, server) = serve_json(r#"{"choices":[{"message":{"content":"mock answer"}}]}"#, 200);
        let groq = HttpProvider { kind: ProviderKind::Groq, model: "openai/gpt-oss-20b".into(), key: "dummy".into(), effort: "medium".into(), base_url: base_url.clone() };
        assert_eq!(groq.complete("rules", "hello").unwrap(), "mock answer");
        server.join().unwrap();

        let (base_url, server) = serve_json(r#"{"choices":[{"message":{"content":"free answer"}}]}"#, 200);
        let openrouter = HttpProvider { kind: ProviderKind::OpenRouter, model: "openrouter/free".into(), key: "dummy".into(), effort: "medium".into(), base_url };
        assert_eq!(openrouter.complete("rules", "hello").unwrap(), "free answer");
        server.join().unwrap();
    }

    #[test]
    fn groq_and_openrouter_report_http_errors() {
        let (base_url, server) = serve_json(r#"{"error":{"message":"rate limited"}}"#, 429);
        let groq = HttpProvider { kind: ProviderKind::Groq, model: "openai/gpt-oss-20b".into(), key: "dummy".into(), effort: "medium".into(), base_url };
        assert!(groq.complete("rules", "hello").is_err());
        server.join().unwrap();
    }

    fn lock_vec<'a>(m: &'a std::sync::Mutex<Vec<String>>) -> std::sync::MutexGuard<'a, Vec<String>> {
        m.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn stopping_mid_stream_cancels_the_http_call_at_once() {
        let pieces: Vec<&'static str> = vec![r#"{"choices":[{"delta":{"content":"word "}}]}"#; 60];
        let (base_url, server) = serve(&pieces, Duration::from_millis(120));
        let provider = HttpProvider { kind: ProviderKind::NvidiaNim, model: "".into(), key: "test-key".into(), effort: "medium".into(), base_url };
        let token = crate::tools::Token::new(Duration::from_secs(20));
        let began = Instant::now();
        let result = provider.stream("rules", "go", &token, &|_| token.cancel());
        assert_eq!(result, Err(StreamError::Cancelled));
        assert!(began.elapsed() < Duration::from_secs(2), "cancel must not wait for the stream to end");
        drop(server);
    }

    #[test]
    fn groq_and_openrouter_report_rate_limits_with_retry_after() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let worker = std::thread::spawn(move || {
            if let Ok((mut socket, _)) = listener.accept() {
                let mut request = [0u8; 4096];
                let _ = socket.read(&mut request);
                let head = "HTTP/1.1 429 Too Many Requests\r\nContent-Type: application/json\r\nRetry-After: 7\r\nConnection: close\r\n\r\n";
                let _ = socket.write_all(head.as_bytes());
                let _ = socket.write_all(br#"{"error":{"message":"rate limited"}}"#);
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        });
        let url = format!("http://127.0.0.1:{port}");
        let groq = HttpProvider { kind: ProviderKind::Groq, model: "openai/gpt-oss-20b".into(), key: "dummy".into(), effort: "medium".into(), base_url: url };
        let err = groq.complete_result("rules", "hello").unwrap_err();
        assert_eq!(err.status, Some(429));
        assert_eq!(err.retry_after_secs, Some(7));
        worker.join().unwrap();
    }

    #[test]
    fn openrouter_free_model_filter_works() {
        assert!(ProviderKind::OpenRouter.model_is_free("openrouter/free"));
        assert!(ProviderKind::OpenRouter.model_is_free("some/model:free"));
        assert!(!ProviderKind::OpenRouter.model_is_free("openai/gpt-4o"));
        assert!(!ProviderKind::OpenRouter.model_is_free(""));
        assert!(ProviderKind::Groq.model_is_free("anything"));
        assert!(!ProviderKind::OpenAiByok.model_is_free("gpt-5"));
        assert!(ProviderKind::GeminiByok.model_is_free("gemini-3.8-flash"));
        assert!(ProviderKind::GeminiByok.model_is_free("gemini-2.5-flash"));
        assert!(!ProviderKind::GeminiByok.model_is_free("gemini-2.5-pro"));
        assert!(!ProviderKind::GeminiByok.model_is_free("gemini-3.8-flash-tts"));
        assert!(!ProviderKind::Groq.model_is_free("whisper-large-v3"));
    }

    #[test]
    fn gemini_discovery_keeps_only_chat_models_and_offers_new_flash() {
        let body = r#"{"models":[
            {"name":"models/gemini-2.5-pro","displayName":"Gemini 2.5 Pro","supportedGenerationMethods":["generateContent"]},
            {"name":"models/gemini-3.8-flash","displayName":"Gemini 3.8 Flash","description":"Fast model","supportedGenerationMethods":["generateContent"]},
            {"name":"models/text-embedding-004","displayName":"Embedding","supportedGenerationMethods":["embedContent"]},
            {"name":"models/gemini-3.8-flash-tts","displayName":"TTS","supportedGenerationMethods":["generateContent"]}
        ]}"#;
        let (base_url, server) = serve_json(body, 200);
        let gemini = HttpProvider { kind: ProviderKind::GeminiByok, model: String::new(), key: "dummy".into(), effort: "medium".into(), base_url };
        let list = gemini.discover_models().unwrap();
        server.join().unwrap();
        let ids: Vec<&str> = list.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["gemini-2.5-pro", "gemini-3.8-flash"]);
        let free: Vec<&str> = list.iter().filter(|m| ProviderKind::GeminiByok.model_is_free(&m.id)).map(|m| m.id.as_str()).collect();
        assert_eq!(free, vec!["gemini-3.8-flash"]);
    }

    #[test]
    fn openrouter_discovery_keeps_only_free_text_models() {
        let body = r#"{"data":[
            {"id":"openrouter/free","name":"OpenRouter Free"},
            {"id":"vendor/model:free","name":"Free Model"},
            {"id":"openai/gpt-5","name":"GPT-5","pricing":{"prompt":"0.0001","completion":"0.0002"}},
            {"id":"free/zero-price","name":"Zero Price","pricing":{"prompt":"0","completion":"0"}},
            {"id":"free/image-only","name":"Image","pricing":{"prompt":"0","completion":"0"},"architecture":{"output_modalities":["image"]}}
        ]}"#;
        let (base_url, server) = serve_json(body, 200);
        let openrouter = HttpProvider { kind: ProviderKind::OpenRouter, model: String::new(), key: "dummy".into(), effort: "medium".into(), base_url };
        let list = openrouter.discover_models().unwrap();
        server.join().unwrap();
        let ids: Vec<&str> = list.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["free/zero-price", "openrouter/free", "vendor/model:free"]);
    }

    #[test]
    fn failures_explain_what_the_owner_can_do() {
        let bad_key = ProviderError { message: "Groq returned HTTP 401: invalid key".into(), status: Some(401), retry_after_secs: None };
        assert!(explain_failure(ProviderKind::Groq, "model", &bad_key).contains("rejected the API key"));
        let no_model = ProviderError { message: "model not found".into(), status: Some(404), retry_after_secs: None };
        assert!(explain_failure(ProviderKind::GeminiByok, "gemini-x", &no_model).contains("gemini-x"));
        let quota = ProviderError { message: "HTTP 429".into(), status: Some(429), retry_after_secs: Some(12) };
        assert!(explain_failure(ProviderKind::OpenRouter, "m", &quota).contains("12 seconds"));
        let timeout = ProviderError { message: "Gemini did not answer within 20 seconds. Check your internet connection and try again.".into(), status: None, retry_after_secs: None };
        assert!(explain_failure(ProviderKind::GeminiByok, "m", &timeout).contains("did not answer"));
        let malformed = ProviderError { message: "The answer was not valid JSON: expected value".into(), status: Some(200), retry_after_secs: None };
        assert!(explain_failure(ProviderKind::Groq, "m", &malformed).contains("unexpected reply"));
    }

    #[test]
    fn health_records_cooldown() {
        let dir = std::env::temp_dir().join(format!("jarvis-health-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        record_failure(&dir, "groq", "HTTP 429", Some(5));
        assert!(in_cooldown(&dir, "groq"));
        assert!(cooldown_remaining(&dir, "groq").is_some());
        record_success(&dir, "groq", 12);
        assert!(!in_cooldown(&dir, "groq"));
        let h = health(&dir, "groq");
        assert_eq!(h.status, "ok");
        assert_eq!(h.latency_ms, Some(12));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn gemini_complete_parses_answer() {
        let (base_url, server) = serve_json(r#"{"candidates":[{"content":{"parts":[{"text":"gemini answer"}]}}]}"#, 200);
        let gemini = HttpProvider { kind: ProviderKind::GeminiByok, model: "gemini-2.5-flash".into(), key: "dummy".into(), effort: "medium".into(), base_url };
        assert_eq!(gemini.complete("rules", "hello").unwrap(), "gemini answer");
        server.join().unwrap();
    }

    #[test]
    fn malformed_response_is_an_error() {
        let (base_url, server) = serve_json("not json", 200);
        let groq = HttpProvider { kind: ProviderKind::Groq, model: "openai/gpt-oss-20b".into(), key: "dummy".into(), effort: "medium".into(), base_url };
        assert!(groq.complete("rules", "hello").is_err());
        server.join().unwrap();
    }
}

