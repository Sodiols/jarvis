//! A live spoken conversation with Google's Gemini Live API. Sound goes both ways over one encrypted connection.
//! Google can only ask for the listed actions; the engine decides whether they run.
//! Protocol: https://aistudio.google.com/docs/live-api/get-started-websocket
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde_json::{json, Value};
use std::{
    io,
    net::TcpStream,
    sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError},
    time::{Duration, Instant},
};
use crate::{
    steer::{Decision, Steerer},
    store::Status,
    truth::{self, Did, Ledger},
};
use tungstenite::{stream::MaybeTlsStream, Error, Message, WebSocket};

pub const ADDRESS: &str =
    "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent";
pub const MODEL: &str = "models/gemini-4-live";
/// Nobody has spoken for this long, so the microphone should not keep streaming.
pub const QUIET: Duration = Duration::from_secs(3 * 60);
const READY_LIMIT: Duration = Duration::from_secs(15);
const ANSWER_LIMIT: Duration = Duration::from_secs(20);
/// How long after an answer its last words may still come.
const TRAILING: Duration = Duration::from_millis(80);

/// These only find something out, and take a while. He can go on talking, and tells what he found when nobody speaks.
const SLOW: &[&str] = &["look_up", "read_page", "look_at_screen", "look_in_documents", "find_files"];

fn slow(name: &str) -> bool {
    SLOW.contains(&name)
}

/// What the window can send in.
pub enum Input {
    /// 16-bit mono sound at 16 kHz.
    Sound(Vec<u8>),
    /// Something the owner typed or pressed while talking.
    Text(String),
    /// News he should mention once nobody is speaking, such as a finished job.
    Note(String),
    /// Something he should know without answering it, such as what the owner typed meanwhile.
    Context(String),
    /// The window in use as it looks now, as a JPEG. Only while the owner shares it.
    Frame(Vec<u8>),
    Stop,
}

pub enum Output<'a> {
    Listening,
    /// The connection broke and is being made again.
    Reconnecting,
    /// 16-bit mono sound at 24 kHz.
    Sound(Vec<u8>),
    /// The owner spoke over the answer, so stop playing it.
    Interrupted,
    /// What has been said so far in this exchange.
    Said { owner: &'a str, jarvis: &'a str },
    /// What he was about to say wasn't true, so this is to be said instead, word for word.
    Instead(&'a str),
    /// His answer is over. What is heard after this belongs to the next one.
    Over,
}

/// The parts of JARVIS a conversation needs. The engine provides them; tests can stand in.
pub trait Host {
    fn output(&self, event: Output);
    /// Starts an action. Returns an id to watch, or why it can't be done.
    fn act(&self, name: &str, args: &Value, request: &str) -> Result<i64, String>;
    /// The result once an action has settled, and whether it is only waiting for permission.
    fn outcome(&self, id: i64) -> Option<(String, bool)>;
    fn record(&self, owner: &str, jarvis: &str);
    /// The sentence so far, while it is still being spoken, and how it steers the work at hand. The host decides what
    /// may run; this is only the reading of the words.
    fn steer(&self, _decision: &Decision, _owner: &str) {}
    /// How an action ended, and whether it is one that can change something.
    fn ended(&self, id: i64) -> (Status, bool);
    /// Called all the time, for things that depend on how long ago somebody spoke.
    fn tick(&self) {}
}

/// Why a conversation ended, in words for the owner.
#[derive(Debug, PartialEq)]
pub enum End {
    Stopped,
    Quiet,
    /// The key was refused. Trying again won't help.
    BadKey,
    /// The free allowance is used up for now.
    Limit,
    Lost(String),
}

impl End {
    pub fn message(&self) -> Option<String> {
        match self {
            End::Stopped => None,
            End::Quiet => Some("It was quiet for a while, so I stopped listening.".into()),
            End::BadKey => Some("Google did not accept the key. Check it in Settings.".into()),
            End::Limit => Some("Google's free allowance is used up for now. I'm using the offline voice until it resets.".into()),
            End::Lost(why) => Some(format!("The connection to Google ended: {why}. I'm using the offline voice for now.")),
        }
    }
}

pub type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

/// Tests use a pretend server on this computer. Any other address is refused, so the key can only go to Google.
pub fn address() -> String {
    match std::env::var("JARVIS_LIVE_ADDRESS") {
        Ok(a) if a.starts_with("ws://127.0.0.1:") => a,
        _ => ADDRESS.into(),
    }
}

