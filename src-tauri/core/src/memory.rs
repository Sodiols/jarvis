//! What JARVIS keeps between tasks: lasting preferences, temporary instructions, project and application context.
//!
//! Lasting preferences stay until the owner deletes them. Temporary instructions expire on their own. Passwords, keys,
//! tokens and screen contents are never stored here. All retrieval is local, from the database on this PC.
use crate::{
    intent::looks_secret,
    store::{Memory, Task},
};

/// The category of a memory that the owner saved. Existing rows from earlier versions have `fact`.
pub const FACT: &str = "fact";
pub const PREFERENCE: &str = "preference";
pub const TEMPORARY: &str = "temporary";
pub const PROJECT: &str = "project";
pub const APP: &str = "app";

/// One hour, one day. Enough for the temporary instructions the owner uses in a normal task.
const HOUR: i64 = 60 * 60 * 1000;
const DAY: i64 = 24 * HOUR;

/// True for text that must not be kept in conversational memory.
pub fn unsafe_to_store(content: &str) -> bool {
    if looks_secret(content) {
        return true;
    }
    let lower = content.to_lowercase();
    let extra = [
        "bearer ", "authorization:", "cookie:", "session id", "refresh token", "access_token", "auth_token",
        "password=", "passwd", "token=", "secret=", "sk-", "ghp_", "xoxb-", "-----begin ",
    ];
    if extra.iter().any(|m| lower.contains(m)) {
        return true;
    }
    // Screen contents are context, never memory.
    if lower.starts_with("screen:") || lower.contains("screen contents") || lower.starts_with("screenshot:") {
        return true;
    }
    // Long runs of random-looking characters are treated as keys.
    lower.split(|c: char| c.is_whitespace() || "\"'=:,;()[]{}".contains(c))
        .any(|word| word.len() >= 28 && word.chars().filter(|c| c.is_ascii_alphanumeric()).count() >= 20)
}

/// A sentence that says what kind of memory it is.
pub fn category_of(content: &str) -> &'static str {
    let lower = content.to_lowercase();
    if ["for now", "for today", "for tonight", "for this task", "for this session", "this time", "temporarily", "until tomorrow", "until i say"]
        .iter()
        .any(|m| lower.contains(m))
    {
        return TEMPORARY;
    }
    if ["i prefer", "prefer ", "i like ", "i always", "i never", "i usually", "from now on", "call me", "always use", "always export", "never use", "i want you to always", "my favourite", "my favorite"]
        .iter()
        .any(|m| lower.starts_with(m) || lower.contains(m))
    {
        return PREFERENCE;
    }
    if lower.contains("project") || lower.contains("repo") {
        return PROJECT;
    }
    if lower.contains(" in chrome") || lower.contains(" in edge") || lower.contains(" in notepad") || lower.contains(" in paint") || lower.contains(" in blender") || lower.contains(" in capcut") || lower.contains(" in excalidraw") || lower.contains(" in excel") || lower.contains(" in word") {
        return APP;
    }
    FACT
}

/// When a temporary instruction stops applying. `None` for a lasting one.
pub fn expires_at(content: &str, now: i64) -> Option<i64> {
    if category_of(content) != TEMPORARY {
        return None;
    }
    let lower = content.to_lowercase();
    if lower.contains("for an hour") || lower.contains("for 1 hour") {
        return Some(now + HOUR);
    }
    if lower.contains("for 10 minutes") || lower.contains("for ten minutes") {
        return Some(now + HOUR / 6);
    }
    if lower.contains("for tonight") || lower.contains("for today") || lower.contains("until tomorrow") {
        return Some(now + DAY);
    }
    // Other temporary instructions last a day, so they do not silently become permanent.
    Some(now + DAY)
}

/// Strips leading words that only tell him to remember.
pub fn clean_content(text: &str) -> String {
    let mut rest = text.trim().trim_end_matches(['.', '!', ' ']).to_string();
    loop {
        let lower = rest.to_lowercase();
        let prefix = ["please remember that ", "please remember ", "remember that ", "remember "]
            .iter()
            .find(|p| lower.starts_with(**p))
            .copied();
        match prefix {
            Some(p) => rest = rest[p.len()..].trim_start().to_string(),
            None => break,
        }
    }
    rest
}

/// The words to search for when the owner asks to forget a preference or a temporary instruction.
pub fn forget_query(text: &str) -> Option<String> {
    let lower = text.trim().to_lowercase();
    let stripped = lower.trim_end_matches(['.', '!', '?', ' ']);
    if matches!(stripped, "that preference" | "this preference" | "the preference" | "that temporary instruction" | "that temporary note" | "that instruction") {
        return Some(if stripped.contains("temporary") { TEMPORARY.to_string() } else { PREFERENCE.to_string() });
    }
    if let Some(about) = stripped.strip_prefix("that preference about ").or_else(|| stripped.strip_prefix("the preference about ")).or_else(|| stripped.strip_prefix("my preference about ")) {
        return Some(about.trim().to_string());
    }
    if let Some(about) = stripped.strip_suffix(" preference") {
        if !about.is_empty() && about != "that" && about != "this" && about != "the" && about != "my" {
            return Some(about.trim().trim_start_matches("the ").trim_start_matches("my ").to_string());
        }
    }
    None
}

