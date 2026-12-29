//! "Hey JARVIS": spots his name in the first words after a silence. Everything happens on this computer: whisper.cpp runs
//! as a private local program that is kept ready, and the sound only ever passes through memory.
use crate::ai::{Job, NO_WINDOW};
use std::{
    net::TcpListener,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{Mutex, MutexGuard},
    thread::sleep,
    time::{Duration, Instant},
};

/// 16-bit mono sound at 16 kHz: two and a half seconds. The name is said in less than one.
const MOST: usize = 80_000;

struct Listening {
    child: Child,
    _job: Job,
    url: String,
}

impl Drop for Listening {
    fn drop(&mut self) {
        let _ = (self.child.kill(), self.child.wait());
    }
}

pub struct Ear {
    folder: PathBuf,
    server: Mutex<Option<Listening>>,
}

impl Ear {
    pub fn new(folder: PathBuf) -> Ear {
        Ear { folder, server: Mutex::default() }
    }

    fn program(&self) -> PathBuf {
        self.folder.join(r"whisper\Release\whisper-server.exe")
    }

    fn model(&self) -> PathBuf {
        self.folder.join(r"models\ggml-base-q5_1.bin")
    }

    pub fn can(&self) -> bool {
        self.program().is_file() && self.model().is_file()
    }

    fn lock(&self) -> MutexGuard<'_, Option<Listening>> {
        self.server.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Gives its memory back.
    pub fn close(&self) {
        *self.lock() = None;
    }

    /// Gets ready, so that the first call is noticed as quickly as any other. Returns where to ask.
    pub fn open(&self) -> Result<String, String> {
        let mut slot = self.lock();
        if let Some(s) = slot.as_mut() {
            if matches!(s.child.try_wait(), Ok(None)) {
                return Ok(s.url.clone());
            }
        }
        *slot = None;
        if !self.can() {
            return Err("The files for listening to my name are missing.".into());
        }
        let oops = |e: std::io::Error| format!("I couldn't start listening for my name: {e}");
        let port = TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map_err(oops)?.port();
        let child = Command::new(self.program())
            .arg("-m").arg(self.model())
            // It looks at eight seconds instead of thirty: with less it sometimes repeats itself for seconds. One try, and two
            // threads, because this may run whenever somebody talks nearby.
            .args(["--host", "127.0.0.1", "--port", &port.to_string(), "-t", "2", "-ac", "384", "-bs", "1", "-bo", "1", "-l", "en", "-nt", "-nf", "-sns"])
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
            .creation_flags(NO_WINDOW)
            .spawn().map_err(oops)?;
        let Some(job) = Job::holding(&child) else {
            let mut child = child;
            let _ = child.kill();
            return Err("Windows would not supervise the listening.".into());
        };
        let mut listening = Listening { child, _job: job, url: format!("http://127.0.0.1:{port}") };
        let began = Instant::now();
        while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
            if !matches!(listening.child.try_wait(), Ok(None)) || began.elapsed() > Duration::from_secs(20) {
                return Err("The listening for my name stopped while starting.".into());
            }
            sleep(Duration::from_millis(40));
        }
        let url = listening.url.clone();
        *slot = Some(listening);
        Ok(url)
    }

    /// The words in a short piece of sound.
    pub fn words(&self, pcm: &[u8]) -> Result<String, String> {
        const EDGE: &str = "jarvis-sound-ends-here";
        let url = self.open()?;
        let pcm = &pcm[..pcm.len().min(MOST) & !1];
        let mut body = format!("--{EDGE}\r\nContent-Disposition: form-data; name=\"response_format\"\r\n\r\ntext\r\n--{EDGE}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.wav\"\r\nContent-Type: audio/wav\r\n\r\n").into_bytes();
        body.extend(wav(pcm));
        body.extend(format!("\r\n--{EDGE}--\r\n").as_bytes());
        let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(4))).build().into();
        let answer = agent.post(format!("{url}/inference")).header("Content-Type", &format!("multipart/form-data; boundary={EDGE}")).send(&body[..]);
        let text = answer.map_err(|e| e.to_string()).and_then(|a| a.into_body().read_to_string().map_err(|e| e.to_string()));
        if text.is_err() {
            // It may hang on strange sound. The next call gets a new one.
            self.close();
        }
        text.map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
    }
}