/// A short read limit lets one thread both listen and send.
pub fn impatient(socket: &mut Socket) -> io::Result<()> {
    let stream = match socket.get_ref() {
        MaybeTlsStream::Plain(s) => s,
        MaybeTlsStream::NativeTls(s) => s.get_ref(),
        _ => return Err(io::ErrorKind::Unsupported.into()),
    };
    let _ = stream.set_nodelay(true);
    stream.set_read_timeout(Some(Duration::from_millis(15)))
}

/// Holds his voice back while it is about work, until his words have been compared with what happened. Ordinary talk goes
/// straight through, and is cut off if it turns into a claim.
#[derive(Default)]
struct Gate {
    sound: Vec<Vec<u8>>,
    /// Nothing more of this answer may be heard.
    cut: bool,
    did: Vec<Did>,
}

impl Gate {
    /// Whether an answer to these words has to wait for its end. Also when the words haven't arrived yet: sound can come
    /// before the transcript, and what was asked isn't known then.
    fn waits(&self, owner: &str, pending: bool) -> bool {
        // What he found out for somebody who has gone on talking comes without new words of theirs, and is ordinary talk.
        let unknown = owner.trim().is_empty() && self.did.is_empty();
        pending || self.did.iter().any(|d| d.effect) || unknown || truth::wants_action(owner)
    }

    fn hear(&mut self, sound: Vec<u8>, waits: bool, host: &dyn Host) {
        if self.cut {
            return;
        }
        if waits { self.sound.push(sound) } else {
            self.flush(host);
            host.output(Output::Sound(sound));
        }
    }

    fn flush(&mut self, host: &dyn Host) {
        for held in self.sound.drain(..) {
            host.output(Output::Sound(held));
        }
    }

    /// Lets a finished answer out if it is true. Otherwise returns what has to be said instead.
    fn settle(&mut self, owner: &str, jarvis: &str, pending: usize, host: &dyn Host) -> Option<String> {
        if self.cut {
            return None;
        }
        let mut did = self.did.clone();
        // Something else can be talked about while work goes on. Only a word about its end would be early.
        if pending > 0 && truth::claims_success(jarvis) {
            did.push(Did { what: "pending".into(), result: "Not confirmed. It isn't finished yet.".into(), status: Status::Unverified, effect: true });
        }
        let unheard = jarvis.trim().is_empty() && !self.sound.is_empty() && !owner.trim().is_empty() && truth::wants_action(owner);
        let (said, _) = if unheard { (truth::account(&did), Status::Unverified) } else { truth::told(jarvis.trim(), owner, &did) };
        if !unheard && said == jarvis.trim() {
            self.flush(host);
            return None;
        }
        self.sound.clear();
        // Without words for his sound there is nothing to compare, and without work nothing to tell.
        let said = if said.is_empty() { "I can't confirm that. Look at the screen, or ask me again.".to_string() } else { said.split("\n\n").next().unwrap_or("").to_string() };
        Some(said)
    }

    fn clear(&mut self) {
        self.sound.clear();
        self.cut = false;
    }

    /// Ends an answer: its sound comes out if it is true, and what is true is said instead if it isn't.
    fn conclude(&mut self, owner: &str, jarvis: &mut String, pending: usize, host: &dyn Host) {
        if let Some(said) = self.settle(owner, jarvis, pending, host) {
            *jarvis = said;
            host.output(Output::Instead(jarvis));
        }
        host.output(Output::Said { owner: owner.trim(), jarvis: jarvis.trim() });
        *self = Gate::default();
    }
}

struct Waiting {
    task: i64,
    call: String,
    name: String,
    /// The action with its details.
    what: String,
    since: Instant,
    /// Google was already told that this needs permission.
    told: bool,
}

pub struct Setup {
    pub address: String,
    pub key: String,
    pub rules: String,
    pub voice: String,
    pub actions: Value,
    /// Earlier (request, answer) pairs, so a conversation can move from typing to talking.
    pub before: Vec<(String, String)>,
    /// Names the owner is likely to say, to help the transcript.
    pub names: Vec<String>,
    /// After how long without a word it ends by itself.
    pub quiet: Duration,
}

