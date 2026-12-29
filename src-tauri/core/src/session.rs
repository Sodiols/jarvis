//! The one session that voice, typing and jobs share: what is being changed, what it was before, and what must stay as it
//! is. It also reads the owner's words when they are about that: an edit, a correction, a stop. Kept in memory only.
use crate::{agenda, agenda::Agenda, truth};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// For how long "it", "the original" and "actually ..." still refer to something.
const FRESH: Duration = Duration::from_secs(20 * 60);

/// One control and its values, in the words the program shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub control: String,
    /// Before JARVIS first touched it for this object.
    pub original: String,
    /// Before the request that is being carried out or corrected.
    pub before: String,
    pub target: String,
    /// Asked for as "ten less", not as "20".
    pub step: bool,
    /// Read back after the change. None while nobody knows whether it arrived.
    pub seen: Option<String>,
    /// Whether the change was sent off.
    pub sent: bool,
}

/// The change that was asked for last.
#[derive(Clone, Debug)]
pub struct Edit {
    pub window: isize,
    pub pid: u32,
    /// What is selected in that window, such as a clip, when the program says so.
    pub object: Option<String>,
    pub items: Vec<Item>,
    pub at: Instant,
}

#[derive(Default)]
pub struct Session {
    /// Goes up with every new or corrected request. Work that belongs to an older one must not act any more.
    pub revision: u64,
    pub goal: String,
    /// The tasks that work on it.
    pub tasks: Vec<i64>,
    pub edit: Option<Edit>,
    /// A new change was asked for and hasn't read anything yet, so `edit` is still about an older one.
    pub starting: bool,
    /// The controls the last request named, known before any of them has been read.
    pub named: Option<(Vec<String>, Instant)>,
    /// What the owner said to leave alone.
    pub keep: Vec<String>,
    /// The last search for a video, as its arguments.
    pub search: Option<(Value, Instant)>,
    /// What was last pointed out: its name and its window.
    pub pointed: Option<(String, isize, Instant)>,
    /// A change that only lacks the name of the control.
    pub asked: Option<(Value, Instant)>,
    /// What is still to be done of the last change, with exact values, so that it can go on after an interruption.
    pub left: Option<Value>,
    /// Corrections for a request that is being planned by an AI, until it has read them.
    pub news: Vec<(i64, String)>,
    /// Goals that were interrupted and can be resumed, oldest first, active last.
    pub agenda: Agenda,
}

/// What the owner's words mean for the session.
#[derive(Debug, PartialEq, Clone)]
pub enum Heard {
    /// Arguments for `input.set`, and whether they replace what was asked before.
    Set(Value, bool),
    /// Arguments for `video.find`, and the same.
    Find(Value, bool),
    /// Stop what is being done now, and nothing else.
    Stop,
    Pause,
    Resume,
    /// Drop the active task and resume the task before it.
    Scratch,
    /// Drop the most recent paused task.
    DropPrevious,
    /// Drop the first task the owner asked for.
    DropOriginal,
    /// A new sentence that replaces the active task, such as "Scratch that, open Paint".
    Replace(String),
}

fn fresh(at: &Instant) -> bool {
    at.elapsed() < FRESH
}

impl Session {
    pub fn recent_edit(&self) -> Option<&Edit> {
        self.edit.as_ref().filter(|e| fresh(&e.at))
    }

    /// The control "it" stands for.
    fn it(&self) -> Option<(String, isize)> {
        let pointed = self.pointed.as_ref().filter(|p| fresh(&p.2));
        let edited = self.recent_edit().filter(|e| e.items.len() == 1 && !self.starting);
        match (pointed, edited) {
            (Some(p), Some(e)) if e.at > p.2 => Some((e.items[0].control.clone(), e.window)),
            (Some(p), _) => Some((p.0.clone(), p.1)),
            (None, Some(e)) => Some((e.items[0].control.clone(), e.window)),
            _ => None,
        }
    }

    pub fn read(&self, text: &str) -> Option<Heard> {
        let text = text.trim();
        if let Some(heard) = agenda_heard(text) {
            return Some(heard);
        }
        if let Some(halt) = halt(text) {
            return Some(halt);
        }
        // The answer to "which one?".
        if let Some((args, _)) = self.asked.as_ref().filter(|a| a.1.elapsed() < Duration::from_secs(120)) {
            let name = bare(text);
            if !name.is_empty() && name.split(' ').count() <= 3 && number(&name).is_none() && !truth::is_order(name.split(' ').next().unwrap_or("")) {
                let mut args = args.clone();
                args["set"][0]["control"] = json!(name);
                return Some(Heard::Set(args, false));
            }
        }
        video(text, self.search.as_ref().filter(|s| fresh(&s.1)).map(|s| &s.0)).map(|(args, correct)| Heard::Find(args, correct)).or_else(|| self.change(text))
    }

