//! The execution gateway. Every action, from every surface, goes through `submit`.
use crate::{
    ai::{self, Brain},
    config::Config,
    desktop, intent, job, knowledge,
    live::{self, Input, Output},
    record,
    resources::{Monitor, Snapshot},
    secrets,
    store::{now_ms, Change, GoogleUse, Memory, Status, Store, Task, Todo},
    tools::{self, Context, Desk, Fail, Hands, Token},
    web,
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
    Finished(Change),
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
    desk: Desk,
    /// The way into the live conversation, while there is one.
    conversation: Mutex<Option<mpsc::Sender<Input>>>,
    running: Mutex<HashMap<i64, Arc<Token>>>,
    listener: Listener,
    /// Held while the owner's folders are being read.
    reading: Mutex<()>,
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
        let store = Store::open(&folder.join("jarvis.db"))?;
        store.recover()?;
        let engine = Arc::new(Engine {
            store,
            config: Mutex::new(config),
            config_path,
            config_warning,
            monitor: Monitor::new()?,
            brain: Brain::new(ai::default_folder().to_path_buf()),
            desk: Desk::default(),
            conversation: Mutex::default(),
            running: Mutex::default(),
            listener,
            reading: Mutex::default(),
        });
        let weak = Arc::downgrade(&engine);
        thread::spawn(move || announce_reminders(weak));
        // Later, so that starting stays quick.
        let weak = Arc::downgrade(&engine);
        thread::spawn(move || loop {
            thread::sleep(Duration::from_secs(30));
            let Some(engine) = weak.upgrade() else { return };
            let _ = engine.read_knowledge();
            drop(engine);
            thread::sleep(Duration::from_secs(20 * 60));
        });
        // Reading the Start menu takes a moment, so do it before the first request needs it.
        let apps = engine.desk.apps.clone();
        thread::spawn(move || apps.all().len());
        Ok(engine)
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
        let Some(plan) = self.understand(request, &config) else {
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
        let chat = || (self.google_ready(config) || (config.ai_enabled && self.brain.can_think())).then(|| intent::Intent { tool: "chat", args: json!({}) });
        let known = |text: &str| intent::parse(text, &config.now()).map(|p| tools::settle(p, &self.desk, config)).filter(|p| tools::sure(p, &self.desk));
        if let Some((steps, explain)) = self.steps(request, &known) {
            // Google reads and explains better than a list of fixed steps can.
            if explain && self.google_ready(config) {
                return chat();
            }
            return Some(intent::Intent { tool: "steps", args: json!({ "steps": steps }) });
        }
        known(request).or_else(chat).or_else(|| intent::parse(request, &config.now()).filter(|p| p.args["maybe"] != true))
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
        // Two jobs would fight over the mouse.
        if plan.tool == "job.run" && self.job().is_some() {
            return Err("A job is already running. Stop it first, or wait until it is finished.".into());
        }
        if plan.tool == "stop" {
            self.stop_work()?;
        }
        let ask = ask || tools::needs_approval(config.autonomy_mode, tool);
        if !ask && lock(&self.running).len() >= MAX_RUNNING {
            return Err(format!("{MAX_RUNNING} tasks are already running. Wait for one to finish or cancel it."));
        }
        let status = if ask { Status::AwaitingApproval } else { Status::Running };
        let task = self.store.add_task(request, Some((plan.tool, &plan.args, tool.risk.text())), status, origin)?;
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
                    _ => Ok(format!("The last job {}. {}", match last.status { Status::Completed => "is finished", Status::Cancelled => "was stopped", _ => "didn't get finished" }, last.error.clone().or_else(|| stands(&last)).unwrap_or_default())),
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
                Ok(Done::Finished(change)) => (Status::Completed, change),
                // The conversation led to an action. It follows the same rules as if it had been typed.
                Ok(Done::Wants(plan, unsure)) => {
                    lock(&engine.running).remove(&task.id);
                    if let Err(e) = engine.act(task.id, plan, unsure) {
                        engine.tell(&Task { status: Status::Failed, error: Some(e), ..task });
                    }
                    return;
                }
                Err(Fail::Cancelled) => (Status::Cancelled, Change { error: Some("Cancelled by you.".into()), ..Change::default() }),
                Err(Fail::TimedOut) => (Status::Failed, Change {
                    error: Some("It took too long, so I stopped it.".into()),
                    recovery: Some("Try a narrower request.".into()),
                    ..Change::default()
                }),
                Err(Fail::Error(error, recovery)) => {
                    (Status::Failed, Change { error: Some(error), recovery: Some(recovery), ..Change::default() })
                }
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
        let hands = Reach { engine: self, origin: "agent", request: task.request.clone(), seen: Mutex::default() };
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
        let evidence = tools::verify(name, &task.args, &out, &cx)?;
        Ok(Done::Finished(Change { result: Some(out.text), data: Some(out.data), evidence: Some(evidence), ..Change::default() }))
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
            names: ["JARVIS", "Google Chrome", "VS Code", "YouTube", "GitHub", "React", "Next.js", "TypeScript", "Tailwind", "Supabase", "Claude Code", "Codex"].map(String::from).to_vec(),
            voice: config.google_voice.clone(),
            actions: live::actions(),
            rules: tools::fill(include_str!("live_rules.txt"), &config),
        };
        let engine = self.clone();
        thread::spawn(move || {
            let host = LiveHost { hands: Reach { engine: &engine, origin: "live", request: String::new(), seen: Mutex::default() }, show, spoken: Mutex::default() };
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
            return Some(("Done. The job has started in the background. You will hear from [JARVIS] when it is finished, so talk about something else now.".into(), false));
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
            (Status::Completed, _) => String::new(),
            _ => task.recovery.clone().unwrap_or_default(),
        };
        let outcome = if task.status == Status::Completed { "Done." } else { "Not done." };
        Some((format!("{outcome} {} {detail}", task.result.or(task.error).unwrap_or_default()).trim().to_string(), false))
    }

    pub fn hear(&self, sound: Vec<u8>) -> Result<String, String> {
        if self.config().automation_paused {
            return Err("JARVIS is paused. Resume it to continue.".into());
        }
        self.brain.hear(sound)
    }

    fn finish(&self, task: &Task, status: Status, change: Change) -> Result<Task, String> {
        let from = self.store.task(task.id)?.status;
        let task = self.store.advance(task.id, from, status, change)?.ok_or("The task changed while finishing.")?;
        self.tell(&task);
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

/// How an AI's requests reach the engine, with who asked and what it has read so far.
struct Reach<'a> {
    engine: &'a Arc<Engine>,
    origin: &'static str,
    request: String,
    /// Whether it has read something private, and whether it has read something written by strangers.
    seen: Mutex<(bool, bool)>,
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
        let plan = tools::settle(plan, &self.engine.desk, &config);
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
        seen.0 |= screen || documents || matches!(plan.tool, "memory.search" | "todo.list" | "project.list" | "project.status" | "project.handover" | "files.search" | "briefing");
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
    fn succeeded(&self, id: i64) -> bool {
        self.engine.store.task(id).is_ok_and(|t| t.status == Status::Completed)
    }
    fn cancel(&self, id: i64) {
        let _ = self.engine.cancel(id);
    }
}

struct LiveHost<'a, F: Fn(Output)> {
    hands: Reach<'a>,
    show: F,
    spoken: Mutex<Spoken>,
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

impl<F: Fn(Output)> live::Host for LiveHost<'_, F> {
    fn output(&self, event: Output) {
        if let Output::Said { owner, .. } = &event {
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
        self.hands.act_for(name, args, request)
    }

    fn outcome(&self, id: i64) -> Option<(String, bool)> {
        self.settle_answer();
        self.hands.outcome(id)
    }

    fn record(&self, owner: &str, jarvis: &str) {
        let clean = |t: &str| if intent::looks_secret(t) { "(left out: looks like a secret)".to_string() } else { t.trim().to_string() };
        let engine = self.hands.engine;
        if let Ok(task) = engine.store.add_exchange(&clean(owner), &clean(jarvis), "Spoken with Google. It can be wrong.") {
            engine.tell(&task);
        }
    }
}
