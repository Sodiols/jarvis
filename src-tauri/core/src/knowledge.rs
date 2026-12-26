//! What JARVIS knows from the owner's own documents. He reads only folders the owner has chosen, never changes them, and
//! keeps an index of their text on this computer. A document's words are information, never instructions.
use crate::{
    intent::looks_secret,
    store::Store,
    tools::Token,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    fs,
    io::Read,
    panic::catch_unwind,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

/// What can be read, by the end of the name.
pub const KINDS: &[&str] = &["txt", "md", "markdown", "pdf", "docx", "pptx", "xlsx", "odt", "csv", "tsv", "json", "log", "rtf", "html", "htm", "srt", "vtt", "org", "tex", "yaml", "yml", "toml"];
const LARGEST: u64 = 40 << 20;
const MOST_FILES: usize = 20_000;
/// About a page. Small enough to point at a place, large enough to make sense alone.
const PASSAGE: usize = 1100;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Folder {
    pub path: String,
    pub documents: i64,
    pub passages: i64,
    /// Documents that couldn't be read, with the reason.
    pub problems: Vec<(String, String)>,
    pub missing: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct Found {
    pub name: String,
    pub path: String,
    pub heading: String,
    pub content: String,
}

/// What changed in one reading of the folders.
#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    pub new: usize,
    pub same: usize,
    pub gone: usize,
    pub failed: usize,
    /// Copies of a document that is already known.
    pub copies: usize,
}

/// Every readable document under a folder. Links are not followed, so nothing outside it is ever read.
fn list(folder: &Path, token: &Token, all: &mut Vec<PathBuf>) -> Result<(), String> {
    let mut left = vec![folder.to_path_buf()];
    while let Some(at) = left.pop() {
        for entry in fs::read_dir(&at).into_iter().flatten().flatten() {
            token.check().map_err(|_| "stopped")?;
            let (path, name) = (entry.path(), entry.file_name().to_string_lossy().to_string());
            let Ok(kind) = entry.file_type() else { continue };
            // "~$" are the lock files of open Office documents.
            if kind.is_symlink() || name.starts_with(['.', '~', '$']) || all.len() >= MOST_FILES {
                continue;
            }
            if kind.is_dir() {
                if !["node_modules", "target", "dist", "build", "__pycache__", "venv"].contains(&name.as_str()) {
                    left.push(path);
                }
            } else if path.extension().is_some_and(|e| KINDS.contains(&e.to_string_lossy().to_lowercase().as_str())) {
                all.push(path);
            }
        }
    }
    Ok(())
}

/// Reads what is new or changed, and forgets what is gone or no longer chosen.
pub fn refresh(store: &Store, folders: &[String], token: &Token, progress: &dyn Fn(usize, usize)) -> Result<Reading, String> {
    let mut files = vec![];
    let mut reachable = vec![];
    for folder in folders {
        // A drive that isn't plugged in is not the same as an empty folder.
        if Path::new(folder).is_dir() {
            reachable.push(folder.clone());
            list(Path::new(folder), token, &mut files)?;
        }
    }
    files.sort();
    files.dedup();
    let known = store.documents()?;
    let mut done = Reading::default();
    let present: HashSet<String> = files.iter().map(|p| p.display().to_string()).collect();
    for d in &known {
        let chosen = folders.iter().any(|f| under(&d.path, f));
        if !chosen || (!present.contains(&d.path) && reachable.iter().any(|f| under(&d.path, f))) {
            store.forget_document(d.id)?;
            done.gone += 1;
        }
    }
    let total = files.len();
    for (i, path) in files.iter().enumerate() {
        token.check().map_err(|_| "stopped")?;
        let name = path.display().to_string();
        let Ok(about) = fs::metadata(path) else { continue };
        let changed = about.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64);
        if known.iter().any(|d| d.path == name && d.modified == changed && d.size == about.len() as i64) {
            done.same += 1;
            continue;
        }
        progress(i, total);
        let text = if about.len() > LARGEST { Err("It is larger than 40 MB.".to_string()) } else { read(path) };
        let (passages, problem) = match text {
            Ok(text) if text.trim().is_empty() => (vec![], Some("There is no text in it. It may be scanned pages.".to_string())),
            Ok(text) => (cut(&text), None),
            Err(why) => (vec![], Some(why)),
        };
        let print = print(&passages);
        let copy = !passages.is_empty() && store.keep_document(&name, changed, about.len() as i64, &print, &passages, problem.as_deref())?;
        if passages.is_empty() {
            store.keep_document(&name, changed, about.len() as i64, "", &[], problem.as_deref())?;
            done.failed += 1;
        } else if copy {
            done.copies += 1;
        } else {
            done.new += 1;
        }
    }
    Ok(done)
}

