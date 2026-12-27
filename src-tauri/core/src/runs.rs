//! A short record of when JARVIS started and why it ended, so that "it was gone" has an answer. Nothing about requests.
use std::{fs, path::Path};

const FILE: &str = "runs.log";
const KEPT: usize = 200;

/// Adds one line. A failure is ignored, because nothing depends on it.
pub fn note(folder: &Path, what: &str) {
    let path = folder.join(FILE);
    let old = fs::read_to_string(&path).unwrap_or_default();
    let mut lines: Vec<&str> = old.lines().collect();
    lines.drain(..lines.len().saturating_sub(KEPT));
    let line = format!("{} {}", jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::system()).strftime("%Y-%m-%d %H:%M:%S"), what.replace(['\r', '\n'], " "));
    lines.push(&line);
    let _ = fs::write(path, lines.join("\n") + "\n");
}

/// Notes a start, and that the last run ended without a word when it did.
pub fn started(folder: &Path) {
    let old = fs::read_to_string(folder.join(FILE)).unwrap_or_default();
    if old.lines().last().is_some_and(|l| !l.contains(" closed: ")) {
        note(folder, "(the run before this one ended without closing: Windows shut down, it broke, or something ended it)");
    }
    note(folder, "started");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_end_without_closing_is_told_from_an_ordinary_one() {
        let dir = std::env::temp_dir().join(format!("jarvis-runs-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let read = || fs::read_to_string(dir.join(FILE)).unwrap();
        started(&dir);
        note(&dir, "closed: Exit in the tray");
        started(&dir);
        assert!(!read().contains("without closing"), "{}", read());
        started(&dir);
        assert!(read().contains("without closing"), "{}", read());
        (0..500).for_each(|i| note(&dir, &format!("line\n{i}")));
        assert_eq!(read().lines().count(), KEPT + 1);
        fs::remove_dir_all(dir).unwrap();
    }
}
