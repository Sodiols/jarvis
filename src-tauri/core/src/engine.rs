//! The execution gateway. Every action, from every surface, goes through `submit`.
use crate::{
    ai::{self, Brain},
    config::Config,
    desktop, google, input, intent, job, knowledge,
    live::{self, Input, Output},
    record,
    resources::{Monitor, Snapshot},
    screen, secrets,
    session::{self, Heard, Session},
    steer::Decision,
    store::{now_ms, Change, GoogleUse, Memory, Status, Store, Task, Todo},
    tools::{self, Context, Desk, Fail, Hands, Proof, Risk, Token},
    truth, wake, web,
};
use serde_json::json;
use std::{
    collections::HashMap,
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex, MutexGuard, Weak},
    thread,
    time::Duration,
};

const MAX_RUNNING: usize = 6;
const MAX_REQUEST: usize = 2000;
const HELP: &str = "Try: open Chrome, search Google for something, what is on my screen, find files named invoice, remind me at 6 pm to upload, my tasks, my projects, brief me, or remember that...";

/// How often due reminders are looked for. Polling, because a long sleep is wrong after the laptop wakes up.
const REMINDER_CHECK: Duration = Duration::from_secs(5);

pub enum Event<'a> {
    Task(&'a Task),
    Due(&'a Todo),
    /// Something for JARVIS's own panel: hide, close, keep, bigger, smaller, copy, or quiet.
    Panel(&'a str),
    /// The running recording, or None when it has ended.
    Recording(Option<record::State>),
}

/// How a task's work ended.
enum Done {
    Finished(Status, Change),
    /// An action the AI proposed, and whether it was unsure.
    Wants(intent::Intent, bool),
}

type Listener = Box<dyn Fn(Event) + Send + Sync>;

pub struct Engine {
    store: Store,
    config: Mutex<Config>,
    config_path: PathBuf,
    pub config_warning: Option<String>,
    monitor: Monitor,
    brain: Brain,
    ear: wake::Ear,
    desk: Desk,
    /// The way into the live conversation, while there is one.
    conversation: Mutex<Option<mpsc::Sender<Input>>>,
    running: Mutex<HashMap<i64, Arc<Token>>>,
    listener: Listener,
    /// Held while the owner's folders are being read.
    reading: Mutex<()>,
    /// The window each request to an AI is about, from the moment it was accepted until its work begins.
    pins: Mutex<HashMap<i64, Pin>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Engine {
    pub fn open(folder: &Path, listener: Listener) -> Result<Arc<Engine>, String> {
        std::fs::create_dir_all(folder)
            .map_err(|e| format!("JARVIS cannot use its data folder {}: {e}", folder.display()))?;
        let config_path = folder.join("config.json");
        let (config, config_warning) = Config::load(&config_path);
        input::SPEED.store(config.pointer_speed, std::sync::atomic::Ordering::Relaxed);
        let store = Store::open(&folder.join("jarvis.db"))?;
        store.recover()?;
        let engine = Arc::new(Engine {
            store,
            config: Mutex::new(config),
            config_path,
            config_warning,
            monitor: Monitor::new()?,
            brain: Brain::new(ai::default_folder().to_path_buf()),
            ear: wake::Ear::new(ai::default_folder().to_path_buf()),
            desk: Desk::default(),
            conversation: Mutex::default(),
            running: Mutex::default(),
            listener,
            reading: Mutex::default(),
            pins: Mutex::default(),
        });
        let weak = Arc::downgrade(&engine);
        thread::spawn(move || announce_reminders(weak));
        // Later, so that starting stays quick.
        let weak = Arc::downgrade(&engine);
        thread::spawn(move || loop {
            thread::sleep(Duration::from_secs(30));
            let Some(engine) = weak.upgrade() else { return };
            if engine.config().ai_enabled {
                engine.brain.prepare();
            }
            let _ = engine.read_knowledge();
            drop(engine);
            thread::sleep(Duration::from_secs(20 * 60));
        });
        // Reading the Start menu takes a moment, so do it before the first request needs it.
        let apps = engine.desk.apps.clone();
        thread::spawn(move || apps.all().len());
        Ok(engine)
    }

    /// Hands the pages he would open to somebody else, so that a test never touches the owner's browser.
    pub fn send_pages_to(&self, pages: Option<tools::Pages>) {
        *lock(&self.desk.pages) = pages;
    }

    fn tell(&self, task: &Task) {
        (self.listener)(Event::Task(task));
    }

    pub fn submit(self: &Arc<Self>, request: &str) -> Result<Task, String> {
        self.submit_as(request, "owner")
    }

    fn submit_as(self: &Arc<Self>, request: &str, origin: &'static str) -> Result<Task, String> {
        let request = request.trim();
        if request.is_empty() {
            return Err("Type a request first.".into());
        }
        if request.chars().count() > MAX_REQUEST {
            return Err(format!("That is too long. Keep it under {MAX_REQUEST} characters."));
        }
        // "Allowed" is the button being pressed. Only the owner's own words count, never a step or an AI's.
        if origin == "owner" {
            if let Some((question, yes)) = self.question()?.zip(intent::answer(request)) {
                return self.decide(question, yes);
            }
        }
        let config = self.config();
        if config.automation_paused {
            return Err("JARVIS is paused. Resume it to continue.".into());
        }
        // Checked before anything is written, so a pasted key never reaches the database.
        if intent::looks_secret(request) {
            return Err("That looks like it contains a password or key, so I did not store or run it.".into());
        }
        if origin == "owner" {
            if let Some(task) = self.follow(request, origin)? {
                return Ok(task);
            }
        }
        let plan = self.understand(request, &config);
        if plan.is_none() && intent::parse(request, &config.now()).is_some_and(|p| intent::swallows(p.tool, request)) {
            let task = self.store.add_task(request, None, Status::Running, origin)?;
            return self.finish(&task, Status::Blocked, Change {
                error: Some("I understood the beginning of that but not all of it, so I did nothing.".into()),
                recovery: Some("Ask for one part at a time, or switch an AI on in Settings.".into()),
                ..Change::default()
            });
        }
        let Some(plan) = plan else {
            let task = self.store.add_task(request, None, Status::Running, origin)?;
            return self.finish(&task, Status::Blocked, Change {
                error: Some("I can't do that yet. I only understand a fixed set of requests while no AI is connected.".into()),
                recovery: Some(HELP.into()),
                ..Change::default()
            });
        };
        self.begin(request, &plan, origin, false)
    }

    /// Fixed phrases first, because they are instant and work offline. Whatever they don't clearly cover goes to an AI.
    fn understand(&self, request: &str, config: &Config) -> Option<intent::Intent> {
        let folder = self.config_path.parent().unwrap_or(Path::new(""));
        let local = config.ai_enabled && self.brain.can_think();
        // A chosen catalog provider handles the request itself and says clearly when it cannot answer. No other
        // provider quietly takes over. With automatic routing, any ready provider is enough.
        let ready = crate::provider_think::ready(config, folder, self.google_ready(config), local);
        let chat = || ready.then(|| intent::Intent { tool: "chat", args: json!({}) });
        // A command that would swallow the rest of the sentence, such as a search with a wish behind it, isn't understood.
        let known = |text: &str| intent::parse(text, &config.now()).filter(|p| !intent::swallows(p.tool, text) && p.tool != "repeat.previous").map(|p| tools::settle(p, &self.desk, config)).filter(|p| tools::sure(p, &self.desk));
        // "Make it like the previous one": reuse the most recent finished action of the same kind.
        if crate::memory::refers_to_previous(request) {
            let tasks = self.store.tasks(200).unwrap_or_default();
            if let Some(prev) = crate::memory::previous_task(&tasks, &["video.find", "web.search", "web.open", "input.set", "path.open", "path.latest"]) {
                if let Some(tool) = prev.tool.as_deref().and_then(tools::find) {
                    return Some(intent::Intent { tool: tool.name, args: prev.args.clone() });
                }
            }
        }
        if let Some((steps, explain)) = self.steps(request, &known) {
            // Google reads and explains better than a list of fixed steps can.
            if explain && self.google_ready(config) {
                return chat();
            }
            return Some(intent::Intent { tool: "steps", args: json!({ "steps": steps }) });
        }
        known(request).or_else(chat).or_else(|| intent::parse(request, &config.now()).filter(|p| p.args["maybe"] != true && !intent::swallows(p.tool, request)))
    }

    /// Words typed into JARVIS. While he is talking with the owner they belong to that conversation, unless they are about
    /// the work at hand or a fixed command, which are carried out right here either way. None when they went there.
    pub fn typed(self: &Arc<Self>, request: &str) -> Result<Option<Task>, String> {
        let talking = lock(&self.conversation).is_some();
        let config = self.config();
        let theirs = talking && !config.automation_paused && self.question()?.is_none() && self.session().read(request).is_none() && !session::corrects(request)
            && self.understand(request.trim(), &config).is_none_or(|p| p.tool == "chat");
        if theirs && self.live_text(request)? {
            return Ok(None);
        }
        self.submit(request).map(Some)
    }

    /// The Stop button: ends the work at hand and his words, and nothing else. The conversation and a recording go on.
    pub fn stop_now(&self) -> bool {
        self.stop_current().is_some()
    }

    /// Gets to know the window in use while the owner is still asking, because browsers need a moment before they describe
    /// their page. Only looks.
    fn look_ahead(&self) {
        thread::spawn(|| desktop::active().filter(|w| input::off_limits(w).is_none()).map(|w| screen::controls(&w).map_or(0, |c| c.len())));
    }

    pub fn see_through(&self, eyes: Option<tools::Eyes>) {
        *lock(&self.desk.eyes) = eyes;
    }

    /// Shows Google the window in use while they talk, for as long as the owner's setting says so. The window is watched here
    /// many times a second; a change is shown at once, or as soon as Google takes the next picture.
    fn share_view(self: &Arc<Self>) {
        /// The most Google accepts.
        const APART: Duration = Duration::from_secs(1);
        /// For how long after an action he watches where he worked.
        const AT_WORK: Duration = Duration::from_secs(4);
        let engine = self.clone();
        thread::spawn(move || {
            let (mut on, mut view, mut sent, mut told) = (false, screen::View::default(), std::time::Instant::now() - APART, String::new());
            while lock(&engine.conversation).is_some() {
                let wanted = { let c = engine.config(); c.screen_live && c.cloud_processing_enabled && !c.automation_paused };
                if wanted != on {
                    on = wanted;
                    (view, told) = (screen::View::default(), String::new());
                    (engine.listener)(Event::Panel(if on { "sight:on" } else { "sight:off" }));
                }
                if on {
                    let send = |what: Input| if let Some(way_in) = lock(&engine.conversation).as_ref() { let _ = way_in.send(what); };
                    let work = lock(&engine.desk.at_work).filter(|(_, at)| at.elapsed() < AT_WORK).map(|(w, _)| w);
                    let window = work.and_then(|h| desktop::windows().into_iter().find(|w| w.handle == h)).or_else(desktop::active);
                    let due = sent.elapsed() >= APART;
                    let picture = match lock(&engine.desk.eyes).as_mut() {
                        Some(eyes) => due.then(eyes).flatten(),
                        None => window.as_ref().and_then(|w| match view.look(w) { Ok(true) if due => match view.show() { Ok(screen::Glimpse::New(jpeg)) => Some(jpeg), _ => None }, _ => None }),
                    };
                    // Words aren't limited like pictures, so where they are is known before it is seen.
                    if let Some(w) = window.filter(|_| lock(&engine.desk.eyes).is_none()).filter(|w| input::off_limits(w).is_none() && !intent::looks_secret(&w.title)) {
                        let dialog = desktop::in_the_way(w.handle).map_or(String::new(), |d| format!(" A dialog is open there: \"{}\".", d.title));
                        let place = format!("{} \"{}\".{dialog}", screen::program_name(&w), w.title.chars().take(120).collect::<String>());
                        if place != told {
                            if work.is_none() || !dialog.is_empty() { send(Input::Context(format!("[JARVIS] In front of the owner now: {place}"))); }
                            told = place;
                        }
                    }
                    // Asked again, because taking the picture took a moment and the owner may have switched it off meanwhile.
                    if let Some(jpeg) = picture.filter(|_| engine.config().screen_live) {
                        send(Input::Frame(jpeg));
                        sent = std::time::Instant::now();
                    }
                }
                thread::sleep(if on { view.pause() } else { Duration::from_millis(120) });
            }
            if on {
                (engine.listener)(Event::Panel("sight:off"));
            }
        });
    }

    fn session(&self) -> MutexGuard<'_, Session> {
        lock(&self.desk.session)
    }

    /// Takes words that are about the work at hand: a change, a correction, a stop. The same for typing and talking. None
    /// when they are about something else, which then leaves the work alone.
    fn follow(self: &Arc<Self>, request: &str, origin: &'static str) -> Result<Option<Task>, String> {
        let heard = {
            let mut session = self.session();
            // A command of its own isn't the answer to "which one?".
            if session.asked.is_some() && intent::parse(request, &self.config().now()).is_some() {
                session.asked = None;
            }
            session.read(request)
        };
        match heard {
            Some(Heard::Set(mut args, correct)) => {
                args["correct"] = json!(correct);
                if correct {
                    // Correction history: what the owner changed their mind about, shared with every provider.
                    let _ = self.store.add_turn(request, "The owner corrected the previous instruction.", "owner", "correction");
                }
                self.begin(request, &intent::Intent { tool: "input.set", args }, origin, false).map(Some)
            }
            Some(Heard::Find(mut args, correct)) => {
                args["correct"] = json!(correct);
                if correct {
                    let _ = self.store.add_turn(request, "The owner corrected the video choice.", "owner", "correction");
                }
                self.begin(request, &intent::Intent { tool: "video.find", args }, origin, false).map(Some)
            }
            Some(Heard::Stop) => self.stop_current().map(|what| self.note_down(request, "stop", &what, origin)).transpose(),
            Some(Heard::Scratch) => self.scratch_current(request, origin).map(Some),
            Some(Heard::DropPrevious) => self.drop_goal(request, "previous", origin).map(Some),
            Some(Heard::DropOriginal) => self.drop_goal(request, "original", origin).map(Some),
            Some(Heard::Replace(goal)) => self.replace_goal(&goal, request, origin).map(Some),
            Some(Heard::Pause) => self.hold_current(true).map(|what| self.note_down(request, "pause", &what, origin)).transpose(),
            Some(Heard::Resume) => {
                if let Some(what) = self.hold_current(false) {
                    return self.note_down(request, "resume", &what, origin).map(Some);
                }
                // What was left when the owner took over, with exact values, so nothing is counted twice.
                let left = self.session().left.clone();
                left.map(|mut args| { args["correct"] = json!(true); self.begin(request, &intent::Intent { tool: "input.set", args }, origin, false) }).transpose()
            }
            // Something an AI is planning right now. It hears about the change before its next step.
            None if session::corrects(request) => {
                let _ = self.store.add_turn(request, "The owner corrected the request while it was being planned.", "owner", "correction");
                let planning = self.store.tasks(30)?.into_iter().find(|t| !t.status.finished() && t.tool.as_deref() == Some("chat") && t.origin == "owner");
                planning.map(|t| {
                    self.session().news.push((t.id, request.to_string()));
                    self.note_down(request, "change", &format!("Changing it: {request}"), origin)
                }).transpose()
            }
            None => Ok(None),
        }
    }

    /// "Scratch that": stops the active task, drops it from the stack, and resumes the task before it when there is
    /// one. Returns the resumed task, or a note when nothing was left to resume.
    fn scratch_current(self: &Arc<Self>, request: &str, origin: &'static str) -> Result<Task, String> {
        let (old, resumed) = self.session().scratch();
        let running = lock(&self.running);
        for id in &old {
            if let Some(token) = running.get(id) {
                token.cancel();
            }
        }
        drop(running);
        for id in self.store.tasks_with(Status::AwaitingApproval).unwrap_or_default() {
            let _ = self.cancel(id);
        }
        self.desk.marks.clear();
        (self.listener)(Event::Panel("hush"));
        match resumed {
            Some(goal) => {
                let config = self.config();
                match self.understand(&goal, &config) {
                    Some(plan) => self.begin(&goal, &plan, origin, false),
                    None => self.note_down(request, "scratch", &format!("Scratched that. I couldn't resume \"{goal}\" on its own."), origin),
                }
            }
            None => self.note_down(request, "scratch", "Scratched that. Nothing else was waiting.", origin),
        }
    }

    /// Drops a paused task from the stack without touching the active one.
    fn drop_goal(&self, request: &str, which: &str, origin: &'static str) -> Result<Task, String> {
        let removed = self.session().drop_goal(which);
        let said = match removed {
            Some(goal) => format!("Dropped the {which} task: {goal}"),
            None => format!("There was no paused {which} task to drop."),
        };
        self.note_down(request, which, &said, origin)
    }

    /// A correction or new sentence that replaces the active task, such as "Scratch that, open Paint".
    fn replace_goal(self: &Arc<Self>, goal: &str, request: &str, origin: &'static str) -> Result<Task, String> {
        let current = self.current();
        let old = self.session().stop();
        let running = lock(&self.running);
        for id in current.iter().chain(old.iter()) {
            if let Some(token) = running.get(id) {
                token.replace("Replaced by what you said after it.");
            }
        }
        drop(running);
        for id in self.store.tasks_with(Status::AwaitingApproval).unwrap_or_default() {
            let _ = self.cancel(id);
        }
        self.desk.marks.clear();
        // The replaced goal was the active one; keep the paused tasks below it and put the new goal in its place.
        {
            let mut s = self.session();
            if s.agenda.is_empty() {
                s.agenda.interrupt(goal);
            } else {
                s.agenda.replace(goal);
            }
        }
        let config = self.config();
        match self.understand(goal, &config) {
            Some(plan) => self.begin(goal, &plan, origin, false),
            None => self.note_down(request, "replace", &format!("Replaced it with: {goal}"), origin),
        }
    }

    /// Writes down something that was done at once, so that it shows in the history like everything else.
    fn note_down(&self, request: &str, what: &str, said: &str, origin: &str) -> Result<Task, String> {
        let task = self.store.add_task(request, Some(("work.control", &json!({ "do": what }), Risk::ReadOnly.text())), Status::Running, origin)?;
        self.finish(&task, Status::Completed, Change { result: Some(said.into()), evidence: Some("Nothing more is sent for it.".into()), ..Change::default() })
    }

    /// What the owner means by "that" when they say stop or wait: the change at hand, or else whatever they asked for last
    /// that is still going on. Recordings and the live conversation have words of their own.
    fn current(&self) -> Vec<i64> {
        let running = lock(&self.running);
        let ours: Vec<i64> = self.session().tasks.iter().copied().filter(|id| running.contains_key(id)).collect();
        if !ours.is_empty() {
            return ours;
        }
        let mut all: Vec<i64> = running.keys().copied().collect();
        drop(running);
        all.sort_unstable();
        // A step belongs to a longer request, and that one is what has to stop.
        all.into_iter().rev().find(|id| self.store.task(*id).is_ok_and(|t| !matches!(t.origin.as_str(), "step" | "agent"))).into_iter().collect()
    }

    /// Stops the work at hand: its keys and clicks, its retries, its questions, and anything of it that is still to come.
    fn stop_current(&self) -> Option<String> {
        let current = self.current();
        let had = { let mut s = self.session(); let left = s.left.is_some() || s.asked.is_some(); s.stop(); left };
        for id in &current {
            if let Some(token) = lock(&self.running).get(id) { token.cancel(); }
        }
        let waiting: Vec<i64> = self.store.tasks_with(Status::AwaitingApproval).unwrap_or_default();
        for id in &waiting { let _ = self.cancel(*id); }
        self.desk.marks.clear();
        (self.listener)(Event::Panel("hush"));
        (had || !current.is_empty() || !waiting.is_empty()).then(|| "Stopped.".into())
    }

    /// Makes the work at hand wait, or go on.
    fn hold_current(&self, on: bool) -> Option<String> {
        let current = self.current();
        let running = lock(&self.running);
        let held: Vec<_> = current.iter().filter_map(|id| running.get(id)).filter(|t| t.paused() != on).collect();
        held.iter().for_each(|t| t.pause(on));
        (!held.is_empty()).then(|| if on { "Waiting. Say \"continue\" to go on.".into() } else { "Going on.".into() })
    }

    /// Splits "open Chrome and search for news" into requests that are each understood, or None when it isn't such a list.
    /// Also says whether one of them asks for an explanation of what an earlier one found.
    fn steps(&self, request: &str, known: &dyn Fn(&str) -> Option<intent::Intent>) -> Option<(Vec<String>, bool)> {
        // Only actions that show something. "Remember that I like tea and open windows" is one request, not two.
        const FIRST: [&str; 12] = ["input.press", "input.type", "input.key", "app.open", "app.window", "web.open", "web.search", "path.open", "path.latest", "project.open", "sound.volume", "system.status"];
        for (first, rest) in intent::cuts(request) {
            let Some(plan) = known(first).filter(|p| FIRST.contains(&p.tool)) else { continue };
            // "Type salt and pepper" is one thing to type. Only a key or a press can follow typing.
            let after = |rest: &str| plan.tool != "input.type" || known(intent::cuts(rest).first().map_or(rest, |(a, _)| a)).is_some_and(|p| p.tool == "input.key" || (p.tool == "input.press" && rest.to_lowercase().starts_with("click")));
            if !after(rest) {
                continue;
            }
            let mut steps = vec![first.to_string()];
            if let Some((more, explain)) = self.steps(rest, known) {
                steps.extend(more);
                return Some((steps, explain));
            }
            if intent::wants_explaining(rest) {
                // "Search for X and explain it": what is explained is what was searched for.
                let about = plan.args["query"].as_str().map(|q| format!("look up {q}"))?;
                steps.push(about);
                return Some((steps, true));
            }
            if known(rest).is_some() {
                steps.push(rest.to_string());
                return Some((steps, false));
            }
        }
        None
    }

    /// Whether Google may be used at all: switched on, with a key.
    fn google_ready(&self, config: &Config) -> bool {
        config.cloud_processing_enabled && self.has_google_key()
    }

    /// Records a plan as a task and runs it, or asks first. Typed, spoken and Google's requests all come through here.
    /// `ask` makes it wait for a yes even when its own rule wouldn't.
    fn begin(self: &Arc<Self>, request: &str, plan: &intent::Intent, origin: &'static str, ask: bool) -> Result<Task, String> {
        let config = self.config();
        if config.automation_paused {
            return Err("JARVIS is paused.".into());
        }
        let tool = tools::find(plan.tool).ok_or("That action does not exist.")?;
        // The window is the one in front when they asked. A moment later they may be somewhere else already.
        let mut pin = None;
        if matches!(plan.tool, "chat" | "job.run") {
            Pin::aim(&mut pin, request, &self.desk);
        }
        // Two jobs would fight over the mouse.
        if plan.tool == "job.run" && self.job().is_some() {
            return Err("A job is already running. Stop it first, or wait until it is finished.".into());
        }
        if plan.tool == "stop" {
            self.stop_work()?;
        }
        let mut plan = intent::Intent { tool: plan.tool, args: plan.args.clone() };
        let mut replaced = vec![];
        // A new substantial request from the owner becomes the active goal; the one before it waits on the stack.
        // Corrections replace the active goal in place, without stacking a ghost.
        let correcting = plan.args["correct"] == true || (plan.tool == "input.set" && plan.args["correct"] == true);
        if matches!(origin, "owner" | "live") && matches!(plan.tool, "chat" | "job.run" | "steps") && plan.args.get("from").is_none() {
            let mut s = self.session();
            if correcting {
                s.agenda.replace(request);
            } else if matches!(plan.tool, "chat" | "job.run") {
                s.agenda.interrupt(request);
            }
        }
        if matches!(plan.tool, "input.set" | "video.find") {
            let correct = plan.args["correct"] == true;
            let mut session = self.session();
            let (revision, old) = session.begin(request, correct);
            plan.args["revision"] = json!(revision);
            replaced = old;
            if plan.tool == "input.set" {
                // Then there is no "before" of the corrected request: it counts from what is there now.
                plan.args["unstarted"] = json!(correct && session.starting);
                session.starting = true;
                let names: Vec<String> = plan.args["set"].as_array().into_iter().flatten().filter_map(|c| c["control"].as_str()).map(String::from).collect();
                session.named = (!names.is_empty()).then(|| (names, std::time::Instant::now()));
            }
            if plan.tool == "video.find" {
                let mut wishes = plan.args.clone();
                if let Some(w) = wishes.as_object_mut() { w.retain(|k, _| !matches!(k.as_str(), "correct" | "revision")); }
                session.search = Some((wishes, std::time::Instant::now()));
            }
        }
        for id in replaced {
            if let Some(token) = lock(&self.running).get(&id) { token.replace("Replaced by what you said after it."); } else { let _ = self.cancel(id); }
        }
        let plan = &plan;
        let ask = ask || tools::needs_approval(config.autonomy_mode, tool);
        if !ask && lock(&self.running).len() >= MAX_RUNNING {
            return Err(format!("{MAX_RUNNING} tasks are already running. Wait for one to finish or cancel it."));
        }
        let status = if ask { Status::AwaitingApproval } else { Status::Running };
        let task = self.store.add_task(request, Some((plan.tool, &plan.args, tool.risk.text())), status, origin)?;
        if matches!(plan.tool, "input.set" | "video.find") {
            self.session().tasks.push(task.id);
        }
        if let Some(pin) = pin {
            lock(&self.pins).insert(task.id, pin);
        }
        self.tell(&task);
        if ask && origin == "agent" {
            self.note(&format!("A question is waiting on the owner's screen, and nothing goes on until they answer it: {}.", tool.description));
        }
        if !ask {
            self.start(task.clone());
        }
        Ok(task)
    }

    /// Tells a running conversation about something, for when nobody is speaking.
    fn note(&self, news: &str) {
        if let Some(way_in) = lock(&self.conversation).as_ref() {
            let _ = way_in.send(Input::Note(format!("[JARVIS] {news}")));
        }
    }

    /// The long job that is running now.
    fn job(&self) -> Option<Task> {
        self.store.last_job().ok().flatten().filter(|t| !t.status.finished())
    }

    /// Pauses, resumes, stops or describes the long job.
    pub fn control_job(self: &Arc<Self>, what: &str) -> Result<String, String> {
        let running = self.job();
        let token = running.as_ref().and_then(|t| lock(&self.running).get(&t.id).cloned());
        let stands = |t: &Task| {
            let s = job::State::read(t.data.as_ref())?;
            let done = s.steps.len() - s.open().len();
            Some(format!("{} of {} steps are done{}.", done, s.steps.len(), if s.now.is_empty() { String::new() } else { format!(", and I'm {}", s.now) }))
        };
        if let (Some(news), Some(t)) = (what.strip_prefix("change:"), &running) {
            self.session().news.push((t.id, news.trim().to_string()));
            return Ok("I'll change the plan before the next step.".into());
        }
        match (what, running, token) {
            ("pause", Some(_), Some(token)) => {
                token.pause(true);
                Ok("The job is paused. Say \"resume the job\" to go on.".into())
            }
            ("resume", Some(_), Some(token)) if token.paused() => {
                token.pause(false);
                Ok("Going on with the job.".into())
            }
            ("resume", Some(t), _) => Ok(format!("The job is already running. {}", stands(&t).unwrap_or_default())),
            ("stop", Some(t), _) => self.cancel(t.id).map(|_| "The job is stopped. What it had done stays as it is.".into()),
            ("status", Some(t), token) => Ok(format!("{}{}", if token.is_some_and(|t| t.paused()) { "The job is paused. " } else { "" }, stands(&t).unwrap_or("The job has just started.".into()))),
            ("resume" | "status", None, _) => {
                let last = self.store.last_job()?.ok_or("There is no job.")?;
                let state = job::State::read(last.data.as_ref());
                match state.filter(|s| last.status != Status::Completed && !s.goal.is_empty()) {
                    Some(s) if what == "resume" => {
                        let plan = intent::Intent { tool: "job.run", args: json!({ "goal": s.goal, "from": s }) };
                        self.begin(&last.request, &plan, "owner", false)?;
                        Ok("Picking the job up where it stopped.".into())
                    }
                    _ => Ok(format!("The last job {}. {}", match last.status { Status::Completed => "is finished", Status::Cancelled => "was stopped", Status::Partial => "is partly done", _ => "didn't get finished" }, last.error.clone().or_else(|| stands(&last)).unwrap_or_default())),
                }
            }
            _ => Err("No job is running.".into()),
        }
    }

    /// The owner's answer to a pending request. Only the window can call this, and it works once per task.
    pub fn decide(self: &Arc<Self>, id: i64, approved: bool) -> Result<Task, String> {
        if approved && self.config().automation_paused {
            return Err("JARVIS is paused. Resume it to continue.".into());
        }
        let (to, change) = if approved {
            (Status::Running, Change::default())
        } else {
            (Status::Cancelled, Change { error: Some("You said no.".into()), ..Change::default() })
        };
        let task = self
            .store
            .advance(id, Status::AwaitingApproval, to, change)?
            .ok_or("That request is no longer waiting for an answer.")?;
        self.tell(&task);
        if approved && task.origin != "owner" && task.tool.as_deref() == Some("knowledge.ask") {
            *lock(&self.desk.lent) = Some(std::time::Instant::now());
        }
        if approved && task.origin != "owner" && task.tool.as_deref().is_some_and(|t| t.starts_with("screen.")) {
            *lock(&self.desk.shown) = Some(std::time::Instant::now());
        }
        if approved {
            self.start(task.clone());
        }
        Ok(task)
    }

    /// The question the owner saw last and hasn't answered yet.
    fn question(&self) -> Result<Option<i64>, String> {
        Ok(self.store.tasks_with(Status::AwaitingApproval)?.into_iter().max())
    }

    pub fn cancel(&self, id: i64) -> Result<(), String> {
        if let Some(token) = lock(&self.running).get(&id) {
            token.cancel();
            return Ok(());
        }
        let change = Change { error: Some("Cancelled by you.".into()), ..Change::default() };
        match self.store.advance(id, Status::AwaitingApproval, Status::Cancelled, change)? {
            Some(task) => {
                self.tell(&task);
                Ok(())
            }
            None => Err("That task has already finished.".into()),
        }
    }

    /// Emergency stop: refuses new work, cancels running work and drops pending approvals.
    pub fn set_paused(&self, paused: bool) -> Result<Config, String> {
        let saved = {
            let mut config = lock(&self.config);
            config.automation_paused = paused;
            config.save(&self.config_path).map(|_| config.clone())
        };
        if paused {
            // Runs even if saving failed: stopping matters more than remembering that we stopped.
            let stopped = self.stop_work();
            self.desk.marks.clear();
            *lock(&self.desk.shown) = None;
            self.desk.recorder.stop();
            (self.listener)(Event::Panel("quiet"));
            (self.listener)(Event::Recording(None));
            stopped?;
        }
        saved
    }

    /// Cancels everything that is running or waiting for an answer, and ends a live conversation.
    fn stop_work(&self) -> Result<(), String> {
        self.session().stop();
        for token in lock(&self.running).values() {
            token.cancel();
        }
        self.hang_up();
        for id in self.store.tasks_with(Status::AwaitingApproval)? {
            let _ = self.cancel(id);
        }
        Ok(())
    }

    /// The emergency key: everything stops at once, without pausing JARVIS.
    pub fn halt(&self) {
        let _ = self.stop_work();
        self.desk.marks.clear();
        *lock(&self.desk.shown) = None;
        self.desk.recorder.stop();
        (self.listener)(Event::Panel("quiet"));
        (self.listener)(Event::Recording(None));
    }

    /// For leaving: ends running work and finishes a recording's file.
    pub fn wind_down(&self) {
        let _ = self.stop_work();
        self.desk.recorder.stop();
    }

    pub fn recording(&self) -> Option<record::State> {
        self.desk.recorder.state()
    }

    fn start(self: &Arc<Self>, task: Task) {
        let tool = task.tool.as_deref().and_then(tools::find);
        let seconds = if task.tool.as_deref() == Some("job.run") { u64::from(self.config().job_minutes) * 60 } else { tool.map_or(10, |t| t.timeout_seconds) };
        let token = Arc::new(Token::new(Duration::from_secs(seconds)));
        lock(&self.running).insert(task.id, token.clone());
        // A pause that landed between the check in `submit` and the line above must still win.
        if self.config().automation_paused {
            token.cancel();
        }
        let engine = self.clone();
        thread::spawn(move || {
            let done = catch_unwind(AssertUnwindSafe(|| engine.run(&task, &token)))
                .unwrap_or_else(|_| Err(Fail::Error("Something broke inside JARVIS.".into(), "Try again.".into())));
            let (status, change) = match done {
                Ok(Done::Finished(status, change)) => (status, change),
                // The conversation led to an action. It follows the same rules as if it had been typed.
                Ok(Done::Wants(plan, unsure)) => {
                    lock(&engine.running).remove(&task.id);
                    // A stop that arrived in this moment must still win.
                    if token.check().is_err() {
                        let _ = engine.finish(&task, Status::Cancelled, Change { error: Some("Cancelled by you.".into()), ..Change::default() });
                        return;
                    }
                    if let Err(e) = engine.act(task.id, plan, unsure) {
                        engine.tell(&Task { status: Status::Failed, error: Some(e), ..task });
                    }
                    return;
                }
                Err(Fail::Cancelled) => (Status::Cancelled, Change {
                    error: Some(token.why().unwrap_or_else(|| "Cancelled by you.".into())),
                    recovery: token.touched().then(|| "I had already begun, so a part of it may have happened.".into()),
                    ..Change::default()
                }),
                // Something was sent before it went wrong, so nobody may say that nothing happened.
                Err(Fail::TimedOut) if token.touched() => (Status::Unverified, Change {
                    result: Some("It took too long, and I can't tell whether it worked.".into()),
                    evidence: Some("Something was already sent when the time ran out.".into()),
                    recovery: Some("Look whether it happened before you ask again.".into()),
                    ..Change::default()
                }),
                Err(Fail::Error(error, recovery)) if token.touched() => (Status::Unverified, Change {
                    result: Some(error),
                    evidence: Some("Something was already sent when this went wrong.".into()),
                    recovery: Some(recovery),
                    ..Change::default()
                }),
                Err(Fail::TimedOut) => (Status::Failed, Change {
                    error: Some("It took too long, so I stopped it.".into()),
                    recovery: Some("Try a narrower request.".into()),
                    ..Change::default()
                }),
                Err(Fail::Error(error, recovery)) => {
                    (Status::Failed, Change { error: Some(error), recovery: Some(recovery), ..Change::default() })
                }
                Err(Fail::Ask(question, help)) => (Status::Blocked, Change { error: Some(question), recovery: Some(help), ..Change::default() }),
                Err(Fail::Taken(why)) => (if token.touched() { Status::Unverified } else { Status::Blocked }, Change {
                    result: token.touched().then(|| why.clone()),
                    error: (!token.touched()).then_some(why),
                    recovery: Some("Say \"continue\" when I may go on.".into()),
                    ..Change::default()
                }),
            };
            lock(&engine.running).remove(&task.id);
            if let Err(e) = engine.finish(&task, status, change) {
                // The database is the only record; if it fails, at least tell the window.
                engine.tell(&Task { status: Status::Failed, error: Some(e), ..task });
            }
        });
    }

    fn run(self: &Arc<Self>, task: &Task, token: &Token) -> Result<Done, Fail> {
        let name = task.tool.as_deref().unwrap_or("");
        let kept: Mutex<Option<serde_json::Value>> = Mutex::default();
        let progress = |text: String| self.tell(&Task { progress: Some(text), data: lock(&kept).clone(), updated_at: now_ms(), ..task.clone() });
        let keep = |data: &serde_json::Value| {
            let _ = self.store.keep(task.id, data);
            *lock(&kept) = Some(data.clone());
            self.tell(&Task { progress: data["now"].as_str().map(String::from), data: Some(data.clone()), updated_at: now_ms(), ..task.clone() });
        };
        let config = self.config();
        let key = self.google_ready(&config).then(|| secrets::read(&self.key_name())).flatten();
        let hands = Reach { engine: self, origin: "agent", request: task.request.clone(), seen: Mutex::default(), pin: Mutex::new(lock(&self.pins).remove(&task.id)), task: Some(task.id) };
        let panel = |what: &str| (self.listener)(Event::Panel(what));
        let cx = Context {
            task_id: task.id,
            folder: self.config_path.parent().unwrap_or(Path::new("")),
            store: &self.store,
            config,
            monitor: &self.monitor,
            brain: &self.brain,
            request: &task.request,
            token,
            progress: &progress,
            keep: &keep,
            desk: &self.desk,
            hands: &hands,
            key,
            for_google: matches!(task.origin.as_str(), "live" | "agent"),
            panel: &panel,
        };
        let mut out = tools::execute(name, &task.args, &cx)?;
        if let Some((plan, unsure)) = out.plan.take() {
            token.check()?;
            return Ok(Done::Wants(plan, unsure));
        }
        if let Some(t) = self.store.advance(task.id, Status::Running, Status::Verifying, Change::default())? {
            self.tell(&t);
        }
        let (status, said, evidence) = match tools::verify(name, &task.args, &out, &cx)? {
            Proof::Seen(what) => (Status::Completed, out.text, what),
            Proof::Unsure(said, why) => (Status::Unverified, said, why),
            Proof::Partly(what) => (Status::Partial, out.text, what),
        };
        Ok(Done::Finished(status, Change { result: Some(said), data: Some(out.data), evidence: Some(evidence), ..Change::default() }))
    }

    /// Runs what the AI proposed, or asks first when the action or the autonomy mode calls for it.
    fn act(self: &Arc<Self>, id: i64, plan: intent::Intent, unsure: bool) -> Result<(), String> {
        let tool = tools::find(plan.tool).ok_or("That action does not exist.")?;
        let ask = unsure || tools::needs_approval(self.config().autonomy_mode, tool);
        let task = self.store.become_action(id, plan.tool, &plan.args, tool.risk.text(), ask)?;
        self.tell(&task);
        if !ask {
            self.start(task);
        }
        Ok(())
    }

    /// Reads the chosen folders: what is new, changed or gone. One reading at a time.
    pub fn read_knowledge(&self) -> Result<knowledge::Reading, String> {
        let Ok(_alone) = self.reading.try_lock() else { return Err("I'm still reading your folders.".into()) };
        let folders = self.config().knowledge_folders;
        // A short rest after each document leaves the disk and the processor to the owner.
        knowledge::refresh(&self.store, &folders, &Token::new(Duration::from_secs(60 * 60)), &|_, _| thread::sleep(Duration::from_millis(4)))
    }

    pub fn knowledge(&self) -> Result<Vec<knowledge::Folder>, String> {
        self.config().knowledge_folders.iter().map(|f| self.store.folder(f)).collect()
    }

    /// Opens a document he has read, for a source in an answer. Nothing else can be opened this way.
    pub fn open_document(&self, path: &str) -> Result<(), String> {
        if !self.store.documents()?.iter().any(|d| d.path == path) {
            return Err("I don't know that document.".into());
        }
        desktop::show_path(Path::new(path)).map_err(|e| format!("{e} The document is {path}."))
    }

    /// One line in one of Google's voices, as sound.
    pub fn voice_sample(&self, voice: &str) -> Result<Vec<u8>, String> {
        let config = Config { google_voice: voice.into(), ..self.config() };
        config.validate()?;
        if !self.google_ready(&config) {
            return Err("Add your Google key first.".into());
        }
        let key = secrets::read(&self.key_name()).ok_or("Add your Google key first.")?;
        live::sample(&key, voice, config.owner_name.trim())
    }

    /// Something he says, read aloud in his Google voice. Refused, so that Windows' voice says it, when it comes from the
    /// owner's private things and Google hasn't seen it anyway.
    pub fn read_aloud(&self, task: Option<i64>, text: &str) -> Result<Vec<u8>, String> {
        let config = self.config();
        if !config.own_voice || !self.google_ready(&config) {
            return Err("His Google voice is off.".into());
        }
        if text.trim().is_empty() || text.chars().count() > 1200 || intent::looks_secret(text) {
            return Err("That isn't read by Google.".into());
        }
        if let Some(t) = task.map(|id| self.store.task(id)).transpose()? {
            // A list of steps can hold anything.
            let theirs = t.data.as_ref().is_some_and(|d| d["by"] == "google");
            if !theirs && t.tool.as_deref().is_none_or(|tool| tools::private(tool) || tool == "steps" || tool == "chat") {
                return Err("That is private, so it stays on this computer.".into());
            }
        }
        let key = secrets::read(&self.key_name()).ok_or("Add your Google key first.")?;
        google::read_aloud(&self.desk.cloud, &key, &config.google_voice, text.trim())
    }

    /// Whether an earlier yes to Google reading documents still counts.
    fn may_lend(&self) -> bool {
        lock(&self.desk.lent).is_some_and(|at| at.elapsed() < Duration::from_secs(30 * 60))
    }

    pub fn can_think(&self) -> bool {
        self.brain.can_think()
    }

    pub fn can_hear(&self) -> bool {
        self.brain.can_hear()
    }

    /// Whether an earlier yes to Google seeing the screen still counts.
    fn may_show(&self) -> bool {
        lock(&self.desk.shown).is_some_and(|at| at.elapsed() < Duration::from_secs(30 * 60))
    }

    /// Whether Google Search itself returned this address lately, so no page made it up.
    fn found(&self, url: &str) -> bool {
        self.store.tasks(40).unwrap_or_default().iter().any(|t| {
            t.tool.as_deref() == Some("web.research") && t.data.as_ref().and_then(|d| d["sources"].as_array()).is_some_and(|s| s.iter().any(|s| s["url"] == url))
        })
    }

    /// Gets the AI ready while the owner is still speaking.
    pub fn warm(self: &Arc<Self>) {
        let config = self.config();
        if !config.automation_paused {
            self.look_ahead();
        }
        if config.ai_enabled && !config.automation_paused && self.brain.can_think() {
            let engine = self.clone();
            thread::spawn(move || engine.brain.wake(&Token::new(Duration::from_secs(60))).map(|_| ()));
        }
    }

    /// Each data folder has its own key, so tests never touch the owner's.
    fn key_name(&self) -> String {
        format!("JARVIS Google key ({})", self.config_path.parent().unwrap_or(Path::new("")).display())
    }

    pub fn folder(&self) -> String {
        self.config_path.parent().unwrap_or(Path::new("")).display().to_string()
    }

    pub fn has_google_key(&self) -> bool {
        secrets::read(&self.key_name()).is_some()
    }

    /// The stored key for a service provider with the owner's own key, for the engine only. The window never reads it.
    pub fn provider_key(&self, id: &str) -> Option<String> {
        secrets::read(&crate::provider_think::key_name(id, self.config_path.parent().unwrap_or(Path::new(""))))
    }

    pub fn has_provider_key(&self, id: &str) -> bool {
        self.provider_key(id).is_some()
    }

    /// Stores or deletes a service provider's key in Windows Credential Manager.
    pub fn set_provider_key(&self, id: &str, key: Option<&str>) -> Result<Config, String> {
        let kind = crate::providers::ProviderKind::from_id(id).filter(|k| k.is_byok()).ok_or("That provider does not use a key.")?;
        let name = crate::provider_think::key_name(kind.id(), self.config_path.parent().unwrap_or(Path::new("")));
        match key {
            Some(key) => secrets::save(&name, key)?,
            None => secrets::forget(&name)?,
        }
        Ok(self.config())
    }

    /// Stores the key and switches Google voice on, or deletes it and switches Google voice off.
    pub fn set_google_key(&self, key: Option<&str>) -> Result<Config, String> {
        match key {
            Some(key) => secrets::save(&self.key_name(), key)?,
            None => {
                self.hang_up();
                secrets::forget(&self.key_name())?;
            }
        }
        self.desk.cloud.reset();
        self.set_config(Config { cloud_processing_enabled: key.is_some(), ..self.config() })
    }

    pub fn hang_up(&self) {
        // Left in place until the conversation has really ended, so a new one can't start on top of it.
        if let Some(way_in) = lock(&self.conversation).as_ref() {
            let _ = way_in.send(Input::Stop);
        }
    }

    /// Passes microphone sound to the live conversation. Returns false when there is none.
    pub fn live_sound(&self, pcm: Vec<u8>) -> bool {
        lock(&self.conversation).as_ref().is_some_and(|way_in| way_in.send(Input::Sound(pcm)).is_ok())
    }

    /// Passes typed words to the live conversation. Returns false when there is none.
    pub fn live_text(&self, text: &str) -> Result<bool, String> {
        if intent::looks_secret(text) {
            return Err("That looks like it contains a password or key, so I did not send it.".into());
        }
        let text: String = text.trim().chars().take(MAX_REQUEST).collect();
        Ok(!text.is_empty() && lock(&self.conversation).as_ref().is_some_and(|way_in| way_in.send(Input::Text(text)).is_ok()))
    }

    /// Starts a live conversation with Google. `show` receives its events and `ended` the reason it stopped.
    pub fn go_live(
        self: &Arc<Self>,
        // Called by his name, he is meant for one thing, so he doesn't keep listening for minutes afterwards.
        called: bool,
        show: impl Fn(Output) + Send + 'static,
        ended: impl FnOnce(live::End) + Send + 'static,
    ) -> Result<(), String> {
        let config = self.config();
        if config.automation_paused {
            return Err("JARVIS is paused. Resume it to continue.".into());
        }
        if !config.cloud_processing_enabled {
            return Err("Google voice is switched off in Settings.".into());
        }
        let key = secrets::read(&self.key_name()).ok_or("Add your Google key in Settings first.")?;
        let mut slot = lock(&self.conversation);
        if slot.is_some() {
            return Err("We're already talking.".into());
        }
        let (way_in, input) = mpsc::channel();
        *slot = Some(way_in);
        drop(slot);
        let setup = live::Setup {
            address: live::address(),
            key,
            before: self.store.conversation(config.now().timestamp().as_millisecond() - 30 * 60 * 1000, 6, true)?,
            names: config.vocabulary(),
            quiet: if called { Duration::from_secs(25) } else { live::QUIET },
            voice: config.google_voice.clone(),
            actions: live::actions(),
            rules: tools::fill(include_str!("live_rules.txt"), &config),
        };
        self.share_view();
        let engine = self.clone();
        thread::spawn(move || {
            let host = LiveHost { hands: Reach { engine: &engine, origin: "live", request: String::new(), seen: Mutex::default(), pin: Mutex::default(), task: None }, show, spoken: Mutex::default(), course: Mutex::default(), handled: Mutex::default(), looked: Mutex::new(std::time::Instant::now() - Duration::from_secs(9)) };
            let began = std::time::Instant::now();
            let end = live::talk(&setup, &input, &host);
            let day = engine.config().now().date().to_string();
            let _ = engine.store.add_google_use(&day, began.elapsed().as_secs());
            lock(&engine.conversation).take();
            ended(end);
        });
        Ok(())
    }

    /// What Google is told about an action. Memories and tasks are included only because it asked for them.
    fn outcome(&self, id: i64) -> Option<(String, bool)> {
        let task = self.store.task(id).ok()?;
        if task.tool.as_deref() == Some("job.run") && !task.status.finished() && task.status != Status::AwaitingApproval {
            return Some(("The job has started in the background, and nothing of it is done yet. You will hear from [JARVIS] when it is finished, so talk about something else now.".into(), false));
        }
        if task.status == Status::AwaitingApproval {
            return Some((String::new(), true));
        }
        if !task.status.finished() {
            return None;
        }
        let detail = match (task.status, task.tool.as_deref()) {
            (Status::Completed, Some("memory.search")) => {
                let found = self.store.memories(task.args["query"].as_str().unwrap_or("")).unwrap_or_default();
                found.iter().take(20).map(|m| format!("{}. {}", m.id, m.content)).collect::<Vec<_>>().join("\n")
            }
            (Status::Completed, Some("todo.list")) => {
                let zone = self.config().now().time_zone().clone();
                let when = |ms| jiff::Timestamp::from_millisecond(ms).map(|t| t.to_zoned_datetime(zone.clone()).strftime(" (due %a %-d %b, %-I:%M %p)").to_string());
                let open = self.store.todos().unwrap_or_default().into_iter().filter(|t| t.done_at.is_none()).take(20);
                open.map(|t| format!("{}. {}{}", t.id, t.text, t.due_at.and_then(|d| when(d).ok()).unwrap_or_default())).collect::<Vec<_>>().join("\n")
            }
            (Status::Completed, Some("web.research")) => {
                let pages = task.data.as_ref().and_then(|d| d["sources"].as_array().cloned()).unwrap_or_default();
                pages.iter().take(6).map(|s| format!("Source: {} {}", s["title"].as_str().unwrap_or(""), s["url"].as_str().unwrap_or(""))).collect::<Vec<_>>().join("\n")
            }
            (Status::Completed, Some("files.search")) => {
                let paths = task.data.as_ref().and_then(|d| d["paths"].as_array().cloned()).unwrap_or_default();
                // Without the rest of the way there, which names the owner's Windows account.
                let near = |p: &str| { let mut last: Vec<&str> = p.rsplit('\\').take(2).collect(); last.reverse(); last.join("\\") };
                paths.iter().filter_map(|p| p.as_str()).take(12).map(near).collect::<Vec<_>>().join("\n")
            }
            (Status::Completed, _) => String::new(),
            _ => task.recovery.clone().unwrap_or_default(),
        };
        Some((format!("{} {} {detail}", truth::heading(task.status), task.result.or(task.error).unwrap_or_default()).trim().to_string(), false))
    }

    pub fn can_wake(&self) -> bool {
        self.ear.can()
    }

    /// Gets ready to hear his name, or gives that memory back.
    pub fn listen_for_name(&self, on: bool) -> Result<(), String> {
        if on && self.config().hey_jarvis { self.ear.open().map(|_| ()) } else { self.ear.close(); Ok(()) }
    }

    /// Whether these first words after a silence call him. Nothing of them is kept, written down or sent anywhere.
    pub fn is_called(&self, sound: &[u8]) -> Result<bool, String> {
        let config = self.config();
        if !config.hey_jarvis || config.automation_paused || lock(&self.conversation).is_some() || desktop::locked() {
            return Ok(false);
        }
        self.ear.words(sound).map(|words| wake::called(&words).is_some())
    }

    /// What was asked after calling him, without his name. Empty when there was nothing more.
    pub fn hear_called(&self, sound: Vec<u8>) -> Result<String, String> {
        self.hear(sound).map(|words| wake::called(&words).unwrap_or(words))
    }

    pub fn hear(&self, sound: Vec<u8>) -> Result<String, String> {
        if self.config().automation_paused {
            return Err("JARVIS is paused. Resume it to continue.".into());
        }
        let config = self.config();
        self.brain.hear(sound, &config.vocabulary(), config.careful_hearing)
    }

    fn finish(&self, task: &Task, status: Status, change: Change) -> Result<Task, String> {
        let from = self.store.task(task.id)?.status;
        let task = self.store.advance(task.id, from, status, change)?.ok_or("The task changed while finishing.")?;
        self.session().tasks.retain(|id| *id != task.id);
        self.tell(&task);
        // What was typed while talking belongs to the same conversation. Told quietly, so that he doesn't answer it.
        if task.origin == "owner" && task.tool.as_deref().is_some_and(|t| t.starts_with("input.") || matches!(t, "video.find" | "work.control" | "app.open" | "web.open" | "web.search")) {
            if let Some(way_in) = lock(&self.conversation).as_ref() {
                let _ = way_in.send(Input::Context(format!("[JARVIS] The owner typed \"{}\". Result: {} {}", task.request, truth::heading(status), task.result.clone().or(task.error.clone()).unwrap_or_default())));
            }
        }
        if task.tool.as_deref() == Some("job.run") && status != Status::Cancelled {
            let how = task.result.clone().or(task.error.clone()).unwrap_or_default();
            self.note(&format!("The background job \"{}\" has ended. Tell the owner in one or two sentences: {}", task.args["goal"].as_str().unwrap_or(""), how.chars().take(1200).collect::<String>()));
        }
        if task.tool.as_deref().is_some_and(|t| t == "stop" || t.starts_with("record.")) {
            (self.listener)(Event::Recording(self.desk.recorder.state()));
        }
        Ok(task)
    }

    pub fn config(&self) -> Config {
        lock(&self.config).clone()
    }

    pub fn set_config(&self, new: Config) -> Result<Config, String> {
        self.edit_config(|_| Ok(new))
    }

    /// Changes only the named settings. The window sends just what was edited, so two quick edits can't undo each other.
    pub fn change_config(&self, change: serde_json::Map<String, serde_json::Value>) -> Result<Config, String> {
        self.edit_config(|now| {
            let mut all = serde_json::to_value(now).map_err(|e| e.to_string())?;
            all.as_object_mut().expect("settings are an object").extend(change);
            serde_json::from_value(all).map_err(|e| format!("That setting can't be used: {e}"))
        })
    }

    fn edit_config(&self, edit: impl FnOnce(&Config) -> Result<Config, String>) -> Result<Config, String> {
        let mut config = lock(&self.config);
        // Pausing has its own path, so a settings change can't silently resume JARVIS.
        let new = Config { automation_paused: config.automation_paused, ..edit(&config)? };
        new.save(&self.config_path)?;
        if !new.cloud_processing_enabled {
            self.hang_up();
        }
        input::SPEED.store(new.pointer_speed, std::sync::atomic::Ordering::Relaxed);
        *config = new;
        Ok(config.clone())
    }

    pub fn tasks(&self) -> Result<Vec<Task>, String> {
        self.store.tasks(200)
    }

    pub fn memories(&self, query: &str) -> Result<Vec<Memory>, String> {
        self.store.memories(query)
    }

    pub fn todos(&self) -> Result<Vec<Todo>, String> {
        self.store.todos()
    }

    pub fn google_use(&self) -> Result<Vec<GoogleUse>, String> {
        self.store.google_use()
    }

    pub fn snapshot(&self) -> Snapshot {
        self.monitor.snapshot()
    }

    /// Runs one read-only tool for an MCP client on this computer. Anything that changes the computer or needs the
    /// owner's approval is refused here, because an outside caller cannot answer for the owner.
    pub fn mcp_call(self: &Arc<Self>, name: &str, args: &serde_json::Value) -> Result<String, String> {
        let tool = tools::find(name).ok_or("That action does not exist.")?;
        if tool.risk != Risk::ReadOnly {
            return Err(format!("{} changes the computer or asks the owner. Call it through JARVIS.", tool.name));
        }
        if intent::looks_secret(&args.to_string()) {
            return Err("That looks like it contains a password or key, so I did not run it.".into());
        }
        let request = format!("mcp: {name}");
        let task = self.store.add_task(&request, Some((name, args, tool.risk.text())), Status::Running, "mcp")?;
        let config = self.config();
        let token = Token::new(Duration::from_secs(tool.timeout_seconds.max(10)));
        let key = self.google_ready(&config).then(|| secrets::read(&self.key_name())).flatten();
        let hands = Reach { engine: self, origin: "mcp", request: request.clone(), seen: Mutex::default(), pin: Mutex::default(), task: Some(task.id) };
        let progress = |_: String| {};
        let keep = |_: &serde_json::Value| {};
        let panel = |_: &str| {};
        let cx = Context {
            task_id: task.id,
            folder: self.config_path.parent().unwrap_or(Path::new("")),
            store: &self.store,
            config,
            monitor: &self.monitor,
            brain: &self.brain,
            request: &request,
            token: &token,
            progress: &progress,
            keep: &keep,
            desk: &self.desk,
            hands: &hands,
            key,
            for_google: false,
            panel: &panel,
        };
        let run = tools::execute(name, args, &cx);
        let out = match run {
            Ok(out) => out,
            Err(Fail::Error(why, help)) => {
                let change = Change { error: Some(why.clone()), recovery: Some(help.clone()), ..Change::default() };
                let _ = self.store.advance(task.id, Status::Running, Status::Failed, change);
                return Err(format!("{why} {help}").trim().to_string());
            }
            Err(Fail::Cancelled) => {
                let _ = self.store.advance(task.id, Status::Running, Status::Cancelled, Change { error: Some("Cancelled.".into()), ..Change::default() });
                return Err("Cancelled.".into());
            }
            Err(Fail::TimedOut) => {
                let _ = self.store.advance(task.id, Status::Running, Status::Failed, Change { error: Some("It took too long.".into()), ..Change::default() });
                return Err("It took too long.".into());
            }
            Err(Fail::Ask(q, h)) => {
                let _ = self.store.advance(task.id, Status::Running, Status::Blocked, Change { error: Some(q.clone()), recovery: Some(h.clone()), ..Change::default() });
                return Err(format!("{q} {h}").trim().to_string());
            }
            Err(Fail::Taken(why)) => {
                let _ = self.store.advance(task.id, Status::Running, Status::Blocked, Change { error: Some(why.clone()), ..Change::default() });
                return Err(why);
            }
        };
        let (status, said, evidence) = match tools::verify(name, args, &out, &cx) {
            Ok(Proof::Seen(what)) => (Status::Completed, out.text.clone(), what),
            Ok(Proof::Unsure(said, why)) => (Status::Unverified, said, why),
            Ok(Proof::Partly(what)) => (Status::Partial, out.text.clone(), what),
            Err(f) => {
                let why = match f { Fail::Error(a, b) => format!("{a} {b}"), _ => "I could not check it.".into() };
                let _ = self.store.advance(task.id, Status::Running, Status::Failed, Change { error: Some(why.clone()), ..Change::default() });
                return Err(why);
            }
        };
        let change = Change { result: Some(said.clone()), data: Some(out.data), evidence: Some(evidence), ..Change::default() };
        let _ = self.store.advance(task.id, Status::Running, status, change);
        Ok(said)
    }
}

/// Runs until the engine is dropped. The emergency stop doesn't silence it: a reminder is the owner's own
/// request, and announcing it changes nothing.
fn announce_reminders(engine: Weak<Engine>) {
    loop {
        thread::sleep(REMINDER_CHECK);
        let Some(engine) = engine.upgrade() else { return };
        engine.brain.rest();
        // A failed read leaves the reminder unmarked, so the next round tries again.
        for todo in engine.store.take_due().unwrap_or_default() {
            (engine.listener)(Event::Due(&todo));
        }
    }
}

/// The window an AI's request is about. It stays the same one when the owner goes on to something else meanwhile.
struct Pin {
    window: desktop::Window,
    /// Every window that was there at the last action, to tell a new one of the program from one the owner switched to.
    known: Vec<isize>,
    /// The words it was chosen for. In a conversation the next ones may be about another window.
    request: String,
    /// Something was just opened, and the request goes on there.
    opened: Option<intent::Intent>,
}

impl Pin {
    /// The window for the next action, or None when there is none.
    fn aim(slot: &mut Option<Pin>, request: &str, desk: &Desk) -> Option<isize> {
        let all = desktop::windows();
        let front = desktop::active();
        let here = |h: isize| all.iter().find(|w| w.handle == h).cloned();
        let next = match slot.take() {
            // Spoken words grow while they are heard, and it was chosen at the first of them.
            Some(p) if request.starts_with(&p.request) => {
                // What was opened comes first, even if the owner's own window is back in front.
                let opened = p.opened.as_ref().and_then(|o| match o.tool {
                    "app.open" | "app.window" => match desk.apps.choose(o.args["app"].as_str().unwrap_or("")) { desktop::Match::One(app) => desktop::windows_of(&app).into_iter().next(), _ => None },
                    t if t.starts_with("web.") || t == "video.find" => all.iter().find(|w| input::is_browser(w)).cloned(),
                    "path.open" => all.iter().find(|w| w.class == "CabinetWClass").cloned(),
                    _ => None,
                }.or_else(|| front.clone()));
                // A new window of the same program belongs to the work; one that was there already is where the owner went.
                // So does a new one of another program, when it came while the owner's hands were still: a press opened it.
                let still = || input::owner_active().is_some_and(|idle| idle > Duration::from_secs(2));
                let grown = front.clone().filter(|f| f.handle != p.window.handle && (desktop::owner(f.handle) == p.window.handle || (!p.known.contains(&f.handle) && (f.pid == p.window.pid || still()))));
                opened.or(grown).or_else(|| here(p.window.handle)).or_else(|| all.iter().find(|w| w.pid == p.window.pid).cloned())
            }
            _ => None,
        }.or(front)?;
        let handle = desktop::in_the_way(next.handle).map_or(next.handle, |d| d.handle);
        *slot = Some(Pin { window: next, known: all.iter().map(|w| w.handle).collect(), request: request.into(), opened: None });
        Some(handle)
    }
}

/// How an AI's requests reach the engine, with who asked and what it has read so far.
struct Reach<'a> {
    engine: &'a Arc<Engine>,
    origin: &'static str,
    request: String,
    /// Whether it has read something private, and whether it has read something written by strangers.
    seen: Mutex<(bool, bool)>,
    pin: Mutex<Option<Pin>>,
    /// The request it works for, when that is one of the listed tasks.
    task: Option<i64>,
}

impl Reach<'_> {
    fn act_for(&self, name: &str, args: &serde_json::Value, request: &str) -> Result<i64, String> {
        let request = if request.is_empty() { "(spoken)" } else { request };
        if intent::looks_secret(request) || intent::looks_secret(&args.to_string()) {
            return Err("That looks like a password or key, which JARVIS never stores.".into());
        }
        let config = self.engine.config();
        let plan = ai::plan(name, args, request, &config.now()).map_err(|e| match e {
            Fail::Error(why, _) => why,
            _ => "It could not be understood.".into(),
        })?;
        let mut plan = tools::settle(plan, &self.engine.desk, &config);
        // "Show me where" never changes anything, whatever an AI makes of it.
        let looks = !matches!(plan.tool, "input.press" | "input.type" | "input.key" | "input.set" | "input.select") && !(plan.tool == "input.mouse" && !matches!(plan.args["how"].as_str(), Some("move" | "scroll down" | "scroll up" | "scroll left" | "scroll right")));
        if !looks && session::only_shows(request) {
            return Err("The owner asked to be shown or told, not for a change. Use point_at, or explain it.".into());
        }
        // Their own words count more than an AI's reading of them, and mean the same as when they are typed.
        if matches!(plan.tool, "input.set" | "video.find") {
            match self.engine.session().read(request) {
                Some(Heard::Set(args, correct)) if plan.tool == "input.set" => { plan.args = args; plan.args["correct"] = json!(correct); }
                Some(Heard::Find(args, correct)) if plan.tool == "video.find" => { plan.args = args; plan.args["correct"] = json!(correct); }
                _ => {}
            }
        }
        // Chosen before anything runs, also for an opening, so that "the window" is still the one the owner spoke about.
        let aim = Pin::aim(&mut lock(&self.pin), request, &self.engine.desk);
        if tools::WORKS_IN_A_WINDOW.contains(&plan.tool) && plan.args["window"].is_null() {
            // A correction finds the window it is about by itself.
            if let Some(window) = aim.filter(|_| plan.args["correct"] != true) { plan.args["window"] = json!(window); }
        }
        if self.origin == "live" {
            *lock(&self.engine.desk.at_work) = aim.map(|w| (w, std::time::Instant::now()));
        }
        let raised = plan.tool == "app.window" && !matches!(plan.args["how"].as_str(), Some("minimize" | "close"));
        if raised || matches!(plan.tool, "app.open" | "web.open" | "web.search" | "web.play" | "video.find" | "path.open" | "path.latest" | "project.open") {
            if let Some(pin) = lock(&self.pin).as_mut() { pin.opened = Some(plan.clone()); }
        }
        let mut seen = lock(&self.seen);
        // A hostile page could tell the AI to put what it knows about the owner into an address. So once it has read both,
        // the owner sees unknown addresses first. Searches go to fixed sites, so they can't carry anything to a stranger.
        let address = match plan.tool {
            "web.open" => web::site(plan.args["site"].as_str().unwrap_or("")),
            "web.read" => plan.args["url"].as_str().map(String::from),
            _ => None,
        };
        let leak = seen.0 && seen.1 && address.is_some_and(|url| !web::harmless(&url) && !self.engine.found(&url));
        let screen = matches!(plan.tool, "screen.explain" | "screen.guide");
        let documents = plan.tool == "knowledge.ask";
        seen.0 |= tools::private(plan.tool);
        seen.1 |= screen || documents || matches!(plan.tool, "web.read" | "web.research");
        drop(seen);
        self.engine.begin(request, &plan, self.origin, leak || (screen && !config.screen_to_google && !self.engine.may_show()) || (documents && !config.knowledge_to_google && !self.engine.may_lend())).map(|t| t.id)
    }
}

