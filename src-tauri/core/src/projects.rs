//! Read-only Git facts about projects in folders the owner approved, and handover documents built from them.
use crate::{intent::looks_secret, tools::{Fail, Token}};
use std::{
    io::Read,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::Duration,
};

pub struct Project {
    pub name: String,
    pub path: PathBuf,
}

/// The approved folders that are repositories, plus the repositories directly inside them. Links are not followed.
pub fn find(folders: &[String]) -> Vec<Project> {
    let mut paths: Vec<PathBuf> = vec![];
    for folder in folders.iter().map(PathBuf::from) {
        let inside = std::fs::read_dir(&folder).into_iter().flatten().flatten();
        let inside = inside.filter(|e| e.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink())).map(|e| e.path());
        paths.extend(std::iter::once(folder.clone()).chain(inside).filter(|p| p.join(".git").exists()));
    }
    paths.sort();
    paths.dedup();
    let name = |p: &Path| p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into_owned();
    paths.into_iter().map(|path| Project { name: name(&path), path }).collect()
}

/// Finds one project by its full name or path, or by part of it when only one fits.
pub fn pick(folders: &[String], wanted: &str) -> Result<Project, Fail> {
    let all = find(folders);
    let wanted = wanted.trim().to_lowercase();
    let matching = |test: &dyn Fn(&str) -> bool| -> Vec<usize> {
        (0..all.len()).filter(|i| test(&all[*i].name.to_lowercase())).collect()
    };
    let mut hits: Vec<_> = (0..all.len()).filter(|i| all[*i].path.display().to_string().to_lowercase() == wanted).collect();
    if hits.is_empty() {
        hits = matching(&|n| n == wanted);
    }
    if hits.is_empty() {
        hits = matching(&|n| n.contains(&wanted));
    }
    match hits[..] {
        [i] => Ok(all.into_iter().nth(i).expect("index came from this list")),
        [] => Err(Fail::Error(
            format!("I can't find a project called \"{wanted}\"."),
            "Say \"my projects\" to see the ones I know, or choose the folder that holds it.".into(),
        )),
        _ => {
            let paths: Vec<_> = hits.iter().map(|i| all[*i].path.display().to_string()).collect();
            Err(Fail::Error(format!("More than one project fits \"{wanted}\"."), format!("Use the full path: {}.", paths.join(", "))))
        }
    }
}

const NO_WINDOW: u32 = 0x0800_0000;

/// Runs one fixed, local Git query.
// Hooks, the file monitor and signature checks are off because a repository's own settings can make them start programs.
// shortcut: a repository's content filters (such as Git LFS) can still run, as with any `git status`; approve only folders you trust.
fn git(repo: &Path, args: &[&str], token: &Token) -> Result<String, Fail> {
    let program = PathBuf::from(std::env::var_os("ProgramFiles").unwrap_or_default()).join(r"Git\mingw64\bin\git.exe");
    if !program.is_file() {
        return Err(Fail::Error("Git is not installed where JARVIS expects it.".into(), format!("Expected {}.", program.display())));
    }
    let mut command = Command::new(program);
    for (name, _) in std::env::vars_os().filter(|(n, _)| n.to_string_lossy().starts_with("GIT_")) {
        command.env_remove(name);
    }
    let mut child = command
        .args(["--no-pager", "--no-optional-locks", "-c", "core.fsmonitor=false", "-c", "core.hooksPath=NUL"])
        .args(["-c", "log.showSignature=false", "-c", "core.quotePath=false", "-C"])
        .arg(repo)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(NO_WINDOW)
        .spawn()
        .map_err(|e| Fail::Error(format!("Git would not start: {e}"), "Try again.".into()))?;
    // Read on other threads: Git would stall once a pipe filled up.
    let drain = |mut pipe: Box<dyn Read + Send>| {
        thread::spawn(move || {
            let mut bytes = vec![];
            let _ = pipe.read_to_end(&mut bytes);
            String::from_utf8_lossy(&bytes).into_owned()
        })
    };
    let out = drain(Box::new(child.stdout.take().expect("stdout is piped")));
    let err = drain(Box::new(child.stderr.take().expect("stderr is piped")));
    let status = loop {
        if let Err(stop) = token.check() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(stop);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => thread::sleep(Duration::from_millis(10)),
            Err(e) => return Err(Fail::Error(format!("Git stopped unexpectedly: {e}"), "Try again.".into())),
        }
    };
    let (out, err) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
    if status.success() {
        Ok(out)
    } else {
        let why = err.lines().next().unwrap_or("no reason given").to_string();
        Err(Fail::Error(format!("Git could not read {}: {why}", repo.display()), "Run git status there yourself to see more.".into()))
    }
}