/// Sound with the head of a WAV file, 16-bit mono at 16 kHz.
fn wav(pcm: &[u8]) -> Vec<u8> {
    let mut file = b"RIFF".to_vec();
    file.extend((36 + pcm.len() as u32).to_le_bytes());
    file.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\x3e\0\0\0\x7d\0\0\x02\0\x10\0data");
    file.extend((pcm.len() as u32).to_le_bytes());
    file.extend(pcm);
    file
}

/// What was said after his name, when the words begin with calling him. The name is written in many ways by the
/// recogniser, so it goes by how it sounds: "Hey Jarvis", "Paige Arvis", "Hi, Zarvis". His name in the middle of a
/// sentence, or at its start without a greeting, is talk about him.
pub fn called(text: &str) -> Option<String> {
    const GREETINGS: &[&str] = &["hey", "hay", "hei", "hi", "high", "hello", "ok", "okay", "oh", "ey", "eh", "yo", "a", "he", "h", "pay", "pai", "pa", "hate"];
    let letters = |w: &str| w.to_lowercase().chars().filter(|c| c.is_alphabetic()).collect::<String>();
    let words: Vec<&str> = text.split(|c: char| c.is_whitespace() || c == '-').filter(|w| w.chars().any(char::is_alphanumeric)).collect();
    for n in 1..=words.len().min(4) {
        let said: String = words[..n].iter().map(|w| letters(w)).collect();
        // The greeting and the name can run together: "Paige Arvis" is "pay" and "jarvis".
        let greeted = (0..=said.len().min(5)).any(|cut| said.is_char_boundary(cut) && (GREETINGS.contains(&&said[..cut]) || (cut == 0 && words.len() == 1)) && sounds_like_him(&said[cut..]));
        if greeted {
            return Some(words[n..].join(" "));
        }
    }
    None
}

fn sounds_like_him(name: &str) -> bool {
    const STARTS: &[&str] = &["jar", "jer", "jor", "jur", "jahr", "jah", "ja", "zar", "char", "gar", "gear", "igear", "jear", "djar", "dar", "ar"];
    const ENDS: &[&str] = &["vis", "viz", "vus", "vas", "vys", "wis", "bis", "vish", "bish", "ves", "vice", "vist"];
    STARTS.iter().any(|s| name.strip_prefix(s).is_some_and(|rest| ENDS.contains(&rest)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hears_his_name_however_it_is_written() {
        for (text, rest) in [("Hey Jarvis.", ""), ("Hey, Jarvis! Open Chrome.", "Open Chrome."), ("Paige Arvis", ""), ("H. Arvis.", ""), ("Page Arvus open notepad", "open notepad"), ("Hi Jarvis, what time is it?", "what time is it?"), ("high-dervis.", "NO"),
            ("Okay Jarvis", ""), ("Hey Zarvis", ""), ("Hey Jarbis, stop", "stop"), ("hey javis", ""), ("Hey, Jarvish.", ""), ("Jarvis!", ""), ("Hey Jarves", "")] {
            assert_eq!(called(text), (rest != "NO").then(|| rest.to_string()), "{text}");
        }
    }

    #[test]
    fn other_words_do_not_wake_him() {
        for text in ["", "Hey Travis.", "Hey service desk.", "The harvest is late.", "Hey Marvis, look", "A jar of biscuits.", "They charge us for it.", "He starves himself.", "He serves lunch", "Hey Charlie", "Hey guys, welcome back", "I like Jarvis a lot", "Jarvis is a program", "The Jarvis project", "I was in the car this morning",
            "Hey John is here", "Hey Siri", "a service", "hey nervous", "High curves", "a chaise", "okay, darling", "Hey Java developers", "he arrives", "a garden vista", "okay carved"] {
            assert_eq!(called(text), None, "{text}");
        }
    }
}