/// Picks the memories that matter for a request: current preferences, memories for this app and project, and keyword
/// matches. Expired temporary instructions are left out.
pub fn relevant(all: &[Memory], request: &str, app: Option<&str>, project: Option<&str>, now: i64) -> Vec<Memory> {
    fn active(m: &Memory, now: i64) -> bool {
        m.expires_at.is_none_or(|at| at > now)
    }
    fn add(picked: &mut Vec<Memory>, m: &Memory, now: i64) {
        if active(m, now) && !picked.iter().any(|p| p.id == m.id) {
            picked.push(m.clone());
        }
    }
    let mut picked: Vec<Memory> = vec![];
    // Preferences first; they constrain every task.
    for m in all.iter().filter(|m| m.category == PREFERENCE) {
        add(&mut picked, m, now);
    }
    if let Some(app) = app.filter(|a| !a.trim().is_empty()) {
        let a = app.to_lowercase();
        for m in all.iter().filter(|m| m.app.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(&a)) || m.content.to_lowercase().contains(&a)) {
            add(&mut picked, m, now);
        }
    }
    if let Some(project) = project.filter(|p| !p.trim().is_empty()) {
        let p = project.to_lowercase();
        for m in all.iter().filter(|m| m.project.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(&p)) || m.content.to_lowercase().contains(&p)) {
            add(&mut picked, m, now);
        }
    }
    let words: Vec<String> = request
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 2 && !["the", "and", "for", "that", "this", "with", "you", "please", "make", "like"].contains(w))
        .map(String::from)
        .collect();
    let mut scored: Vec<(usize, &Memory)> = all
        .iter()
        .filter(|m| active(m, now) && !picked.iter().any(|p| p.id == m.id))
        .filter_map(|m| {
            let lower = m.content.to_lowercase();
            let hits = words.iter().filter(|w| lower.contains(w.as_str())).count();
            (hits > 0).then_some((hits, m))
        })
        .collect();
    scored.sort_by_key(|(hits, m)| (usize::MAX - hits, -m.id));
    for (_, m) in scored {
        if picked.len() >= 10 {
            break;
        }
        add(&mut picked, m, now);
    }
    picked.truncate(10);
    picked
}

/// How a memory is shown to an AI.
pub fn line(m: &Memory) -> String {
    match m.category.as_str() {
        PREFERENCE => format!("Preference: {}", m.content),
        TEMPORARY => format!("Temporary instruction: {}", m.content),
        PROJECT => format!("Project: {}", m.content),
        APP => format!("Application note: {}", m.content),
        _ => format!("Memory {}: {}", m.id, m.content),
    }
}

/// The latest folder from an earlier task, for "use the same folder as yesterday". Only folders that still exist count.
pub fn latest_folder(tasks: &[Task], before: i64) -> Option<String> {
    for t in tasks.iter().filter(|t| t.created_at < before) {
        let from_data = t.data.as_ref().and_then(|d| d["path"].as_str()).filter(|p| std::path::Path::new(p).is_dir());
        if let Some(path) = from_data {
            return Some(path.to_string());
        }
    }
    None
}

/// The most recent finished task using one of the listed tools, with its arguments, for "make it like the previous one".
pub fn previous_task<'a>(tasks: &'a [Task], allowed: &[&str]) -> Option<&'a Task> {
    tasks.iter().find(|t| {
        t.status == crate::store::Status::Completed
            && t.tool.as_deref().is_some_and(|name| allowed.contains(&name))
            && t.args.as_object().is_some_and(|a| !a.is_empty())
    })
}

/// True for the words that point back at an earlier task or folder.
pub fn refers_to_previous(text: &str) -> bool {
    let lower = text.trim().to_lowercase();
    let lower = lower.trim_end_matches(['.', '!', '?', ' ']);
    matches!(
        lower,
        "make it like the previous one" | "do it like the previous one" | "do that like the previous one" | "same as the previous one" | "same as before" | "make it like the last one" | "do it like the last one" | "do it again like before"
    )
}