/// What outlives a single connection.
struct Talk {
    resume: Option<String>,
    /// How much is asked for when connecting: everything, only what has long been accepted, or no language for the transcript.
    wishes: u8,
    waiting: Vec<Waiting>,
    notes: Vec<String>,
    /// What to tell him without wanting an answer.
    context: Vec<String>,
    /// The actions asked for since the owner last spoke: Google's number for it, the action with its details, and the task.
    asked: Vec<(String, String, i64)>,
    /// The connection broke since the owner last spoke, so Google may ask for the same thing again.
    broke: bool,
    /// When Google last became ready. None until it has once.
    ready: Option<Instant>,
}

pub fn talk(setup: &Setup, input: &Receiver<Input>, host: &dyn Host) -> End {
    /// How often a broken connection is made again before giving up.
    const TRIES: u32 = 4;
    let mut t = Talk { resume: None, wishes: 2, waiting: vec![], notes: vec![], context: vec![], asked: vec![], broke: false, ready: None };
    let mut tries = 0;
    loop {
        let began = Instant::now();
        match connection(setup, &mut t, input, host) {
            Ok(Next::Simpler) => continue,
            // Google closes long connections on purpose; the conversation continues on a new one.
            Ok(Next::Resume) if t.resume.is_some() => {}
            Ok(Next::Resume) => return End::Lost("Google closed it".into()),
            Err(End::Lost(why)) if t.ready.is_some() => {
                // A connection that had held for a while starts the count again.
                tries = if t.ready.is_some_and(|at| at > began) && began.elapsed() > Duration::from_secs(20) { 1 } else { tries + 1 };
                if tries > TRIES {
                    return End::Lost(why);
                }
                host.output(Output::Reconnecting);
                let until = Instant::now() + Duration::from_millis(400 * 2u64.pow(tries - 1));
                while Instant::now() < until {
                    match input.recv_timeout(until.saturating_duration_since(Instant::now())) {
                        Ok(Input::Stop) | Err(RecvTimeoutError::Disconnected) => return End::Stopped,
                        Ok(Input::Text(text) | Input::Note(text)) => t.notes.push(text),
                        Ok(Input::Context(text)) => t.context.push(text),
                        // Old sound would only be heard too late.
                        Ok(Input::Sound(_) | Input::Frame(_)) | Err(RecvTimeoutError::Timeout) => {}
                    }
                }
            }
            Err(end) => return end,
        }
        t.broke = true;
        // A new connection doesn't know the questions of the old one, so their answers go as news.
        for w in &mut t.waiting {
            w.told = true;
        }
    }
}

/// Why a connection should be opened again.
enum Next {
    Resume,
    /// Google refused how the conversation was to be set up, so ask for less.
    Simpler,
}