impl Hands for Reach<'_> {
    fn act(&self, name: &str, args: &serde_json::Value) -> Result<i64, String> {
        self.act_for(name, args, &self.request)
    }
    fn ask(&self, request: &str) -> Result<i64, String> {
        self.engine.submit_as(request, "step").map(|t| t.id)
    }
    fn outcome(&self, id: i64) -> Option<(String, bool)> {
        self.engine.outcome(id)
    }
    fn sources(&self, id: i64) -> Vec<serde_json::Value> {
        self.engine.store.task(id).ok().and_then(|t| t.data?["sources"].as_array().cloned()).unwrap_or_default()
    }
    fn job(&self, what: &str) -> Result<String, String> {
        self.engine.control_job(what)
    }
    fn ended(&self, id: i64) -> (Status, bool) {
        let Ok(task) = self.engine.store.task(id) else { return (Status::Failed, false) };
        let effect = task.tool.as_deref().and_then(tools::find).is_some_and(|t| t.risk != Risk::ReadOnly);
        // For a long job, having started is all that can be done here.
        (if task.tool.as_deref() == Some("job.run") && !task.status.finished() { Status::Completed } else { task.status }, effect)
    }
    fn news(&self) -> Option<String> {
        let mut session = self.engine.session();
        let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut session.news).into_iter().partition(|(id, _)| Some(*id) == self.task);
        session.news = rest;
        (!mine.is_empty()).then(|| mine.into_iter().map(|(_, n)| n).collect::<Vec<_>>().join(". "))
    }
    fn cancel(&self, id: i64) {
        let _ = self.engine.cancel(id);
    }
}

