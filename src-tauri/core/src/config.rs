use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Autonomy {
    Observer,
    Balanced,
    Autonomous,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Animation {
    Full,
    Reduced,
    Off,
}

/// How answers are given.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum AnswerMode {
    Both,
    Speak,
    Write,
}

/// The owner's settings. Values without an implementation behind them are pinned to "off" by `validate`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub project_name: String,
    pub owner_name: String,
    /// One sentence about the owner's work. Given to the AI in use.
    pub occupation: String,
    /// For the weather. Empty means weather is off.
    pub city: String,
    pub owner_timezone: String,
    pub primary_language: String,
    pub secondary_language: String,
    pub additional_spending_limit_bdt: u32,
    pub work_start: Option<String>,
    pub personal_time: Option<String>,
    pub work_preparation_time: Option<String>,
    pub focus_review_time: Option<String>,
    pub upload_cadence_days: u32,
    pub autonomy_mode: Autonomy,
    pub discipline_mode: String,
    pub resource_profile: String,
    pub execution_profile: String,
    pub microphone_mode: String,
    pub wake_word_enabled: bool,
    pub screen_monitoring_enabled: bool,
    /// Talk through Google's live voice. Needs a key, and sends the owner's voice to Google while talking.
    pub cloud_processing_enabled: bool,
    pub google_voice: String,
    /// Start with Windows, showing only the companion.
    pub automatic_startup_enabled: bool,
    pub remote_access_enabled: bool,
    pub memory_enabled: bool,
    pub sensitive_memory_enabled: bool,
    pub shutdown_after_overnight: bool,
    pub telemetry_enabled: bool,
    pub animation: Animation,
    /// Read from settings saved before `answer_mode` existed. No longer used.
    #[serde(skip_serializing)]
    pub speak_replies: bool,
    pub answer_mode: AnswerMode,
    /// Let Google see the screen without asking each time. Off means every look needs a yes.
    pub screen_to_google: bool,
    /// While talking, let Google see the window in use as it changes, up to one picture a second. Off unless switched on.
    pub screen_live: bool,
    /// Read typed answers aloud in his Google voice too, not in Windows'. Private lists, notes and files never go there.
    pub own_voice: bool,
    /// Keep the microphone open and wake at "Hey JARVIS". Heard on this PC only. `wake_word_enabled` stays off, because V7
    /// refuses settings that have it on.
    pub hey_jarvis: bool,
    /// Use the larger speech model on this PC: slower, and better with accents.
    pub careful_hearing: bool,
    /// Names and words the owner often says, with commas between them, to help both kinds of listening.
    pub my_words: String,
    /// How fast the pointer travels when JARVIS moves it, in percent.
    pub pointer_speed: u32,
    /// Where the small companion sits: "bottom", "bottom_right", "top", or "x,y" in pixels after it was dragged.
    pub companion_place: String,
    /// Keep the companion on the desktop until it is hidden, instead of only while it has something to show.
    pub companion_stays: bool,
    /// Which character he is: one of `LOOKS`.
    pub companion_look: String,
    /// "full", "small", or "cursor", which follows the mouse.
    pub companion_size: String,
    /// Let what is behind a floating panel shine through, blurred.
    pub glass: bool,
    /// "auto", "full" or "low": how much may move, and how finely.
    pub performance: String,
    /// The keys that work everywhere, such as "ctrl+alt+j".
    pub key_open: String,
    pub key_talk: String,
    pub key_ask: String,
    /// Stops everything at once.
    pub key_stop: String,
    /// Folders whose documents he has read, and may look things up in. He never changes them.
    pub knowledge_folders: Vec<String>,
    /// Let Google read passages of those documents without asking each time.
    pub knowledge_to_google: bool,
    /// The camera and hand control. The camera is only on while the hand window is open.
    pub hands_enabled: bool,
    /// How far the pointer goes for a movement of the hand, in percent.
    pub hands_speed: u32,
    /// How close thumb and finger must be to count as a pinch, in percent of the usual.
    pub hands_pinch: u32,
    /// The part of the camera picture that reaches the whole screen: left, top, right and bottom, from 0 to 1.
    pub hands_area: String,
    /// Whether the first steps have been gone through.
    pub set_up: bool,
    /// Pictures per second in screen recordings.
    pub recording_frames: u32,
    pub record_microphone: bool,
    pub record_sound: bool,
    /// Use the AI on this computer for requests that aren't a fixed phrase.
    pub ai_enabled: bool,
    /// How many actions a long job may take, and for how many minutes.
    pub job_steps: u32,
    pub job_minutes: u32,
    /// Folders file search may look in.
    pub approved_folders: Vec<String>,
    /// Repositories, or folders that hold them, whose Git status JARVIS may read. Empty until the owner chooses.
    pub project_folders: Vec<String>,
    /// Emergency stop. Kept here so it survives a restart.
    pub automation_paused: bool,
    /// Which thinking provider the owner chose: "google", "local", or one of the catalog ids.
    pub provider: String,
    /// The model chosen for that provider. Empty means the provider's first model.
    pub provider_model: String,
    /// Reasoning effort for providers that support it: "low", "medium", "high" or "xhigh".
    pub provider_effort: String,
    /// Who chooses the provider for each request: "manual" (the one selected in Settings) or "auto" (by task).
    pub provider_routing: String,
    /// Free Only mode: when on, automatic routing never uses paid or commercial providers.
    #[serde(alias = "free_only_mode", alias = "freeOnly")]
    pub free_only: bool,
    /// Provider ids the owner switched off. A disabled provider is never routed to and cannot be used by hand.
    #[serde(default)]
    pub disabled_providers: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        let home = std::env::var("USERPROFILE").unwrap_or_default();
        Config {
            project_name: "JARVIS".into(),
            owner_name: "Sodiol".into(),
            occupation: String::new(),
            city: String::new(),
            owner_timezone: "Asia/Dhaka".into(),
            primary_language: "en".into(),
            secondary_language: "bn".into(),
            additional_spending_limit_bdt: 0,
            work_start: None,
            personal_time: None,
            work_preparation_time: None,
            focus_review_time: None,
            upload_cadence_days: 3,
            autonomy_mode: Autonomy::Balanced,
            discipline_mode: "gentle".into(),
            resource_profile: "balanced".into(),
            execution_profile: "interactive".into(),
            microphone_mode: "push_to_talk".into(),
            wake_word_enabled: false,
            screen_monitoring_enabled: false,
            cloud_processing_enabled: false,
            google_voice: "Charon".into(),
            automatic_startup_enabled: false,
            remote_access_enabled: false,
            memory_enabled: true,
            sensitive_memory_enabled: false,
            shutdown_after_overnight: false,
            telemetry_enabled: false,
            animation: Animation::Full,
            speak_replies: false,
            answer_mode: AnswerMode::Both,
            screen_to_google: false,
            screen_live: false,
            own_voice: true,
            careful_hearing: false,
            hey_jarvis: false,
            my_words: String::new(),
            pointer_speed: 100,
            companion_place: "bottom".into(),
            companion_stays: true,
            companion_look: "core".into(),
            companion_size: "full".into(),
            glass: true,
            performance: "auto".into(),
            key_open: "ctrl+alt+j".into(),
            key_talk: "ctrl+alt+f".into(),
            key_ask: "ctrl+alt+h".into(),
            key_stop: "ctrl+alt+end".into(),
            knowledge_folders: vec![],
            knowledge_to_google: false,
            hands_enabled: false,
            hands_speed: 100,
            hands_pinch: 100,
            hands_area: "0.16,0.14,0.84,0.76".into(),
            set_up: false,
            recording_frames: 20,
            record_microphone: false,
            record_sound: false,
            ai_enabled: true,
            job_steps: 80,
            job_minutes: 30,
            approved_folders: ["Desktop", "Documents", "Downloads"]
                .iter()
                .map(|d| format!("{home}\\{d}"))
                .collect(),
            project_folders: vec![],
            automation_paused: false,
            provider: "google".into(),
            provider_model: String::new(),
            provider_effort: "medium".into(),
            provider_routing: "manual".into(),
            free_only: true,
            disabled_providers: vec![],
        }
    }
}

