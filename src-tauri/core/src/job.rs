//! Long jobs: many steps in several programs, in the background. Google plans and asks for actions; every action goes
//! through the engine with the same approvals as always. After each one the job's state is written down, so it can be
//! paused, looked at, and picked up again after a restart.
use crate::{
    desktop::{self, Window},
    google::{self, Problem, Trouble},
    input,
    store::Status,
    tools::{fill, google_actions, Context, Fail, Output, Token},
    truth::{self, Did, Ledger},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    thread::sleep,
    time::{Duration, Instant},
};

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Step {
    pub text: String,
    /// What was seen that proves it. Empty until it is done.
    pub seen: String,
    /// The engine's own record that backs it: the last thing that was confirmed or looked at.
    #[serde(default)]
    pub by: String,
}

/// Everything needed to go on with a job later.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct State {
    pub goal: String,
    pub steps: Vec<Step>,
    pub notes: Vec<String>,
    /// The last actions and how they turned out, oldest first.
    pub log: Vec<String>,
    /// Actions so far, and how many are allowed.
    pub used: u32,
    pub most: u32,
    pub now: String,
    pub paused: bool,
    /// The action that is under way, written down before it starts. Still here after a crash, it may or may not have happened.
    pub doing: Option<(String, Value)>,
    /// The last thing that was confirmed or looked at, unless something uncertain happened since.
    pub saw: String,
}

impl State {
    pub fn read(data: Option<&Value>) -> Option<State> {
        serde_json::from_value::<State>(data?.clone()).ok().filter(|s| !s.goal.is_empty())
    }

    pub fn open(&self) -> Vec<usize> {
        (0..self.steps.len()).filter(|i| self.steps[*i].seen.is_empty()).map(|i| i + 1).collect()
    }

    /// Where things stand, in words for the AI. Used at the start, after a restart, and when a conversation got too long.
    fn told(&self) -> String {
        let mut text = format!("The job: {}\n", self.goal);
        if !self.steps.is_empty() {
            text += "\nYour plan:\n";
            for (i, s) in self.steps.iter().enumerate() {
                text += &format!("{}. {}{}\n", i + 1, s.text, if s.seen.is_empty() { String::new() } else { format!(" [done: {}]", s.seen) });
            }
        }
        if !self.notes.is_empty() {
            text += &format!("\nYour notes:\n- {}\n", self.notes.join("\n- "));
        }
        if let Some((name, args)) = &self.doing {
            text += &format!("\nYou were interrupted in the middle of: {} {args}. It may have happened already. Look before you do it again.\n", describe(name, args));
        }
        if !self.log.is_empty() {
            text += &format!("\nWhat you did last:\n- {}\n\nGo on from here. Look at the screen first, because it may have changed.", self.log.iter().rev().take(12).rev().cloned().collect::<Vec<_>>().join("\n- "));
        }
        text
    }
}

/// Notices when the same thing is tried again and again.
#[derive(Default)]
pub struct Repeats(HashMap<u64, u32>);

#[derive(PartialEq, Debug)]
pub enum Again {
    Fine,
    /// Say that it is going in circles.
    Warn,
    Stop,
}

impl Repeats {
    pub fn saw(&mut self, name: &str, args: &Value, result: &str) -> Again {
        use std::hash::{Hash, Hasher};
        let mut h = std::hash::DefaultHasher::new();
        // Scrolling or pressing "next" the same way is normal while its result changes, so that counts too.
        (name, args.to_string(), result.chars().take(400).collect::<String>()).hash(&mut h);
        let n = self.0.entry(h.finish()).or_insert(0);
        *n += 1;
        let (warn, stop) = if result.starts_with("Not ") { (3, 6) } else { (6, 14) };
        if *n >= stop { Again::Stop } else if *n >= warn { Again::Warn } else { Again::Fine }
    }
}