struct LiveHost<'a, F: Fn(Output)> {
    hands: Reach<'a>,
    show: F,
    spoken: Mutex<Spoken>,
    /// Words that may stop or correct the work at hand, and when the last of them came. The work holds still meanwhile.
    course: Mutex<Option<(String, std::time::Instant)>>,
    /// A sentence that was acted on, and its task, so that Google asking for the same doesn't do it twice.
    handled: Mutex<Option<(String, i64)>>,
    /// When he last got to know the window in use.
    looked: Mutex<std::time::Instant>,
}

/// The owner's answer to a question, taken from what they say aloud.
#[derive(Default)]
struct Spoken {
    /// What they had already said when the last action was asked for. Only words after that can answer its question.
    before: String,
    answer: Option<(bool, std::time::Instant)>,
}

impl<F: Fn(Output)> LiveHost<'_, F> {
    /// An answer counts once nothing was added to it for a moment: "yes" may still become "yesterday" or "yes, but".
    fn settle_answer(&self) {
        const PAUSE: Duration = Duration::from_millis(700);
        let mut spoken = lock(&self.spoken);
        let Some((yes, _)) = spoken.answer.filter(|(_, at)| at.elapsed() > PAUSE) else { return };
        spoken.answer = None;
        drop(spoken);
        if let Ok(Some(question)) = self.hands.engine.question() {
            let _ = self.hands.engine.decide(question, yes);
        }
    }
}