/// Every setting added after V7. V7 refuses a file with a setting it doesn't know, so these are kept in a file of their own,
/// which older versions never read. Add each new setting here, and going back to an older version keeps working.
const NEWER: &[&str] = &["screen_live", "pointer_speed", "own_voice", "my_words", "careful_hearing", "hey_jarvis", "provider", "provider_model", "provider_effort", "provider_routing", "free_only", "disabled_providers"];
const NEWER_FILE: &str = "config.newer.json";

type Settings = serde_json::Map<String, serde_json::Value>;

/// The characters he can be. Each is drawn in `Character.tsx`.
pub const LOOKS: &[&str] = &["core", "tide", "pip", "ember", "prism"];

/// Whether a shortcut leaves ordinary typing and the usual shortcuts of other programs alone.
fn usable_keys(keys: &str) -> bool {
    let parts: Vec<&str> = keys.split('+').collect();
    let Some((last, first)) = parts.split_last() else { return false };
    let named = ["space", "end", "home", "insert", "pause", "pageup", "pagedown", "up", "down", "left", "right"].contains(last) || last.strip_prefix('f').is_some_and(|n| n.parse::<u8>().is_ok_and(|n| (1..=24).contains(&n)));
    let letter = last.len() == 1 && last.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    let held: std::collections::HashSet<&&str> = first.iter().collect();
    held.len() == first.len() && first.iter().all(|k| ["ctrl", "alt", "shift"].contains(k)) && ((named && !first.is_empty()) || (letter && first.len() >= 2 && first != ["ctrl", "shift"]))
}

