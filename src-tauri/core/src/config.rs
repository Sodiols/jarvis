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
        }
    }
}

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
        if !one_of(&self.companion_look, LOOKS) || !one_of(&self.companion_size, &["full", "small", "cursor"]) || !one_of(&self.performance, &["auto", "full", "low"]) {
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
        match serde_json::from_str::<Config>(&text)
            .map_err(|e| e.to_string())
            .and_then(|c| c.validate().map(|_| c))
        {
            Ok(config) => (config, None),
            Err(e) => Self::fallback(path, e),
        }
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
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let temp = path.with_extension("tmp");
        fs::write(&temp, text)
            .and_then(|_| fs::rename(&temp, path))
            .map_err(|e| format!("Settings could not be saved: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
