//! Thinking with the provider the owner chose (or, with automatic routing on, the provider best suited to the request):
//! a vendor program on this computer, or an HTTP service with the owner's own key. The provider only proposes one listed
//! action or an answer. Every action goes through the engine's hands, so permission, cancellation and verification stay
//! the same as everywhere else. There is no automatic fallback to another provider: when the chosen one cannot answer,
//! the owner is told which one it was.
use crate::{
    ai, cli::CliSession, config::Config,
    context, google::wait,
    job::{Again, Repeats},
    providers::{self, HttpProvider, ProviderKind, StreamError},
    store::Status,
    tools::{Context, Fail, Output, Token},
    truth::{self, Did, Ledger},
};
use serde_json::{json, Value};

/// The catalog provider chosen in Settings, or None when Google or the local model is chosen.
pub fn selected(config: &Config) -> Option<ProviderKind> {
    if matches!(config.provider.as_str(), "google" | "local") {
        return None;
    }
    ProviderKind::from_id(&config.provider)
}

/// The key name for a BYOK provider. Each data folder has its own, like the Google key.
pub fn key_name(provider: &str, folder: &std::path::Path) -> String {
    format!("JARVIS {provider} key ({})", folder.display())
}

fn api_key(id: &str, folder: &std::path::Path) -> Option<String> {
    crate::secrets::read(&key_name(id, folder))
}

/// Whether one catalog provider can be tried right now from this data folder.
pub fn available_for(kind: ProviderKind, folder: &std::path::Path) -> bool {
    if providers::in_cooldown(folder, kind.id()) {
        return false;
    }
    if kind.is_byok() {
        api_key(kind.id(), folder).is_some()
    } else {
        providers::resolve_executable(kind.command()).is_some()
    }
}

/// Whether the chosen provider can be tried right now: its program is installed, or its key is stored.
pub fn available(config: &Config, folder: &std::path::Path) -> bool {
    selected(config).is_some_and(|kind| available_for(kind, folder))
}

/// Who thinks about this request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Catalog(ProviderKind),
    Google,
    Local,
}

/// Chooses the provider for one request: the one selected in Settings when routing is manual, or the best available one
/// for the kind of request when routing is automatic (reasoning, vision, quick talk, privacy stays local).
pub fn route(cx: &Context) -> Route {
    let config = &cx.config;
    if config.provider_routing == "auto" {
        let key = |id: &str| api_key(id, cx.folder);
        let google = config.cloud_processing_enabled && cx.key.is_some();
        let local = config.ai_enabled && cx.brain.can_think();
        let free_only = config.free_only;
        let disabled = config.disabled_providers.clone();
        return match context::choose(cx.request, &|k| context::catalog_available(k, &key) && !disabled.contains(&k.id().to_string()) && (!free_only || k.is_free()), google, local).as_deref() {
            Some("google") => Route::Google,
            Some("local") => Route::Local,
            Some(id) => ProviderKind::from_id(id).map(Route::Catalog).unwrap_or(Route::Local),
            None => Route::Local,
        };
    }
    // Manual mode never switches silently: the chosen provider answers, or fails with its own clear reason.
    match selected(config) {
        Some(kind) => Route::Catalog(kind),
        None if config.provider == "local" => Route::Local,
        None => Route::Google,
    }
}

/// Whether any provider is ready for a free request. A manually chosen catalog provider always counts, so that a missing
/// program or key is reported as its own clear failure instead of a silent fallback.
pub fn ready(config: &Config, folder: &std::path::Path, google: bool, local: bool) -> bool {
    if config.provider_routing == "auto" {
        google || local || providers::ALL.iter().copied().any(|k| available_for(k, folder) && !config.disabled_providers.contains(&k.id().to_string()) && (!config.free_only || k.is_free()))
    } else if selected(config).is_some() {
        true
    } else if config.provider == "local" {
        local
    } else {
        google || local
    }
}

/// The rules a catalog provider gets: the same actions as the local model, plus the one-object contract.
fn rules(cx: &Context) -> String {
    let base = ai::rules();
    let filled = crate::tools::fill(&base, &cx.config);
    format!(
        "{filled}\n\nYou are reached through one JSON reply. Reply with ONE raw JSON object and nothing else: either {{\"do\":\"talk\",\"say\":\"...\"}} or one listed action such as {{\"do\":\"open_app\",\"app\":\"notepad\"}}. No Markdown fences. JARVIS checks and runs every action after you reply; never say that an action is done. When you get a result beginning [JARVIS], decide the next action or answer the owner."
    )
}