impl<F: Fn(Output)> LiveHost<'_, F> {
    /// "Actually ..." and "wait" count from the first word: nothing more is sent until the sentence is clear.
    fn watch_course(&self, owner: &str) {
        let mut course = lock(&self.course);
        let same = |old: &(String, std::time::Instant)| old.0 == owner;
        if owner.is_empty() || course.as_ref().is_some_and(same) || lock(&self.handled).as_ref().is_some_and(|h| h.0 == owner) {
            return;
        }
        // The first words of something new: it is about the window they are in now, wherever they go while he thinks.
        let mut pin = lock(&self.hands.pin);
        if !pin.as_ref().is_some_and(|p| owner.starts_with(&p.request)) {
            *pin = None;
            Pin::aim(&mut pin, owner, &self.hands.engine.desk);
        }
        drop(pin);
        if owner.len() < 40 && course.is_none() && lock(&self.looked).elapsed() > Duration::from_secs(4) {
            *lock(&self.looked) = std::time::Instant::now();
            self.hands.engine.look_ahead();
        }
        if course.is_some() || session::may_change_course(owner) {
            self.hands.engine.hold_current(true);
            *course = Some((owner.to_string(), std::time::Instant::now()));
        }
    }

    fn settle_course(&self) {
        const PAUSE: Duration = Duration::from_millis(650);
        let ready = { let mut course = lock(&self.course); if course.as_ref().is_some_and(|c| c.1.elapsed() > PAUSE) { course.take() } else { None } };
        let Some((said, _)) = ready else { return };
        let engine = self.hands.engine;
        let heard = engine.session().read(&said);
        match heard {
            // Already waiting. The owner says when it may go on.
            Some(Heard::Pause) => {}
            Some(Heard::Stop | Heard::Set(_, true) | Heard::Find(_, true)) => {
                engine.hold_current(false);
                if let Ok(Some(task)) = engine.follow(&said, "live") {
                    *lock(&self.handled) = Some((said, task.id));
                }
            }
            _ => { engine.hold_current(false); }
        }
    }
}

