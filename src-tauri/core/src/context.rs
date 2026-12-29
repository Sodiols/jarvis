//! Shared provider context: one conversation history across every provider, compressed to fit a prompt, plus the
//! routing rules that choose who thinks about a request when automatic routing is on.
use crate::providers::{self, ProviderKind};
use crate::store::Turn;

/// Longest text kept from one answer in the prompt.
const TURN_CHARS: usize = 700;
/// Most pinned instructions kept.
const MOST_PINNED: usize = 6;

fn clip(text: &str, most: usize) -> String {
    let clean: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.chars().count() <= most {
        clean
    } else {
        let cut: String = clean.chars().take(most.saturating_sub(1)).collect();
        format!("{}…", cut.trim_end())
    }
}

/// True for a request that states a lasting instruction the owner does not want lost when the context is shortened.
pub fn is_instruction(request: &str) -> bool {
    let lower = request.to_lowercase();
    ["remember", "always ", "never ", "don't ", "do not ", "from now on", "keep in mind", "make sure", "i prefer", "i want you to"]
        .iter()
        .any(|m| lower.contains(m))
}

/// Pinned instructions: what the owner asked to be kept, across the whole conversation.
pub fn pinned(turns: &[Turn]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for turn in turns {
        if turn.kind == "answer" && is_instruction(&turn.request) {
            let line = format!("Instruction from the owner: {}", clip(&turn.request, 220));
            if !out.contains(&line) {
                out.push(line);
            }
        }
    }
    // The newest instructions matter most.
    if out.len() > MOST_PINNED {
        out.drain(..out.len() - MOST_PINNED);
    }
    out
}

/// Shortens the shared history to a character budget. Recent turns stay whole; older ones become one-line summaries.
/// Pinned instructions are always kept and are returned first.
pub fn compress(turns: &[Turn], budget: usize) -> Vec<String> {
    let mut pinned_lines = pinned(turns);
    let mut fresh: Vec<String> = vec![];
    let mut used = 0usize;
    for turn in turns.iter().rev() {
        if turn.kind == "answer" && is_instruction(&turn.request) {
            continue;
        }
        let line = if turn.kind == "action" {
            format!("[Earlier action] {} -> {}", clip(&turn.request, 180), clip(&turn.answer, 200))
        } else if turn.kind == "correction" {
            format!("[Correction] Owner: {} ({})", clip(&turn.request, 240), clip(&turn.answer, 120))
        } else {
            format!("[Earlier] Owner: {} | You ({}): {}", clip(&turn.request, 300), turn.provider, clip(&turn.answer, TURN_CHARS))
        };
        if used + line.chars().count() > budget && !fresh.is_empty() {
            break;
        }
        used += line.chars().count() + 1;
        fresh.push(line);
    }
    fresh.reverse();
    let mut older: Vec<String> = vec![];
    let skipped = turns.len().saturating_sub(fresh.len() + offers_pinned(turns));
    if skipped > 0 {
        for turn in turns.iter().take(skipped).rev().take(6) {
            if turn.kind != "answer" || is_instruction(&turn.request) {
                continue;
            }
            older.push(format!("- {}", clip(&turn.request, 110)));
        }
        older.reverse();
    }
    let mut out = std::mem::take(&mut pinned_lines);
    if !older.is_empty() {
        out.push(format!("[Even earlier, in short]\n{}", older.join("\n")));
    }
    out.extend(fresh);
    out
}

fn offers_pinned(turns: &[Turn]) -> usize {
    turns.iter().filter(|t| t.kind == "answer" && is_instruction(&t.request)).count()
}

/// True when a request asks for careful reasoning rather than small talk or a simple command.
pub fn wants_reasoning(request: &str) -> bool {
    let lower = request.to_lowercase();
    let words = [
        "plan", "analyze", "analyse", "design", "debug", "refactor", "architecture", "algorithm", "prove",
        "compare", "trade-off", "tradeoff", "step by step", "why does", "how does", "explain how", "write code",
        "review", "summarize", "summarise", "research", "calculate", "strategy", "optimize", "optimise",
    ];
    request.chars().count() > 180 || words.iter().any(|w| lower.contains(w))
}

/// True when a request is about a picture or what is visibly on the screen.
pub fn needs_vision(request: &str) -> bool {
    let lower = request.to_lowercase();
    ["image", "picture", "photo", "screenshot", "diagram", "chart", "drawing", "look at this", "on my screen"]
        .iter()
        .any(|w| lower.contains(w))
}

