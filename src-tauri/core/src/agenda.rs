//! A stack of tasks that the owner can interrupt and come back to.
//!
//! New instructions may arrive while a task is still running. The running task is paused on the stack and the new
//! one becomes active. "Scratch that" drops the active task and resumes the previous one. "Don't do the previous
//! task" drops the paused one, and "scratch the first task" drops the original one. "Stop" clears the stack.
//!
//! Only the owner's words change the stack. This module only reads and stores goals; the engine stops and resumes
//! the tasks themselves.
use std::fmt;

/// What a sentence does to the active task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// A new task that should run now, while the active one waits on the stack.
    Interrupt(String),
    /// A correction or a new sentence that replaces the active task without stacking a ghost.
    Replace(String),
    /// Drop the active task and resume the previous one.
    Discard,
    /// Drop the most recent paused task.
    DropPrevious,
    /// Drop the first task the owner asked for.
    DropOriginal,
    /// Stop everything: the stack is cleared.
    Stop,
    /// The words belong to the active task, or say nothing about it.
    None,
}

impl fmt::Display for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Change::Interrupt(g) => write!(f, "interrupt: {g}"),
            Change::Replace(g) => write!(f, "replace: {g}"),
            Change::Discard => write!(f, "discard"),
            Change::DropPrevious => write!(f, "drop previous"),
            Change::DropOriginal => write!(f, "drop original"),
            Change::Stop => write!(f, "stop"),
            Change::None => write!(f, "none"),
        }
    }
}

/// The stack of goals. The active goal is the last one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Agenda {
    stack: Vec<String>,
}

impl Agenda {
    pub fn active(&self) -> Option<&str> {
        self.stack.last().map(String::as_str)
    }

    /// Paused goals, oldest first.
    pub fn paused(&self) -> &[String] {
        self.stack.get(..self.stack.len().saturating_sub(1)).unwrap_or(&[])
    }

    pub fn len(&self) -> usize {
        self.stack.len()
    }

    pub fn is_empty(&self) -> bool {
        self.stack.is_empty()
    }

    /// Every goal, oldest first, active last. For traces and tests.
    pub fn goals(&self) -> &[String] {
        &self.stack
    }

    /// Starts a new task. The active one stays on the stack. Returns the goal that was paused, if any.
    pub fn interrupt(&mut self, goal: &str) -> Option<String> {
        let goal = goal.trim();
        if goal.is_empty() || self.active() == Some(goal) {
            return None;
        }
        let paused = self.active().map(String::from);
        self.stack.push(goal.to_string());
        paused
    }

    /// Corrects the active task in place. Returns the goal it replaced.
    pub fn replace(&mut self, goal: &str) -> Option<String> {
        let goal = goal.trim();
        if goal.is_empty() || self.active() == Some(goal) {
            return None;
        }
        match self.stack.last_mut() {
            Some(top) => Some(std::mem::replace(top, goal.to_string())),
            None => {
                self.stack.push(goal.to_string());
                None
            }
        }
    }

    /// Drops the active task and returns the goal to resume.
    pub fn discard(&mut self) -> Option<String> {
        self.stack.pop();
        self.active().map(String::from)
    }

    /// Marks the active task finished and returns the next paused goal to resume.
    pub fn complete(&mut self) -> Option<String> {
        self.discard()
    }

    /// Drops the most recent paused goal, keeping the active one. Returns the dropped goal.
    pub fn drop_previous(&mut self) -> Option<String> {
        let at = self.stack.len().checked_sub(2)?;
        Some(self.stack.remove(at))
    }

    /// Drops the first goal, keeping the active one and the rest. Returns the dropped goal.
    pub fn drop_original(&mut self) -> Option<String> {
        if self.stack.len() < 2 {
            return None;
        }
        Some(self.stack.remove(0))
    }

    /// Clears the whole stack. Returns how many goals were dropped.
    pub fn stop(&mut self) -> usize {
        let n = self.stack.len();
        self.stack.clear();
        n
    }
}

/// Lower case, single spaces, no punctuation at the ends.
fn clean(s: &str) -> String {
    s.trim().trim_end_matches(['.', '!', '?', ',']).to_lowercase().replace('\u{2019}', "'")
}