/// Pulls the JSON object out of a reply, even when the provider wrapped it in a code fence or extra words.
pub fn parse_reply(reply: &str) -> Option<(String, Value)> {
    let trimmed = reply.trim();
    let start = trimmed.find('{')?;
    let end = trimmed.rfind('}')?;
    if end <= start {
        return None;
    }
    let parsed: Value = serde_json::from_str(&trimmed[start..=end]).ok()?;
    let name = parsed.get("do").and_then(Value::as_str)?.to_string();
    let mut args = parsed;
    if let Some(obj) = args.as_object_mut() {
        obj.remove("do");
        obj.remove("say");
    }
    Some((name, args))
}

/// Says what the provider program wrote when it refused to think at all, such as a license or sign-in message.
pub fn refusal(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let looks_like_refusal = text.trim_start().starts_with('⚠')
        || ["do not have a valid license", "not signed in", "not logged in", "please sign in", "please log in", "authentication failed", "invalid api key"]
            .iter()
            .any(|m| lower.contains(m));
    looks_like_refusal.then(|| format!("The provider could not answer: {}", text.trim()))
}

/// How the owner's words said the answer, falling back to the whole reply.
fn talk_text(reply: &str) -> String {
    let trimmed = reply.trim();
    let start = trimmed.find('{');
    let end = trimmed.rfind('}');
    if let (Some(s), Some(e)) = (start, end) {
        if e > s {
            if let Ok(v) = serde_json::from_str::<Value>(&trimmed[s..=e]) {
                if let Some(said) = v.get("say").and_then(Value::as_str) {
                    return said.to_string();
                }
            }
        }
    }
    trimmed.to_string()
}

pub fn think(cx: &Context) -> Result<Output, Fail> {
    let kind = selected(&cx.config).ok_or_else(|| Fail::Error("No AI provider is selected.".into(), "Choose one in Settings.".into()))?;
    think_as(cx, kind, None)
}