    /// "Lower it by ten", "actually, only five down from the original, and leave exposure alone". Every part of the
    /// sentence has to be understood, or it is left to an AI.
    fn change(&self, text: &str) -> Option<Heard> {
        let known = self.recent_edit().filter(|_| !self.starting);
        let (mut set, mut keep, mut correct) = (Vec::<Value>::new(), Vec::<String>::new(), false);
        let (whole, corrects) = lead(text);
        if let Some((mut set, correct)) = put_right(&whole, corrects, corrects && !bare(text).contains("make that"), known) {
            // What replaces a step counts from where that step began.
            set.iter_mut().filter(|c| correct && c.get("by").is_some()).for_each(|c| c["from"] = json!("before"));
            return Some(Heard::Set(json!({ "set": set, "keep": [], "window": known?.window }), correct));
        }
        for (i, clause) in clauses(text).iter().enumerate() {
            let (rest, corrects) = lead(clause);
            correct |= corrects;
            if rest.is_empty() {
                continue;
            }
            if let Some(names) = left_alone(&rest) {
                keep.extend(names);
                continue;
            }
            // "Change the width to 1200 but keep the height": the wish to keep something is clear next to a change.
            if let Some(names) = rest.strip_prefix("keep the ").filter(|n| !set.is_empty() && n.split(' ').count() <= 3 && number(n).is_none()) {
                keep.push(names.to_string());
                continue;
            }
            // Between the names of a list there is a comma, which is gone by now.
            let listed = clause.contains(", ").then(|| lead(&clause.replace(", ", " and ")).0).filter(|l| l.contains(" and "));
            // "Only change the background to blue": the same change, with everything else left untouched.
            let (rest, only) = match rest.strip_prefix("only change ").or_else(|| rest.strip_prefix("just change ")) {
                Some(r) => (format!("change {r}"), true),
                None => (rest, false),
            };
            let rest = plainer(&listed.unwrap_or(rest));
            // A fragment such as "five down" only means something next to a change that is already known.
            let made = one_change(&rest, (known.is_some() || self.named.as_ref().is_some_and(|n| fresh(&n.1))) && (correct || i > 0 || rest.split(' ').count() <= 4), known, !set.is_empty())?;
            set.extend(made);
            if only {
                keep.push("*".into());
            }
        }
        if set.is_empty() && (keep.is_empty() || known.is_none()) {
            return None;
        }
        let mut window = None;
        for change in &mut set {
            if change["control"].is_null() {
                // While a request is still being carried out, a correction is about what it named.
                let started = self.named.as_ref().filter(|n| fresh(&n.1) && n.0.len() == 1).map(|n| n.0[0].clone());
                let first = known.filter(|e| e.items.len() == 1).map(|e| (e.items[0].control.clone(), e.window));
                if let Some(name) = started.filter(|_| correct) {
                    window = known.filter(|e| e.items.iter().any(|i| i.control.eq_ignore_ascii_case(&name))).map(|e| e.window);
                    change["control"] = json!(name);
                } else if let Some((name, at)) = first.filter(|_| correct).or_else(|| self.it()) {
                    change["control"] = json!(name);
                    window = Some(at);
                }
            }
            // A correction starts again from where the corrected request started.
            if correct && change.get("by").is_some() && change["from"].is_null() {
                change["from"] = json!("before");
            }
        }
        if correct {
            window = window.or(known.map(|e| e.window));
        }
        if set.is_empty() {
            // "And leave exposure alone", on its own: the same change, with one more thing to look after.
            set = known?.items.iter().map(|i| json!({ "control": i.control, "to": i.target })).collect();
            window = known.map(|e| e.window);
            correct = true;
        }
        let mut args = json!({ "set": set, "keep": keep });
        if let Some(handle) = window {
            args["window"] = json!(handle);
        }
        Some(Heard::Set(args, correct))
    }

    /// Begins a request. A correction starts a new revision, so whatever belongs to the old one can't act any more; an
    /// unrelated request leaves running work alone. Returns the revision, and the tasks that are replaced.
    pub fn begin(&mut self, goal: &str, correct: bool) -> (u64, Vec<i64>) {
        self.asked = None;
        self.goal = goal.to_string();
        if correct {
            self.revision += 1;
            self.agenda.replace(goal);
            return (self.revision, std::mem::take(&mut self.tasks));
        }
        self.keep.clear();
        (self.revision, vec![])
    }

    /// The owner said stop: nothing of this may go on, now or later. The task stack is cleared.
    pub fn stop(&mut self) -> Vec<i64> {
        self.revision += 1;
        self.left = None;
        self.asked = None;
        self.news.clear();
        self.agenda.stop();
        std::mem::take(&mut self.tasks)
    }

    /// "Scratch that": drops the active goal and returns the tasks of the active request and the goal to resume.
    pub fn scratch(&mut self) -> (Vec<i64>, Option<String>) {
        self.revision += 1;
        self.left = None;
        self.asked = None;
        self.news.clear();
        self.starting = false;
        let old = std::mem::take(&mut self.tasks);
        let resumed = self.agenda.discard();
        if let Some(goal) = &resumed {
            self.goal = goal.clone();
        }
        (old, resumed)
    }

    /// Drops the paused task the owner named. Returns the goal that was dropped.
    pub fn drop_goal(&mut self, which: &str) -> Option<String> {
        match which {
            "previous" => self.agenda.drop_previous(),
            "original" => self.agenda.drop_original(),
            _ => None,
        }
    }

    /// What an AI needs to understand "it", "the original" and "the other one". Values only, nothing private.
    pub fn told(&self) -> String {
        let mut text = String::new();
        if let Some(e) = self.recent_edit() {
            let items: Vec<String> = e.items.iter().map(|i| format!("{} was {} at first, {} before the last request, asked to become {}, {}", i.control, i.original, i.before, i.target, i.seen.as_ref().map_or("not confirmed".into(), |s| format!("now {s}")))).collect();
            text += &format!("The change being worked on{}: {}. ", e.object.as_ref().map(|o| format!(" (selected: {o})")).unwrap_or_default(), items.join("; "));
        }
        if !self.keep.is_empty() {
            text += &format!("Must not change: {}. ", self.keep.join(", "));
        }
        if let Some((what, ..)) = self.pointed.as_ref().filter(|p| fresh(&p.2)) {
            text += &format!("Last pointed out: {what}. ");
        }
        text.trim().to_string()
    }
}

/// Scratch commands the task stack owns. Ordinary Stop words stay with `halt`, so typing and speech behave as before.
fn agenda_heard(text: &str) -> Option<Heard> {
    let lower = text.trim().trim_end_matches(['.', '!', '?', ',']).to_lowercase().replace('\u{2019}', "'");
    let stripped = ["please ", "okay ", "ok ", "alright ", "no ", "actually ", "wait ", "jarvis ", "hey "]
        .iter()
        .fold(lower.as_str(), |s, p| s.strip_prefix(p).map(str::trim_start).unwrap_or(s));
    if matches!(stripped, "scratch that" | "scratch this" | "this is good enough" | "that's good enough" | "thats good enough" | "cancel the current task") {
        return Some(Heard::Scratch);
    }
    for verb in ["scratch", "cancel", "drop", "forget", "skip", "don't do", "do not do", "don't resume"] {
        if let Some(target) = stripped.strip_prefix(verb).and_then(|s| s.strip_prefix(' ')) {
            let target = target.strip_prefix("the ").unwrap_or(target);
            if matches!(target, "original task" | "first task" | "original goal" | "first goal") {
                return Some(Heard::DropOriginal);
            }
            if matches!(target, "previous" | "previous one" | "previous task" | "earlier task" | "paused task" | "last task" | "old task" | "previous goal") {
                return Some(Heard::DropPrevious);
            }
        }
    }
    // "Scratch that, open Paint" and mid-sentence reversals replace the active task.
    if lower.contains(" scratch that") || lower.contains(" scratch this") {
        if let Some(tail) = agenda::strip_mid_sentence_reversal(text) {
            if !tail.trim().is_empty() {
                return Some(Heard::Replace(tail));
            }
        }
    }
    for phrase in ["scratch that", "scratch this", "this is good enough", "that's good enough", "thats good enough"] {
        if let Some(tail) = stripped.strip_prefix(phrase) {
            if tail.is_empty() || tail.starts_with([' ', ',', '.']) {
                let rest = tail.trim_start_matches([' ', ',', '.']);
                let rest = rest.strip_prefix("and ").unwrap_or(rest).trim();
                if !rest.is_empty() {
                    let orig = text.to_ascii_lowercase().rfind(rest).map(|i| text[i..].trim().to_string()).unwrap_or_else(|| rest.to_string());
                    return Some(Heard::Replace(orig));
                }
            }
        }
    }
    None
}