fn strip_filler(mut text: &str) -> &str {
    loop {
        let before = text;
        for lead in ["please ", "okay ", "ok ", "alright ", "uh ", "um ", "so ", "well ", "no ", "bro ", "actually ", "actually, ", "wait, "] {
            if let Some(rest) = text.strip_prefix(lead) {
                text = rest.trim_start_matches([' ', ',']);
            }
        }
        if text == before {
            return text.trim_end_matches(" please").trim();
        }
    }
}

/// A VAD boundary after a determiner is not a new task, even if the recognizer produced a final transcript for the
/// first half. "Draw a" waits for its subject.
pub fn unfinished_request(s: &str) -> bool {
    let text = clean(s);
    ["draw a", "draw an", "draw the", "paint a", "sketch a", "open the", "find the", "search for", "show me where", "make a", "create a", "like a", "can you draw a"]
        .iter()
        .any(|tail| text == *tail || text.ends_with(&format!(" {tail}")))
}

/// Extracts the tail after a mid-sentence reversal such as "Then on scratch that, open docs and write a story".
/// `Some("")` means the sentence cancels without a new task.
pub fn strip_mid_sentence_reversal(raw_text: &str) -> Option<String> {
    let lower = raw_text.trim().to_lowercase().replace('\u{2019}', "'");
    for marker in [" scratch that", " scratch this", " never mind", " nevermind", " forget that", " cancel that"] {
        if let Some(pos) = lower.rfind(marker) {
            let start = pos + marker.len();
            let tail = lower[start..].trim_start_matches([' ', ',', '.', '?', '!']);
            let tail = tail.strip_prefix("and ").unwrap_or(tail).trim();
            if tail.is_empty() {
                return Some(String::new());
            }
            // Keep the owner's casing, paths and typed text.
            if let Some(index) = raw_text.to_ascii_lowercase().rfind(tail) {
                return Some(raw_text[index..].trim().to_owned());
            }
            return Some(tail.to_owned());
        }
    }
    None
}

/// A finished sentence that changes the work already planned, such as "make it red" or "but don't send it".
/// Steps planned before it are out of date. Added clauses such as "and use blue" are not.
pub fn revises_plan(planned: &str, next: &str) -> bool {
    if clean(planned) == clean(next) {
        return false;
    }
    let text = clean(next);
    let mut text = text.as_str();
    while let Some(rest) = ["okay", "ok", "please", "uh", "um", "so", "well"].iter().find_map(|lead| text.strip_prefix(lead).filter(|rest| rest.starts_with([' ', ',']))) {
        text = rest.trim_start_matches([' ', ',']);
    }
    ["make it ", "make that ", "change it ", "change the ", "use ", "click use ", "like use ", "i meant ", "i mean ", "but ", "and don't ", "and do not "]
        .iter()
        .any(|start| text.starts_with(start))
}

