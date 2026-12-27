//! What JARVIS may say about his own work. An AI's words are checked against what the engine saw happen, so that a claim
//! without evidence never reaches the owner, in writing or aloud.
use crate::store::Status;

/// One action an AI asked for, and how it turned out.
#[derive(Clone, Debug)]
pub struct Did {
    /// The action with its details, to notice a second try of the same thing.
    pub what: String,
    /// The engine's own words about it.
    pub result: String,
    pub status: Status,
    /// Whether it can change anything. Looking and reading can't.
    pub effect: bool,
}

/// What was tried in one request, so that nothing uncertain is simply tried again.
#[derive(Default)]
pub struct Ledger(pub Vec<Did>);

impl Ledger {
    pub fn key(name: &str, args: &serde_json::Value) -> String {
        format!("{name} {args}")
    }

    /// Why an action must wait: the very same one was tried and nobody has looked since whether it worked. Pressing twice
    /// can undo the first press, and typing twice writes everything double.
    pub fn refuse(&self, name: &str, args: &serde_json::Value) -> Option<String> {
        let adds_up = match name {
            "press_button" | "type_text" => true,
            "use_mouse" => args["action"].as_str().is_some_and(|a| a.contains("click") || a == "drag"),
            "press_key" => matches!(args["key"].as_str(), Some("enter" | "paste" | "space")),
            _ => false,
        };
        let key = Self::key(name, args);
        let last = self.0.iter().rposition(|d| d.what == key)?;
        let looked = self.0[last + 1..].iter().any(|d| !d.effect && d.status == Status::Completed);
        (adds_up && self.0[last].status == Status::Unverified && !looked).then(|| "Not done. You already tried exactly this, and it may have worked. Look at the screen first, then decide.".to_string())
    }

    /// Whether anything was attempted that could have changed something.
    pub fn acted(&self) -> bool {
        self.0.iter().any(|d| d.effect)
    }
}

/// How an action's result begins when it is passed on. An AI may only say something is done after the first one.
pub fn heading(status: Status) -> &'static str {
    match status {
        Status::Completed => "Done.",
        Status::Unverified => "Not confirmed.",
        Status::Partial => "Partly done.",
        _ => "Not done.",
    }
}

/// A result without its heading.
pub fn plain(result: &str) -> &str {
    ["Done.", "Not confirmed.", "Partly done.", "Not done."].iter().find_map(|h| result.strip_prefix(h)).unwrap_or(result).trim()
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase().replace('\u{2019}', "'").split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).map(String::from).collect()
}

/// Things that are done to the computer or to what JARVIS keeps. Writing an answer isn't one of them.
const DID: &[&str] = &[
    "added", "set", "noted", "saved", "stored", "marked", "deleted", "removed", "scheduled", "updated", "finished", "completed", "remembered", "forgotten", "opened", "recorded", "changed",
    "started", "lowered", "raised", "reduced", "increased", "adjusted", "moved", "typed", "clicked", "pressed", "ticked", "sent", "posted", "closed", "turned", "renamed", "filled", "played", "applied", "selected",
    "resized", "uploaded", "stopped", "cancelled", "copied", "pasted", "searched", "minimized", "maximized", "restored", "undone",
];
const WILL: &[&str] = &["call", "remember", "remind", "add", "save", "note", "delete", "remove", "schedule"];

/// True when words claim a finished or promised action, such as "I have noted that" or "I'll remind you".
// shortcut: English patterns only, so an unusual wording can slip through; extend the lists when one does.
pub fn claims(said: &str) -> bool {
    let words = words(said);
    let word = |i: usize| words.get(i).map_or("", String::as_str);
    (0..words.len()).any(|i| {
        let after = |n: usize, list: &[&str]| words.iter().skip(i + n).take(3).any(|w| list.contains(&w.as_str()));
        match (word(i), word(i + 1)) {
            ("i've", _) => after(1, DID) && word(i + 1) != "not",
            ("i", "have") => after(2, DID) && word(i + 2) != "not",
            ("i'll", _) => after(1, WILL),
            ("i", "will") => after(2, WILL) && word(i + 2) != "not",
            _ => false,
        }
    })
}