fn halt(text: &str) -> Option<Heard> {
    let said = bare(text);
    let said = ["please ", "okay ", "ok ", "jarvis ", "hey ", "no "].iter().fold(said, |s, p| s.strip_prefix(p).map(String::from).unwrap_or(s));
    match said.trim_end_matches(" please").trim_end_matches(" jarvis") {
        "stop" | "stop it" | "stop that" | "stop this" | "stop now" | "cancel" | "cancel it" | "cancel that" | "cancel this" | "never mind" | "nevermind" | "forget it" | "don't do that" | "don't" | "abort" => Some(Heard::Stop),
        "pause" | "pause it" | "pause that" | "wait" | "hold on" | "wait a moment" | "wait a second" | "wait a minute" | "hold it" | "one moment" | "one second" | "one sec" | "just a second" | "just a moment" | "hang on" | "hang on a second" | "hang on a minute" | "hang on a moment" | "hold on a second" | "hold up" => Some(Heard::Pause),
        "resume" | "resume it" | "continue" | "go on" | "carry on" | "keep going" | "go ahead and continue" | "you can continue" => Some(Heard::Resume),
        _ => None,
    }
}

/// Whether half-heard words may be the start of a correction or a stop, so that work should hold still for a moment.
pub fn may_change_course(text: &str) -> bool {
    halt(text).is_some() || lead(text).1
}

/// Whether the owner only wants to be shown or told something. Then nothing may be changed, whatever an AI makes of it.
pub fn only_shows(text: &str) -> bool {
    let (said, _) = lead(text);
    // "Show me where it is and click it" asks for both.
    let more = crate::intent::cuts(&said).iter().any(|(_, b)| truth::is_order(b.split(' ').next().unwrap_or("")));
    !more && ["show me where", "show me which", "show me how", "where ", "where's ", "which ", "how do i ", "how can i ", "how would i ", "how to ", "what does ", "what is ", "what's ", "what are ", "why ", "is ", "are ", "does ", "do i ", "should i ", "point to ", "point at ", "highlight ", "explain "].iter().any(|p| said.starts_with(p))
}

/// Whether words announce a correction of what is going on.
pub fn corrects(text: &str) -> bool {
    let (rest, corrects) = lead(text);
    corrects && !rest.is_empty()
}

/// Lower case, single spaces, no punctuation around the words.
fn bare(text: &str) -> String {
    text.to_lowercase().replace('\u{2019}', "'").split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '%' && c != '-' && c != '\'')).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

const DOWN: &[&str] = &["lower", "decrease", "reduce", "drop", "dim", "shrink", "down", "less", "fewer"];
const UP: &[&str] = &["raise", "increase", "boost", "bump", "lift", "up", "more", "higher"];
const SET: &[&str] = &["set", "change", "make", "put", "turn", "adjust", "move", "bring", "take", "pull", "push", "have", "knock", "crank", "nudge", "dial", "slide", "tone", "ease"];

/// Says the same in the few forms the rest of the grammar knows: "take 15 off the exposure" is "lower the exposure by 15".
fn plainer(rest: &str) -> String {
    let words: Vec<&str> = rest.split(' ').collect();
    let first = words[0];
    let join = |w: &[&str]| w.join(" ");
    if ["take", "knock", "shave", "cut"].contains(&first) {
        if let Some(i) = words.iter().position(|w| *w == "off").filter(|i| *i > 1 && number(&join(&words[1..*i])).is_some() && words.len() > i + 1) {
            let name = if words[i + 1] == "of" { &words[i + 2..] } else { &words[i + 1..] };
            return format!("lower {} by {}", join(name), join(&words[1..i]));
        }
    }
    if first == "add" {
        if let Some(i) = words.iter().position(|w| *w == "to").filter(|i| *i > 1 && number(&join(&words[1..*i])).is_some() && words.len() > i + 1) {
            return format!("raise {} by {}", join(&words[i + 1..]), join(&words[1..i]));
        }
    }
    for says in [" should be ", " needs to be ", " has to be ", " must be "] {
        if let Some((name, value)) = rest.split_once(says).filter(|(n, v)| number(v.trim_end_matches(" percent").trim_start_matches("at ")).is_some() && !["i", "you", "we", "they", "he", "she", "there"].contains(n)) {
            return format!("set {name} to {}", value.trim_start_matches("at "));
        }
    }
    rest.to_string()
}

/// What the last change did to its one control, to do the same again or something else instead: "ten less", or "20".
fn done_before(known: Option<&Edit>, n: Option<f64>) -> Option<(&Item, Value)> {
    let [item] = known?.items.as_slice() else { return None };
    if !item.step {
        return Some((item, json!({ "to": n.map_or(item.target.clone(), trim) })));
    }
    let by = number(&item.target)? - number(&item.before)?;
    Some((item, json!({ "by": n.map_or(by, |n| n * by.signum()), "from": null })))
}

