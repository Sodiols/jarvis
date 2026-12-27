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
use tungstenite::{stream::MaybeTlsStream, Error, Message, WebSocket};

pub const ADDRESS: &str =
    "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent";
pub const MODEL: &str = "models/gemini-4-live";
/// Nobody has spoken for this long, so the microphone should not keep streaming.
const QUIET: Duration = Duration::from_secs(3 * 60);
const READY_LIMIT: Duration = Duration::from_secs(15);
const ANSWER_LIMIT: Duration = Duration::from_secs(20);

/// What the window can send in.
pub enum Input {
    /// 16-bit mono sound at 16 kHz.
    Sound(Vec<u8>),
    /// Something the owner typed or pressed while talking.
    Text(String),
    /// News he should mention once nobody is speaking, such as a finished job.
    Note(String),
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
}

/// The parts of JARVIS a conversation needs. The engine provides them; tests can stand in.
pub trait Host {
    fn output(&self, event: Output);
    /// Starts an action. Returns an id to watch, or why it can't be done.
    fn act(&self, name: &str, args: &Value, request: &str) -> Result<i64, String>;
    /// The result once an action has settled, and whether it is only waiting for permission.
    fn outcome(&self, id: i64) -> Option<(String, bool)>;
    fn record(&self, owner: &str, jarvis: &str);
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

struct Waiting {
    task: i64,
    call: String,
    name: String,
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
}

/// What outlives a single connection.
struct Talk {
    resume: Option<String>,
    english: bool,
    waiting: Vec<Waiting>,
    notes: Vec<String>,
    /// When Google last became ready. None until it has once.
    ready: Option<Instant>,
}

pub fn talk(setup: &Setup, input: &Receiver<Input>, host: &dyn Host) -> End {
    /// How often a broken connection is made again before giving up.
    const TRIES: u32 = 4;
    let mut t = Talk { resume: None, english: true, waiting: vec![], notes: vec![], ready: None };
    let mut tries = 0;
    loop {
        let began = Instant::now();
        match connection(setup, &mut t, input, host) {
            Ok(Next::PlainTranscript) => continue,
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
                        // Old sound would only be heard too late.
                        Ok(Input::Sound(_)) | Err(RecvTimeoutError::Timeout) => {}
                    }
                }
            }
            Err(end) => return end,
        }
        // A new connection doesn't know the questions of the old one, so their answers go as news.
        for w in &mut t.waiting {
            w.told = true;
        }
    }
}

/// Why a connection should be opened again.
enum Next {
    Resume,
    /// Google refused the language setting for the transcript, so do without it.
    PlainTranscript,
}