/// File names and commit messages are saved and shown, so they get the same secret check as typed text.
fn safe(line: &str) -> String {
    if looks_secret(line) { "(left out: looks like a secret)".into() } else { line.into() }
}

#[derive(Default, Debug, PartialEq)]
pub struct State {
    pub branch: String,
    /// None before the first commit.
    pub commit: Option<String>,
    /// Commits ahead of and behind the online copy, as of the last fetch.
    pub ahead_behind: Option<(u32, u32)>,
    pub changed: Vec<String>,
}

pub fn state(repo: &Path, token: &Token) -> Result<State, Fail> {
    let args = ["status", "--porcelain=v2", "--branch", "-z", "--untracked-files=normal", "--ignore-submodules=all"];
    Ok(read_status(&git(repo, &args, token)?))
}

/// Reads Git's machine format: https://git-scm.com/docs/git-status#_porcelain_format_version_2
fn read_status(text: &str) -> State {
    let mut s = State::default();
    let mut entries = text.split('\0');
    while let Some(entry) = entries.next() {
        let (kind, rest) = entry.split_once(' ').unwrap_or((entry, ""));
        let path = |fields: usize| rest.splitn(fields, ' ').last().unwrap_or("").to_string();
        match kind {
            "#" => match rest.split_once(' ') {
                Some(("branch.oid", id)) if id != "(initial)" => s.commit = Some(id.into()),
                Some(("branch.head", name)) => s.branch = name.into(),
                Some(("branch.ab", counts)) => {
                    let mut n = counts.split(' ').map(|c| c[1..].parse().unwrap_or(0));
                    s.ahead_behind = Some((n.next().unwrap_or(0), n.next().unwrap_or(0)));
                }
                _ => {}
            },
            "1" => {
                let what = match rest.get(..2).unwrap_or("") {
                    xy if xy.contains('D') => "deleted",
                    xy if xy.starts_with('A') => "added",
                    _ => "changed",
                };
                s.changed.push(format!("{what}: {}", path(8)));
            }
            "2" => {
                let old = entries.next().unwrap_or("");
                s.changed.push(format!("renamed: {old} -> {}", path(9)));
            }
            "u" => s.changed.push(format!("in conflict: {}", path(10))),
            "?" => s.changed.push(format!("new: {rest}")),
            _ => {}
        }
    }
    s.changed.iter_mut().for_each(|c| *c = safe(c));
    s
}

pub fn summary(p: &Project, s: &State) -> String {
    let mut text = format!("{} is on {}", p.name, s.branch);
    if s.commit.is_none() {
        text += " with no commits yet";
    }
    text += &match s.changed.len() {
        0 => ", with nothing uncommitted.".into(),
        1 => ", with 1 uncommitted change.".to_string(),
        n => format!(", with {n} uncommitted changes."),
    };
    match s.ahead_behind {
        Some((0, 0)) | None => {}
        Some((a, 0)) => text += &format!(" {a} commits not pushed."),
        Some((0, b)) => text += &format!(" {b} commits to pull."),
        Some((a, b)) => text += &format!(" {a} commits not pushed and {b} to pull."),
    }
    text
}