/// Corrections that name what was wrong: "not ten, twelve", "I said five", "exposure, not contrast", "the same for exposure".
fn put_right(rest: &str, correct: bool, amount: bool, known: Option<&Edit>) -> Option<(Vec<Value>, bool)> {
    let with = |control: &str, mut change: Value| { change["control"] = json!(control); change };
    let name = |t: &str| { let t = t.trim().trim_start_matches("the ").to_string(); (!t.is_empty() && t.split(' ').count() <= 3 && number(&t).is_none()).then_some(t) };
    for start in ["same for ", "the same for ", "do the same for ", "same thing for ", "do the same with ", "the same with ", "do the same to "] {
        if let Some(other) = rest.strip_prefix(start).and_then(name) {
            return Some((vec![with(&other, done_before(known, None)?.1)], false));
        }
    }
    if ["undo that", "undo it", "undo this", "undo your change", "undo the last change", "undo what you did"].contains(&rest) {
        // Only right after it. Later they may mean something they did themselves.
        let edit = known.filter(|e| e.at.elapsed() < Duration::from_secs(180))?;
        return Some((edit.items.iter().map(|i| json!({ "control": i.control, "to": i.before })).collect(), false));
    }
    // After "lower it by ten", a bare "no, five" is five less. "Make it five" names a value.
    if let Some(said) = rest.strip_prefix("i said ").and_then(number).or_else(|| number(rest).filter(|_| amount && known.is_some_and(|e| e.items.len() == 1 && e.items[0].step))) {
        let (item, change) = done_before(known, Some(said))?;
        return Some((vec![with(&item.control, change)], true));
    }
    if let Some(both) = rest.strip_prefix("not ") {
        let words: Vec<&str> = both.split(' ').filter(|w| *w != "but").collect();
        let cut = (1..words.len()).find(|i| number(&words[..*i].join(" ")).is_some() && number(&words[*i..].join(" ")).is_some())?;
        let (wrong, right) = (number(&words[..cut].join(" "))?, number(&words[cut..].join(" "))?);
        let (item, change) = done_before(known, Some(right))?;
        // The wrong number has to be the one that was used, or they mean something else.
        let used = if item.step { (number(&item.target)? - number(&item.before)?).abs() } else { number(&item.target)? };
        return ((used - wrong.abs()).abs() < 0.0005).then(|| (vec![with(&item.control, change)], true));
    }
    if let Some((right, wrong)) = rest.split_once(" not ").filter(|_| correct) {
        let (item, change) = done_before(known, None)?;
        return (name(wrong)?.eq_ignore_ascii_case(&item.control)).then(|| Some((vec![json!({ "control": item.control, "to": item.before }), with(&name(right)?, change)], true)))?;
    }
    None
}

/// Where one part of a request ends and the next begins.
fn clauses(text: &str) -> Vec<String> {
    let mut parts: Vec<String> = vec![String::new()];
    let chars: Vec<char> = text.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        // A point inside a number isn't the end of a sentence.
        if matches!(c, '.' | '!' | '?' | ';') && !chars.get(i + 1).is_some_and(|n| n.is_ascii_digit()) {
            parts.push(String::new());
        } else {
            parts.last_mut().unwrap().push(*c);
        }
    }
    let mut out = vec![];
    for part in parts {
        let mut rest = part.trim().to_string();
        loop {
            let lower = rest.to_lowercase();
            let cut = [", but ", " but ", ", and ", " and then ", " and ", ", then ", " then ", ", "].iter().flat_map(|j| lower.match_indices(j).map(|(i, j)| (i, j.len())).collect::<Vec<_>>())
                .filter(|(i, n)| lower.is_char_boundary(*i) && rest.is_char_boundary(*i) && rest.is_char_boundary(i + n) && begins(&bare(&rest[i + n..]), &bare(&rest[..*i]))).min_by_key(|(i, n)| (*i, usize::MAX - n));
            let Some((i, n)) = cut else { break };
            out.push(rest[..i].to_string());
            rest = rest[i + n..].trim().to_string();
        }
        out.push(rest);
    }
    out.retain(|p| !p.trim().is_empty());
    out
}

/// Whether words after a joint start something of their own, so that "leave exposure and shadows alone" stays whole.
fn begins(right: &str, left: &str) -> bool {
    let first = right.split(' ').next().unwrap_or("");
    let numbered = |t: &str| t.split(' ').any(|w| number(w).is_some());
    let keeps = ["leave", "keep", "don't", "do", "without", "not", "only", "just"].contains(&first);
    // "Actually, only five down": what comes before is only the word that announces a correction.
    keeps || truth::is_order(first) || [DOWN, UP, SET].iter().any(|l| l.contains(&first)) || lead(left).0.is_empty() || (numbered(left) && numbered(right) && !lead(left).0.starts_with("leave"))
}

/// Removes what only leads up to the point, and says whether it announces a correction.
fn lead(text: &str) -> (String, bool) {
    let (mut rest, mut correct) = (bare(text), false);
    loop {
        let before = rest.len();
        for (words, corrects) in [("actually", true), ("no", true), ("nah", true), ("nope", true), ("wait", true), ("sorry", true), ("i mean", true), ("i meant", true), ("instead", true), ("rather", true), ("on second thought", true), ("make that", true), ("hmm", false), ("um", false), ("uh", false), ("well", false), ("ok", false), ("okay", false),
            ("hey", false), ("jarvis", false), ("please", false), ("can you", false), ("could you", false), ("would you", false), ("will you", false), ("i want you to", false), ("i'd like you to", false), ("now", false), ("and", false), ("but", false), ("then", false), ("also", false), ("let's", false)] {
            if let Some(more) = rest.strip_prefix(words).filter(|m| m.is_empty() || m.starts_with(' ')) {
                rest = more.trim().to_string();
                correct |= corrects;
            }
        }
        for (words, corrects) in [(" instead", true), (" please", false), (" for me", false), (" jarvis", false), (" now", false)] {
            if let Some(more) = rest.strip_suffix(words) {
                rest = more.trim().to_string();
                correct |= corrects;
            }
        }
        if rest.len() == before {
            return (rest, correct);
        }
    }
}

/// "Leave exposure and shadows alone": the names, when that is all the words say.
fn left_alone(rest: &str) -> Option<Vec<String>> {
    let names = |t: &str| {
        let all: Vec<String> = t.split(',').flat_map(|p| p.split(" and ")).flat_map(|p| p.split(" or ")).map(|n| n.trim().trim_start_matches("the ").to_string()).filter(|n| !n.is_empty()).collect();
        (!all.is_empty() && all.iter().all(|n| n.split(' ').count() <= 3)).then_some(all)
    };
    // "Leave everything else untouched": a star stands for every control that was not named.
    for whole in ["leave everything else alone", "leave everything else untouched", "leave everything else unchanged", "leave everything else the same", "leave the rest alone", "leave the rest untouched", "leave the rest unchanged", "don't touch anything else", "do not touch anything else", "don't change anything else", "do not change anything else", "change nothing else", "touch nothing else", "without changing anything else", "without touching anything else"] {
        if rest == whole {
            return Some(vec!["*".into()]);
        }
    }
    for (start, ends) in [("leave ", &[" alone", " as it is", " as they are", " untouched", " unchanged", " the way it is", " where it is"][..]), ("keep ", &[" the same", " as it is", " as they are", " unchanged", " untouched", " where it is", " the way it is"])] {
        if let Some(t) = rest.strip_prefix(start) {
            return ends.iter().find_map(|e| t.strip_suffix(e)).and_then(names);
        }
    }
    ["don't touch ", "do not touch ", "don't change ", "do not change ", "don't move ", "do not move ", "without changing ", "without touching "].iter().find_map(|s| rest.strip_prefix(s)).and_then(names)
}