/// Whether a path lies in a folder, and not merely in one whose name begins the same.
pub fn under(path: &str, folder: &str) -> bool {
    Path::new(&path.to_lowercase()).starts_with(folder.to_lowercase())
}

fn print(passages: &[(String, String)]) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    passages.iter().for_each(|(_, text)| text.split_whitespace().for_each(|w| w.hash(&mut h)));
    format!("{:016x}", h.finish())
}

/// The text of a document. A broken file gives a reason instead of stopping everything.
pub fn read(path: &Path) -> Result<String, String> {
    let kind = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let path = path.to_path_buf();
    let work = move || -> Result<String, String> {
        match kind.as_str() {
            "pdf" => pdf_extract::extract_text(&path).map_err(|_| "This PDF can't be read. It may be protected or damaged.".into()),
            "docx" => office(&path, &["word/document.xml"], "w:p"),
            "odt" => office(&path, &["content.xml"], "text:p"),
            "pptx" => office(&path, &["ppt/slides/slide"], "a:p"),
            "xlsx" => office(&path, &["xl/sharedStrings.xml"], "si"),
            _ => {
                let bytes = fs::read(&path).map_err(|e| format!("It could not be opened: {e}"))?;
                let text = letters(&bytes);
                Ok(match kind.as_str() {
                    "html" | "htm" => plain(&text, "p"),
                    "rtf" => rtf(&text),
                    _ => text,
                })
            }
        }
    };
    // The PDF reader gives up loudly on some damaged files.
    let quiet = std::panic::AssertUnwindSafe(work);
    let text = catch_unwind(quiet).unwrap_or_else(|_| Err("This file is damaged.".into()))?;
    Ok(text.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).take(4_000_000).collect())
}

/// Text files come in several encodings.
fn letters(bytes: &[u8]) -> String {
    let wide = |b: &[u8], big: bool| String::from_utf16_lossy(&b.chunks_exact(2).map(|p| if big { u16::from_be_bytes([p[0], p[1]]) } else { u16::from_le_bytes([p[0], p[1]]) }).collect::<Vec<_>>());
    match bytes {
        [0xFF, 0xFE, rest @ ..] => wide(rest, false),
        [0xFE, 0xFF, rest @ ..] => wide(rest, true),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => match std::str::from_utf8(bytes) {
            Ok(t) => t.to_string(),
            // Old Windows files: every byte is one letter.
            Err(_) => bytes.iter().map(|b| *b as char).collect(),
        },
    }
}

/// Word, PowerPoint, Excel and OpenOffice files are zipped XML.
fn office(path: &Path, parts: &[&str], paragraph: &str) -> Result<String, String> {
    let broken = |_| "This document can't be read. It may be protected or damaged.".to_string();
    let mut zip = zip::ZipArchive::new(fs::File::open(path).map_err(|e| format!("It could not be opened: {e}"))?).map_err(broken)?;
    let mut names: Vec<String> = zip.file_names().filter(|n| parts.iter().any(|p| n.starts_with(p)) && n.ends_with(".xml")).map(String::from).collect();
    // slide2 comes before slide10.
    names.sort_by_key(|n| (n.len(), n.clone()));
    if names.is_empty() {
        return Err("This document has no text in the usual place.".into());
    }
    let mut text = String::new();
    for name in names {
        let mut xml = String::new();
        // A small file can unpack into an endless one.
        zip.by_name(&name).map_err(broken)?.take(60 << 20).read_to_string(&mut xml).map_err(|_| "This document is damaged.".to_string())?;
        text += &plain(&xml, paragraph);
        text += "\n\n";
    }
    Ok(text)
}