impl Config {
    pub fn validate(&self) -> Result<(), String> {
        let name = self.owner_name.trim();
        if name.is_empty() || name.chars().count() > 60 {
            return Err("Your name must be 1 to 60 characters.".into());
        }
        if jiff::tz::TimeZone::get(&self.owner_timezone).is_err() {
            return Err(format!("\"{}\" is not a known timezone. Use a name like Asia/Dhaka.", self.owner_timezone));
        }
        for folder in self.approved_folders.iter().chain(&self.project_folders).chain(&self.knowledge_folders) {
            let path = Path::new(folder);
            if !path.is_absolute() || path.components().any(|c| c.as_os_str() == "..") {
                return Err(format!("\"{folder}\" is not a full folder path."));
            }
        }
        if self.my_words.chars().count() > 600 {
            return Err("Keep your words under 600 letters.".into());
        }
        if self.occupation.chars().count() > 200 || self.city.chars().count() > 80 {
            return Err("Keep that to one short sentence.".into());
        }
        if self.google_voice.is_empty() || self.google_voice.len() > 40 || !self.google_voice.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err("Choose one of the listed voices.".into());
        }
        let place = self.companion_place.as_str();
        if !["bottom", "bottom_right", "top"].contains(&place) && !place.split_once(',').is_some_and(|(x, y)| x.parse::<i32>().is_ok() && y.parse::<i32>().is_ok()) {
            return Err("Choose one of the listed places.".into());
        }
        let one_of = |value: &str, all: &[&str]| all.contains(&value);
        if !one_of(&self.companion_look, LOOKS) || !one_of(&self.companion_size, &["full", "small", "cursor", "notch"]) || !one_of(&self.performance, &["auto", "full", "low"]) {
            return Err("Choose one of the listed looks.".into());
        }
        let keys = [&self.key_open, &self.key_talk, &self.key_ask, &self.key_stop];
        if let Some(bad) = keys.iter().find(|k| !usable_keys(k)) {
            return Err(format!("\"{bad}\" can't be used. Take Ctrl, Alt or Shift with one more key, at least two of them for a letter."));
        }
        if (1..keys.len()).any(|i| keys[..i].contains(&keys[i])) {
            return Err("Each shortcut needs its own keys.".into());
        }
        if !(25..=300).contains(&self.pointer_speed) {
            return Err("The pointer speed goes from 25 to 300 percent.".into());
        }
        if !(25..=300).contains(&self.hands_speed) || !(50..=180).contains(&self.hands_pinch) {
            return Err("That hand setting is out of range.".into());
        }
        let area: Vec<f64> = self.hands_area.split(',').filter_map(|n| n.parse().ok()).collect();
        if !matches!(area.as_slice(), &[l, t, r, b] if l >= 0.0 && t >= 0.0 && r <= 1.0 && b <= 1.0 && r - l >= 0.1 && b - t >= 0.1) {
            return Err("That hand area can't be used. Calibrate again.".into());
        }
        if !(5..=30).contains(&self.recording_frames) {
            return Err("Recordings can have 5 to 30 pictures per second.".into());
        }
        if !(5..=500).contains(&self.job_steps) || !(2..=240).contains(&self.job_minutes) {
            return Err("A job can take 5 to 500 actions and 2 to 240 minutes.".into());
        }
        if !crate::providers::known(&self.provider) {
            return Err("Choose one of the listed AI providers.".into());
        }
        if !["low", "medium", "high", "xhigh"].contains(&self.provider_effort.as_str()) {
            return Err("Choose a reasoning effort: low, medium, high or xhigh.".into());
        }
        if !["manual", "auto"].contains(&self.provider_routing.as_str()) {
            return Err("Choose manual or automatic provider routing.".into());
        }
        let unavailable = [
            ("Wake word", self.wake_word_enabled),
            ("Screen monitoring", self.screen_monitoring_enabled),
            ("Remote access", self.remote_access_enabled),
            ("Sensitive memory", self.sensitive_memory_enabled),
            ("Automatic shutdown", self.shutdown_after_overnight),
            ("Telemetry", self.telemetry_enabled),
            ("Paid spending", self.additional_spending_limit_bdt > 0),
        ];
        match unavailable.iter().find(|(_, on)| *on) {
            Some((what, _)) => Err(format!("{what} is not available in this version.")),
            None => Ok(()),
        }
    }

    /// What the owner is likely to say: their own words first, then names and terms that listening often gets wrong.
    pub fn vocabulary(&self) -> Vec<String> {
        const USUAL: &str = "JARVIS, Sodiol Sayem, Sylhet, Google Chrome, VS Code, YouTube, GitHub, React, Next.js, TypeScript, Tailwind, Supabase, Claude Code, Codex, CapCut, Canva, Photoshop, Premiere Pro, Figma, Notepad, Excel, WhatsApp, Facebook, Gmail, contrast, exposure, brightness, saturation, temperature, opacity, timeline, clip, caption, subtitle, transition, keyframe, template, export, square, portrait, thumbnail, playlist, browser tab, Bangla, Dhaka, taka";
        let mut all: Vec<String> = vec![];
        for word in self.my_words.split([',', '\n']).chain([self.owner_name.as_str()]).chain(USUAL.split(',')).map(str::trim).filter(|w| !w.is_empty() && w.chars().count() <= 60) {
            if !all.iter().any(|w| w.eq_ignore_ascii_case(word)) {
                all.push(word.to_string());
            }
        }
        // Google says that more than a hundred no longer help.
        all.truncate(100);
        all
    }

    /// What the owner has told JARVIS about themselves, as a sentence for the AI.
    pub fn about(&self) -> String {
        let work = self.occupation.trim();
        let city = self.city.trim();
        let mut text = if work.is_empty() { String::new() } else { format!("About them: {work}. ") };
        if !city.is_empty() {
            text += &format!("They live in {city}.");
        }
        text.trim().to_string()
    }

    /// The current time where the owner is.
    pub fn now(&self) -> jiff::ZonedDateTime {
        let zone = jiff::tz::TimeZone::get(&self.owner_timezone).unwrap_or(jiff::tz::TimeZone::UTC);
        jiff::Timestamp::now().to_zoned_datetime(zone)
    }

    /// Loads the settings. An unreadable file is set aside, never overwritten, and JARVIS falls back
    /// to observer mode so a damaged file can't widen what it may do.
    pub fn load(path: &Path) -> (Config, Option<String>) {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return (Config::default(), None),
            Err(e) => return Self::fallback(path, e.to_string()),
        };
        let read = |all: Settings| serde_json::from_value::<Config>(all.into()).map_err(|e| e.to_string()).and_then(|c| c.validate().map(|_| c));
        let mut all: Settings = match serde_json::from_str(&text) {
            Ok(all) => all,
            Err(e) => return Self::fallback(path, e.to_string()),
        };
        let plain = all.clone();
        // V8 still wrote these into the main file. If that was the last version to save, its values are the newest.
        for (key, value) in Self::newer(path).into_iter().filter(|(k, _)| NEWER.contains(&k.as_str())) {
            all.entry(key).or_insert(value);
        }
        match read(all) {
            Ok(config) => (config, None),
            // Only the newer settings are damaged. They start again from their defaults, and nothing else is lost.
            Err(e) => match read(plain) {
                Ok(config) => (config, Some(format!("Some of your newer settings could not be used ({e}), so those are back to their defaults."))),
                Err(e) => Self::fallback(path, e),
            },
        }
    }

    fn newer(path: &Path) -> Settings {
        fs::read_to_string(path.with_file_name(NEWER_FILE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    fn fallback(path: &Path, why: String) -> (Config, Option<String>) {
        let aside = path.with_extension("invalid.json");
        let kept = fs::rename(path, &aside).is_ok();
        let place = if kept { &aside } else { path };
        let config = Config {
            autonomy_mode: Autonomy::Observer,
            ..Config::default()
        };
        let warning = format!(
            "Your settings file could not be used ({why}). JARVIS started in observer mode with default settings. The old file is at {}.",
            place.display()
        );
        (config, Some(warning))
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        let oops = |e: String| format!("Settings could not be saved: {e}");
        let serde_json::Value::Object(mut all) = serde_json::to_value(self).map_err(|e| oops(e.to_string()))? else { return Err(oops("not an object".into())) };
        // What a still newer version put there stays.
        let mut newer = Self::newer(path);
        newer.extend(NEWER.iter().filter_map(|k| all.shift_remove(*k).map(|v| (k.to_string(), v))));
        let write = |to: &Path, what: &Settings| {
            let temp = to.with_extension("tmp");
            serde_json::to_string_pretty(what).map_err(|e| e.to_string()).and_then(|text| fs::write(&temp, text).and_then(|_| fs::rename(&temp, to)).map_err(|e| e.to_string())).map_err(oops)
        };
        write(&path.with_file_name(NEWER_FILE), &newer)?;
        write(path, &all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The settings as V7 declares them: it refuses anything else and then starts in observer mode.
    const V7: &str = "project_name owner_name occupation city owner_timezone primary_language secondary_language additional_spending_limit_bdt work_start personal_time work_preparation_time focus_review_time upload_cadence_days autonomy_mode discipline_mode resource_profile execution_profile microphone_mode wake_word_enabled screen_monitoring_enabled cloud_processing_enabled google_voice automatic_startup_enabled remote_access_enabled memory_enabled sensitive_memory_enabled shutdown_after_overnight telemetry_enabled animation speak_replies answer_mode screen_to_google companion_place companion_stays companion_look companion_size glass performance key_open key_talk key_ask key_stop knowledge_folders knowledge_to_google hands_enabled hands_speed hands_pinch hands_area set_up recording_frames record_microphone record_sound ai_enabled job_steps job_minutes approved_folders project_folders automation_paused";

    #[test]
    fn older_and_newer_versions_can_take_turns() {
        let dir = std::env::temp_dir().join(format!("jarvis-config-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let read = |name: &str| fs::read_to_string(dir.join(name)).unwrap();
        let wanted = Config { screen_live: true, pointer_speed: 150, occupation: "editor".into(), autonomy_mode: Autonomy::Autonomous, ..Config::default() };
        // From V8, which kept everything in one file.
        fs::write(&path, serde_json::to_string(&wanted).unwrap()).unwrap();
        assert_eq!(Config::load(&path), (wanted.clone(), None));
        wanted.save(&path).unwrap();
        let old: Settings = serde_json::from_str(&read("config.json")).unwrap();
        assert!(old.keys().all(|k| V7.split(' ').any(|known| known == k)), "V7 would refuse this: {old:?}");
        // V7 changes something of its own, and a later version left something here that this one doesn't know.
        fs::write(&path, read("config.json").replace("editor", "teacher")).unwrap();
        fs::write(dir.join(NEWER_FILE), r#"{"screen_live":true,"pointer_speed":150,"from_v9":[1],"autonomy_mode":"observer"}"#).unwrap();
        let (back, problem) = Config::load(&path);
        assert_eq!((back.occupation.as_str(), back.screen_live, back.pointer_speed, problem), ("teacher", true, 150, None));
        assert_eq!(back.autonomy_mode, Autonomy::Autonomous, "only newer settings are read from the second file");
        back.save(&path).unwrap();
        assert!(read(NEWER_FILE).contains("from_v9"));
        // Damage to the newer ones costs only those.
        fs::write(dir.join(NEWER_FILE), r#"{"screen_live":true,"pointer_speed":9000}"#).unwrap();
        let (kept, problem) = Config::load(&path);
        assert!(problem.is_some() && kept.occupation == "teacher" && !kept.screen_live && kept.pointer_speed == 100 && kept.autonomy_mode == Autonomy::Autonomous);
        // A setting nobody knows in the main file is still refused as before.
        fs::write(&path, r#"{"autonomy_mod":"observer"}"#).unwrap();
        assert_eq!(Config::load(&path).0.autonomy_mode, Autonomy::Observer);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn shortcuts_stay_out_of_the_way_of_typing() {
        for good in ["ctrl+alt+j", "ctrl+alt+f", "ctrl+alt+space", "alt+f8", "ctrl+alt+shift+k", "ctrl+alt+end"] {
            assert!(usable_keys(good), "{good}");
        }
        for bad in ["", "j", "ctrl+c", "ctrl+shift+t", "shift+a", "space", "ctrl+ctrl+j", "win+r", "ctrl+alt+", "ctrl+alt+delete", "alt+f99", "Ctrl+Alt+J"] {
            assert!(!usable_keys(bad), "{bad}");
        }
        assert!(Config::default().validate().is_ok());
        assert!(Config { key_ask: "ctrl+alt+j".into(), ..Config::default() }.validate().is_err());
        assert!(Config { automatic_startup_enabled: true, ..Config::default() }.validate().is_ok());
        assert!(Config { companion_look: "../x".into(), ..Config::default() }.validate().is_err());
    }
}