/// A number as a digit or a word, with its sign and without its percent sign.
pub fn number(word: &str) -> Option<f64> {
    const SMALL: &[&str] = &["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
    const TENS: &[&str] = &["twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    let word = word.trim().trim_end_matches('%').replace(',', "");
    if let Ok(n) = word.parse::<f64>() {
        return n.is_finite().then_some(n);
    }
    let one = |w: &str| SMALL.iter().position(|s| *s == w).map(|i| i as f64).or_else(|| TENS.iter().position(|s| *s == w).map(|i| (i as f64 + 2.0) * 10.0));
    let mut total = 0.0;
    let parts: Vec<&str> = word.split(['-', ' ']).filter(|w| *w != "and").collect();
    if parts.is_empty() || parts[0].is_empty() {
        return None;
    }
    if let Some(rest) = word.strip_prefix("minus ") {
        return number(rest).map(|n| -n);
    }
    for (i, p) in parts.iter().enumerate() {
        match *p {
            "hundred" if total > 0.0 => total *= 100.0,
            "a" if i == 0 && parts.get(1) == Some(&"hundred") => total = 1.0,
            p => total += one(p).filter(|n| i == 0 || *n < 10.0 || total % 100.0 == 0.0)?,
        }
    }
    Some(total)
}

/// Finds the number in some words: where it starts, how many words it takes, and its value. None when there are two.
fn only_number(words: &[&str]) -> Option<(usize, usize, f64)> {
    let start = (0..words.len()).find(|i| number(words[*i]).is_some() || (["a", "minus"].contains(&words[*i]) && words.get(i + 1).is_some_and(|w| *w == "hundred" || number(w).is_some())))?;
    let long = (1..=4).filter(|n| start + n <= words.len() && number(&words[start..start + n].join(" ")).is_some()).max()?;
    let again = words[start + long..].iter().any(|w| number(w).is_some());
    (!again).then(|| (start, long, number(&words[start..start + long].join(" ")).unwrap()))
}

/// One change in words, as arguments. An empty list never comes back; None means it isn't understood.
fn one_change(rest: &str, fragment: bool, known: Option<&Edit>, goes_on: bool) -> Option<Vec<Value>> {
    let mut rest = rest.to_string();
    // "Back to the original" is a value of its own.
    let back = ["go back to the original", "go back to the first version", "back to the original", "back to the first version", "put it back", "put it back to the original", "put it back to where it was", "put it back how it was", "change it back", "set it back", "restore the original", "restore it", "restore the original value", "go back to how it was", "go back to where it was", "go back to the start", "go back to the original value"];
    if back.contains(&rest.as_str()) {
        return known.map(|e| e.items.iter().map(|i| json!({ "control": i.control, "to": i.original })).collect());
    }
    let mut from = Value::Null;
    for (words, base) in [("from the original value", "original"), ("from the original", "original"), ("than the original", "original"), ("compared to the original", "original"), ("from the original one", "original"), ("from where it started", "original"), ("from where it was at first", "original"), ("from where it was", "before"), ("than it was", "before"), ("than before", "before"),
        ("from here", "now"), ("from there", "now"), ("from where it is", "now"), ("from the current value", "now"), ("than it is", "now"), ("than now", "now")] {
        if let Some(more) = rest.strip_suffix(words).filter(|m| m.ends_with(' ')) {
            rest = more.trim().to_string();
            from = json!(base);
            break;
        }
    }
    let words: Vec<&str> = rest.split(' ').filter(|w| !["only", "just", "about", "around", "exactly", "maybe", "points", "point", "percent", "pixels", "px", "units"].contains(w)).collect();
    if let Some(sizes) = size(&words, known) {
        return Some(sizes);
    }
    // "Double the size", and not "double click" or "double check".
    if let ([times @ ("halve" | "double"), name @ ..], true) = (words.as_slice(), from.is_null() && ["the", "it", "that", "its"].contains(words.get(1).unwrap_or(&""))) {
        let name: Vec<&str> = name.iter().copied().filter(|w| *w != "the").collect();
        let it = matches!(name.as_slice(), ["it"] | ["that"]);
        return (!name.is_empty() && name.len() <= 3 && !name.iter().any(|w| NEVER.contains(w) && !it)).then(|| vec![json!({ "control": if it { Value::Null } else { json!(name.join(" ")) }, "times": if *times == "halve" { 0.5 } else { 2.0 } })]);
    }
    let (at, long, n) = only_number(&words)?;
    let (head, tail) = (&words[..at], &words[at + long..]);
    let another = head.iter().chain(tail).any(|w| ["another", "further", "extra", "again"].contains(w));
    if another && from.is_null() {
        from = json!("now");
    }
    let head: Vec<&str> = head.iter().copied().filter(|w| !["another", "a", "further", "extra", "by"].contains(w) || *w == "by").collect();
    let tail: Vec<&str> = tail.iter().copied().filter(|w| !["again", "further", "extra"].contains(w)).collect();
    let to = head.last() == Some(&"to") || head.last() == Some(&"at");
    let by = head.last() == Some(&"by");
    let head = if to || by { &head[..head.len() - 1] } else { &head[..] };
    let first = head.first().copied().unwrap_or("");
    let way = |w: &str| if DOWN.contains(&w) { Some(-1.0) } else if UP.contains(&w) { Some(1.0) } else { None };
    // The direction may stand before the name ("lower the contrast"), after it ("bring the contrast down") or at the end.
    let last = head.last().copied().unwrap_or("");
    let ended = match tail.as_slice() { [] => None, [w] => Some(way(w)?), _ => return None };
    let (dir, name) = if let Some(d) = way(first) {
        (Some(d), &head[1..])
    } else if SET.contains(&first) {
        match way(last).filter(|_| head.len() > 1) { Some(d) => (Some(d), &head[1..head.len() - 1]), None => (ended, &head[1..]) }
    } else if goes_on && to {
        (None, head)
    } else if fragment && head.is_empty() {
        (ended, head)
    } else {
        return None;
    };
    let dir = dir.or(ended);
    // "Turn up the contrast": the direction can also stand right behind the verb.
    let (dir, name) = match name.first().and_then(|w| way(w)) { Some(d) if dir.is_none() => (Some(d), &name[1..]), _ => (dir, name) };
    let name: Vec<&str> = name.iter().copied().filter(|w| !["the", "its", "my", "value", "level", "of"].contains(w)).collect();
    let control = match name.as_slice() {
        [] | ["it"] | ["that"] | ["this"] | ["them"] => Value::Null,
        some if some.len() <= 4 && !some.iter().any(|w| NEVER.contains(w)) => json!(some.join(" ")),
        // Several at once: "brightness and contrast to zero".
        some => {
            let names: Vec<&[&str]> = some.split(|w| *w == "and").collect();
            if !(2..=5).contains(&names.len()) || !names.iter().all(|n| (1..=3).contains(&n.len()) && !n.iter().any(|w| NEVER.contains(w))) {
                return None;
            }
            json!(names.iter().map(|n| n.join(" ")).collect::<Vec<_>>())
        }
    };
    // "Set the contrast 25" and "make it 25" name the value itself.
    let change = match dir {
        Some(d) if !to => json!({ "control": control, "by": d * n, "from": from }),
        None if by => return None,
        _ if from.is_null() => json!({ "control": control, "to": trim(n) }),
        _ => return None,
    };
    Some(match change["control"].as_array() {
        Some(names) => names.iter().map(|n| { let mut c = change.clone(); c["control"] = n.clone(); c }).collect(),
        None => vec![change],
    })
}

/// Words that are in no control's name when somebody says it. A sentence with one of them is about something else.
const NEVER: &[&str] = &["it", "that", "this", "timer", "alarm", "reminder", "volume", "sound", "file", "files", "window", "for", "in", "on", "with", "and", "list", "cart", "basket", "calendar", "order", "group", "folder", "what", "than", "if", "when", "my", "your"];

/// "Make this design 1080 by 1350", "make it square at 1080".
fn size(words: &[&str], known: Option<&Edit>) -> Option<Vec<Value>> {
    let sized = known.is_some_and(|e| e.items.iter().any(|i| i.control.eq_ignore_ascii_case("width")));
    let verb = words.first().is_some_and(|w| SET.contains(w) || *w == "resize");
    let plain = |w: &&str| ["it", "this", "that", "the", "design", "canvas", "page", "image", "picture", "size", "to", "a", "at", "in", "size,", "with"].contains(w);
    let pair = |w: f64, h: f64| Some(vec![json!({ "control": "width", "to": trim(w) }), json!({ "control": "height", "to": trim(h) })]);
    let rest = &words[usize::from(verb)..];
    if let Some(i) = rest.iter().position(|w| *w == "square") {
        let others: Vec<&str> = rest[..i].iter().chain(&rest[i + 1..]).filter(|w| !plain(w)).copied().collect();
        return match others.as_slice() {
            [n] if verb || sized => pair(number(n)?, number(n)?),
            [] if sized => { let w = number(&known?.items.iter().find(|i| i.control.eq_ignore_ascii_case("width"))?.target)?; pair(w, w) }
            _ => None,
        };
    }
    let (at, w, h, long) = rest.iter().enumerate().find_map(|(i, x)| {
        if let Some((a, b)) = x.split_once(['x', '\u{d7}']) { return Some((i, number(a)?, number(b)?, 1)); }
        (rest.len() > i + 2 && ["by", "x", "times"].contains(&rest[i + 1])).then(|| Some((i, number(x)?, number(rest[i + 2])?, 3)))?
    })?;
    let clean = rest[..at].iter().chain(&rest[at + long..]).all(|w| plain(&w));
    // "9 by 16" is a shape, not a size. What that is in pixels depends on what is there.
    ((verb || sized) && clean && w.max(h) > 40.0 && w >= 1.0 && h >= 1.0).then(|| pair(w, h))?
}

/// A number the way programs write it: 25, not 25.0.
pub fn trim(n: f64) -> String {
    let n = (n * 1000.0).round() / 1000.0;
    if n == n.trunc() { format!("{}", n as i64) } else { format!("{n}") }
}

const LANGUAGES: &[(&str, &str)] = &[("bangla", "Bangla"), ("bengali", "Bangla"), ("english", "English"), ("hindi", "Hindi"), ("urdu", "Urdu"), ("arabic", "Arabic"), ("spanish", "Spanish"), ("french", "French"), ("german", "German"), ("tamil", "Tamil"), ("japanese", "Japanese"), ("korean", "Korean")];

/// "Search YouTube for CapCut tutorials, choose the shortest useful one under ten minutes and play it", and corrections of
/// that. A plain search, without a choice, is not meant here.
fn video(text: &str, known: Option<&Value>) -> Option<(Value, bool)> {
    let (rest, correct) = lead(text);
    let start = ["search youtube for ", "search on youtube for ", "look on youtube for ", "find on youtube ", "go on youtube and find ", "go to youtube and find ", "open youtube and find ", "open youtube and search for "].iter().find_map(|s| rest.strip_prefix(s).map(String::from));
    if let Some(all) = start {
        // The punctuation is gone here, so the first word that chooses ends the topic.
        let words: Vec<&str> = all.split(' ').collect();
        let cut = (1..words.len()).find(|i| ["choose", "pick", "select", "play", "open"].contains(&words[*i]))?;
        let topic = words[..cut].join(" ");
        let topic = ["and then", "and", "then"].iter().fold(topic.as_str(), |t, j| t.strip_suffix(j).map_or(t, str::trim_end));
        let mut args = json!({ "topic": topic, "pick": "first" });
        wishes(&words[cut..], topic, &mut args)?;
        return (!topic.is_empty()).then_some((args, false));
    }
    // "Find me a short clip about colour grading, nothing over 5 minutes": the wishes say that a choice is meant.
    let words: Vec<&str> = rest.split(' ').collect();
    let asks = ["find", "get", "show", "play", "search", "look", "put", "pick", "choose"].contains(&words[0]);
    if let Some(noun) = words.iter().position(|w| ["video", "videos", "tutorial", "tutorials", "clip", "clips"].contains(w)).filter(|i| asks && *i < 8 && words.get(i + 1).is_some_and(|w| ["about", "on", "of", "for"].contains(w)) && words.len() > i + 2) {
        let mut args = json!({ "pick": "first" });
        let before: Vec<&str> = words[1..noun].iter().copied().filter(|w| !["me", "for", "on", "up", "a", "the", "an", "some", "quick", "nice", "youtube"].contains(w)).map(|w| if w == "short" { "shortest" } else { w }).collect();
        let mut wished = if before.is_empty() { Some(false) } else { wishes(&before, "", &mut args) }?;
        let about = &words[noun + 2..];
        let mut topic = about;
        if let Some((cut, found)) = (1..about.len()).find_map(|cut| { let mut a = args.clone(); wishes(&about[cut..], "", &mut a).filter(|any| *any).map(|_| (cut, a)) }) {
            (topic, args, wished) = (&about[..cut], found, true);
        }
        let topic = topic.join(" ");
        let topic = [" and", " but", " that's", " that is", " which is"].iter().fold(topic.as_str(), |t, end| t.trim_end_matches(end));
        if !wished || topic.is_empty() {
            return None;
        }
        // A tutorial is more than its subject.
        args["topic"] = json!(if words[noun].starts_with("tutorial") { format!("{topic} tutorial") } else { topic.to_string() });
        return Some((args, false));
    }
    let known = known?;
    let mut args = known.clone();
    let topic = known["topic"].as_str().unwrap_or("").to_string();
    // Without a word like "actually" it must at least begin like a wish.
    let begins = correct || ["only", "just", "make", "the", "in", "under", "not"].contains(&words[0]);
    (begins && wishes(&words, &topic, &mut args)? && args != *known).then_some((args, true))
}

/// Reads what kind of video is wanted. None when a word is left that isn't understood; false when nothing was asked.
fn wishes(words: &[&str], topic: &str, args: &mut Value) -> Option<bool> {
    let (mut i, mut any) = (0, false);
    while i < words.len() {
        let w = words[i];
        let next = |n: usize| words.get(i + n).copied().unwrap_or("");
        if ["shortest", "longest", "newest", "latest", "first"].contains(&w) {
            args["pick"] = json!(if w == "latest" { "newest" } else { w });
            any = true;
        } else if let Some((_, name)) = LANGUAGES.iter().find(|(l, _)| *l == w) {
            args["language"] = json!(name);
            any = true;
        } else if let Some((skip, key)) = match (w, next(1)) {
            ("under" | "below" | "within", _) => Some((1, "under")),
            ("less" | "shorter", "than") => Some((2, "under")),
            ("no" | "not" | "nothing", "longer" | "more") if next(2) == "than" => Some((3, "under")),
            ("no" | "not" | "nothing", "over" | "above") => Some((2, "under")),
            ("no" | "not" | "nothing", "under" | "below") => Some((2, "over")),
            ("at", "most") => Some((2, "under")),
            ("over", _) => Some((1, "over")),
            ("longer" | "more", "than") => Some((2, "over")),
            ("at", "least") => Some((2, "over")),
            _ => None,
        } {
            let long = (1..=3).filter(|n| words.len() >= i + skip + n && number(&words[i + skip..i + skip + n].join(" ")).is_some()).max()?;
            let n = number(&words[i + skip..i + skip + long].join(" "))?;
            let unit = words.get(i + skip + long).copied().unwrap_or("");
            let seconds = if unit.starts_with("min") { n * 60.0 } else if unit.starts_with("sec") { n } else if unit.starts_with("hour") { n * 3600.0 } else { return None };
            args[key] = json!(seconds as i64);
            any = true;
            i += skip + long + 1;
            continue;
        } else if !["choose", "pick", "select", "play", "open", "find", "the", "a", "one", "ones", "it", "me", "and", "but", "then", "that", "is", "are", "useful", "good", "relevant", "best", "video", "videos", "only", "just", "make", "in", "language", "with", "to", "them", "please", "tutorial", "tutorials", "of", "which", "for", "be"].contains(&w)
            && !topic.split(' ').any(|t| t == w) {
            return None;
        }
        i += 1;
    }
    Some(any || words.first().is_some_and(|w| ["choose", "pick", "select", "play"].contains(w)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session {
        let item = Item { control: "Contrast".into(), original: "30".into(), before: "30".into(), target: "20".into(), step: true, seen: Some("20".into()), sent: true };
        Session { edit: Some(Edit { window: 7, pid: 1, object: None, items: vec![item], at: Instant::now() }), ..Session::default() }
    }

    fn set(s: &Session, text: &str) -> Option<(Value, bool)> {
        match s.read(text) { Some(Heard::Set(args, correct)) => Some((args, correct)), _ => None }
    }

    #[test]
    fn reads_edits_in_many_wordings() {
        let empty = Session::default();
        for (text, change) in [
            ("Lower the contrast by ten.", json!({"control": "contrast", "by": -10.0, "from": null})),
            ("could you bring the contrast down by 10 please", json!({"control": "contrast", "by": -10.0, "from": null})),
            ("turn up the shadow detail by twenty five", json!({"control": "shadow detail", "by": 25.0, "from": null})),
            ("raise saturation 5 percent", json!({"control": "saturation", "by": 5.0, "from": null})),
            ("set the exposure to -12.5", json!({"control": "exposure", "to": "-12.5"})),
            ("reduce brightness to 40%", json!({"control": "brightness", "to": "40"})),
            ("Lower it by ten", json!({"control": null, "by": -10.0, "from": null})),
        ] {
            assert_eq!(set(&empty, text), Some((json!({"set": [change], "keep": []}), false)), "{text}");
        }
        let two = set(&empty, "set the width to 800 and the height to 600, but leave the title and the colour alone").unwrap().0;
        assert_eq!((two["set"].as_array().unwrap().len(), two["set"][1]["to"].as_str(), &two["keep"]), (2, Some("600"), &json!(["title", "colour"])), "{two}");
        for not in ["remind me to lower the rent by ten", "why is the contrast 10", "set a timer for 10 minutes", "set the volume to 40", "lower the lights", "I have 10 apples", "make 5 copies of the file", "write 10 titles", "open 3 tabs", "lower the contrast by ten and send it to Sam", "five down", "10"] {
            assert_eq!(set(&empty, not), None, "{not}");
        }
    }

    #[test]
    fn a_correction_starts_from_where_it_began() {
        let s = session();
        let (args, correct) = set(&s, "Actually, only five down from the original. Leave exposure alone.").unwrap();
        assert_eq!((args, correct), (json!({"set": [{"control": "Contrast", "by": -5.0, "from": "original"}], "keep": ["exposure"], "window": 7}), true));
        for (text, change, corrects) in [
            ("no, five down", json!({"control": "Contrast", "by": -5.0, "from": "before"}), true),
            ("wait, make it 25 instead", json!({"control": "Contrast", "to": "25"}), true),
            ("sorry, I meant lower it by 5", json!({"control": "Contrast", "by": -5.0, "from": "before"}), true),
            ("another five down", json!({"control": "Contrast", "by": -5.0, "from": "now"}), false),
            ("two more", json!({"control": "Contrast", "by": 2.0, "from": null}), false),
            ("go back to the original", json!({"control": "Contrast", "to": "30"}), false),
            ("actually, raise the exposure by two", json!({"control": "exposure", "by": 2.0, "from": "before"}), true),
        ] {
            let (args, was) = set(&s, text).unwrap_or_else(|| panic!("{text}"));
            assert_eq!((&args["set"][0], was), (&change, corrects), "{text}");
        }
        assert_eq!(set(&s, "and don't touch the exposure").unwrap().0["keep"], json!(["exposure"]));
        for aside in ["actually, that looks great", "what is the weather", "no, I like it", "actually, tell me a joke"] {
            assert_eq!(set(&s, aside), None, "{aside}");
        }
    }

    #[test]
    fn sizes_and_their_corrections() {
        let mut s = Session::default();
        let (args, _) = set(&s, "Make this design 1080 by 1350.").unwrap();
        assert_eq!(args["set"], json!([{"control": "width", "to": "1080"}, {"control": "height", "to": "1350"}]));
        let item = |c: &str, t: &str| Item { control: c.into(), original: "1".into(), before: "1".into(), target: t.into(), step: false, seen: None, sent: false };
        s.edit = Some(Edit { window: 7, pid: 1, object: None, items: vec![item("Width", "1080"), item("Height", "1350")], at: Instant::now() });
        for text in ["Actually, make it square at 1080.", "actually make it 1080x1080", "no, square"] {
            let (args, correct) = set(&s, text).unwrap_or_else(|| panic!("{text}"));
            assert!(correct && args["set"][0]["to"] == "1080" && args["set"][1]["to"] == "1080" && args["window"] == 7, "{text}: {args}");
        }
    }

    #[test]
    fn stopping_is_not_the_same_as_anything_that_starts_with_stop() {
        let s = Session::default();
        for (text, want) in [("Stop!", Heard::Stop), ("no, cancel that", Heard::Stop), ("wait", Heard::Pause), ("Hold on, please", Heard::Pause), ("carry on", Heard::Resume)] {
            assert_eq!(s.read(text), Some(want), "{text}");
        }
        for not in ["stop everything", "stop recording", "stop the job", "wait for the upload and tell me", "continue the job"] {
            assert_eq!(s.read(not), None, "{not}");
        }
        assert!(may_change_course("actually") && may_change_course("No, only") && !may_change_course("what is this"));
    }

    #[test]
    fn scratch_commands_drop_the_right_task_from_the_stack() {
        let s = Session::default();
        assert_eq!(s.read("scratch that"), Some(Heard::Scratch));
        assert_eq!(s.read("Scratch that, open Paint"), Some(Heard::Replace("open Paint".into())));
        assert_eq!(s.read("don't do the previous task"), Some(Heard::DropPrevious));
        assert_eq!(s.read("scratch the first task"), Some(Heard::DropOriginal));
        // Ordinary stop words stay as they were.
        assert_eq!(s.read("stop everything"), None);
        assert_eq!(s.read("no, cancel that"), Some(Heard::Stop));
        // The stack keeps three goals, and scratch returns the one before the active one.
        let mut s = Session::default();
        s.agenda.interrupt("draw a house");
        s.agenda.interrupt("open Blender");
        s.agenda.interrupt("add a window");
        s.tasks = vec![7, 8];
        let (old, resumed) = s.scratch();
        assert_eq!((old, resumed.as_deref()), (vec![7, 8], Some("open Blender")));
        assert_eq!(s.agenda.goals(), ["draw a house", "open Blender"]);
        assert_eq!(s.drop_goal("previous"), Some("draw a house".into()));
        assert_eq!(s.drop_goal("original"), None, "only the active goal is left");
        s.stop();
        assert!(s.agenda.is_empty());
    }

    #[test]
    fn a_choice_of_video_keeps_the_topic_clean() {
        let mut s = Session::default();
        let Some(Heard::Find(args, false)) = s.read("Search YouTube for CapCut tutorials, choose the shortest useful one under ten minutes and play it") else { panic!() };
        assert_eq!(args, json!({"topic": "capcut tutorials", "pick": "shortest", "under": 600}));
        s.search = Some((args, Instant::now()));
        let Some(Heard::Find(args, true)) = s.read("Actually, only Bangla tutorials") else { panic!() };
        assert_eq!(args, json!({"topic": "capcut tutorials", "pick": "shortest", "under": 600, "language": "Bangla"}));
        let Some(Heard::Find(args, true)) = s.read("no, the longest one, but under 5 minutes") else { panic!() };
        assert_eq!((&args["pick"], &args["under"]), (&json!("longest"), &json!(300)));
        for not in ["search youtube for capcut tutorials", "search youtube for capcut tutorials and tell me which one my brother likes", "search youtube for salt and pepper shrimp"] {
            assert_eq!(Session::default().read(not), None, "{not}");
        }
    }

    #[test]
    fn being_shown_is_not_being_changed() {
        for shown in ["Show me where the contrast is", "Where do I adjust the contrast on this clip?", "how do I lower the contrast", "what does this slider do"] {
            assert!(only_shows(shown), "{shown}");
        }
        for done in ["lower the contrast", "show me where it is and then click it", "can you turn it down by ten"] {
            assert!(!only_shows(done), "{done}");
        }
        assert!(corrects("no, use the other one") && !corrects("no") && !corrects("what is it"));
    }

    #[test]
    fn a_stop_or_a_correction_ends_the_old_revision_but_a_new_request_does_not() {
        let mut s = Session { tasks: vec![4], left: Some(json!({})), ..session() };
        assert_eq!(s.begin("something else", false), (0, vec![]));
        assert_eq!(s.begin("no, five", true), (1, vec![4]));
        s.tasks = vec![5];
        assert_eq!((s.stop(), s.revision, s.left.is_none()), (vec![5], 2, true));
    }

    #[test]
    fn numbers_in_words() {
        for (word, n) in [("ten", 10.0), ("twenty five", 25.0), ("twenty-five", 25.0), ("a hundred", 100.0), ("one hundred and five", 105.0), ("-3.5", -3.5), ("40%", 40.0), ("1,080", 1080.0), ("minus four", -4.0)] {
            assert_eq!(number(word), Some(n), "{word}");
        }
        for not in ["", "contrast", "five ten", "hundred", "ninety twelve"] {
            assert_eq!(number(not), None, "{not}");
        }
    }
}