fn own_actions() -> Vec<Value> {
    let f = |name: &str, about: &str, fields: Value, need: &[&str]| json!({ "name": name, "description": about, "parameters": { "type": "object", "properties": fields, "required": need } });
    vec![
        f("plan_steps", "Write down or change the plan. Steps already done keep their mark when their words stay the same.", json!({ "steps": { "type": "array", "items": { "type": "string" } } }), &["steps"]),
        f("step_done", "Mark a step as done after checking it.", json!({ "number": { "type": "integer" }, "seen": { "type": "string", "description": "What you saw that proves it" } }), &["number", "seen"]),
        f("keep_note", "Keep something you will need later, word for word.", json!({ "note": { "type": "string" } }), &["note"]),
        f("wait", "Wait for something slow, such as a page or an upload.", json!({ "seconds": { "type": "integer" } }), &["seconds"]),
        f("job_finished", "End the job.", json!({ "summary": { "type": "string" }, "not_done": { "type": "string", "description": "What is missing and why, or empty" } }), &["summary"]),
    ]
}

/// Actions that need the owner's screen, mouse or keyboard.
fn hands_on(name: &str) -> bool {
    matches!(name, "press_button" | "type_text" | "press_key" | "use_mouse" | "select_text" | "open_app" | "open_site" | "search_web" | "arrange_window" | "look_at_screen" | "point_at" | "open_folder" | "open_latest" | "open_project")
}

/// Keeps out of the owner's way: waits until they have let go of the mouse and keyboard, then works in the job's own
/// window, and gives the owner theirs back.
struct Place {
    window: Option<isize>,
}

impl Place {
    fn enter(&self, cx: &Context, state: &State) -> Result<Option<Window>, Fail> {
        const LET_GO: Duration = Duration::from_millis(1300);
        let began = Instant::now();
        let mut said = false;
        while input::owner_active().is_some_and(|idle| idle < LET_GO) {
            cx.token.check()?;
            cx.token.hold()?;
            if !said && began.elapsed() > Duration::from_secs(2) {
                (cx.progress)("waiting until you let go of the mouse and keyboard".into());
                said = true;
            }
            sleep(Duration::from_millis(120));
        }
        cx.token.spare(began.elapsed());
        if said {
            (cx.progress)(state.now.clone());
        }
        let front = desktop::active();
        let Some(own) = self.window.and_then(|h| desktop::windows().into_iter().find(|w| w.handle == h)) else { return Ok(None) };
        if front.as_ref().is_some_and(|f| f.handle == own.handle) {
            return Ok(None);
        }
        desktop::focus(&own);
        Ok(front)
    }

    fn leave(&mut self, was: Option<Window>, opened: bool) {
        if let Some(now) = desktop::active() {
            if opened || self.window.is_none() || was.as_ref().is_none_or(|w| w.handle != now.handle) {
                self.window = Some(now.handle);
            }
        }
        // Only when the owner was somewhere else, and not when the job has just opened something they may want to see.
        if let Some(theirs) = was.filter(|w| Some(w.handle) != self.window) {
            desktop::focus(&theirs);
        }
    }
}