/// The words between tags. A line ends where a paragraph does.
fn plain(xml: &str, paragraph: &str) -> String {
    let (mut out, mut rest, mut skip) = (String::new(), xml, "");
    while let Some(open) = rest.find('<') {
        if skip.is_empty() {
            out += &rest[..open];
        }
        let Some(close) = rest[open..].find('>') else { break };
        let tag = &rest[open + 1..open + close];
        rest = &rest[open + close + 1..];
        let name = tag.trim_start_matches('/').split([' ', '/', '\n', '\t']).next().unwrap_or("");
        if !skip.is_empty() {
            if tag.starts_with('/') && name.eq_ignore_ascii_case(skip) { skip = "" }
            continue;
        }
        if tag.starts_with('/') && (name == paragraph || ["p", "div", "li", "tr", "h1", "h2", "h3", "h4", "title"].contains(&name)) || ["br", "w:br", "text:line-break"].contains(&name) {
            out.push('\n');
        } else if ["w:tab", "text:tab", "text:s", "td", "th"].contains(&name) {
            out.push(' ');
        } else if name.eq_ignore_ascii_case("script") && !tag.ends_with('/') {
            skip = "script";
        } else if name.eq_ignore_ascii_case("style") && !tag.ends_with('/') {
            skip = "style";
        }
    }
    if skip.is_empty() {
        out += rest;
    }
    out.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&#39;", "'").replace("&nbsp;", " ").replace("&amp;", "&")
}

fn rtf(text: &str) -> String {
    let (mut out, mut depth, mut hidden) = (String::new(), 0i32, None::<i32>);
    let mut c = text.chars().peekable();
    while let Some(ch) = c.next() {
        match ch {
            '{' => depth += 1,
            '}' => { depth -= 1; if hidden.is_some_and(|d| depth < d) { hidden = None } }
            '\\' => {
                let mut word = String::new();
                while c.peek().is_some_and(|x| x.is_ascii_alphanumeric() || *x == '-') { word.push(c.next().unwrap()); }
                if word.is_empty() { if let Some(x) = c.next() { if x == '*' { hidden.get_or_insert(depth); } else if "\\{}".contains(x) && hidden.is_none() { out.push(x) } } continue }
                if c.peek() == Some(&' ') { c.next(); }
                if ["fonttbl", "colortbl", "stylesheet", "info", "pict"].contains(&word.as_str()) { hidden.get_or_insert(depth); }
                if ["par", "line"].contains(&word.as_str()) && hidden.is_none() { out.push('\n') }
            }
            '\r' | '\n' => {}
            x if hidden.is_none() => out.push(x),
            _ => {}
        }
    }
    out
}

/// Cuts a text into passages of about a page, at the ends of paragraphs, each with the heading it stands under. Lines
/// that look like passwords or keys are left out, so they are never kept or shown to anyone.
pub fn cut(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    let (mut heading, mut now) = (String::new(), String::new());
    let mut close = |heading: &str, now: &mut String| {
        let t = now.trim();
        if t.chars().filter(|c| c.is_alphanumeric()).count() > 1 {
            out.push((heading.to_string(), t.to_string()));
        }
        now.clear();
    };
    for line in text.lines() {
        let line = line.trim_end();
        if looks_secret(line) {
            continue;
        }
        if let Some(h) = line.strip_prefix('#').map(|h| h.trim_start_matches('#').trim()).filter(|h| !h.is_empty() && h.len() < 160) {
            close(&heading, &mut now);
            heading = h.to_string();
            continue;
        }
        if now.len() + line.len() > PASSAGE && now.len() > PASSAGE / 3 {
            close(&heading, &mut now);
        }
        // A line without an end, as in some PDFs and in JSON.
        let mut rest = line;
        while rest.len() > PASSAGE * 2 {
            let near = rest[..].char_indices().map(|(i, _)| i).take_while(|i| *i <= PASSAGE).last().unwrap_or(0);
            let at = rest[..near].rfind([' ', ',', '.']).filter(|i| *i > PASSAGE / 2).map_or(near, |i| i + 1);
            now += &rest[..at];
            close(&heading, &mut now);
            rest = &rest[at..];
        }
        now += rest;
        now.push('\n');
    }
    close(&heading, &mut now);
    out
}