/// Decides what a sentence does to the active task.
pub fn route(active: Option<&str>, raw: &str) -> Change {
    let lower = clean(raw);
    if lower.is_empty() {
        return Change::None;
    }
    let text = strip_filler(&lower);
    if matches!(text, "stop" | "cancel" | "abort" | "stop now" | "stop everything" | "cancel all" | "cancel everything" | "cancel all tasks" | "scratch everything") {
        return Change::Stop;
    }
    for verb in ["scratch", "cancel", "drop", "forget", "skip", "don't do", "do not do", "don't resume"] {
        if let Some(target) = text.strip_prefix(verb).and_then(|s| s.strip_prefix(' ')) {
            let target = target.strip_prefix("the ").unwrap_or(target);
            if matches!(target, "original task" | "first task" | "original goal" | "first goal") {
                return Change::DropOriginal;
            }
            if matches!(
                target,
                "previous" | "previous one" | "previous task" | "earlier task" | "paused task" | "last task" | "old task" | "previous goal"
            ) {
                return Change::DropPrevious;
            }
        }
    }
    for phrase in [
        "scratch that", "scratch this", "cancel this", "cancel that", "forget that", "forget this", "don't do that", "do not do that",
        "don't do it", "do not do it", "don't do this", "cancel the current task", "never mind", "nevermind", "this is good enough",
        "that's good enough", "thats good enough",
    ] {
        if let Some(tail) = text.strip_prefix(phrase) {
            if !tail.is_empty() && !tail.starts_with([' ', ',', '.']) {
                continue;
            }
            let rest = tail.trim_start_matches([' ', ',', '.']);
            let rest = rest.strip_prefix("and ").unwrap_or(rest).trim();
            let filler_tail = rest.is_empty()
                || rest.split_whitespace().all(|w| {
                    matches!(
                        w.trim_matches(|c: char| !c.is_alphanumeric()),
                        "task" | "one" | "anymore" | "any" | "more" | "again" | "now" | "and" | "uh" | "um" | "can" | "could" | "would" | "you" | "please" | "okay" | "ok" | "so" | "well" | "bro"
                    )
                });
            if filler_tail {
                return Change::Discard;
            }
            if let Some(index) = raw.to_ascii_lowercase().rfind(rest) {
                return Change::Replace(raw[index..].trim().to_owned());
            }
            return Change::Replace(rest.to_owned());
        }
    }
    // Mid-sentence self-reversal during streaming speech.
    if let Some(tail) = strip_mid_sentence_reversal(raw) {
        return if tail.trim().is_empty() { Change::Discard } else { Change::Replace(tail) };
    }
    if let Some(a) = active {
        if lower == clean(a) {
            return Change::None;
        }
        if unfinished_request(a) {
            return Change::None;
        }
    }
    if text.ends_with(" instead")
        || text.starts_with("instead ")
        || [
            "okay now ", "okay, now ", "ok now ", "ok, now ", "now ", "i didn't say ", "i didnt say ", "no, not ", "no not ", "not the ",
            "no, close ", "no close ", "go back to ", "back to ", "return to ", "switch back to ", "switch to ", "why did you ",
            "please close this", "close this app", "close the desktop app",
        ]
        .iter()
        .any(|p| text.starts_with(p))
    {
        return Change::Replace(raw.trim().to_owned());
    }
    if let Some(rest) = text.strip_prefix("also ").or_else(|| text.strip_prefix("and ")) {
        if ["open ", "launch ", "switch to ", "look up ", "search for "].iter().any(|p| rest.starts_with(p)) {
            // Keep the original words after the joint.
            let lower_raw = raw.trim().to_lowercase();
            if let Some(at) = lower_raw.find(rest).filter(|_| raw.len() == lower_raw.len()) {
                return Change::Interrupt(raw.trim()[at..].to_owned());
            }
            return Change::Interrupt(rest.to_owned());
        }
    }
    // Refinements and the next clause of a spoken command stay with the active goal.
    if [
        "and ", "then ", "also ", "with ", "but ", "make it ", "make that ", "change it ", "change the ", "use ", "click use ",
        "like use ", "no ", "no, ", "wait no", "i meant ", "i mean ", "actually, make ", "actually make ", "actually change ",
        "actually use ",
    ]
    .iter()
    .any(|s| text.starts_with(s))
        || matches!(text, "yes" | "no" | "ok" | "okay" | "continue" | "go ahead" | "yes please")
    {
        return Change::None;
    }
    match active {
        Some(_) => Change::Interrupt(raw.trim().to_owned()),
        None => Change::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_nested_tasks_resume_in_order_and_values_stay() {
        let mut a = Agenda::default();
        assert_eq!(a.interrupt("draw a house"), None);
        assert_eq!(a.interrupt("open Blender"), Some("draw a house".into()));
        assert_eq!(a.interrupt("add a window"), Some("open Blender".into()));
        assert_eq!(a.goals(), ["draw a house", "open Blender", "add a window"]);
        // Scratch the active task: the one before it comes back, with its goal unchanged.
        assert_eq!(a.discard(), Some("open Blender".into()));
        assert_eq!(a.active(), Some("open Blender"));
        assert_eq!(a.paused(), ["draw a house"]);
        // Drop the paused one, then the original.
        assert_eq!(a.drop_previous(), Some("draw a house".into()));
        assert_eq!(a.goals(), ["open Blender"]);
        assert_eq!(a.drop_original(), None, "the active task is never dropped as an original");
        assert_eq!(a.stop(), 1);
        assert!(a.is_empty());
    }

    #[test]
    fn scratch_resumes_previous_and_drops_the_active_goal() {
        let mut a = Agenda::default();
        a.interrupt("write a report");
        a.interrupt("play music");
        assert_eq!(a.discard(), Some("write a report".into()));
        assert_eq!(a.goals(), ["write a report"]);
        assert_eq!(a.discard(), None);
        assert_eq!(a.active(), None);
    }

    #[test]
    fn drop_previous_keeps_the_active_and_drop_original_keeps_the_rest() {
        let mut a = Agenda::default();
        a.interrupt("first");
        a.interrupt("second");
        a.interrupt("third");
        assert_eq!(a.drop_original(), Some("first".into()));
        assert_eq!(a.goals(), ["second", "third"]);
        assert_eq!(a.drop_previous(), Some("second".into()));
        assert_eq!(a.goals(), ["third"]);
        assert_eq!(a.drop_original(), None);
        assert_eq!(a.drop_previous(), None);
    }

    #[test]
    fn replacing_keeps_the_stack_below() {
        let mut a = Agenda::default();
        a.interrupt("draw a house");
        a.interrupt("make it blue");
        assert_eq!(a.replace("make it red"), Some("make it blue".into()));
        assert_eq!(a.goals(), ["draw a house", "make it red"]);
        assert_eq!(a.complete(), Some("draw a house".into()));
    }

    #[test]
    fn scratch_and_previous_commands_are_told_apart() {
        assert_eq!(route(Some("draw a house"), "scratch that"), Change::Discard);
        assert_eq!(route(Some("draw a house"), "Never mind."), Change::Discard);
        assert_eq!(route(Some("draw a house"), "don't do the previous task"), Change::DropPrevious);
        assert_eq!(route(Some("draw a house"), "scratch the first task"), Change::DropOriginal);
        assert_eq!(route(Some("draw a house"), "stop everything"), Change::Stop);
        assert_eq!(route(Some("draw a house"), "Scratch that, open Paint"), Change::Replace("open Paint".into()));
        assert_eq!(route(Some("draw a house"), "Okay this is good enough can you open my LinkedIn"), Change::Replace("can you open my LinkedIn".into()));
        // Unrelated task interrupts and stacks.
        assert_eq!(route(Some("draw a house"), "open Calculator"), Change::Interrupt("open Calculator".into()));
        assert_eq!(route(Some("draw a house"), "also open Blender"), Change::Interrupt("open Blender".into()));
    }

    #[test]
    fn refinements_and_unfinished_sentences_stay_with_the_active_task() {
        for text in ["and add a chimney", "make it red", "use blue", "yes", "continue", "Actually, make it red"] {
            assert_eq!(route(Some("draw a house"), text), Change::None, "{text}");
        }
        // "Draw a" is unfinished; the next words complete the same task.
        assert_eq!(unfinished_request("Can you draw a"), true);
        assert_eq!(route(Some("Can you draw a"), "car like a"), Change::None);
        assert_eq!(route(Some("can you draw a car like a"), "Lamborghini"), Change::None);
        assert!(!unfinished_request("Draw a Lamborghini"));
        // Sequential corrections replace instead of stacking ghosts.
        for text in ["Okay, now go to LinkedIn", "I didn't say YouTube, I said WhatsApp", "Go back to Dia", "Why did you open Chrome?", "Please close this app"] {
            assert!(matches!(route(Some("open WhatsApp"), text), Change::Replace(_)), "{text}");
        }
    }

    #[test]
    fn mid_sentence_reversal_finds_the_tail_once() {
        assert_eq!(strip_mid_sentence_reversal("Then on scratch that, open docs and write a story").as_deref(), Some("open docs and write a story"));
        assert_eq!(strip_mid_sentence_reversal("okay scratch that").as_deref(), Some(""));
        assert_eq!(strip_mid_sentence_reversal("open paint"), None);
    }

    #[test]
    fn plan_revision_is_not_an_added_clause() {
        for text in ["Make it red.", "Okay use blue", "I meant the left one", "But don't send it", "and don't save it"] {
            assert!(revises_plan("draw a house", text), "{text}");
        }
        for text in ["and use blue", "Then add a chimney", "also make it red", "yes", "continue"] {
            assert!(!revises_plan("draw a house", text), "{text}");
        }
    }
}