/// One answer from a named provider. `question` overrides the owner's request when another AI (such as the live voice)
/// asked this provider a question of its own.
pub fn think_as(cx: &Context, kind: ProviderKind, question: Option<&str>) -> Result<Output, Fail> {
    let label = kind.display_name();
    let model = if cx.config.provider_model.trim().is_empty() { providers::fallback_models(kind).first().map_or(String::new(), |m| m.id.clone()) } else { cx.config.provider_model.clone() };
    if cx.config.provider_routing == "auto" && cx.config.free_only && (!kind.is_free() || !kind.model_is_free(&model)) {
        return Err(Fail::Error("This provider or model is not free, and Free Only mode is on.".into(), "Choose a free provider or model, or turn Free Only off in Settings.".into()));
    }
    if cx.config.disabled_providers.contains(&kind.id().to_string()) {
        return Err(Fail::Error(format!("{label} is disabled in Settings."), "Enable it in Settings, AI, or choose another provider.".into()));
    }
    if providers::in_cooldown(cx.folder, kind.id()) {
        let left = providers::cooldown_remaining(cx.folder, kind.id()).unwrap_or(0);
        return Err(Fail::Error(format!("{label} is cooling down after a rate limit ({left}s left)."), "Try again shortly, or choose another provider.".into()));
    }
    let now = cx.config.now();
    let since = now.timestamp().as_millisecond() - REMEMBERED;
    let mut request_text = question.map(str::trim).filter(|q| !q.is_empty()).unwrap_or(cx.request).to_string();
    let system = rules(cx);
    let effort = cx.config.provider_effort.clone();
    let http = if kind.is_byok() {
        let key = api_key(kind.id(), cx.folder).ok_or_else(|| Fail::Error(format!("Add a {label} API key in Settings first."), "Paste your own key in Settings, AI.".into()))?;
        Some(HttpProvider { kind, model: model.clone(), key, effort: effort.clone(), base_url: String::new() })
    } else {
        None
    };
    let session = if http.is_none() { Some(CliSession::new(kind, &model, &effort, &system)) } else { None };

    // Shared conversation and task memory: the same history for every provider, compressed to fit, kept in the database
    // so that switching providers or restarting JARVIS does not lose earlier instructions or finished steps.
    let past = cx.store.turns(since, 60).unwrap_or_default();
    let mut earlier = if past.is_empty() {
        cx.store.conversation(since, 8, false)?.into_iter().map(|(asked, answered)| format!("[Earlier] Owner: {asked} | You: {answered}")).collect::<Vec<_>>()
    } else {
        context::compress(&past, 3000)
    };
    // Long-term memory: lasting preferences first, then notes for the current app and project and keyword matches.
    let all_memories = cx.store.all_memories().unwrap_or_default();
    let active_app = crate::desktop::active().map(|w| crate::screen::program_name(&w));
    let active_project = cx
        .config
        .project_folders
        .iter()
        .find_map(|root| crate::projects::find(std::slice::from_ref(root)).into_iter().find(|p| cx.request.to_lowercase().contains(&p.name.to_lowercase())).map(|p| p.name));
    for m in crate::memory::relevant(&all_memories, cx.request, active_app.as_deref(), active_project.as_deref(), now.timestamp().as_millisecond()) {
        earlier.push(format!("[Memory] {}", crate::memory::line(&m)));
    }

    let ask = |prompt: &str, token: &Token, progress: &dyn Fn(&str)| -> Result<String, Fail> {
        let started = std::time::Instant::now();
        match (&http, &session) {
            (Some(h), _) => match h.stream(&system, prompt, token, progress) {
                Ok(text) => {
                    providers::record_success(cx.folder, kind.id(), started.elapsed().as_millis() as u64);
                    Ok(text)
                }
                Err(StreamError::Cancelled) => Err(Fail::Cancelled),
                Err(StreamError::RateLimited { message, retry_after_secs }) => {
                    providers::record_failure(cx.folder, kind.id(), &message, retry_after_secs);
                    Err(Fail::Error(message, "Check the key and the connection in Settings, AI. Commands such as \"open Chrome\" still work.".into()))
                }
                Err(StreamError::Message(why)) => {
                    providers::record_failure(cx.folder, kind.id(), &why, None);
                    Err(Fail::Error(why, "Check the key and the connection in Settings, AI. Commands such as \"open Chrome\" still work.".into()))
                }
            },
            (_, Some(s)) => {
                let result = s.ask(prompt, token, progress).map(|t| t.text);
                let elapsed = started.elapsed().as_millis() as u64;
                match &result {
                    Ok(_) => providers::record_success(cx.folder, kind.id(), elapsed),
                    Err(Fail::Error(why, _)) => providers::record_failure(cx.folder, kind.id(), why, None),
                    _ => {}
                }
                result
            }
            _ => Err(Fail::Error("No AI provider is connected.".into(), "Choose one in Settings, AI.".into())),
        }
    };

    let mut sources: Vec<Value> = vec![];
    let mut did = Ledger::default();
    let mut repeats = Repeats::default();
    let most = cx.config.job_steps as usize;
    let told = |did: &Ledger, sources: Vec<Value>, why: &str| {
        let ended = truth::verdict(&did.0);
        let text = format!("{} {why}", truth::account(&did.0)).trim().to_string();
        Output { text, data: json!({ "by": kind.id(), "model": model, "sources": sources, "ended": ended }), plan: None }
    };
    for step in 0..=most {
        cx.token.check()?;
        let mut prompt = String::new();
        if step == 0 {
            for line in earlier.drain(..) {
                prompt.push_str(&line);
                prompt.push('\n');
            }
            prompt.push_str(&format!("[Owner] {}\n", request_text));
            if let Some(known) = background() {
                if !known.is_empty() {
                    prompt.push_str(&format!("[JARVIS] {known}\n"));
                }
            }
        } else {
            prompt = request_text.clone();
        }
        if step == most && !did.0.is_empty() {
            prompt.push_str("\nYou have no actions left. Reply with {\"do\":\"talk\",\"say\":\"...\"} only.");
        }
        (cx.progress)(format!("asking {label}"));
        let reply = ask(&prompt, cx.token, &|text| {
            if !truth::claims(text) {
                (cx.progress)(text.to_string());
            }
        })?;
        let Some((name, args)) = parse_reply(&reply) else {
            // Plain words are an answer, not an action. They are checked for false claims like every other answer.
            let text = talk_text(&reply);
            if text.is_empty() {
                return Err(Fail::Error(format!("{label} gave no answer."), "Try again, or choose another provider in Settings.".into()));
            }
            // A provider that says it cannot serve is a failure, never a finished request.
            if let Some(why) = refusal(&text) {
                return Err(Fail::Error(why, "Check the provider in Settings, or choose another provider.".into()));
            }
            let _ = cx.store.add_turn(&request_text, &text, kind.id(), "answer");
            let ended = truth::verdict(&did.0);
            let final_text = if did.acted() && truth::claims(&text) { format!("{} {}", text, truth::account(&did.0)).trim().to_string() } else { text };
            return Ok(Output { text: final_text, data: json!({ "by": kind.id(), "model": model, "sources": sources, "ended": ended, "routed": cx.config.provider_routing }), plan: None });
        };
        if name == "talk" {
            let text = args.get("say").and_then(Value::as_str).unwrap_or("").trim().to_string();
            let text = if text.is_empty() { talk_text(&reply) } else { text };
            if let Some(why) = refusal(&text) {
                return Err(Fail::Error(why, "Check the provider in Settings, or choose another provider.".into()));
            }
            let _ = cx.store.add_turn(&request_text, &text, kind.id(), "answer");
            let ended = truth::verdict(&did.0);
            return Ok(Output { text, data: json!({ "by": kind.id(), "model": model, "sources": sources, "ended": ended, "routed": cx.config.provider_routing }), plan: None });
        }
        // The proposal is checked exactly like a proposal from the local or Google model.
        if let Err(f) = ai::plan(&name, &args, &request_text, &now) {
            let why = match f {
                Fail::Error(why, _) => why,
                _ => "That is not a listed action.".into(),
            };
            request_text = format!("[JARVIS] Result of {name}: Not done. {why} Choose a listed action, or answer with talk.");
            continue;
        }
        let owner_news = cx.hands.news();
        if let Some(news) = owner_news {
            request_text = format!("[JARVIS] The owner said: \"{news}\". What is done stays done. Change the rest of the plan to fit, and do not do what no longer applies.");
            continue;
        }
        let result = match did.refuse(&name, &args).map_or_else(|| cx.hands.act(&name, &args), Err) {
            Ok(id) => {
                let (result, found) = wait(cx.hands, id, cx.token, &mut || ())?;
                sources.extend(found);
                let (status, effect) = cx.hands.ended(id);
                did.0.push(Did { what: Ledger::key(&name, &args), result: result.clone(), status, effect });
                result
            }
            Err(why) if why.starts_with("Not done.") => why,
            Err(why) => {
                did.0.push(Did { what: Ledger::key(&name, &args), result: format!("Not done. {why}"), status: Status::Failed, effect: true });
                format!("Not done. {why}")
            }
        };
        let result = match repeats.saw(&name, &args, &result) {
            Again::Fine => result,
            Again::Warn => format!("{result}\nYou have had this same result several times. Do something different, or answer."),
            Again::Stop if did.0.iter().any(|d| d.effect && d.status == Status::Completed) => return Ok(told(&did, sources, "Then I was going in circles, so I stopped.")),
            Again::Stop => return Err(Fail::Error("I was going in circles, so I stopped.".into(), "Ask for one part of it at a time.".into())),
        };
        // Persistent task memory: what was done and what came back, shared with every provider and kept on disk.
        let _ = cx.store.add_turn(&format!("[action] {name} {}", args), &result.chars().take(500).collect::<String>(), kind.id(), "action");
        request_text = format!("[JARVIS] Result of {name}: {result}");
    }
    if did.acted() {
        return Ok(told(&did, sources, "Then I ran out of the steps I allow myself."));
    }
    Err(Fail::Error("That took more steps than I allow myself.".into(), "Ask for one part of it at a time.".into()))
}