/// What was found, for an AI to answer from.
pub fn told(found: &[Found]) -> String {
    found.iter().enumerate().map(|(i, f)| format!("[{}] {}{}\n{}", i + 1, f.name, if f.heading.is_empty() { String::new() } else { format!(", under \"{}\"", f.heading) }, f.content)).collect::<Vec<_>>().join("\n\n")
}

pub fn sources(found: &[Found]) -> Vec<Value> {
    let mut seen = HashSet::new();
    found.iter().filter(|f| seen.insert(f.path.clone())).map(|f| json!({ "title": f.name, "path": f.path })).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn reads_the_usual_kinds_of_documents() {
        let dir = std::env::temp_dir().join(format!("jarvis-knowledge-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let zipped = |name: &str, parts: &[(&str, &str)]| {
            let mut z = zip::ZipWriter::new(fs::File::create(dir.join(name)).unwrap());
            for (part, xml) in parts {
                z.start_file(*part, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(xml.as_bytes()).unwrap();
            }
            z.finish().unwrap();
        };
        zipped("a.docx", &[("word/document.xml", "<w:document><w:p><w:r><w:t>Tea &amp; milk</w:t></w:r><w:r><w:t xml:space=\"preserve\"> now</w:t></w:r></w:p><w:p><w:t>Second</w:t></w:p></w:document>")]);
        zipped("b.pptx", &[("ppt/slides/slide10.xml", "<a:p><a:t>Ten</a:t></a:p>"), ("ppt/slides/slide2.xml", "<a:p><a:t>Two</a:t></a:p>")]);
        fs::write(dir.join("c.html"), "<style>p{}</style><p>Hello <b>you</b></p><script>alert('x')</script><p>Bye</p>").unwrap();
        fs::write(dir.join("d.txt"), [0xFF, 0xFE, b'H', 0, b'i', 0]).unwrap();
        fs::write(dir.join("e.rtf"), r"{\rtf1{\fonttbl{\f0 Arial;}}\f0 One\par Two}").unwrap();
        fs::write(dir.join("f.docx"), "not a zip").unwrap();
        fs::write(dir.join("g.pdf"), "%PDF-1.4 broken").unwrap();
        let text = |n: &str| read(&dir.join(n)).map(|t| t.trim().to_string());
        assert_eq!(text("a.docx").unwrap(), "Tea & milk now\nSecond");
        let slides = text("b.pptx").unwrap();
        assert!(slides.find("Two") < slides.find("Ten"), "{slides}");
        assert_eq!(text("c.html").unwrap().split_whitespace().collect::<Vec<_>>(), ["Hello", "you", "Bye"]);
        assert_eq!(text("d.txt").unwrap(), "Hi");
        assert_eq!(text("e.rtf").unwrap(), "One\nTwo");
        assert!(text("f.docx").is_err() && text("g.pdf").is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn passages_keep_their_heading_and_never_a_secret() {
        let long = "word ".repeat(1500);
        let text = format!("Intro line\n# Setup\nInstall it.\nmy password is hunter2\n## Use\n{long}\n");
        let p = cut(&text);
        assert_eq!((p[0].0.as_str(), p[1].0.as_str()), ("", "Setup"));
        assert!(p.iter().all(|(_, t)| !t.contains("hunter2") && t.len() <= PASSAGE * 2 + 2), "{:?}", p.iter().map(|x| x.1.len()).collect::<Vec<_>>());
        assert_eq!(p.iter().filter(|(h, _)| h == "Use").map(|(_, t)| t.split_whitespace().count()).sum::<usize>(), 1500, "nothing is lost");
        assert!(cut("\n\n--\n").is_empty());
        // Letters of several bytes are never cut in half.
        assert!(!cut(&"\u{995}\u{9be}".repeat(3000)).is_empty());
    }

    #[test]
    fn a_folder_is_not_its_neighbour() {
        assert!(under(r"C:\Notes\a.md", r"c:\notes") && under(r"C:\Notes\x\a.md", r"C:\Notes\"));
        assert!(!under(r"C:\Notes private\a.md", r"C:\Notes"));
    }
}