pub fn run(args: &Value, cx: &Context) -> Result<Output, Fail> {
    let key = cx.key.as_ref().ok_or_else(|| Fail::Error("Long jobs need Google, and it isn't switched on.".into(), "Add your Google key in Settings, AI. Single steps work without it.".into()))?;
    let mut s = State::read(args.get("from")).unwrap_or_else(|| State { goal: args["goal"].as_str().unwrap_or("").trim().to_string(), ..State::default() });
    if s.goal.is_empty() {
        return Err(Fail::Error("I don't know what the job is.".into(), "Say what should be finished at the end.".into()));
    }
    s.most = s.used + cx.config.job_steps;
    s.paused = false;
    s.now = "making a plan".into();
    (cx.keep)(&json!(s));
    let rules = format!("{}\n\n{}", fill(include_str!("google_rules.txt"), &cx.config), fill(include_str!("job_rules.txt"), &cx.config));
    let actions: Vec<Value> = google_actions().into_iter().filter(|a| !matches!(a["name"].as_str(), Some("start_job" | "job_control" | "stop_everything" | "panel" | "guide_me"))).chain(own_actions()).collect();
    let mut place = Place { window: desktop::active().map(|w| w.handle) };
    let mut repeats = Repeats::default();
    // An action that was cut off counts as tried, so it isn't repeated before somebody has looked.
    let mut did = Ledger(s.doing.iter().map(|(name, args)| Did { what: Ledger::key(name, args), result: String::new(), status: Status::Unverified, effect: true }).collect());
    let mut trouble = 0usize;
    s.saw.clear();
    let mut turns = vec![json!({ "role": "user", "parts": [{ "text": s.told() }] })];
    let (mut troubles, mut nudged) = (0u32, false);
    let mut using: Option<&'static str> = None;
    loop {
        cx.token.check()?;
        pause(&mut s, cx)?;
        if s.used >= s.most {
            return stopped(&s, &format!("I used all {} actions this job was allowed.", cx.config.job_steps));
        }
        // Old screens are long and no longer true. The state says what matters.
        if turns.len() > 44 {
            let from = (turns.len() - 16..turns.len()).find(|i| turns[*i]["role"] == "model").unwrap_or(turns.len());
            turns = std::iter::once(json!({ "role": "user", "parts": [{ "text": s.told() }] })).chain(turns.split_off(from)).collect();
        }
        // Stays with one model for as long as it answers, because another can't read its notes to itself.
        let awake = cx.desk.cloud.awake();
        let Some(model) = using.filter(|m| awake.contains(m)).or(awake.first().copied()) else {
            let wait = cx.desk.cloud.wakes_in();
            if wait > Duration::from_secs(5 * 60) {
                return stopped(&s, "Google's free allowance is used up for now.");
            }
            (cx.progress)("waiting for Google, which is busy".into());
            rest(wait + Duration::from_millis(50), cx.token)?;
            continue;
        };
        if using.is_some_and(|m| m != model) {
            turns = vec![json!({ "role": "user", "parts": [{ "text": s.told() }] })];
        }
        using = Some(model);
        let body = json!({
            "systemInstruction": { "parts": [{ "text": rules }] }, "contents": turns, "tools": [{ "functionDeclarations": actions }],
            "generationConfig": { "maxOutputTokens": 8192, "thinkingConfig": { "thinkingLevel": google::effort(if s.steps.is_empty() { "plan" } else { "" }, trouble) } },
        });
        let parts = match google::ask(key, model, &body, cx.token, &|_| ()) {
            Ok(parts) => { troubles = 0; parts }
            Err(Problem::Trouble(Trouble::Stop(fail))) => return Err(fail),
            Err(Problem::Resting(long, _)) => {
                cx.desk.cloud.rest(model, long);
                continue;
            }
            Err(Problem::Trouble(Trouble::Unavailable(why))) => {
                troubles += 1;
                if troubles > 5 {
                    return stopped(&s, &format!("I lost Google: {why}."));
                }
                let wait = Duration::from_millis(google::PATIENCE.load(std::sync::atomic::Ordering::Relaxed) * 2u64.pow(troubles - 1));
                (cx.progress)(format!("{why}, trying again"));
                rest(wait, cx.token)?;
                continue;
            }
        };
        // A correction makes what was just thought up out of date.
        if let Some(news) = cx.hands.news() {
            changed(&mut s, &news);
            (cx.keep)(&json!(s));
            turns.push(json!({ "role": "user", "parts": [{ "text": format!("[JARVIS] The owner changed the job: \"{news}\". What is done stays done. Call plan_steps with what is left now, and don't do what no longer applies.") }] }));
            continue;
        }
        let calls: Vec<Value> = parts.iter().filter_map(|p| p.get("functionCall").cloned()).collect();
        turns.push(json!({ "role": "model", "parts": parts }));
        if calls.is_empty() {
            if nudged {
                let text: String = turns.last().unwrap()["parts"].as_array().into_iter().flatten().filter(|p| p["thought"] != true).filter_map(|p| p["text"].as_str()).collect();
                return finish(&s, &text, "");
            }
            nudged = true;
            turns.push(json!({ "role": "user", "parts": [{ "text": "Nobody can answer you. Go on with the job, or call job_finished." }] }));
            continue;
        }
        let mut answers = vec![];
        for call in &calls {
            pause(&mut s, cx)?;
            let (name, args) = (call["name"].as_str().unwrap_or(""), &call["args"]);
            let mut result = match name {
                "plan_steps" => plan(&mut s, args),
                "step_done" => done(&mut s, args),
                "keep_note" => {
                    let note: String = args["note"].as_str().unwrap_or("").trim().chars().take(2000).collect();
                    if note.is_empty() || crate::intent::looks_secret(&note) { "Not done. That can't be kept.".into() } else {
                        if s.notes.len() >= 60 { s.notes.remove(0); }
                        s.notes.push(note);
                        "Done. Kept.".to_string()
                    }
                }
                "wait" => { rest(Duration::from_secs(args["seconds"].as_u64().unwrap_or(2).clamp(1, 60)), cx.token)?; "Done. Waited.".to_string() }
                "job_finished" => {
                    let left = s.open();
                    let missing = args["not_done"].as_str().unwrap_or("").trim();
                    if !left.is_empty() && missing.is_empty() && !nudged {
                        nudged = true;
                        format!("Not done. These steps are not marked as done: {left:?}. Finish them, mark them, or say in not_done why they are missing.")
                    } else {
                        return finish(&s, args["summary"].as_str().unwrap_or(""), missing);
                    }
                }
                _ => match did.refuse(name, args) {
                    Some(why) => why,
                    None => {
                        s.used += 1;
                        s.now = describe(name, args);
                        s.doing = Some((name.to_string(), args.clone()));
                        (cx.keep)(&json!(s));
                        let (result, status, effect) = act(name, args, &mut place, &s, cx)?;
                        s.doing = None;
                        match status {
                            Status::Completed => { trouble = 0; s.saw = format!("{}: {}", describe(name, args), truth::plain(&result).chars().take(160).collect::<String>()); }
                            _ => { trouble += 1; if effect { s.saw.clear(); } }
                        }
                        did.0.push(Did { what: Ledger::key(name, args), result: result.clone(), status, effect });
                        result
                    }
                },
            };
            if !matches!(name, "plan_steps" | "step_done" | "keep_note" | "wait" | "job_finished") {
                s.log.push(format!("{}: {}", describe(name, args), result.chars().take(160).collect::<String>().replace('\n', " ")));
                if s.log.len() > 40 { s.log.remove(0); }
            }
            match repeats.saw(name, args, &result) {
                Again::Fine => {}
                Again::Warn => result += "\nYou have had this same result several times. Do something different.",
                Again::Stop => return stopped(&s, &format!("I was going in circles: {}.", describe(name, args))),
            }
            (cx.keep)(&json!(s));
            let mut answer = json!({ "name": name, "response": { "result": result } });
            if let Some(id) = call.get("id") {
                answer["id"] = id.clone();
            }
            answers.push(json!({ "functionResponse": answer }));
        }
        turns.push(json!({ "role": "user", "parts": answers }));
    }
}