/// Runs one connection.
fn connection(setup: &Setup, t: &mut Talk, input: &Receiver<Input>, host: &dyn Host) -> Result<Next, End> {
    let Talk { resume, wishes, waiting, notes, context, asked, broke, ready: since } = t;
    let (mut socket, _) = tungstenite::connect(format!("{}?key={}", setup.address, setup.key)).map_err(why)?;
    impatient(&mut socket).map_err(|e| End::Lost(e.to_string()))?;
    // Without a language, Google guesses one from the accent, and guessed Hindi for the owner's English.
    // Indian English is the closest to a Bangladeshi accent that it knows.
    let transcript = match *wishes {
        2 => json!({ "languageCodes": ["en-IN", "en-US"], "customVocabulary": setup.names }),
        1 => json!({ "languageCodes": ["en-US"], "customVocabulary": setup.names.iter().take(12).collect::<Vec<_>>() }),
        _ => json!({}),
    };
    let mut wanted = json!({ "setup": {
        "model": MODEL,
        "generationConfig": { "responseModalities": ["AUDIO"], "speechConfig": {
            "voiceConfig": { "prebuiltVoiceConfig": { "voiceName": setup.voice } }, "languageCode": "en-US" } },
        "systemInstruction": { "parts": [{ "text": setup.rules }] },
        "tools": [{ "functionDeclarations": setup.actions }],
        "inputAudioTranscription": transcript, "outputAudioTranscription": {},
        "contextWindowCompression": { "slidingWindow": {} },
        "sessionResumption": resume.as_ref().map_or(json!({}), |h| json!({ "handle": h })),
    }});
    if *wishes == 2 {
        // Google waits about 800 ms before it takes a pause for the end. Shorter feels like talking, and leaves room to think.
        wanted["setup"]["realtimeInputConfig"] = json!({ "automaticActivityDetection": { "silenceDurationMs": 600, "prefixPaddingMs": 100 } });
    }
    send(&mut socket, wanted)?;

    let (mut ready, mut owner, mut jarvis) = (false, String::new(), String::new());
    let mut steerer = Steerer::default();
    let mut early: Vec<Vec<u8>> = vec![];
    // Only the newest one: an older picture is already wrong.
    let mut frame: Option<Vec<u8>> = None;
    let mut acted = false;
    let mut last_words = Instant::now();
    let mut last_sound = Instant::now();
    let mut gate = Gate::default();
    // Google says at once when an answer is made, but calls the turn complete only after the time it takes to play it. What
    // is held back must not wait for that. The words can come a little later than their sound.
    let (mut made, mut said_at, mut concluded): (Option<Instant>, Instant, bool) = (None, Instant::now(), false);
    loop {
        host.tick();
        if made.is_some_and(|at| at.elapsed() > TRAILING) && said_at.elapsed() > TRAILING && !jarvis.trim().is_empty() && !concluded {
            gate.conclude(&owner, &mut jarvis, waiting.iter().filter(|w| !w.told && !slow(&w.name)).count(), host);
            (made, concluded) = (None, true);
        }
        loop {
            match input.try_recv() {
                Ok(Input::Sound(pcm)) => early.push(pcm),
                Ok(Input::Text(text)) if ready => {
                    last_words = Instant::now();
                    if !jarvis.is_empty() {
                        host.output(Output::Interrupted);
                    }
                    owner = text.clone();
                    jarvis.clear();
                    acted = false;
                    gate = Gate::default();
                    (made, concluded) = (None, false);
                    (*broke, *asked) = (false, vec![]);
                    host.output(Output::Said { owner: &owner, jarvis: "" });
                    send(&mut socket, json!({ "realtimeInput": { "text": text } }))?;
                }
                Ok(Input::Text(text) | Input::Note(text)) => notes.push(text),
                Ok(Input::Context(text)) => context.push(text),
                Ok(Input::Frame(jpeg)) => frame = Some(jpeg),
                Ok(Input::Stop) | Err(TryRecvError::Disconnected) => {
                    if !owner.is_empty() && !acted && gate.sound.is_empty() {
                        host.record(&owner, &jarvis);
                    }
                    let _ = socket.close(None);
                    let _ = socket.flush();
                    return Err(End::Stopped);
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        // Until Google is ready, sound is kept instead of lost.
        if ready {
            // Google hangs up after two minutes without anything, and a closed microphone sends nothing.
            if early.is_empty() && last_sound.elapsed() > Duration::from_secs(40) {
                early.push(vec![0; 3200]);
            }
            for pcm in early.drain(..) {
                last_sound = Instant::now();
                send(&mut socket, json!({ "realtimeInput": { "audio": { "data": BASE64.encode(pcm), "mimeType": "audio/pcm;rate=16000" } } }))?;
            }
            if let Some(jpeg) = frame.take() {
                send(&mut socket, json!({ "realtimeInput": { "video": { "data": BASE64.encode(jpeg), "mimeType": "image/jpeg" } } }))?;
            }
            // This would cut him off in the middle of a sentence.
            if !context.is_empty() && jarvis.is_empty() && gate.sound.is_empty() {
                let turns: Vec<Value> = context.drain(..).map(|c| json!({ "role": "user", "parts": [{ "text": c }] })).collect();
                send(&mut socket, json!({ "clientContent": { "turns": turns, "turnComplete": false } }))?;
            }
            // Not while somebody is speaking: news can wait for the end of a sentence.
            if owner.is_empty() && jarvis.is_empty() {
                for note in notes.drain(..) {
                    last_words = Instant::now();
                    send(&mut socket, json!({ "realtimeInput": { "text": note } }))?;
                }
            }
        } else if last_words.elapsed() > READY_LIMIT {
            return Err(End::Lost("Google did not answer".into()));
        }
        if last_words.elapsed() > setup.quiet && waiting.is_empty() {
            let _ = socket.close(None);
            return Err(End::Quiet);
        }
        report(&mut socket, waiting, &mut gate.did, host)?;

        let text = match socket.read() {
            Ok(Message::Text(t)) => t.to_string(),
            Ok(Message::Binary(b)) => String::from_utf8_lossy(&b).into_owned(),
            Ok(Message::Close(frame)) => {
                let (code, reason) = frame.map_or((1000, String::new()), |f| (u16::from(f.code), f.reason.to_string()));
                if !ready && *wishes > 0 && code == 1007 {
                    *wishes -= 1;
                    return Ok(Next::Simpler);
                }
                return if code == 1000 || (resume.is_some() && code == 1001) { Ok(Next::Resume) } else { Err(refusal(&reason)) };
            }
            Ok(_) => continue,
            Err(Error::Io(e)) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => continue,
            Err(e) => return Err(why(e)),
        };
        let Ok(event) = serde_json::from_str::<Value>(&text) else { continue };
        if event.get("setupComplete").is_some() {
            ready = true;
            *since = Some(Instant::now());
            // A resumed conversation already knows this.
            if resume.is_none() && !setup.before.is_empty() {
                let turns: Vec<Value> = setup.before.iter().flat_map(|(asked, answered)| [json!({ "role": "user", "parts": [{ "text": asked }] }), json!({ "role": "model", "parts": [{ "text": answered }] })]).collect();
                send(&mut socket, json!({ "clientContent": { "turns": turns, "turnComplete": false } }))?;
            }
            host.output(Output::Listening);
        }
        if let Some(error) = event.get("error") {
            return Err(refusal(error["message"].as_str().unwrap_or("")));
        }
        if event["sessionResumptionUpdate"]["resumable"] == true {
            *resume = event["sessionResumptionUpdate"]["newHandle"].as_str().map(String::from).or(resume.take());
        }
        if event.get("goAway").is_some() && resume.is_some() && waiting.is_empty() {
            let _ = socket.close(None);
            return Ok(Next::Resume);
        }
        let content = &event["serverContent"];
        if content["interrupted"] == true {
            gate.clear();
            host.output(Output::Interrupted);
        }
        // Google forgot the question, but what was begun goes on, and how it ends is told as news.
        for id in event["toolCallCancellation"]["ids"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            waiting.iter_mut().filter(|w| w.call == id).for_each(|w| w.told = true);
        }
        for part in content["modelTurn"]["parts"].as_array().into_iter().flatten() {
            if let Some(sound) = part["inlineData"]["data"].as_str().and_then(|d| BASE64.decode(d).ok()) {
                gate.hear(sound, gate.waits(&owner, waiting.iter().any(|w| !slow(&w.name))), host);
            }
        }
        let heard = content["inputTranscription"]["text"].as_str().unwrap_or("");
        let said = content["outputTranscription"]["text"].as_str().unwrap_or("");
        if !heard.is_empty() || !said.is_empty() {
            // New words from the owner after an answer begin the next exchange.
            if !heard.is_empty() && !jarvis.is_empty() {
                if !owner.is_empty() && !acted {
                    host.record(&owner, &jarvis);
                }
                (owner, jarvis, acted) = (String::new(), String::new(), false);
                steerer.reset();
            }
            if !heard.is_empty() && owner.is_empty() {
                acted = false;
                (made, concluded) = (None, false);
                gate = Gate { sound: std::mem::take(&mut gate.sound), ..Gate::default() };
                (*broke, *asked) = (false, vec![]);
            }
            if !said.is_empty() {
                said_at = Instant::now();
            }
            owner += heard;
            if !heard.is_empty() {
                // A sentence that is still growing steers the work at hand about every three words. A partial ending in
                // the middle of a word is never sent.
                let boundary = owner.ends_with(char::is_whitespace) || owner.ends_with(['.', '!', '?', ',']);
                let decision = steerer.on_partial(&owner, boundary);
                if decision != Decision::None {
                    host.steer(&decision, owner.trim());
                }
            }
            jarvis += said;
            last_words = Instant::now();
            let waits = gate.waits(&owner, waiting.iter().any(|w| !slow(&w.name)));
            if !waits && !gate.cut {
                // Ordinary talk that turns into a claim is stopped where it is.
                if truth::claims(&jarvis) && !gate.did.iter().any(|d| !d.effect) {
                    gate.clear();
                    gate.cut = true;
                    host.output(Output::Interrupted);
                    let (said, _) = truth::told(jarvis.trim(), &owner, &gate.did);
                    jarvis = said;
                    host.output(Output::Instead(&jarvis));
                } else {
                    gate.flush(host);
                }
            }
            let shown = if waits { "" } else { jarvis.trim() };
            host.output(Output::Said { owner: owner.trim(), jarvis: shown });
        }
        for call in event["toolCall"]["functionCalls"].as_array().into_iter().flatten() {
            let (name, id) = (call["name"].as_str().unwrap_or(""), call["id"].as_str().unwrap_or(""));
            last_words = Instant::now();
            // What he said before asking for something was only the way there.
            if !gate.sound.is_empty() {
                if truth::claims_success(&jarvis) { gate.sound.clear() } else { gate.flush(host) }
            }
            jarvis.clear();
            let what = Ledger::key(name, &call["args"]);
            // The same call again is the same action, not a second one: Google repeats itself after a lost connection, and
            // "ten less" twice would be twenty.
            let adds_up = name == "change_value" && call["args"].to_string().contains("\"by\"");
            let before = asked.iter().find(|(call, key, _)| (!id.is_empty() && call == id) || ((*broke || adds_up) && *key == what)).map(|a| a.2);
            let begun = match before { Some(task) => Ok(task), None => Ledger(gate.did.clone()).refuse(name, &call["args"]).map_or_else(|| host.act(name, &call["args"], owner.trim()), Err) };
            match begun {
                Ok(task) => {
                    acted = true;
                    if before.is_none() { asked.push((id.into(), what.clone(), task)); }
                    waiting.push(Waiting { task, call: id.into(), name: name.into(), what, since: Instant::now(), told: false });
                }
                Err(e) if e.starts_with("Not done.") => answer(&mut socket, id, name, &e)?,
                Err(e) => answer(&mut socket, id, name, &format!("Not done. {e}"))?,
            }
        }
        if content["generationComplete"] == true && !concluded {
            made = Some(Instant::now());
        }
        if content["turnComplete"] == true {
            if !concluded && (!jarvis.trim().is_empty() || !gate.sound.is_empty()) {
                gate.conclude(&owner, &mut jarvis, waiting.iter().filter(|w| !w.told && !slow(&w.name)).count(), host);
            }
            (made, concluded) = (None, false);
            if !owner.is_empty() && !jarvis.is_empty() && !acted {
                host.record(owner.trim(), jarvis.trim());
            }
            // The last few words that did not reach a three-word boundary go with the final sentence.
            let decision = steerer.on_final(&owner);
            if decision != Decision::None {
                host.steer(&decision, owner.trim());
            }
            (owner, jarvis, acted) = (String::new(), String::new(), false);
            host.output(Output::Over);
        }
    }
}

/// Says one line in a voice, in a short conversation of its own. Returns 16-bit mono sound at 24 kHz.
pub fn sample(key: &str, voice: &str, name: &str) -> Result<Vec<u8>, String> {
    let ended = |e: End| e.message().unwrap_or_else(|| "It ended early.".into());
    let (mut socket, _) = tungstenite::connect(format!("{}?key={key}", address())).map_err(|e| ended(why(e)))?;
    impatient(&mut socket).map_err(|_| "The connection type is not supported.".to_string())?;
    send(&mut socket, json!({ "setup": { "model": MODEL, "generationConfig": { "responseModalities": ["AUDIO"], "speechConfig": { "voiceConfig": { "prebuiltVoiceConfig": { "voiceName": voice } }, "languageCode": "en-US" } },
        "systemInstruction": { "parts": [{ "text": "Say exactly what you are asked to say, warmly, and nothing else." }] } } })).map_err(ended)?;
    let (began, mut sound) = (Instant::now(), vec![]);
    while began.elapsed() < Duration::from_secs(20) {
        let text = match socket.read() {
            Ok(Message::Text(t)) => t.to_string(),
            Ok(Message::Binary(b)) => String::from_utf8_lossy(&b).into_owned(),
            Ok(Message::Close(frame)) => return Err(ended(refusal(&frame.map_or(String::new(), |f| f.reason.to_string())))),
            Ok(_) => continue,
            Err(Error::Io(e)) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => continue,
            Err(e) => return Err(ended(why(e))),
        };
        let Ok(event) = serde_json::from_str::<Value>(&text) else { continue };
        if event.get("setupComplete").is_some() {
            send(&mut socket, json!({ "clientContent": { "turns": [{ "role": "user", "parts": [{ "text": format!("Say: Hello {name}. This is how I sound.") }] }], "turnComplete": true } })).map_err(ended)?;
        }
        let content = &event["serverContent"];
        sound.extend(content["modelTurn"]["parts"].as_array().into_iter().flatten().filter_map(|p| p["inlineData"]["data"].as_str().and_then(|d| BASE64.decode(d).ok())).flatten());
        if content["turnComplete"] == true && !sound.is_empty() {
            let _ = socket.close(None);
            let _ = socket.flush();
            return Ok(sound);
        }
    }
    Err("Google took too long.".into())
}

/// Tells Google how its actions turned out.
fn report(socket: &mut Socket, waiting: &mut Vec<Waiting>, did: &mut Vec<Did>, host: &dyn Host) -> Result<(), End> {
    let mut left = vec![];
    for mut w in waiting.drain(..) {
        if let Some((result, false)) = host.outcome(w.task) {
            let (status, effect) = host.ended(w.task);
            did.push(Did { what: w.what.clone(), result, status, effect });
        }
        match host.outcome(w.task) {
            Some((_, true)) if w.told => left.push(w),
            Some((_, true)) => {
                answer(socket, &w.call, &w.name, "Not done yet. It is waiting for the owner to say \"allow\" or \"no\", or to press it on the screen.")?;
                w.told = true;
                left.push(w);
            }
            Some((result, false)) if w.told => {
                send(socket, json!({ "realtimeInput": { "text": format!("[JARVIS] The owner answered. Result: {result}") } }))?
            }
            Some((result, false)) => answer(socket, &w.call, &w.name, &result)?,
            None if !w.told && w.since.elapsed() > if slow(&w.name) { 5 * ANSWER_LIMIT } else { ANSWER_LIMIT } => {
                answer(socket, &w.call, &w.name, "Still working. The result will appear on the screen.")?
            }
            None => left.push(w),
        }
    }
    *waiting = left;
    Ok(())
}

fn answer(socket: &mut Socket, id: &str, name: &str, result: &str) -> Result<(), End> {
    let mut one = json!({ "id": id, "name": name, "response": { "result": result } });
    if slow(name) {
        one["scheduling"] = json!("WHEN_IDLE");
    }
    send(socket, json!({ "toolResponse": { "functionResponses": [one] } }))
}

fn send(socket: &mut Socket, message: Value) -> Result<(), End> {
    match socket.send(Message::text(message.to_string())) {
        // Kept by the library and sent with the next write.
        Err(Error::Io(e)) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => Ok(()),
        other => other.map_err(why),
    }
}

/// Explains a failure without ever repeating the address, which contains the key.
fn why(e: Error) -> End {
    match e {
        Error::Http(r) => match r.status().as_u16() {
            400 | 401 | 403 => End::BadKey,
            429 => End::Limit,
            code => End::Lost(format!("Google answered with error {code}")),
        },
        Error::Io(e) => End::Lost(match e.kind() {
            io::ErrorKind::ConnectionRefused | io::ErrorKind::TimedOut => "Google could not be reached".into(),
            _ => "the internet connection failed".into(),
        }),
        Error::Tls(_) => End::Lost("a secure connection could not be made".into()),
        _ => End::Lost("the connection broke".into()),
    }
}

fn refusal(reason: &str) -> End {
    let lower = reason.to_lowercase();
    if lower.contains("api key") || lower.contains("api_key") || lower.contains("permission") || lower.contains("unauthenticated") {
        End::BadKey
    } else if ["quota", "exhausted", "rate limit", "billing"].iter().any(|w| lower.contains(w)) {
        End::Limit
    } else if reason.is_empty() {
        End::Lost("Google gave no reason".into())
    } else {
        End::Lost(reason.chars().take(160).collect())
    }
}

/// The actions Google may ask for: the same ones the offline AI has, plus two for looking things up.
pub fn actions() -> Value {
    let mut all: Vec<Value> = serde_json::from_str(include_str!("ai_tools.json")).expect("the built-in action list is valid");
    let more: Vec<Value> = serde_json::from_str(include_str!("live_tools.json")).expect("the built-in action list is valid");
    // Google's own version of an action, with more to choose from, takes the place of the short one.
    all.retain(|a| !more.iter().any(|m| m["name"] == a["name"]));
    all.extend(more);
    for action in &mut all {
        // For everything else he waits for the result before speaking, so he can't announce something that then fails.
        let quick = !action["name"].as_str().is_some_and(slow);
        action["behavior"] = json!(if !quick { "NON_BLOCKING" } else { "BLOCKING" });
    }
    Value::Array(all)
}