/// Runs one connection.
fn connection(setup: &Setup, t: &mut Talk, input: &Receiver<Input>, host: &dyn Host) -> Result<Next, End> {
    let Talk { resume, english, waiting, notes, ready: since } = t;
    let (mut socket, _) = tungstenite::connect(format!("{}?key={}", setup.address, setup.key)).map_err(why)?;
    impatient(&mut socket).map_err(|e| End::Lost(e.to_string()))?;
    // Without a language, Google guesses one from the accent, and guessed Hindi for the owner's English.
    let transcript = if *english { json!({ "languageCodes": ["en-US"], "customVocabulary": setup.names }) } else { json!({}) };

    send(&mut socket, json!({ "setup": {
        "model": MODEL,
        "generationConfig": { "responseModalities": ["AUDIO"], "speechConfig": {
            "voiceConfig": { "prebuiltVoiceConfig": { "voiceName": setup.voice } }, "languageCode": "en-US" } },
        "systemInstruction": { "parts": [{ "text": setup.rules }] },
        "tools": [{ "functionDeclarations": setup.actions }],
        "inputAudioTranscription": transcript, "outputAudioTranscription": {},
        "contextWindowCompression": { "slidingWindow": {} },
        "sessionResumption": resume.as_ref().map_or(json!({}), |h| json!({ "handle": h })),
    }}))?;

    let (mut ready, mut owner, mut jarvis) = (false, String::new(), String::new());
    let mut early: Vec<Vec<u8>> = vec![];
    let mut acted = false;
    let mut last_words = Instant::now();
    loop {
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
                    host.output(Output::Said { owner: &owner, jarvis: "" });
                    send(&mut socket, json!({ "realtimeInput": { "text": text } }))?;
                }
                Ok(Input::Text(text) | Input::Note(text)) => notes.push(text),
                Ok(Input::Stop) | Err(TryRecvError::Disconnected) => {
                    if !owner.is_empty() && !acted {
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
            for pcm in early.drain(..) {
                send(&mut socket, json!({ "realtimeInput": { "audio": { "data": BASE64.encode(pcm), "mimeType": "audio/pcm;rate=16000" } } }))?;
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
        if last_words.elapsed() > QUIET && waiting.is_empty() {
            let _ = socket.close(None);
            return Err(End::Quiet);
        }
        report(&mut socket, waiting, host)?;

        let text = match socket.read() {
            Ok(Message::Text(t)) => t.to_string(),
            Ok(Message::Binary(b)) => String::from_utf8_lossy(&b).into_owned(),
            Ok(Message::Close(frame)) => {
                let (code, reason) = frame.map_or((1000, String::new()), |f| (u16::from(f.code), f.reason.to_string()));
                if !ready && *english && code == 1007 {
                    *english = false;
                    return Ok(Next::PlainTranscript);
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
            host.output(Output::Interrupted);
        }
        for part in content["modelTurn"]["parts"].as_array().into_iter().flatten() {
            if let Some(sound) = part["inlineData"]["data"].as_str().and_then(|d| BASE64.decode(d).ok()) {
                host.output(Output::Sound(sound));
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
            }
            if !heard.is_empty() && owner.is_empty() {
                acted = false;
            }
            owner += heard;
            jarvis += said;
            last_words = Instant::now();
            host.output(Output::Said { owner: owner.trim(), jarvis: jarvis.trim() });
        }
        for call in event["toolCall"]["functionCalls"].as_array().into_iter().flatten() {
            let (name, id) = (call["name"].as_str().unwrap_or(""), call["id"].as_str().unwrap_or(""));
            last_words = Instant::now();
            match host.act(name, &call["args"], owner.trim()) {
                Ok(task) => {
                    acted = true;
                    waiting.push(Waiting { task, call: id.into(), name: name.into(), since: Instant::now(), told: false });
                }
                Err(e) => answer(&mut socket, id, name, &format!("Not done. {e}"))?,
            }
        }
        if content["turnComplete"] == true {
            if !owner.is_empty() && !jarvis.is_empty() && !acted {
                host.record(owner.trim(), jarvis.trim());
            }
            (owner, jarvis, acted) = (String::new(), String::new(), false);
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
fn report(socket: &mut Socket, waiting: &mut Vec<Waiting>, host: &dyn Host) -> Result<(), End> {
    let mut left = vec![];
    for mut w in waiting.drain(..) {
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
            None if !w.told && w.since.elapsed() > ANSWER_LIMIT => {
                answer(socket, &w.call, &w.name, "Still working. The result will appear on the screen.")?
            }
            None => left.push(w),
        }
    }
    *waiting = left;
    Ok(())
}

fn answer(socket: &mut Socket, id: &str, name: &str, result: &str) -> Result<(), End> {
    send(socket, json!({ "toolResponse": { "functionResponses": [{ "id": id, "name": name, "response": { "result": result } }] } }))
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
    all.extend(serde_json::from_str::<Vec<Value>>(include_str!("live_tools.json")).expect("the built-in action list is valid"));
    for action in &mut all {
        // He waits for the result before speaking, so he can't announce something that then fails.
        action["behavior"] = json!("BLOCKING");
    }
    Value::Array(all)
}