/// Does one action, with a second try for things that only needed a moment.
fn act(name: &str, args: &Value, place: &mut Place, s: &State, cx: &Context) -> Result<(String, Status, bool), Fail> {
    let mut tries = 0;
    loop {
        let was = if hands_on(name) { place.enter(cx, s)? } else { None };
        let (result, status, effect) = match cx.hands.act(name, args) {
            Ok(id) => {
                let result = google::wait(cx.hands, id, cx.token)?.0;
                let (status, effect) = cx.hands.ended(id);
                (result, status, effect)
            }
            Err(why) => (format!("Not done. {why}"), Status::Failed, false),
        };
        if hands_on(name) {
            place.leave(was, matches!(name, "open_app" | "open_site" | "search_web" | "open_folder" | "open_latest" | "open_project"));
        }
        // Pages and windows are often just late. "Not done" means nothing was sent, so trying again can't do it twice.
        let late = ["can't find", "couldn't bring", "no window", "No text field", "took too long", "reach"].iter().any(|w| result.contains(w));
        if result.starts_with("Not done") && late && tries < 1 {
            tries += 1;
            rest(Duration::from_millis(1500), cx.token)?;
            continue;
        }
        return Ok((result, status, effect));
    }
}

fn plan(s: &mut State, args: &Value) -> String {
    let new: Vec<String> = args["steps"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|t| t.trim().chars().take(160).collect()).filter(|t: &String| !t.is_empty()).take(20).collect();
    if new.is_empty() {
        return "Not done. A plan needs steps.".into();
    }
    let old = std::mem::take(&mut s.steps);
    s.steps = new.into_iter().map(|text| match old.iter().find(|o| o.text.eq_ignore_ascii_case(&text)) { Some(o) => Step { text, ..o.clone() }, None => Step { text, ..Step::default() } }).collect();
    format!("Done. {} steps.", s.steps.len())
}

