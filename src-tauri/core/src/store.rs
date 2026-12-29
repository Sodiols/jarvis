//! SQLite persistence: tasks (the execution history) and memories.
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Status {
    AwaitingApproval,
    Running,
    Verifying,
    /// Done, and seen to be done.
    Completed,
    /// Attempted, but nothing showed whether it worked.
    Unverified,
    /// Some of it is done, the rest isn't. A job can go on from there.
    Partial,
    Failed,
    Cancelled,
    Blocked,
}

impl Status {
    fn text(self) -> &'static str {
        match self {
            Status::AwaitingApproval => "AWAITING_APPROVAL",
            Status::Running => "RUNNING",
            Status::Verifying => "VERIFYING",
            Status::Completed => "COMPLETED",
            Status::Unverified => "UNVERIFIED",
            Status::Partial => "PARTIAL",
            Status::Failed => "FAILED",
            Status::Cancelled => "CANCELLED",
            Status::Blocked => "BLOCKED",
        }
    }
    pub fn finished(self) -> bool {
        !matches!(self, Status::AwaitingApproval | Status::Running | Status::Verifying)
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct Task {
    pub id: i64,
    pub request: String,
    pub tool: Option<String>,
    pub args: Value,
    pub risk: Option<String>,
    pub status: Status,
    pub progress: Option<String>,
    pub result: Option<String>,
    pub data: Option<Value>,
    pub evidence: Option<String>,
    pub error: Option<String>,
    pub recovery: Option<String>,
    pub created_at: i64,
    pub started_at: Option<i64>,
    pub updated_at: i64,
    pub completed_at: Option<i64>,
    /// Who asked: the owner, "live" or "agent" for Google, or "step" for a part of a longer request.
    pub origin: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct Memory {
    pub id: i64,
    pub kind: String,
    pub content: String,
    pub source: String,
    pub confidence: f64,
    pub sensitivity: String,
    pub retention: String,
    pub project: Option<String>,
    pub approval: String,
    pub created_at: i64,
    pub updated_at: i64,
    /// What kind of memory this is: fact, preference, temporary, project or app.
    pub category: String,
    /// When a temporary instruction stops applying. None for a lasting memory.
    pub expires_at: Option<i64>,
    /// The application this note belongs to, when known.
    pub app: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct GoogleUse {
    pub day: String,
    pub conversations: i64,
    pub seconds: i64,
}

/// Something to do. With a due time it is also a reminder.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Todo {
    pub id: i64,
    pub text: String,
    pub due_at: Option<i64>,
    pub notified_at: Option<i64>,
    pub done_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// One exchange kept for the shared provider conversation.
#[derive(Clone, Debug, PartialEq)]
pub struct Turn {
    pub request: String,
    pub answer: String,
    pub provider: String,
    pub kind: String,
    pub created_at: i64,
}

/// Applied in order; `user_version` records how many have run. Never edit one that has shipped, add another.
const MIGRATIONS: &[&str] = &["
    CREATE TABLE tasks (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        request TEXT NOT NULL,
        tool TEXT,
        args TEXT NOT NULL,
        risk TEXT,
        status TEXT NOT NULL,
        result TEXT,
        data TEXT,
        evidence TEXT,
        error TEXT,
        recovery TEXT,
        created_at INTEGER NOT NULL,
        started_at INTEGER,
        updated_at INTEGER NOT NULL,
        completed_at INTEGER
    );
    CREATE TABLE memories (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        kind TEXT NOT NULL,
        content TEXT NOT NULL,
        content_key TEXT NOT NULL UNIQUE,
        source TEXT NOT NULL,
        confidence REAL NOT NULL,
        sensitivity TEXT NOT NULL,
        retention TEXT NOT NULL,
        project TEXT,
        approval TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
    );
    CREATE VIRTUAL TABLE memories_fts USING fts5(content, content='memories', content_rowid='id');
    CREATE TRIGGER memories_ai AFTER INSERT ON memories BEGIN
        INSERT INTO memories_fts(rowid, content) VALUES (new.id, new.content);
    END;
    CREATE TRIGGER memories_ad AFTER DELETE ON memories BEGIN
        INSERT INTO memories_fts(memories_fts, rowid, content) VALUES ('delete', old.id, old.content);
    END;
", "
    CREATE TABLE todos (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        text TEXT NOT NULL,
        due_at INTEGER,
        notified_at INTEGER,
        done_at INTEGER,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
    );
    CREATE INDEX todos_due ON todos(due_at) WHERE notified_at IS NULL AND done_at IS NULL;
", "
    CREATE TABLE google_use (day TEXT PRIMARY KEY, conversations INTEGER NOT NULL, seconds INTEGER NOT NULL);
", "
    ALTER TABLE tasks ADD COLUMN origin TEXT NOT NULL DEFAULT 'owner';
", "
    CREATE TABLE documents (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        path TEXT NOT NULL UNIQUE,
        modified INTEGER NOT NULL,
        size INTEGER NOT NULL,
        print TEXT NOT NULL,
        copy_of INTEGER,
        problem TEXT,
        read_at INTEGER NOT NULL
    );
    CREATE INDEX documents_print ON documents(print);
    CREATE TABLE passages (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        document INTEGER NOT NULL,
        heading TEXT NOT NULL,
        content TEXT NOT NULL
    );
    CREATE INDEX passages_document ON passages(document);
    CREATE VIRTUAL TABLE passages_fts USING fts5(heading, content, content='passages', content_rowid='id', tokenize='porter unicode61 remove_diacritics 2');
    CREATE TRIGGER passages_ai AFTER INSERT ON passages BEGIN
        INSERT INTO passages_fts(rowid, heading, content) VALUES (new.id, new.heading, new.content);
    END;
    CREATE TRIGGER passages_ad AFTER DELETE ON passages BEGIN
        INSERT INTO passages_fts(passages_fts, rowid, heading, content) VALUES ('delete', old.id, old.heading, old.content);
    END;
", "
    CREATE TABLE provider_turns (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        request TEXT NOT NULL,
        answer TEXT NOT NULL,
        provider TEXT NOT NULL,
        kind TEXT NOT NULL DEFAULT 'turn',
        created_at INTEGER NOT NULL
    );
    CREATE INDEX provider_turns_time ON provider_turns(created_at);
", "
    ALTER TABLE memories ADD COLUMN category TEXT NOT NULL DEFAULT 'fact';
    ALTER TABLE memories ADD COLUMN expires_at INTEGER;
    ALTER TABLE memories ADD COLUMN app TEXT;
    CREATE INDEX memories_category_expiry ON memories(category, expires_at);
"];

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64
}

type Res<T> = Result<T, String>;
fn oops(e: rusqlite::Error) -> String {
    format!("The JARVIS database reported a problem: {e}")
}

pub struct Store(Mutex<Connection>);

impl Store {
    pub fn open(path: &Path) -> Res<Store> {
        let mut conn = Connection::open(path).map_err(oops)?;
        conn.busy_timeout(Duration::from_secs(3)).map_err(oops)?;
        // secure_delete: a forgotten memory must not linger in free pages.
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA secure_delete=ON;")
            .map_err(oops)?;
        let done: u32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(oops)?;
        let done = done as usize;
        if done > MIGRATIONS.len() {
            return Err("This data was saved by a newer version of JARVIS. Update JARVIS to open it.".into());
        }
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(done) {
            let tx = conn.transaction().map_err(oops)?;
            tx.execute_batch(sql).map_err(oops)?;
            tx.pragma_update(None, "user_version", i as u32 + 1).map_err(oops)?;
            tx.commit().map_err(oops)?;
        }
        Ok(Store(Mutex::new(conn)))
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Adds an exchange that already happened, such as one spoken with Google.
    pub fn add_exchange(&self, request: &str, answer: &str, evidence: &str) -> Res<Task> {
        let now = now_ms();
        let id = {
            let db = self.db();
            db.execute(
                "INSERT INTO tasks(request,tool,args,risk,status,result,data,evidence,created_at,started_at,updated_at,completed_at,origin)
                 VALUES(?1,'chat','{}','read_only','COMPLETED',?2,'{\"by\":\"google\"}',?3,?4,?4,?4,?4,'live')",
                params![request, answer, evidence, now]).map_err(oops)?;
            db.last_insert_rowid()
        };
        self.task(id)
    }

    /// Turns a running conversation into the action it led to, keeping what the owner said.
    pub fn become_action(&self, id: i64, tool: &str, args: &Value, risk: &str, ask: bool) -> Res<Task> {
        let status = if ask { Status::AwaitingApproval } else { Status::Running };
        self.db().execute(
            "UPDATE tasks SET tool=?2, args=?3, risk=?4, status=?5, updated_at=?6 WHERE id=?1 AND status='RUNNING'",
            params![id, tool, args.to_string(), risk, status.text(), now_ms()]).map_err(oops)?;
        self.task(id)
    }

    /// What was said since a moment, oldest first, as (request, answer). For Google, only what Google already knows plus
    /// harmless actions: not memories, tasks, files, or anything asked while working offline.
    pub fn conversation(&self, since: i64, limit: u32, for_google: bool) -> Res<Vec<(String, String)>> {
        let db = self.db();
        // Another provider's answers are part of the shared conversation too, so switching providers keeps context.
        let known = if for_google {
            "AND (tool IN ('app.open','web.search','web.open','web.research','screen.point','record.start','record.stop','answer.show','job.run') OR tool='chat')"
        } else { "" };
        let mut q = db.prepare(&format!(
            "SELECT request, COALESCE(result,error) FROM tasks WHERE completed_at>=?1 AND COALESCE(result,error) IS NOT NULL
             AND origin IN ('owner','live') {known} ORDER BY id DESC LIMIT ?2")).map_err(oops)?;
        let rows = q.query_map(params![since, limit], |r| Ok((r.get(0)?, r.get(1)?))).map_err(oops)?;
        let mut turns: Vec<_> = rows.collect::<Result<_, _>>().map_err(oops)?;
        turns.reverse();
        Ok(turns)
    }

    /// Writes down one exchange with a provider, so that every provider shares the same conversation and a task keeps
    /// its memory across provider switches and restarts. `kind` is "answer" or "action".
    pub fn add_turn(&self, request: &str, answer: &str, provider: &str, kind: &str) -> Res<()> {
        self.db().execute(
            "INSERT INTO provider_turns(request,answer,provider,kind,created_at) VALUES(?1,?2,?3,?4,?5)",
            params![request, answer, provider, kind, now_ms()]).map(|_| ()).map_err(oops)
    }

    /// The shared provider conversation since a moment, oldest first.
    pub fn turns(&self, since: i64, limit: u32) -> Res<Vec<Turn>> {
        let db = self.db();
        let mut q = db.prepare("SELECT request, answer, provider, kind, created_at FROM provider_turns WHERE created_at>=?1 ORDER BY id DESC LIMIT ?2").map_err(oops)?;
        let rows = q.query_map(params![since, limit], |r| {
            Ok(Turn { request: r.get(0)?, answer: r.get(1)?, provider: r.get(2)?, kind: r.get(3)?, created_at: r.get(4)? })
        }).map_err(oops)?;
        let mut list: Vec<Turn> = rows.collect::<Result<_, _>>().map_err(oops)?;
        list.reverse();
        Ok(list)
    }

    /// Settles tasks a previous run left unfinished. Nothing is re-run automatically.
    pub fn recover(&self) -> Res<usize> {
        let now = now_ms();
        let db = self.db();
        let stopped = db.execute(
            "UPDATE tasks SET status='FAILED', error='JARVIS closed before this finished.',
             recovery='Check whether it took effect, then ask again if needed.', updated_at=?1, completed_at=?1
             WHERE status IN ('RUNNING','VERIFYING')", [now]).map_err(oops)?;
        let expired = db.execute(
            "UPDATE tasks SET status='CANCELLED', error='JARVIS closed before you approved this.',
             updated_at=?1, completed_at=?1 WHERE status='AWAITING_APPROVAL'", [now]).map_err(oops)?;
        Ok(stopped + expired)
    }

    pub fn add_task(&self, request: &str, tool: Option<(&str, &Value, &str)>, status: Status, origin: &str) -> Res<Task> {
        let now = now_ms();
        let (name, args, risk) = match tool {
            Some((n, a, r)) => (Some(n), a.to_string(), Some(r)),
            None => (None, "{}".into(), None),
        };
        let id = {
            let db = self.db();
            db.execute(
                "INSERT INTO tasks(request,tool,args,risk,status,created_at,updated_at,started_at,origin) VALUES(?1,?2,?3,?4,?5,?6,?6,?7,?8)",
                params![request, name, args, risk, status.text(), now, (status == Status::Running).then_some(now), origin]).map_err(oops)?;
            db.last_insert_rowid()
        };
        self.task(id)
    }

    /// Moves a task from one status to another. Returns None if it was no longer in `from`,
    /// which is what makes a double approval or a late cancel harmless.
    pub fn advance(&self, id: i64, from: Status, to: Status, set: Change) -> Res<Option<Task>> {
        let now = now_ms();
        let changed = self.db().execute(
            "UPDATE tasks SET status=?3, updated_at=?4,
               started_at = CASE WHEN ?3='RUNNING' THEN ?4 ELSE started_at END,
               completed_at = CASE WHEN ?5 THEN ?4 ELSE completed_at END,
               result=COALESCE(?6,result), data=COALESCE(?7,data), evidence=COALESCE(?8,evidence),
               error=COALESCE(?9,error), recovery=COALESCE(?10,recovery)
             WHERE id=?1 AND status=?2",
            params![id, from.text(), to.text(), now, to.finished(), set.result,
                set.data.map(|d| d.to_string()), set.evidence, set.error, set.recovery]).map_err(oops)?;
        if changed == 0 { Ok(None) } else { self.task(id).map(Some) }
    }

    /// Writes down where a running task stands, without changing its status.
    pub fn keep(&self, id: i64, data: &Value) -> Res<()> {
        self.db().execute("UPDATE tasks SET data=?2, updated_at=?3 WHERE id=?1 AND completed_at IS NULL", params![id, data.to_string(), now_ms()]).map(|_| ()).map_err(oops)
    }

    /// The newest long job, whatever became of it.
    pub fn last_job(&self) -> Res<Option<Task>> {
        self.db().query_row("SELECT * FROM tasks WHERE tool='job.run' ORDER BY id DESC LIMIT 1", [], task_row).optional().map_err(oops)
    }

    pub fn task(&self, id: i64) -> Res<Task> {
        self.db().query_row("SELECT * FROM tasks WHERE id=?1", [id], task_row).map_err(oops)
    }

    pub fn tasks(&self, limit: u32) -> Res<Vec<Task>> {
        let db = self.db();
        let mut q = db.prepare("SELECT * FROM tasks ORDER BY id DESC LIMIT ?1").map_err(oops)?;
        let rows = q.query_map([limit], task_row).map_err(oops)?;
        rows.collect::<Result<_, _>>().map_err(oops)
    }

    pub fn tasks_with(&self, status: Status) -> Res<Vec<i64>> {
        let db = self.db();
        let mut q = db.prepare("SELECT id FROM tasks WHERE status=?1").map_err(oops)?;
        let rows = q.query_map([status.text()], |r| r.get(0)).map_err(oops)?;
        rows.collect::<Result<_, _>>().map_err(oops)
    }

    pub fn clear_finished_tasks(&self) -> Res<usize> {
        self.db().execute(
            "DELETE FROM tasks WHERE status NOT IN ('AWAITING_APPROVAL','RUNNING','VERIFYING')", []).map_err(oops)
    }

    pub fn count_finished_before(&self, id: i64) -> Res<i64> {
        self.db().query_row(
            "SELECT count(*) FROM tasks WHERE id < ?1 AND status NOT IN ('AWAITING_APPROVAL','RUNNING','VERIFYING')",
            [id], |r| r.get(0)).map_err(oops)
    }

    /// Saves a memory. Returns it with `false` when the same text (ignoring case and spacing) already exists.
    pub fn remember(&self, content: &str) -> Res<(Memory, bool)> {
        self.remember_as(content, "fact", None, None, None)
    }

    /// Saves a memory with its category, optional project, application and expiry time.
    pub fn remember_as(&self, content: &str, category: &str, project: Option<&str>, app: Option<&str>, expires_at: Option<i64>) -> Res<(Memory, bool)> {
        let key = content.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        let now = now_ms();
        let retention = if expires_at.is_some() { "until_expiry" } else { "until_deleted" };
        let db = self.db();
        let added = db.execute(
            "INSERT INTO memories(kind,content,content_key,source,confidence,sensitivity,retention,project,approval,created_at,updated_at,category,expires_at,app)
             VALUES('semantic',?1,?2,'owner',1.0,'normal',?3,?4,'approved',?5,?5,?6,?7,?8)
             ON CONFLICT(content_key) DO NOTHING",
            params![content, key, retention, project, now, category, expires_at, app]).map_err(oops)?;
        if added == 0 {
            // The same text updates its kind and expiry instead of making a second copy.
            db.execute(
                "UPDATE memories SET category=?2, expires_at=?3, app=?4, project=?5, retention=?6, updated_at=?7 WHERE content_key=?1",
                params![key, category, expires_at, app, project, retention, now]).map_err(oops)?;
        }
        let memory = db.query_row("SELECT * FROM memories WHERE content_key=?1", [key], memory_row).map_err(oops)?;
        Ok((memory, added == 1))
    }

    /// Every memory that has not expired, newest first. Used for context retrieval and the Memory page.
    pub fn all_memories(&self) -> Res<Vec<Memory>> {
        let now = now_ms();
        let db = self.db();
        let mut q = db.prepare("SELECT * FROM memories WHERE expires_at IS NULL OR expires_at>?1 ORDER BY updated_at DESC, id DESC LIMIT 500").map_err(oops)?;
        let rows = q.query_map([now], memory_row).map_err(oops)?;
        rows.collect::<Result<_, _>>().map_err(oops)
    }

    /// Deletes memories that have expired. Returns how many were removed.
    pub fn forget_expired(&self) -> Res<usize> {
        let now = now_ms();
        let mut db = self.db();
        let tx = db.transaction().map_err(oops)?;
        let gone = tx.execute("DELETE FROM memories WHERE expires_at IS NOT NULL AND expires_at<=?1", [now]).map_err(oops)?;
        tx.commit().map_err(oops)?;
        Ok(gone)
    }

    pub fn memory(&self, id: i64) -> Res<Option<Memory>> {
        self.db().query_row("SELECT * FROM memories WHERE id=?1", [id], memory_row).optional().map_err(oops)
    }

    /// Best match first; an empty query lists the newest.
    pub fn memories(&self, query: &str) -> Res<Vec<Memory>> {
        // Each word becomes a quoted prefix, so FTS5 operators in the text are only ever text.
        let terms: Vec<String> = query
            .split(|c: char| !c.is_alphanumeric() && !('\u{0980}'..='\u{09FF}').contains(&c))
            .filter(|w| !w.is_empty())
            .map(|w| format!("\"{w}\"*"))
            .collect();
        if terms.is_empty() && !query.trim().is_empty() {
            return Ok(vec![]);
        }
        let db = self.db();
        let now = now_ms();
        // Expired temporary instructions are invisible everywhere: retrieval, Memory page and history.
        let sql = if terms.is_empty() {
            "SELECT * FROM memories WHERE ?1='' AND (expires_at IS NULL OR expires_at>?2) ORDER BY updated_at DESC, id DESC LIMIT 200"
        } else {
            "SELECT m.* FROM memories_fts f JOIN memories m ON m.id=f.rowid WHERE memories_fts MATCH ?1 AND (m.expires_at IS NULL OR m.expires_at>?2) ORDER BY f.rank LIMIT 50"
        };
        let mut q = db.prepare(sql).map_err(oops)?;
        let rows = q.query_map(params![terms.join(" OR "), now], memory_row).map_err(oops)?;
        rows.collect::<Result<_, _>>().map_err(oops)
    }

    pub fn add_todo(&self, text: &str, due: Option<i64>) -> Res<Todo> {
        let db = self.db();
        db.query_row(
            "INSERT INTO todos(text,due_at,created_at,updated_at) VALUES(?1,?2,?3,?3) RETURNING *",
            params![text, due, now_ms()], todo_row).map_err(oops)
    }

    pub fn todo(&self, id: i64) -> Res<Option<Todo>> {
        self.db().query_row("SELECT * FROM todos WHERE id=?1", [id], todo_row).optional().map_err(oops)
    }

    /// Open items first, soonest due first, then recently finished ones.
    pub fn todos(&self) -> Res<Vec<Todo>> {
        let db = self.db();
        let mut q = db.prepare(
            "SELECT * FROM todos ORDER BY done_at IS NOT NULL, done_at DESC, due_at IS NULL, due_at, id LIMIT 300").map_err(oops)?;
        let rows = q.query_map([], todo_row).map_err(oops)?;
        rows.collect::<Result<_, _>>().map_err(oops)
    }

    pub fn finish_todo(&self, id: i64, done: bool) -> Res<Option<Todo>> {
        self.db().query_row(
            "UPDATE todos SET done_at=CASE WHEN ?2 THEN COALESCE(done_at,?3) END, updated_at=?3 WHERE id=?1 RETURNING *",
            params![id, done, now_ms()], todo_row).optional().map_err(oops)
    }

    pub fn delete_todo(&self, id: i64) -> Res<bool> {
        Ok(self.db().execute("DELETE FROM todos WHERE id=?1", [id]).map_err(oops)? == 1)
    }

    /// Takes every reminder that has come due. Marking and reading are one statement, so each is announced once.
    pub fn take_due(&self) -> Res<Vec<Todo>> {
        let db = self.db();
        let mut q = db.prepare(
            "UPDATE todos SET notified_at=?1 WHERE due_at<=?1 AND notified_at IS NULL AND done_at IS NULL RETURNING *").map_err(oops)?;
        let rows = q.query_map([now_ms()], todo_row).map_err(oops)?;
        rows.collect::<Result<_, _>>().map_err(oops)
    }

    pub fn add_google_use(&self, day: &str, seconds: u64) -> Res<()> {
        self.db().execute(
            "INSERT INTO google_use VALUES(?1,1,?2)
             ON CONFLICT(day) DO UPDATE SET conversations=conversations+1, seconds=seconds+excluded.seconds",
            params![day, seconds as i64]).map(|_| ()).map_err(oops)
    }

    /// The last 14 days with any use, newest first.
    pub fn google_use(&self) -> Res<Vec<GoogleUse>> {
        let db = self.db();
        let mut q = db.prepare("SELECT day, conversations, seconds FROM google_use ORDER BY day DESC LIMIT 14").map_err(oops)?;
        let rows = q.query_map([], |r| Ok(GoogleUse { day: r.get(0)?, conversations: r.get(1)?, seconds: r.get(2)? })).map_err(oops)?;
        rows.collect::<Result<_, _>>().map_err(oops)
    }

    pub fn documents(&self) -> Res<Vec<Document>> {
        let db = self.db();
        let mut q = db.prepare("SELECT id, path, modified, size FROM documents").map_err(oops)?;
        let rows = q.query_map([], |r| Ok(Document { id: r.get(0)?, path: r.get(1)?, modified: r.get(2)?, size: r.get(3)? })).map_err(oops)?;
        rows.collect::<Result<_, _>>().map_err(oops)
    }

    /// Keeps what was read in a document. Returns whether it is only a copy of another one; then its text isn't kept twice.
    pub fn keep_document(&self, path: &str, modified: i64, size: i64, print: &str, passages: &[(String, String)], problem: Option<&str>) -> Res<bool> {
        let mut db = self.db();
        let tx = db.transaction().map_err(oops)?;
        let old: Option<i64> = tx.query_row("SELECT id FROM documents WHERE path=?1", [path], |r| r.get(0)).optional().map_err(oops)?;
        if let Some(id) = old {
            drop_document(&tx, id)?;
        }
        let first: Option<i64> = if print.is_empty() { None } else { tx.query_row("SELECT id FROM documents WHERE print=?1 AND copy_of IS NULL", [print], |r| r.get(0)).optional().map_err(oops)? };
        tx.execute("INSERT INTO documents(path,modified,size,print,copy_of,problem,read_at) VALUES(?1,?2,?3,?4,?5,?6,?7)", params![path, modified, size, print, first, problem, now_ms()]).map_err(oops)?;
        let id = tx.last_insert_rowid();
        if first.is_none() {
            let mut add = tx.prepare("INSERT INTO passages(document,heading,content) VALUES(?1,?2,?3)").map_err(oops)?;
            for (heading, content) in passages {
                add.execute(params![id, heading, content]).map_err(oops)?;
            }
        }
        tx.commit().map_err(oops)?;
        Ok(first.is_some())
    }

    pub fn forget_document(&self, id: i64) -> Res<()> {
        let mut db = self.db();
        let tx = db.transaction().map_err(oops)?;
        drop_document(&tx, id)?;
        tx.commit().map_err(oops)
    }

    /// The passages that fit best. Every word counts, rare ones more, and headings most.
    pub fn passages(&self, words: &str, limit: u32) -> Res<Vec<crate::knowledge::Found>> {
        const COMMON: &[&str] = &["the", "a", "an", "of", "in", "on", "and", "or", "to", "is", "are", "was", "were", "do", "does", "did", "my", "me", "i", "what", "which", "who", "when", "where", "how", "about", "for", "with", "it", "this", "that", "notes", "documents", "say", "says", "have"];
        let mut seen = std::collections::HashSet::new();
        let terms: Vec<String> = words.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 1 && !COMMON.contains(w) && seen.insert(w.to_string())).take(40)
            // Longer words also match their longer forms.
            .map(|w| if w.chars().count() > 4 { format!("\"{w}\"*") } else { format!("\"{w}\"") }).collect();
        if terms.is_empty() {
            return Ok(vec![]);
        }
        let db = self.db();
        let mut q = db.prepare(
            "SELECT d.path, p.heading, p.content FROM passages_fts f JOIN passages p ON p.id=f.rowid JOIN documents d ON d.id=p.document
             WHERE passages_fts MATCH ?1 ORDER BY bm25(passages_fts, 3.0, 1.0) LIMIT ?2").map_err(oops)?;
        let rows = q.query_map(params![terms.join(" OR "), limit], |r| {
            let path: String = r.get(0)?;
            Ok(crate::knowledge::Found { name: Path::new(&path).file_name().unwrap_or_default().to_string_lossy().into_owned(), path, heading: r.get(1)?, content: r.get(2)? })
        }).map_err(oops)?;
        rows.collect::<Result<_, _>>().map_err(oops)
    }

    /// How much is known from a folder.
    pub fn folder(&self, folder: &str) -> Res<crate::knowledge::Folder> {
        let all = self.documents()?;
        let mine: Vec<&Document> = all.iter().filter(|d| crate::knowledge::under(&d.path, folder)).collect();
        let db = self.db();
        let mut out = crate::knowledge::Folder { path: folder.into(), documents: 0, passages: 0, problems: vec![], missing: !Path::new(folder).is_dir() };
        for d in mine {
            let (count, problem): (i64, Option<String>) = db.query_row("SELECT (SELECT count(*) FROM passages WHERE document=documents.id), problem FROM documents WHERE id=?1", [d.id], |r| Ok((r.get(0)?, r.get(1)?))).map_err(oops)?;
            out.documents += 1;
            out.passages += count;
            if let Some(why) = problem {
                if out.problems.len() < 50 {
                    out.problems.push((Path::new(&d.path).file_name().unwrap_or_default().to_string_lossy().into_owned(), why));
                }
            }
        }
        Ok(out)
    }

    /// Deletes a memory together with the copies of its text in the history of saving it.
    pub fn forget(&self, id: i64) -> Res<bool> {
        let mut db = self.db();
        let tx = db.transaction().map_err(oops)?;
        let deleted = tx.execute("DELETE FROM memories WHERE id=?1", [id]).map_err(oops)? == 1;
        if deleted {
            tx.execute(
                "UPDATE tasks SET request='remember (since forgotten)', args='{}', data=NULL, result='Remembered, and since forgotten.'
                 WHERE tool='memory.save' AND json_extract(data,'$.id')=?1", [id]).map_err(oops)?;
        }
        tx.commit().map_err(oops)?;
        Ok(deleted)
    }
}

#[derive(Clone, Debug)]
pub struct Document {
    pub id: i64,
    pub path: String,
    pub modified: i64,
    pub size: i64,
}

/// Removes a document. When copies of it exist, the first of them takes over its text.
fn drop_document(tx: &rusqlite::Transaction, id: i64) -> Res<()> {
    let heir: Option<i64> = tx.query_row("SELECT id FROM documents WHERE copy_of=?1 ORDER BY id LIMIT 1", [id], |r| r.get(0)).optional().map_err(oops)?;
    match heir {
        Some(heir) => {
            tx.execute("UPDATE passages SET document=?2 WHERE document=?1", [id, heir]).map_err(oops)?;
            tx.execute("UPDATE documents SET copy_of=?2 WHERE copy_of=?1", [id, heir]).map_err(oops)?;
            tx.execute("UPDATE documents SET copy_of=NULL WHERE id=?1", [heir]).map_err(oops)?;
        }
        None => {
            tx.execute("DELETE FROM passages WHERE document=?1", [id]).map_err(oops)?;
        }
    }
    tx.execute("DELETE FROM documents WHERE id=?1", [id]).map(|_| ()).map_err(oops)
}

#[derive(Default)]
pub struct Change {
    pub result: Option<String>,
    pub data: Option<Value>,
    pub evidence: Option<String>,
    pub error: Option<String>,
    pub recovery: Option<String>,
}

fn task_row(r: &Row) -> rusqlite::Result<Task> {
    let status: String = r.get("status")?;
    let json = |s: String| serde_json::from_str(&s).unwrap_or(Value::Null);
    Ok(Task {
        id: r.get("id")?,
        request: r.get("request")?,
        tool: r.get("tool")?,
        args: json(r.get("args")?),
        risk: r.get("risk")?,
        status: serde_json::from_value(Value::String(status)).unwrap_or(Status::Failed),
        progress: None,
        result: r.get("result")?,
        data: r.get::<_, Option<String>>("data")?.map(json),
        evidence: r.get("evidence")?,
        error: r.get("error")?,
        recovery: r.get("recovery")?,
        created_at: r.get("created_at")?,
        started_at: r.get("started_at")?,
        updated_at: r.get("updated_at")?,
        completed_at: r.get("completed_at")?,
        origin: r.get("origin")?,
    })
}

fn todo_row(r: &Row) -> rusqlite::Result<Todo> {
    Ok(Todo {
        id: r.get("id")?,
        text: r.get("text")?,
        due_at: r.get("due_at")?,
        notified_at: r.get("notified_at")?,
        done_at: r.get("done_at")?,
        created_at: r.get("created_at")?,
        updated_at: r.get("updated_at")?,
    })
}

fn memory_row(r: &Row) -> rusqlite::Result<Memory> {
    Ok(Memory {
        id: r.get("id")?,
        kind: r.get("kind")?,
        content: r.get("content")?,
        source: r.get("source")?,
        confidence: r.get("confidence")?,
        sensitivity: r.get("sensitivity")?,
        retention: r.get("retention")?,
        project: r.get("project")?,
        approval: r.get("approval")?,
        created_at: r.get("created_at")?,
        updated_at: r.get("updated_at")?,
        category: r.get("category")?,
        expires_at: r.get("expires_at")?,
        app: r.get("app")?,
    })
}