const REMEMBERED: i64 = 30 * 60 * 1000;

/// Facts about the desktop that help the first step, from the same helper the other AIs use.
fn background() -> Option<String> {
    let name = crate::desktop::active().map(|w| crate::screen::program_name(&w))?;
    Some(format!("The window in front is {name}."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replies_are_read_as_actions_or_answers() {
        let (name, args) = parse_reply("{\"do\":\"open_app\",\"app\":\"notepad\"}").unwrap();
        assert_eq!(name, "open_app");
        assert_eq!(args["app"], "notepad");
        let (name, _args) = parse_reply("```json\n{\"do\":\"talk\",\"say\":\"Hello\"}\n```").unwrap();
        assert_eq!(name, "talk");
        assert_eq!(talk_text("```json\n{\"do\":\"talk\",\"say\":\"Hello\"}\n```"), "Hello");
        assert!(parse_reply("Just some words.").is_none());
        assert!(parse_reply("{\"do\":\"run_command\",\"command\":\"del *\"}").is_some_and(|(n, _)| n == "run_command"));
    }

    #[test]
    fn selection_is_manual_and_google_or_local_have_none() {
        let mut config = Config::default();
        assert_eq!(selected(&config), None);
        config.provider = "local".into();
        assert_eq!(selected(&config), None);
        config.provider = "nvidia".into();
        assert_eq!(selected(&config), Some(ProviderKind::NvidiaNim));
        config.provider = "antigravity".into();
        assert_eq!(selected(&config), Some(ProviderKind::Antigravity));
        config.provider = "nonsense".into();
        assert_eq!(selected(&config), None);
    }

    #[test]
    fn refusals_become_failures_not_answers() {
        assert!(refusal("⚠ You do not have a valid license of this product").is_some());
        assert!(refusal("Please sign in to continue").is_some());
        assert!(refusal("The answer is 42.").is_none());
    }
}