fn done(s: &mut State, args: &Value) -> String {
    let seen: String = args["seen"].as_str().unwrap_or("").trim().chars().take(300).collect();
    let n = args["number"].as_u64().unwrap_or(0) as usize;
    match s.steps.get_mut(n.wrapping_sub(1)) {
        None => format!("Not done. There is no step {n}."),
        Some(_) if seen.is_empty() => "Not done. Say what you saw that proves it.".into(),
        // The AI's word alone isn't proof. Something must have been confirmed or looked at, with nothing uncertain after it.
        Some(_) if s.saw.is_empty() => "Not done. Nothing you did or looked at shows that yet. Look at it first, then mark the step.".into(),
        Some(step) => {
            step.seen = seen;
            step.by = s.saw.clone();
            let left = s.open().len();
            format!("Done. {left} left.")
        }
    }
}

/// Writes a correction into the job, so that it also holds after a restart.
fn changed(s: &mut State, news: &str) {
    s.notes.push(format!("The owner changed the job: {news}"));
    s.now = "changing the plan".into();
}

/// What an action is, in words for the owner.
fn describe(name: &str, args: &Value) -> String {
    let a = |k: &str| args[k].as_str().unwrap_or("").chars().take(60).collect::<String>();
    match name {
        "press_button" => format!("pressing {}", a("name")),
        "type_text" => format!("typing \"{}\"", a("text")),
        "press_key" => format!("pressing {}", a("key")),
        "use_mouse" => format!("{} {}", a("action"), a("what")),
        "look_at_screen" => "looking at the screen".into(),
        "open_app" => format!("opening {}", a("app")),
        "open_site" => format!("opening {}", a("site")),
        "search_web" => format!("searching for {}", a("query")),
        "look_up" => format!("looking up {}", a("question")),
        "read_page" => format!("reading {}", a("url")),
        "add_task" => format!("adding \"{}\" to the list", a("task")),
        "find_files" => format!("looking for files called {}", a("name")),
        "select_text" => format!("selecting \"{}\"", a("text")),
        "arrange_window" => format!("{} {}", a("how"), a("app")),
        other => other.replace('_', " "),
    }
}

/// Waits while the owner has paused the job.
fn pause(s: &mut State, cx: &Context) -> Result<(), Fail> {
    if cx.token.paused() {
        s.paused = true;
        (cx.keep)(&json!(s));
        let held = cx.token.hold();
        s.paused = false;
        (cx.keep)(&json!(s));
        held?;
    }
    Ok(())
}

fn rest(long: Duration, token: &Token) -> Result<(), Fail> {
    let until = Instant::now() + long;
    while Instant::now() < until {
        token.check()?;
        sleep(Duration::from_millis(50));
    }
    Ok(())
}

/// Ends a job that couldn't be completed. What was reached stays in its state, so it can be picked up again.
fn stopped(s: &State, why: &str) -> Result<Output, Fail> {
    let (all, left) = (s.steps.len(), s.open().len());
    if all > left {
        return finish(s, "", why);
    }
    Err(Fail::Error(format!("{why} {} of {all} steps are done.", all - left), "Say \"continue the job\" to go on from there.".into()))
}

