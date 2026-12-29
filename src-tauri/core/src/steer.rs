//! Incremental steering from a sentence that is still being spoken or typed.
//!
//! The words arrive a few at a time from speech recognition. Roughly every three words the sentence so far is sent to
//! the work that is running. Short, complete local commands go earlier. Incomplete lead-ins such as "can you open" wait
//! for their target, and a partial that ends in the middle of a word is never sent. This module only decides; the engine
//! decides what may run.
use std::fmt;

/// How many new words gather before the sentence is passed on.
pub const STRIDE: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    /// Nothing new to send.
    None,
    /// Only filler so far: get the AI ready while the owner is still talking.
    Prepare(String),
    /// "Wait" or "actually": hold pending actions while the intent is worked out.
    Hold(String),
    /// A clear stop: cancel the work at once.
    Stop(String),
    /// The sentence so far, sent while more words may still come.
    Partial { full: String, delta: String, words: usize, first: bool },
    /// End of speech or Enter: the whole sentence, and only the words not sent yet.
    Final { full: String, delta: Option<String>, words: usize, first: bool },
}

impl fmt::Display for Decision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Decision::None => write!(f, "none"),
            Decision::Prepare(s) => write!(f, "prepare: {s}"),
            Decision::Hold(s) => write!(f, "hold: {s}"),
            Decision::Stop(s) => write!(f, "stop: {s}"),
            Decision::Partial { full, words, .. } => write!(f, "partial ({words}): {full}"),
            Decision::Final { full, words, .. } => write!(f, "final ({words}): {full}"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Steerer {
    stride: usize,
    sent: Vec<String>,
    started: bool,
    revision: u64,
    prepared: bool,
}

impl Default for Steerer {
    fn default() -> Self {
        Steerer::new(STRIDE)
    }
}

impl Steerer {
    pub fn new(stride: usize) -> Self {
        Steerer { stride: stride.max(1), sent: Vec::new(), started: false, revision: 0, prepared: false }
    }

    /// For a new sentence.
    pub fn reset(&mut self) {
        *self = Steerer { stride: self.stride, ..Self::default() };
    }

    /// Goes up with every decision that changes what is sent.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn has_started(&self) -> bool {
        self.started
    }

    /// Words already passed on, for tests and traces.
    pub fn sent(&self) -> &[String] {
        &self.sent
    }

    /// A growing transcript. `boundary` is true when the latest text ends with a space or punctuation, so its last word
    /// is complete. When false, the last word is held back because recognition may still add letters to it.
    pub fn on_partial(&mut self, raw: &str, boundary: bool) -> Decision {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Decision::None;
        }
        let lower = clean(trimmed);
        if let Some(control) = control(&lower) {
            self.revision += 1;
            return control;
        }
        // "Scratch that", "don't do the previous task" are for the task stack, not for steering a goal.
        if starts_with_command(&lower) {
            return Decision::None;
        }
        let all: Vec<String> = trimmed.split_whitespace().map(str::to_string).collect();
        let hold_trailing = !boundary && !raw.ends_with(['.', '!', '?', ',']);
        let complete: &[String] = if hold_trailing {
            if all.len() <= 1 {
                return Decision::None;
            }
            &all[..all.len() - 1]
        } else {
            &all
        };
        let prev = self.sent.len();
        if complete.len() < prev + self.stride {
            // A clear two-word command ("open calculator", "scroll down") may go at once, before the stride is reached.
            if !self.started && boundary && complete.len() >= 2 && complete.len() < self.stride && local_command(complete) {
                self.sent = complete.to_vec();
                self.started = true;
                self.revision += 1;
                let full = complete.join(" ");
                return Decision::Partial { full: full.clone(), delta: full, words: complete.len(), first: true };
            }
            return Decision::None;
        }
        // Pure filler is not a goal yet; wait for the first real word. If a decoder releases a burst, take the words
        // that include the first real target rather than cutting them at the stride.
        let chosen: &[String] = if !self.started && !actionable(&complete[..prev + self.stride]) {
            if !actionable(complete) {
                if !self.prepared {
                    self.prepared = true;
                    return Decision::Prepare(trimmed.to_string());
                }
                return Decision::None;
            }
            complete
        } else {
            &complete[..(prev + self.stride).min(complete.len())]
        };
        let delta = chosen[prev..].join(" ");
        let full = chosen.join(" ");
        let first = !self.started;
        self.sent = chosen.to_vec();
        self.started = true;
        self.revision += 1;
        Decision::Partial { full, delta, words: chosen.len(), first }
    }

    /// End of speech or Enter. Sends only what was not sent yet. If recognition changed its mind about earlier words,
    /// the corrected sentence is sent as a whole.
    pub fn on_final(&mut self, raw: &str) -> Decision {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            self.reset();
            return Decision::None;
        }
        let words: Vec<String> = trimmed.split_whitespace().map(str::to_string).collect();
        let prev = self.sent.len();
        if words == self.sent {
            self.reset();
            return Decision::None;
        }
        let first = !self.started;
        let delta = if words.len() > prev && words[..prev] == self.sent[..] {
            Some(words[prev..].join(" "))
        } else {
            Some(words.join(" "))
        };
        let full = words.join(" ");
        let count = words.len();
        self.reset();
        if delta.as_deref() == Some("") {
            return Decision::None;
        }
        Decision::Final { full, delta, words: count, first }
    }
}