/// The newest commits as "id date subject".
pub fn commits(repo: &Path, s: &State, token: &Token) -> Result<Vec<String>, Fail> {
    if s.commit.is_none() {
        return Ok(vec![]);
    }
    Ok(git(repo, &["log", "-n", "10", "--format=%h %cs %s"], token)?.lines().map(safe).collect())
}

pub struct Handover<'a> {
    pub project: &'a Project,
    pub state: &'a State,
    pub commits: &'a [String],
    pub note: &'a str,
    pub tasks: &'a [String],
    pub memories: &'a [String],
    pub when: String,
}

/// Builds the document. Anything JARVIS does not know is said to be unknown, never guessed.
pub fn document(h: &Handover) -> String {
    let list = |items: &[String], none: &str| {
        const MOST: usize = 100;
        let mut lines: Vec<_> = items.iter().take(MOST).map(|i| format!("- {i}")).collect();
        if items.len() > MOST {
            lines.push(format!("- and {} more", items.len() - MOST));
        }
        if lines.is_empty() { none.to_string() } else { lines.join("\n") }
    };
    let docs: Vec<String> = ["CLAUDE.md", "AGENTS.md", "HANDOVER.md", "PROGRESS.md", "ROADMAP.md", "DECISIONS.md", "ARCHITECTURE.md", "SECURITY.md", "TESTING.md", "README.md"]
        .iter()
        .filter(|f| h.project.path.join(f).is_file())
        .map(|f| f.to_string())
        .collect();
    format!(
        "# Handover: {name}\n\nWritten by JARVIS on {when} from Git and the owner's own notes. Check `git status` before relying on it.\n\n\
         - Location: `{path}`\n- Branch: {branch}\n- Latest commit: {commit}\n\n\
         ## Next step\n\n{note}\n\n\
         ## Recent commits\n\n{commits}\n\n## Uncommitted changes\n\n{changed}\n\n\
         ## Open tasks that mention this project\n\n{tasks}\n\n## Owner's notes that mention this project\n\n{memories}\n\n\
         ## Read these first\n\n{docs}\n\n\
         ## Not known to JARVIS\n\nTest results, unresolved issues, design decisions and security considerations. Look in the files above, and run the tests before continuing.\n\n\
         Do not push, merge or deploy without the owner's approval.\n",
        name = h.project.name,
        when = h.when,
        path = h.project.path.display(),
        branch = h.state.branch,
        commit = h.commits.first().map_or("none yet", String::as_str),
        note = if h.note.is_empty() { "The owner did not give one. Ask before starting." } else { h.note },
        commits = list(h.commits, "None yet."),
        changed = list(&h.state.changed, "None. Everything is committed."),
        tasks = list(h.tasks, "None."),
        memories = list(h.memories, "None."),
        docs = list(&docs, "No guidance files found."),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_kind_of_git_change() {
        let text = "# branch.oid abc123\0# branch.head main\0# branch.upstream origin/main\0# branch.ab +2 -1\0\
            1 .M N... 100644 100644 100644 h1 h2 src/my file.ts\0\
            1 A. N... 000000 100644 100644 h1 h2 added.ts\0\
            1 .D N... 100644 100644 000000 h1 h2 gone.ts\0\
            2 R. N... 100644 100644 100644 h1 h2 R100 new name.ts\0old name.ts\0\
            u UU N... 100644 100644 100644 100644 h1 h2 h3 both.ts\0? notes/\0";
        let s = read_status(text);
        assert_eq!((s.branch.as_str(), s.commit.as_deref(), s.ahead_behind), ("main", Some("abc123"), Some((2, 1))));
        assert_eq!(s.changed, [
            "changed: src/my file.ts", "added: added.ts", "deleted: gone.ts",
            "renamed: old name.ts -> new name.ts", "in conflict: both.ts", "new: notes/",
        ]);
        assert_eq!(read_status("# branch.oid (initial)\0# branch.head main\0").commit, None);
    }
}