/// The same, and also "Done.", "Lowered the contrast." and "Contrast is now 25". For answers to a request to do something,
/// where such words can only be about that.
pub fn claims_success(said: &str) -> bool {
    claims(said) || said.split(['.', '!', '?', '\n', ';', ',']).any(|part| {
        let w = words(part);
        let first = w.iter().position(|w| !["okay", "ok", "sure", "all", "right", "and", "there", "alright", "yes", "it", "that", "it's", "that's", "is", "i", "just", "now", "the", "everything", "everything's"].contains(&w.as_str()));
        let Some(first) = first.map(|i| w[i].as_str()) else { return false };
        let negated = w.iter().any(|w| ["not", "couldn't", "can't", "isn't", "didn't", "won't", "never", "no", "nothing", "unable", "failed", "if", "once", "when", "should", "would", "cannot"].contains(&w.as_str()) || w.ends_with("n't"));
        !negated && (first == "done" || DID.contains(&first) || w.windows(2).any(|p| ["is", "are", "it's", "been"].contains(&p[0].as_str()) && (p[1] == "now" || p[1] == "done" || DID.contains(&p[1].as_str()))))
    })
}

/// Whether words admit that something isn't certain or isn't done.
pub fn hedges(said: &str) -> bool {
    words(said).iter().any(|w| ["not", "couldn't", "can't", "cannot", "unsure", "unclear", "tried", "confirm", "check", "missing", "failed", "still", "only", "partly", "unable", "yet"].contains(&w.as_str()) || w.ends_with("n't"))
}

/// Whether a request asks for something to be done, rather than for an answer.
pub fn wants_action(request: &str) -> bool {
    const LEADS: &[&str] = &["please", "can", "could", "would", "will", "you", "jarvis", "hey", "ok", "okay", "now", "then", "and", "also", "just", "actually", "no", "wait", "instead", "go", "ahead", "i", "want", "to", "need", "let's", "kindly"];
    request.split(['.', ',', ';', '!', '?', '\n']).flat_map(|p| p.split(" and ")).flat_map(|p| p.split(" then ")).any(|part| {
        words(part).iter().find(|w| !LEADS.contains(&w.as_str())).is_some_and(|w| is_order(w))
    })
}

/// Verbs that order something on this computer. A closed set of plain verbs, not of phrases.
pub fn is_order(word: &str) -> bool {
    const ORDERS: &[&str] = &[
        "add", "adjust", "apply", "arrange", "book", "bring", "buy", "cancel", "change", "check", "choose", "clear", "click", "close", "copy", "create", "crop", "cut", "decrease", "delete", "download", "drag",
        "duplicate", "edit", "enter", "export", "fill", "finish", "fix", "get", "hide", "import", "increase", "insert", "install", "launch", "lower", "make", "mark", "maximize", "minimize", "move", "mute", "name", "open", "order", "paste",
        "pause", "pick", "play", "post", "press", "publish", "put", "raise", "record", "reduce", "remember", "remind", "remove", "rename", "replace", "reset", "resize", "restore", "resume", "rotate", "run", "save", "scroll", "search", "select", "send",
        "set", "share", "skip", "sort", "split", "start", "stop", "submit", "switch", "take", "tick", "trim", "turn", "type", "undo", "untick", "update", "upload", "write", "zoom", "do",
    ];
    ORDERS.contains(&word.to_lowercase().as_str())
}

/// What is left to tell the owner about: the last try of each action that didn't end well.
fn open(did: &[Did]) -> Vec<&Did> {
    did.iter().enumerate().filter(|(i, d)| d.effect && d.status != Status::Completed && !did[i + 1..].iter().any(|l| l.what == d.what)).map(|(_, d)| d).collect()
}

/// What happened, in the engine's words, for when an AI has none or can't be believed.
pub fn account(did: &[Did]) -> String {
    let (left, done): (Vec<&Did>, Vec<&Did>) = (open(did), did.iter().filter(|d| d.effect && d.status == Status::Completed).collect());
    let mut said: Vec<&str> = vec![];
    for d in done.into_iter().chain(left) {
        let line = plain(&d.result);
        if !line.is_empty() && !said.contains(&line) {
            said.push(line);
        }
    }
    said.join(" ")
}

/// How a request that led to these actions ended, as a whole. What the owner said no to is settled, not unfinished.
pub fn verdict(did: &[Did]) -> Status {
    let left: Vec<Status> = open(did).iter().map(|d| d.status).filter(|s| *s != Status::Cancelled).collect();
    let any = did.iter().any(|d| d.effect && d.status == Status::Completed);
    match left.iter().find(|s| **s != Status::Unverified) {
        Some(_) if any => Status::Partial,
        Some(s) => *s,
        None if left.is_empty() => Status::Completed,
        None => Status::Unverified,
    }
}