fn clean(s: &str) -> String {
    s.trim().trim_end_matches(['.', '!', '?', ',']).to_lowercase().replace('’', "'")
}

/// Leading conversational filler, removed again and again.
fn strip_filler(mut text: &str) -> &str {
    loop {
        let before = text;
        for lead in ["please ", "okay ", "ok ", "alright ", "uh ", "um ", "so ", "well ", "no ", "bro ", "actually ", "actually, ", "wait, ", "wait "] {
            if let Some(rest) = text.strip_prefix(lead) {
                text = rest.trim_start_matches([' ', ',']);
            }
        }
        if text == before {
            return text;
        }
    }
}

fn control(lower: &str) -> Option<Decision> {
    let text = lower.strip_prefix("please ").unwrap_or(lower).trim();
    let text = text.strip_suffix(" please").unwrap_or(text);
    if matches!(text, "stop" | "cancel" | "abort" | "stop now" | "stop everything" | "cancel all" | "cancel everything" | "cancel all tasks" | "scratch everything") {
        return Some(Decision::Stop(text.to_string()));
    }
    if matches!(text, "wait" | "hold on" | "hold it" | "wait a moment" | "wait a second" | "wait a minute" | "hang on" | "hang on a second" | "hang on a minute" | "one moment" | "just a second" | "just a moment" | "hold up" | "actually")
        || ["wait,", "wait ", "hold on", "actually,", "actually ", "no, wait", "no wait"].iter().any(|p| text.starts_with(p))
    {
        return Some(Decision::Hold(text.to_string()));
    }
    None
}

fn starts_with_command(lower: &str) -> bool {
    let text = strip_filler(lower);
    ["scratch ", "cancel ", "forget ", "drop ", "skip ", "don't ", "do not ", "never mind", "nevermind", "stop "]
        .iter()
        .any(|p| text.starts_with(p))
}

fn is_filler(word: &str) -> bool {
    matches!(
        word,
        "uh" | "um" | "erm" | "oh" | "hey" | "yo" | "bro" | "okay" | "ok" | "alright" | "cool" | "nice" | "yeah" | "yes"
            | "so" | "but" | "and" | "now" | "actually" | "wait" | "how" | "can" | "could" | "would" | "you" | "please"
            | "just" | "jarvis" | "the" | "a" | "an" | "to" | "for" | "me" | "i" | "want" | "like" | "maybe"
            | "then" | "which" | "first" | "sure" | "going" | "good" | "enough" | "easier" | "app"
    )
}

/// Bare verbs with no target yet. "Can you open" waits for "Paint".
fn is_bare_verb(word: &str) -> bool {
    matches!(
        word,
        "open" | "launch" | "start" | "close" | "draw" | "build" | "built" | "create" | "add" | "click" | "press"
            | "type" | "write" | "search" | "find" | "play" | "watch" | "highlight" | "annotate" | "scroll" | "drag"
            | "drop" | "copy" | "paste" | "send" | "text" | "message" | "see" | "cant" | "dont" | "show" | "make"
            | "put" | "set" | "change" | "move" | "go" | "run" | "use" | "take" | "capture" | "label" | "remove"
            | "delete" | "turn" | "give" | "keep" | "fix" | "edit" | "resize" | "save" | "download" | "upload"
    )
}