pub fn asks_same_folder(text: &str) -> bool {
    let lower = text.trim().to_lowercase();
    let lower = lower.trim_end_matches(['.', '!', '?', ' ']);
    [
        "use the same folder as yesterday",
        "open the same folder as yesterday",
        "use the same folder as before",
        "open the same folder as before",
        "same folder as yesterday",
        "the same folder as yesterday",
    ]
    .contains(&lower)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{now_ms, Memory, Status};
    use serde_json::json;

    fn mem(id: i64, content: &str, category: &str, app: Option<&str>, expires: Option<i64>) -> Memory {
        Memory {
            id,
            kind: "semantic".into(),
            content: content.into(),
            source: "owner".into(),
            confidence: 1.0,
            sensitivity: "normal".into(),
            retention: "until_deleted".into(),
            project: None,
            approval: "approved".into(),
            created_at: 0,
            updated_at: 0,
            category: category.into(),
            expires_at: expires,
            app: app.map(String::from),
        }
    }

    #[test]
    fn preferences_and_temporary_instructions_are_kept_apart() {
        assert_eq!(category_of("I prefer Chrome over Edge"), PREFERENCE);
        assert_eq!(category_of("Always export square videos"), PREFERENCE);
        assert_eq!(category_of("use dark mode for today"), TEMPORARY);
        assert_eq!(category_of("for now open links in Edge"), TEMPORARY);
        assert_eq!(category_of("the jarvis project uses Rust"), PROJECT);
        assert_eq!(category_of("keep notes in Notepad"), APP);
        assert_eq!(category_of("the budget sheet lives in Documents"), FACT);
        let now = 1_000_000;
        let temp = "for now use Chrome";
        assert!(expires_at(temp, now).is_some_and(|at| at > now));
        assert_eq!(expires_at("I prefer Chrome", now), None, "a preference does not expire on its own");
    }

    #[test]
    fn secrets_and_keys_are_never_stored() {
        for bad in [
            "my password is hunter2",
            "api key sk-1234567890abcdefghijkl",
            "bearer abcdefghijklmnopqrstuvwxyz123456",
            "token=ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789",
            "-----BEGIN PRIVATE KEY-----",
            "screen: login page with my bank details",
        ] {
            assert!(unsafe_to_store(bad), "{bad}");
        }
        assert!(!unsafe_to_store("I prefer Chrome for browsing"));
        assert!(!unsafe_to_store("my project notes live in Documents"));
    }

    #[test]
    fn retrieval_prefers_preferences_and_current_context_without_expired_ones() {
        let now = 10_000;
        let all = vec![
            mem(1, "I prefer Chrome", PREFERENCE, None, None),
            mem(2, "old temporary note", TEMPORARY, None, Some(now - 1)),
            mem(3, "Paint strokes should be thin", APP, Some("paint"), None),
            mem(4, "the jarvis project uses Rust", PROJECT, None, None),
            mem(5, "export videos as mp4", FACT, None, None),
        ];
        let found = relevant(&all, "export the video as mp4 in Paint", Some("Paint"), None, now);
        assert_eq!(found[0].content, "I prefer Chrome", "preferences come first");
        assert!(found.iter().any(|m| m.id == 3), "app note is included");
        assert!(found.iter().any(|m| m.id == 5), "keyword match is included");
        assert!(!found.iter().any(|m| m.id == 2), "expired note is left out");
        let for_project = relevant(&all, "build it", None, Some("jarvis"), now);
        assert!(for_project.iter().any(|m| m.id == 4));
        let none = relevant(&all, "unrelated words", None, None, now);
        assert_eq!(none.iter().map(|m| m.id).collect::<Vec<_>>(), vec![1], "only preferences always apply");
    }

    #[test]
    fn deletion_phrases_find_the_right_memories() {
        assert_eq!(forget_query("that preference").as_deref(), Some("preference"));
        assert_eq!(forget_query("that preference about Chrome").as_deref(), Some("chrome"));
        assert_eq!(forget_query("the Chrome preference").as_deref(), Some("chrome"));
        assert_eq!(forget_query("memory 4"), None);
        assert_eq!(clean_content("remember that I prefer Chrome."), "I prefer Chrome");
    }

    #[test]
    fn references_find_the_previous_folder_and_task() {
        let make = |id: i64, created_at: i64, tool: &str, data: serde_json::Value| Task {
            id,
            request: "x".into(),
            tool: Some(tool.into()),
            args: json!({}),
            risk: None,
            status: Status::Completed,
            progress: None,
            result: None,
            data: Some(data),
            evidence: None,
            error: None,
            recovery: None,
            created_at,
            started_at: None,
            updated_at: created_at,
            completed_at: Some(created_at),
            origin: "owner".into(),
        };
        let here = std::env::temp_dir().display().to_string();
        let tasks = vec![
            make(2, 2000, "path.open", json!({ "path": here })),
            make(1, 1000, "path.open", json!({ "path": "Z:/does/not/exist/anywhere" })),
        ];
        let folder = latest_folder(&tasks, 2500).unwrap();
        assert_eq!(latest_folder(&tasks, 1500), None, "nothing was used before the cutoff");
        assert!(folder.len() > 0 && std::path::Path::new(&folder).is_dir());
        let mut prev = make(3, 500, "web.search", json!({}));
        prev.args = json!({ "query": "rust", "site": "google" });
        let list = [tasks[0].clone(), prev.clone()];
        let last = previous_task(&list, &["web.search", "video.find"]).unwrap();
        assert_eq!(last.args["query"], "rust");
        assert!(refers_to_previous("Make it like the previous one."));
        assert!(asks_same_folder("Use the same folder as yesterday"));
        let before = now_ms();
        assert!(before > 0);
    }
}