/// Picks a provider for automatic routing. `available` says whether a catalog provider can run right now: its program is
/// installed, or its key is stored. Returns the provider id, or "google" / "local". None when nothing can answer.
pub fn choose(request: &str, available: &dyn Fn(ProviderKind) -> bool, google: bool, local: bool) -> Option<String> {
    let vision = needs_vision(request);
    let reasoning = wants_reasoning(request);
    // Capable desktop agents first for reasoning; lighter services first for quick chat.
    let reasoning_order = [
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
        ProviderKind::NvidiaNim,
        ProviderKind::GeminiByok,
        ProviderKind::Groq,
        ProviderKind::OpenRouter,
    ];
    let quick_order = [
        ProviderKind::GeminiByok,
        ProviderKind::NvidiaNim,
        ProviderKind::Groq,
        ProviderKind::OpenRouter,
        ProviderKind::OpenAiByok,
        ProviderKind::AnthropicByok,
        ProviderKind::Codex,
        ProviderKind::Claude,
        ProviderKind::Antigravity,
        ProviderKind::Cursor,
        ProviderKind::OpenCode,
        ProviderKind::Grok,
        ProviderKind::Kiro,
        ProviderKind::Pi,
    ];
    // Short talk stays on this PC when it can think, before any catalog provider is tried.
    if local && !reasoning && !vision {
        return Some("local".into());
    }
    let order = if reasoning { &reasoning_order } else { &quick_order };
    for kind in order {
        if vision && !kind.supports_vision() {
            continue;
        }
        if available(*kind) {
            return Some(kind.id().to_string());
        }
    }
    if google {
        return Some("google".into());
    }
    if local {
        return Some("local".into());
    }
    None
}

/// Whether a catalog provider can be used right now from this data folder. `key` returns the owner's stored key.
pub fn catalog_available(kind: ProviderKind, key: &dyn Fn(&str) -> Option<String>) -> bool {
    // Antigravity's installed CLI currently ends in license refusal #3501; keep it out of automatic routing until a successful recheck.
    if kind == ProviderKind::Antigravity {
        return false;
    }
    if kind.is_byok() {
        key(kind.id()).is_some()
    } else {
        providers::resolve_executable(kind.command()).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(request: &str, answer: &str, provider: &str, kind: &str) -> Turn {
        Turn { request: request.into(), answer: answer.into(), provider: provider.into(), kind: kind.into(), created_at: 0 }
    }

    #[test]
    fn compression_keeps_instructions_and_recent_turns() {
        let mut all = vec![
            turn("Remember that I always export square videos", "Noted.", "codex", "answer"),
            turn("open YouTube", "Opened.", "codex", "action"),
        ];
        for i in 0..20 {
            all.push(turn(&format!("question number {i} about the long project"), &format!("answer number {i} with detail"), "claude", "answer"));
        }
        let lines = compress(&all, 1200);
        assert!(lines[0].contains("Remember that I always export square videos"), "instruction must be pinned: {lines:?}");
        let joined = lines.join("\n");
        assert!(joined.contains("question number 19"), "newest turn must stay: {lines:?}");
        assert!(joined.chars().count() < 2600, "compressed context must stay small: {}", joined.chars().count());
        assert!(lines.iter().any(|l| l.contains("\n- ")), "older turns are summarized: {lines:?}");
        assert_eq!(lines.iter().filter(|l| l.starts_with("Instruction")).count(), 1, "pinned once");
    }

    #[test]
    fn an_empty_history_gives_an_empty_context() {
        assert!(compress(&[], 1000).is_empty());
        assert!(pinned(&[]).is_empty());
    }

    #[test]
    fn corrections_are_kept_separately() {
        let all = vec![
            turn("make the second sentence shorter", "The owner corrected the previous instruction.", "owner", "correction"),
            turn("open notepad and write a paragraph", "Opened Notepad.", "codex", "answer"),
        ];
        let lines = compress(&all, 2000);
        assert!(lines.iter().any(|l| l.starts_with("[Correction]")), "corrections are labelled: {lines:?}");
        assert!(lines.iter().any(|l| l.contains("open notepad")), "normal turns stay: {lines:?}");
    }

    #[test]
    fn automatic_routing_matches_the_kind_of_request() {
        let installed = |k: ProviderKind| matches!(k, ProviderKind::Codex | ProviderKind::NvidiaNim);
        let smart = choose("Design a step by step plan to refactor my Rust project and review the trade-offs", &installed, true, true).unwrap();
        assert_eq!(smart, "codex", "complex reasoning prefers an installed desktop agent");
        let quick = choose("tell me a joke", &installed, true, true).unwrap();
        assert_eq!(quick, "local", "short talk stays on this PC when it can think");
        let vision = choose("what is in this image?", &installed, true, true).unwrap();
        assert_eq!(vision, "codex", "a vision request skips providers without vision");
        let none = |_: ProviderKind| false;
        assert_eq!(choose("plan thoroughly", &none, false, true).as_deref(), Some("local"));
        assert_eq!(choose("plan thoroughly", &none, true, false).as_deref(), Some("google"));
        assert_eq!(choose("plan thoroughly", &none, false, false), None);
        let short_local = choose("hello", &none, true, true).unwrap();
        assert_eq!(short_local, "local", "short talk stays offline when the PC can think");
    }
}