fn alnum(word: &str) -> String {
    word.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn actionable(words: &[String]) -> bool {
    let meaningful: Vec<String> = words.iter().map(|w| alnum(w)).filter(|w| !w.is_empty() && !is_filler(w)).collect();
    match meaningful.len() {
        0 => false,
        1 => !is_bare_verb(&meaningful[0]),
        _ => true,
    }
}

fn local_command(words: &[String]) -> bool {
    if words.len() != 2 {
        return false;
    }
    let (verb, target) = (clean(&words[0]), clean(&words[1]));
    match verb.as_str() {
        "open" | "launch" | "start" => matches!(
            target.as_str(),
            "calculator" | "calc" | "notepad" | "youtube" | "docs" | "gmail" | "whatsapp" | "github" | "spotify"
                | "discord" | "paint" | "blender" | "excalidraw" | "figma" | "settings" | "explorer" | "downloads"
                | "desktop" | "documents"
        ),
        "scroll" => matches!(target.as_str(), "up" | "down" | "left" | "right"),
        _ => matches!((verb.as_str(), target.as_str()), ("pause", "it") | ("pause", "video") | ("play", "it")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn partial(s: &mut Steerer, text: &str) -> Decision {
        s.on_partial(text, text.ends_with(' ') || text.ends_with(['.', '!', '?', ',']))
    }

    #[test]
    fn a_sentence_is_sent_about_every_three_words() {
        let mut s = Steerer::default();
        assert_eq!(partial(&mut s, "open youtube and"), Decision::None, "three words with the last one not finished");
        assert_eq!(partial(&mut s, "open youtube and "), Decision::Partial { full: "open youtube and".into(), delta: "open youtube and".into(), words: 3, first: true });
        assert_eq!(partial(&mut s, "open youtube and find"), Decision::None);
        assert_eq!(partial(&mut s, "open youtube and find a"), Decision::None);
        assert_eq!(partial(&mut s, "open youtube and find a rust "), Decision::Partial { full: "open youtube and find a rust".into(), delta: "find a rust".into(), words: 6, first: false });
        // Final sends only the words that were not sent yet.
        assert_eq!(s.on_final("open youtube and find a rust tutorial"), Decision::Final { full: "open youtube and find a rust tutorial".into(), delta: Some("tutorial".into()), words: 7, first: false });
        // A new sentence after reset is sent whole.
        assert_eq!(s.on_final("open youtube and find a rust tutorial"), Decision::Final { full: "open youtube and find a rust tutorial".into(), delta: Some("open youtube and find a rust tutorial".into()), words: 7, first: true });
    }

    #[test]
    fn incomplete_lead_ins_wait_for_their_target() {
        let mut s = Steerer::default();
        assert_eq!(partial(&mut s, "can you "), Decision::None);
        assert_eq!(partial(&mut s, "can you open "), Decision::Prepare("can you open".into()));
        assert_eq!(partial(&mut s, "can you open paint "), Decision::Partial { full: "can you open paint".into(), delta: "can you open paint".into(), words: 4, first: true });
    }

    #[test]
    fn a_clear_two_word_command_goes_early() {
        for (said, words) in [("Open Calculator.", 2), ("scroll down ", 2), ("pause it.", 2)] {
            let mut s = Steerer::default();
            let full = said.trim().to_string();
            assert_eq!(partial(&mut s, said), Decision::Partial { full: full.clone(), delta: full, words, first: true }, "{said}");
        }
        // Not a complete command: "open You" may still become "YouTube".
        let mut s = Steerer::default();
        assert_eq!(partial(&mut s, "open You "), Decision::None);
        assert_eq!(s.on_final("open YouTube"), Decision::Final { full: "open YouTube".into(), delta: Some("open YouTube".into()), words: 2, first: true });
    }

    #[test]
    fn stop_wait_and_scratch_are_told_apart() {
        let mut s = Steerer::default();
        for said in ["stop", "Cancel.", "please abort", "stop everything", "Cancel all."] {
            let mut s2 = Steerer::default();
            assert!(matches!(partial(&mut s2, said), Decision::Stop(_)), "{said}");
        }
        for said in ["wait", "Wait,", "hold on", "Actually", "actually, make it red"] {
            assert!(matches!(partial(&mut s, said), Decision::Hold(_)), "{said}");
        }
        assert_eq!(partial(&mut s, "scratch that"), Decision::None);
        assert_eq!(partial(&mut s, "don't do the previous task"), Decision::None);
        // A partial word that may become "stop" is not a stop.
        assert_eq!(partial(&mut s, "sto"), Decision::None);
        assert_eq!(partial(&mut s, "wai"), Decision::None);
    }

    #[test]
    fn a_decoder_burst_is_not_cut_before_its_target() {
        let mut s = Steerer::default();
        // Recognition releases four words in one update after filler.
        assert_eq!(partial(&mut s, "uh can you open paint "), Decision::Partial { full: "uh can you open paint".into(), delta: "uh can you open paint".into(), words: 5, first: true });
        s.reset();
        assert_eq!(partial(&mut s, "uh um "), Decision::None);
        assert_eq!(partial(&mut s, "uh um so "), Decision::Prepare("uh um so".into()));
        assert_eq!(partial(&mut s, "uh um so "), Decision::None, "prepared once per sentence");
    }

    #[test]
    fn a_revised_hypothesis_sends_the_new_sentence() {
        let mut s = Steerer::default();
        assert!(matches!(partial(&mut s, "open youtube and "), Decision::Partial { .. }));
        assert_eq!(s.on_final("open you tube and search"), Decision::Final { full: "open you tube and search".into(), delta: Some("open you tube and search".into()), words: 5, first: false });
        // The last word held back while it was unfinished goes with the final sentence.
        let mut s = Steerer::default();
        assert!(matches!(partial(&mut s, "open youtube and see "), Decision::Partial { .. }));
        assert_eq!(s.on_final("open youtube and see."), Decision::Final { full: "open youtube and see.".into(), delta: Some("see.".into()), words: 4, first: false });
        // If recognition revised earlier words, the whole corrected sentence is sent once more.
        let mut s = Steerer::default();
        assert!(matches!(partial(&mut s, "open google docs and "), Decision::Partial { .. }));
        assert_eq!(s.on_final("open youtube and search"), Decision::Final { full: "open youtube and search".into(), delta: Some("open youtube and search".into()), words: 4, first: false });
    }

    #[test]
    fn filler_alone_prepares_once() {
        let mut s = Steerer::default();
        assert_eq!(partial(&mut s, "uh "), Decision::None);
        assert_eq!(s.on_final(""), Decision::None);
    }
}