fn finish(s: &State, summary: &str, missing: &str) -> Result<Output, Fail> {
    let left = s.open();
    let whole = !s.steps.is_empty() && left.is_empty() && missing.is_empty();
    let mut text = summary.trim().to_string();
    if !whole {
        // Honest by counting, whatever the summary claims.
        let count = if s.steps.is_empty() { "The job ended without a plan, so I can't tell what was done.".to_string() } else { format!("{} of {} steps are done.", s.steps.len() - left.len(), s.steps.len()) };
        text = if text.is_empty() || truth::claims_success(text.split("\n\n").next().unwrap_or("")) { count } else { format!("{count} {text}") };
        let names: Vec<String> = left.iter().map(|n| format!("- {}", s.steps[n - 1].text)).collect();
        if !names.is_empty() { text += &format!("\n\n**Not confirmed as done:**\n{}", names.join("\n")); }
        if !missing.is_empty() { text += &format!("\n\n**Missing:** {missing}"); }
        if !left.is_empty() { text += "\n\nSay \"continue the job\" to go on from there."; }
    } else if text.is_empty() {
        text = "The job is finished.".into();
    }
    let proof: Vec<String> = s.steps.iter().filter(|p| !p.seen.is_empty()).map(|p| format!("- {}: {}", p.text, p.seen)).collect();
    if !proof.is_empty() { text += &format!("\n\n**Checked:**\n{}", proof.join("\n")); }
    let mut data = json!(s);
    data["by"] = json!("google");
    data["now"] = json!("");
    data["missing"] = json!(missing);
    Ok(Output::new(text, data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_can_change_without_losing_what_is_done() {
        let mut s = State { goal: "x".into(), saw: "looking at the screen: five lines".into(), ..State::default() };
        assert!(plan(&mut s, &json!({ "steps": ["Read the list", "Add the cards"] })).starts_with("Done"));
        assert!(done(&mut s, &json!({ "number": 1, "seen": "" })).starts_with("Not done"));
        assert!(done(&mut s, &json!({ "number": 9, "seen": "x" })).starts_with("Not done"));
        assert_eq!(done(&mut s, &json!({ "number": 1, "seen": "five lines" })), "Done. 1 left.");
        assert_eq!(s.steps[0].by, "looking at the screen: five lines");
        s.saw.clear();
        assert!(done(&mut s, &json!({ "number": 2, "seen": "surely" })).starts_with("Not done. Nothing"), "words alone prove nothing");
        plan(&mut s, &json!({ "steps": ["read the list", "Add card one", "Add card two"] }));
        assert_eq!(s.open(), [2, 3]);
        assert!(s.told().contains("[done: five lines]"));
        let again = State::read(Some(&json!(s))).unwrap();
        assert_eq!(again.steps, s.steps);
        assert!(State::read(Some(&json!({ "count": 3 }))).is_none(), "other tasks' data is not a job");
    }

    #[test]
    fn going_in_circles_is_noticed() {
        let mut r = Repeats::default();
        let a = json!({ "name": "Save" });
        let failing: Vec<Again> = (0..6).map(|_| r.saw("press_button", &a, "Not done. gone")).collect();
        assert_eq!(failing, [Again::Fine, Again::Fine, Again::Warn, Again::Warn, Again::Warn, Again::Stop]);
        // The same press with a new result each time is progress.
        assert!((0..40).all(|i| r.saw("press_key", &json!({ "key": "down" }), &format!("Done. Row {i}")) == Again::Fine));
    }

    #[test]
    fn a_summary_never_hides_what_is_missing() {
        let s = State { goal: "x".into(), steps: vec![Step { text: "One".into(), seen: "saw it".into(), by: "x".into() }, Step { text: "Two".into(), ..Step::default() }], ..State::default() };
        let out = finish(&s, "All done!", "").ok().unwrap();
        assert!(out.text.starts_with("1 of 2 steps are done.") && !out.text.contains("All done!"), "{}", out.text);
        assert!(out.text.contains("Not confirmed as done") && out.text.contains("- Two") && out.text.contains("- One: saw it"));
    }
}