/// An AI's answer, made to agree with what happened. Returns the text for the owner and how the request ended.
pub fn told(text: &str, request: &str, did: &[Did]) -> (String, Status) {
    let status = verdict(did);
    let opening = text.split("\n\n").next().unwrap_or("");
    if status == Status::Completed {
        let looked_back = did.iter().any(|d| !d.effect);
        let acted = did.iter().any(|d| d.effect);
        if !open(did).is_empty() && claims_success(opening) {
            return (account(did), status);
        }
        // Something written was asked for, and there it is. "Here it is, all set out" is about that.
        let wrote = text.trim().contains("\n\n");
        let lie = !acted && if wants_action(request) && !wrote { claims_success(opening) && !looked_back } else { claims(opening) && !looked_back };
        return if lie { ("I haven't done that: nothing was changed. Ask me again, and say exactly what to change.".into(), Status::Failed) } else { (text.into(), status) };
    }
    let account = account(did);
    // His own words will do when they are as careful as the facts.
    if claims_success(opening) || (matches!(status, Status::Unverified | Status::Partial) && !hedges(opening)) {
        // The rest may still be worth reading, but the part that is read aloud has to be true.
        let rest = text.split_once("\n\n").map(|(_, r)| format!("\n\n{r}")).unwrap_or_default();
        let keep = if claims_success(opening) { rest } else { format!("\n\n{text}") };
        return (format!("{account}{keep}"), status);
    }
    // It says plainly that it didn't work, which is an answer.
    (text.into(), status)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn did(what: &str, result: &str, status: Status) -> Did {
        Did { what: what.into(), result: format!("{} {result}", heading(status)), status, effect: true }
    }

    #[test]
    fn spots_claims_of_things_never_done() {
        for lie in ["Your birthday is the fourth of May. I have noted that down.", "I've added it.", "Sure, I\u{2019}ll remind you at six.", "I have just set a reminder", "I will save that.", "Understood. I will call it the portal from now on."] {
            assert!(claims(lie) && claims_success(lie), "{lie}");
        }
        for fine in ["You have two tasks: write the intro and send the invoice.", "I have two ideas for you.", "I can add that if you like.", "I have not saved anything.", "I will not remember that.", "Would you like me to remind you?", "You set a reminder for six.", "I've written a comparison below."] {
            assert!(!claims(fine), "{fine}");
        }
        for lie in ["Done.", "Okay, done!", "Lowered the contrast.", "Contrast is now 25.", "Sure. It's been changed to 25.", "All done, sir."] {
            assert!(claims_success(lie), "{lie}");
        }
        for fine in ["I couldn't lower it.", "The value isn't changed.", "It's not done yet.", "Which clip do you mean?", "I can't find the contrast slider.", "Shall I delete it?"] {
            assert!(!claims_success(fine), "{fine}");
        }
    }

    #[test]
    fn the_answer_agrees_with_what_happened() {
        let tried = [did("a", "I pressed Apply, but the value is still 30.", Status::Unverified)];
        let (said, status) = told("Done. Contrast is now 25.", "lower it", &tried);
        assert_eq!((said.as_str(), status), ("I pressed Apply, but the value is still 30.", Status::Unverified));
        let careful = "I tried it, but I couldn't confirm that it worked.";
        assert_eq!(told(careful, "lower it", &tried), (careful.into(), Status::Unverified));
        assert!(told("What would you like next?", "lower it", &tried).0.starts_with("I pressed Apply, but"), "the doubt is never left out");
        // A second try that worked settles the first.
        let both = [did("a", "It didn't move.", Status::Failed), did("a", "Contrast is now 25.", Status::Completed)];
        assert_eq!(told("Contrast is now 25.", "lower it", &both), ("Contrast is now 25.".into(), Status::Completed));
        let part = [did("a", "Added tea.", Status::Completed), did("b", "There is no task 9.", Status::Failed)];
        let (said, status) = told("I've added tea and finished task 9.", "add tea and finish 9", &part);
        assert!(status == Status::Partial && said.contains("no task 9") && said.contains("Added tea") && !said.contains("finished task 9"), "{said}");
        assert_eq!(told("I've lowered it.", "lower the contrast", &[]).1, Status::Failed);
        assert_eq!(told("Done. It's set out by price.\n\n| Phone | Price |", "make a table of these phones", &[]).1, Status::Completed);
        assert_eq!(told("Rust is now 11 years old.", "how old is Rust", &[]).1, Status::Completed, "an ordinary answer is left alone");
    }

    #[test]
    fn tells_an_order_from_a_question() {
        for order in ["lower the contrast", "Could you please open Chrome?", "actually, make it square", "find out why, then delete it"] {
            assert!(wants_action(order), "{order}");
        }
        for question in ["how do I lower the contrast", "why is the sky blue", "where do I adjust the contrast", "what is open now"] {
            assert!(!wants_action(question), "{question}");
        }
    }
}
