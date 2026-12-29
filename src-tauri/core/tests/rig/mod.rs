//! What the tests share: a JARVIS with a folder of its own, and a pretend Google on this computer.
#![allow(dead_code)]
pub use jarvis_core::{
    config::Config,
    engine::{Engine, Event},
    store::{Status, Task},
};
pub use std::{
    fs,
    path::{Path, PathBuf},
    sync::{atomic::{AtomicU32, Ordering}, mpsc, Arc, Mutex},
    time::{Duration, Instant},
};

pub struct Rig {
    pub dir: PathBuf,
    pub engine: Arc<Engine>,
    pub events: Mutex<mpsc::Receiver<Task>>,
    /// The pages that would have been opened. Tests never open them in the owner's browser unless they say so.
    pub pages: Arc<Mutex<Vec<String>>>,
}

pub static NEXT: AtomicU32 = AtomicU32::new(0);

pub fn open(dir: &Path) -> (Arc<Engine>, mpsc::Receiver<Task>) {
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let engine = Engine::open(dir, Box::new(move |e| {
        if let Event::Task(t) = e {
            let _ = tx.lock().unwrap().send(t.clone());
        }
    })).unwrap();
    (engine, rx)
}

impl Rig {
    pub fn new() -> Rig {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("jarvis-test-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (engine, rx) = open(&dir);
        let rig = Rig { dir, engine, events: Mutex::new(rx), pages: Arc::default() };
        rig.catch_pages();
        // Fixed phrases only, so results never depend on what the AI feels like saying.
        rig.configure(|c| c.ai_enabled = false);
        rig
    }
    pub fn catch_pages(&self) {
        let pages = self.pages.clone();
        self.engine.send_pages_to(Some(Box::new(move |url| { pages.lock().unwrap().push(url.into()); Ok(()) })));
    }
    pub fn files(&self, count: usize) {
        let root = self.dir.join("files");
        for i in 0..count {
            let folder = root.join(format!("d{}", i / 500));
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join(format!("note-{i}.txt")), "").unwrap();
        }
        self.configure(|c| c.approved_folders = vec![root.display().to_string()]);
    }
    pub fn configure(&self, edit: impl FnOnce(&mut Config)) {
        let mut c = self.engine.config();
        edit(&mut c);
        self.engine.set_config(c).unwrap();
    }
    pub fn wait(&self, id: i64) -> Task {
        let end = Instant::now() + Duration::from_secs(20);
        while Instant::now() < end {
            if let Ok(t) = self.events.lock().unwrap().recv_timeout(Duration::from_secs(1)) {
                if t.id == id && t.status.finished() {
                    return t;
                }
            }
        }
        panic!("task {id} never finished");
    }
    pub fn ask(&self, text: &str) -> Task {
        let t = self.engine.submit(text).unwrap();
        self.wait(t.id)
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Google's side of a conversation, played by this test on this computer.
pub type Google = tungstenite::WebSocket<std::net::TcpStream>;

pub fn tell(google: &mut Google, message: serde_json::Value) {
    // The real service sends its JSON in binary frames.
    google.send(tungstenite::Message::binary(message.to_string().into_bytes())).unwrap();
}

/// The next message that isn't microphone sound.
pub fn next(google: &mut Google) -> serde_json::Value {
    loop {
        let message: serde_json::Value = serde_json::from_slice(&google.read().unwrap().into_data()).unwrap();
        if message["realtimeInput"].get("audio").is_none() {
            return message;
        }
    }
}

pub fn result(message: &serde_json::Value) -> String {
    message["toolResponse"]["functionResponses"][0]["response"]["result"].as_str().unwrap_or_else(|| panic!("{message}")).to_string()
}

/// A pretend Google for typed requests: answers each request with the next of these, and keeps what it was sent.
pub fn typed_google(answers: Vec<(u16, String)>) -> Arc<Mutex<Vec<(String, serde_json::Value)>>> {
    slow_google(answers.into_iter().map(|a| (0, a)).collect()).1
}

/// The same, thinking for some milliseconds before each answer.
pub fn slow_google(answers: Vec<(u64, (u16, String))>) -> ((), Arc<Mutex<Vec<(String, serde_json::Value)>>>) {
    use std::io::{BufRead, BufReader, Read, Write};
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    std::env::set_var("JARVIS_GOOGLE_ADDRESS", format!("http://{}", server.local_addr().unwrap()));
    let asked = Arc::new(Mutex::new(vec![]));
    let kept = asked.clone();
    std::thread::spawn(move || {
        for (wait, (code, body)) in answers {
            let mut stream = server.accept().unwrap().0;
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let (mut head, mut size) = (String::new(), 0);
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
                    size = n.trim().parse().unwrap();
                }
                if line == "\r\n" { break }
                head += &line;
            }
            let mut sent = vec![0; size];
            reader.read_exact(&mut sent).unwrap();
            kept.lock().unwrap().push((head, serde_json::from_slice(&sent).unwrap()));
            std::thread::sleep(Duration::from_millis(wait));
            write!(stream, "HTTP/1.1 {code} X\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
    });
    ((), asked)
}

pub fn says(parts: serde_json::Value) -> (u16, String) {
    (200, format!("data: {}\r\n\r\n", serde_json::json!({"candidates": [{"content": {"role": "model", "parts": parts}}]})))
}

/// Both tests of Google share its address through the environment, so they can't run at the same time.
pub static ONE_GOOGLE: Mutex<()> = Mutex::new(());

pub fn calls(all: &[(&str, serde_json::Value)]) -> (u16, String) {
    says(all.iter().map(|(name, args)| serde_json::json!({"functionCall": {"name": name, "args": args}})).collect())
}

/// Starts talking with a pretend Google. Returns its side, ready for the first words, and everything the owner would hear
/// and see, as text.
pub fn talk(rig: &Rig) -> (Google, mpsc::Receiver<String>) {
    use jarvis_core::live::Output;
    rig.engine.set_google_key(Some("pretend-key-000000000082")).unwrap();
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    std::env::set_var("JARVIS_LIVE_ADDRESS", format!("ws://{}/live", server.local_addr().unwrap()));
    let (tx, seen) = mpsc::channel();
    let show = move |o: Output| {
        let _ = tx.send(match o {
            Output::Listening => "listening".to_string(),
            Output::Reconnecting => "reconnecting".into(),
            Output::Sound(s) => format!("sound {}", s.len()),
            Output::Interrupted => "interrupted".into(),
            Output::Said { owner, jarvis } => format!("{owner} | {jarvis}"),
            Output::Instead(said) => format!("instead {said}"),
            Output::Over => "over".into(),
        });
    };
    rig.engine.go_live(false, show, |_| ()).unwrap();
    (answer(&server), seen)
}

/// Google's side of the next connection.
pub fn answer(server: &std::net::TcpListener) -> Google {
    let mut google = tungstenite::accept(server.accept().unwrap().0).unwrap();
    next(&mut google);
    tell(&mut google, serde_json::json!({"setupComplete": {}}));
    google
}