impl<F: Fn(Output)> live::Host for LiveHost<'_, F> {
    fn steer(&self, decision: &Decision, _owner: &str) {
        let engine = self.hands.engine;
        match decision {
            // A clear stop stops at once, without the short wait that an unclear sentence gets.
            Decision::Stop(_) => {
                if engine.stop_current().is_some() {
                    lock(&self.course).take();
                }
            }
            Decision::Hold(_) => {
                if engine.hold_current(true).is_some() {
                    lock(&self.course).take();
                }
            }
            Decision::Prepare(_) => engine.warm(),
            // New words of a growing sentence reach the job that is running before its next step.
            Decision::Partial { delta, .. } | Decision::Final { delta: Some(delta), .. } if !delta.trim().is_empty() => {
                let _ = engine.control_job(&format!("change: {delta}"));
            }
            _ => {}
        }
    }

    fn output(&self, event: Output) {
        if let Output::Said { owner, .. } = &event {
            self.watch_course(owner);
            let mut spoken = lock(&self.spoken);
            let new = owner.strip_prefix(spoken.before.as_str()).unwrap_or(owner);
            let waiting = matches!(self.hands.engine.question(), Ok(Some(_)));
            // His own words arrive here too, and must not start the wait again.
            let same = spoken.answer.map(|(yes, _)| yes);
            match intent::answer(new).filter(|_| waiting) {
                found if found == same => {}
                found => spoken.answer = found.map(|yes| (yes, std::time::Instant::now())),
            }
        }
        (self.show)(event)
    }

    fn act(&self, name: &str, args: &serde_json::Value, request: &str) -> Result<i64, String> {
        lock(&self.spoken).before = request.to_string();
        if matches!(name, "change_value" | "choose_video") {
            // The sentence is complete once Google acts on it.
            if let Some(at) = lock(&self.course).as_mut() { at.1 -= Duration::from_secs(2); }
            self.settle_course();
            if let Some((_, id)) = lock(&self.handled).as_ref().filter(|h| h.0 == request && !request.is_empty()) {
                return Ok(*id);
            }
        }
        self.hands.act_for(name, args, request)
    }

    fn outcome(&self, id: i64) -> Option<(String, bool)> {
        self.settle_answer();
        self.hands.outcome(id)
    }

    fn ended(&self, id: i64) -> (Status, bool) {
        self.hands.ended(id)
    }

    fn tick(&self) {
        self.settle_course();
    }

    fn record(&self, owner: &str, jarvis: &str) {
        let clean = |t: &str| if intent::looks_secret(t) { "(left out: looks like a secret)".to_string() } else { t.trim().to_string() };
        let engine = self.hands.engine;
        if let Ok(task) = engine.store.add_exchange(&clean(owner), &clean(jarvis), "Spoken with Google. It can be wrong.") {
            engine.tell(&task);
        }
    }
}
