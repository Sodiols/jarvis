//! Control of Chrome and Edge through the DevTools Protocol, with a separate profile of JARVIS's own.
//!
//! Tabs are named by their target animal id, not by their title, so they stay the same while their page changes. Actions
//! find elements by role, name and text, then click them with the browser's own input, and read the page back to check it.
use serde_json::{json, Value};
use std::{
    fs,
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};
use tungstenite::{stream::MaybeTlsStream, Message, WebSocket};

/// Where the browser keeps its debugging port once it is up.
fn port_file(profile: &Path) -> PathBuf {
    profile.join("DevToolsActivePort")
}

/// Finds the Chrome or Edge program installed on this computer.
pub fn discover() -> Option<PathBuf> {
    if let Ok(chosen) = std::env::var("JARVIS_BROWSER") {
        let p = PathBuf::from(chosen);
        if p.is_file() {
            return Some(p);
        }
    }
    let roots = [
        std::env::var("PROGRAMFILES").unwrap_or_else(|_| r"C:\Program Files".into()),
        std::env::var("PROGRAMFILES(X86)").unwrap_or_else(|_| r"C:\Program Files (x86)".into()),
        std::env::var("LOCALAPPDATA").unwrap_or_default(),
    ];
    let mut places: Vec<PathBuf> = vec![];
    for root in &roots {
        if root.is_empty() {
            continue;
        }
        places.push(Path::new(root).join(r"Google\Chrome\Application\chrome.exe"));
        places.push(Path::new(root).join(r"Microsoft\Edge\Application\msedge.exe"));
    }
    let chrome = places.iter().find(|p| p.is_file()).cloned();
    // Chrome first, then Edge, as the owner expects Chrome when both are installed.
    chrome.or_else(|| places.iter().skip(1).find(|p| p.is_file()).cloned())
}

pub fn browser_name(program: &Path) -> &'static str {
    let lower = program.to_string_lossy().to_lowercase();
    if lower.contains("edge") { "Edge" } else { "Chrome" }
}

/// The port file says the port on its first line.
pub fn read_port(profile: &Path) -> Option<u16> {
    fs::read_to_string(port_file(profile)).ok()?.lines().next()?.trim().parse().ok()
}

fn http(port: u16, method: &str, path: &str) -> Result<Value, String> {
    let url = format!("http://127.0.0.1:{port}{path}");
    let answer = match method {
        "GET" => ureq::get(&url).call(),
        "PUT" => ureq::put(&url).send_empty(),
        _ => ureq::post(&url).send_empty(),
    }
    .map_err(|e| format!("The browser did not answer: {e}"))?;
    let body = answer.into_body().read_to_string().map_err(|e| e.to_string())?;
    serde_json::from_str(&body).or_else(|_| Ok(Value::String(body))).map_err(|e: serde_json::Error| e.to_string())
}

pub struct Session {
    pub port: u16,
    pub program: PathBuf,
    pub profile: PathBuf,
}

impl Session {
    pub fn name(&self) -> &'static str {
        browser_name(&self.program)
    }
    /// Every open tab, with its stable id.
    pub fn tabs(&self) -> Result<Vec<Value>, String> {
        let list = http(self.port, "GET", "/json/list")?;
        Ok(list
            .as_array()
            .map(|a| a.iter().filter(|t| t["type"] == "page").map(|t| json!({ "id": t["id"], "title": t["title"], "url": t["url"] })).collect())
            .unwrap_or_default())
    }
    /// Reuses a tab with this address or title, or opens a new one and goes to the address.
    pub fn go(&self, address: &str) -> Result<Value, String> {
        let tabs = self.tabs()?;
        let wanted = wanted_tab(&tabs, address).or_else(|| wanted_tab(&tabs, ""));
        if let Some(tab) = wanted {
            let id = tab["id"].as_str().unwrap_or("").to_string();
            let already = same_page(tab["url"].as_str().unwrap_or(""), address);
            let ws = self.ws_for(&id)?;
            if !already {
                let mut page = Page::open(&ws)?;
                page.call("Page.navigate", json!({ "url": address }))?;
                page.wait_loaded(Duration::from_secs(15))?;
            } else {
                let _ = http(self.port, "GET", &format!("/json/activate/{id}"));
            }
            let info = Page::open(&ws)?.snapshot()?;
            return Ok(json!({ "id": id, "reused": true, "title": info["title"], "url": info["url"], "ready": info["ready"] }));
        }
        let opened = http(self.port, "PUT", &format!("/json/new?url={}", encode(address)))?;
        let id = opened["id"].as_str().unwrap_or("").to_string();
        let ws = opened["webSocketDebuggerUrl"].as_str().map(String::from).or_else(|| self.ws_for(&id).ok()).unwrap_or_default();
        let mut page = Page::open(&ws)?;
        page.wait_loaded(Duration::from_secs(15))?;
        let info = page.snapshot()?;
        Ok(json!({ "id": id, "reused": false, "title": info["title"], "url": info["url"], "ready": info["ready"] }))
    }
    /// The WebSocket address of one tab.
    pub fn ws_for(&self, id: &str) -> Result<String, String> {
        let list = http(self.port, "GET", "/json/list")?;
        list.as_array()
            .into_iter()
            .flatten()
            .find(|t| t["id"] == id)
            .and_then(|t| t["webSocketDebuggerUrl"].as_str().map(String::from))
            .ok_or_else(|| "That tab is gone.".to_string())
    }
    /// The tab an action is about: the one that is active, then one with the address or title, then a new one.
    pub fn target(&self, about: &str) -> Result<String, String> {
        let tabs = self.tabs()?;
        if let Some(t) = wanted_tab(&tabs, about) {
            return t["id"].as_str().map(String::from).ok_or_else(|| "That tab has no id.".into());
        }
        let opened = self.go("about:blank")?;
        opened["id"].as_str().map(String::from).ok_or_else(|| "No tab could be opened.".into())
    }
    pub fn page(&self, id: &str) -> Result<Page, String> {
        Page::open(&self.ws_for(id)?)
    }
}

fn encode(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || "-_.~:/?&=".contains(b as char) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Finds a tab by address, title, or "this" for the first tab. Pure, so it is tested without a browser.
pub fn wanted_tab<'a>(tabs: &'a [Value], about: &str) -> Option<&'a Value> {
    let about = about.trim();
    if about.is_empty() || about.eq_ignore_ascii_case("this") || about.eq_ignore_ascii_case("active") || about.eq_ignore_ascii_case("current") {
        return tabs.first();
    }
    let lower = about.to_lowercase();
    let host = lower.strip_prefix("https://").or(lower.strip_prefix("http://")).unwrap_or(&lower).split('/').next().unwrap_or("").trim_start_matches("www.");
    tabs.iter().find(|t| {
        let url = t["url"].as_str().unwrap_or("").to_lowercase();
        let title = t["title"].as_str().unwrap_or("").to_lowercase();
        (!host.is_empty() && (url.contains(host) || url == lower)) || title.contains(&lower) || lower.contains(&title) && title.len() > 3
    })
}

/// True when two addresses are the same page, ignoring a trailing slash and the scheme.
pub fn same_page(a: &str, b: &str) -> bool {
    fn clean(s: &str) -> String {
        let s = s.trim().to_lowercase();
        let s = s.strip_prefix("https://").or(s.strip_prefix("http://")).unwrap_or(&s).to_string();
        let s = s.strip_prefix("www.").unwrap_or(&s).to_string();
        s.trim_end_matches('/').to_string()
    }
    !a.is_empty() && clean(a) == clean(b)
}

/// Starts the browser with JARVIS's own profile and waits for its debugging port. Returns the session and the child.
/// `headless` is for tests and servers without a screen.
pub fn launch(folder: &Path, headless: bool) -> Result<(Session, Child), String> {
    let program = discover().ok_or_else(|| "Chrome or Edge is not installed on this computer.".to_string())?;
    let profile = folder.join("browser-profile");
    fs::create_dir_all(&profile).map_err(|e| e.to_string())?;
    // A port file from an older run is stale; Chrome writes it again when it is ready.
    let _ = fs::remove_file(port_file(&profile));
    let mut cmd = Command::new(&program);
    cmd.arg("--remote-debugging-port=0")
        .arg(format!("--user-data-dir={}", profile.display()))
        .args(["--no-first-run", "--no-default-browser-check", "--disable-background-networking", "--disable-sync", "--disable-extensions", "--disable-popup-blocking"])
        .arg(if headless { "--headless=new" } else { "--start-maximized" });
    if headless {
        cmd.args(["--disable-gpu", "--window-size=1280,900"]);
    }
    cmd.arg("about:blank").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // Not shown in a console window.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let child = cmd.spawn().map_err(|e| format!("{} would not start: {e}", browser_name(&program)))?;
    let began = Instant::now();
    let mut port = None;
    while began.elapsed() < Duration::from_secs(20) {
        if let Some(p) = read_port(&profile) {
            if http(p, "GET", "/json/version").is_ok() {
                port = Some(p);
                break;
            }
        }
        sleep(Duration::from_millis(150));
    }
    match port {
        Some(port) => Ok((Session { port, program, profile }, child)),
        None => {
            let mut child = child;
            let _ = child.kill();
            Err("The browser did not open a debugging port.".into())
        }
    }
}

/// Uses a running browser of JARVIS's own, or starts one. The browser stays open for the next task.
pub fn ensure(folder: &Path, headless: bool) -> Result<Session, String> {
    let profile = folder.join("browser-profile");
    if let Some(port) = read_port(&profile) {
        if http(port, "GET", "/json/version").is_ok() {
            let program = discover().unwrap_or_else(|| PathBuf::from("chrome.exe"));
            return Ok(Session { port, program, profile });
        }
    }
    let (session, _child) = launch(folder, headless)?;
    Ok(session)
}

/// One tab's DevTools connection.
pub struct Page {
    socket: WebSocket<MaybeTlsStream<TcpStream>>,
    next: i64,
    pub dialogs: Vec<String>,
}

impl Page {
    pub fn open(ws: &str) -> Result<Page, String> {
        let (mut socket, _) = tungstenite::connect(ws).map_err(|e| format!("Could not talk to the tab: {e}"))?;
        if let MaybeTlsStream::Plain(stream) = socket.get_mut() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(12)));
            let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
        }
        Ok(Page { socket, next: 0, dialogs: vec![] })
    }

    /// Sends one command and waits for its own answer. Handles alerts and confirms on the way, accepting them, and
    /// stores what they said.
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next += 1;
        let id = self.next;
        let body = json!({ "id": id, "method": method, "params": params }).to_string();
        self.socket.send(Message::text(body)).map_err(|e| e.to_string())?;
        let began = Instant::now();
        loop {
            if began.elapsed() > Duration::from_secs(15) {
                return Err(format!("The browser took too long to answer {method}."));
            }
            let text = match self.socket.read() {
                Ok(Message::Text(t)) => t.to_string(),
                Ok(Message::Binary(b)) => String::from_utf8_lossy(&b).to_string(),
                Ok(Message::Close(_)) => return Err("The tab closed the connection.".into()),
                Ok(_) => continue,
                Err(tungstenite::Error::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => {
                    return Err(format!("The browser did not answer {method} in time."))
                }
                Err(e) => return Err(e.to_string()),
            };
            let Ok(answer) = serde_json::from_str::<Value>(&text) else { continue };
            if answer["method"] == "Page.javascriptDialogOpening" {
                let message = answer["params"]["message"].as_str().unwrap_or("").to_string();
                self.dialogs.push(message);
                let _ = self.handle_dialog(true);
                continue;
            }
            if answer["id"].as_i64() != Some(id) {
                continue;
            }
            if let Some(err) = answer.get("error") {
                return Err(format!("{}: {}", method, err["message"].as_str().unwrap_or("failed")));
            }
            return Ok(answer.get("result").cloned().unwrap_or(Value::Null));
        }
    }

    fn handle_dialog(&mut self, accept: bool) -> Result<(), String> {
        self.next += 1;
        let id = self.next;
        let body = json!({ "id": id, "method": "Page.handleJavaScriptDialog", "params": { "accept": accept } }).to_string();
        self.socket.send(Message::text(body)).map_err(|e| e.to_string())?;
        for _ in 0..20 {
            let Ok(Message::Text(t)) = self.socket.read() else { continue };
            if let Ok(v) = serde_json::from_str::<Value>(&t.to_string()) {
                if v["id"].as_i64() == Some(id) {
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    /// Runs JavaScript in the page and returns its value.
    pub fn eval(&mut self, expression: &str) -> Result<Value, String> {
        let answer = self.call("Runtime.evaluate", json!({ "expression": expression, "returnByValue": true, "awaitPromise": true, "userGesture": true }))?;
        if let Some(err) = answer.get("exceptionDetails") {
            return Err(format!("The page script failed: {}", err["text"].as_str().unwrap_or("error")));
        }
        Ok(answer["result"]["value"].clone())
    }

    /// Waits until the page says it has finished loading, including a short settle time for scripts.
    pub fn wait_loaded(&mut self, within: Duration) -> Result<(), String> {
        let began = Instant::now();
        loop {
            if let Ok(v) = self.eval("document.readyState") {
                if v == "complete" {
                    sleep(Duration::from_millis(250));
                    return Ok(());
                }
            }
            if began.elapsed() > within {
                return Err("The page did not finish loading.".into());
            }
            sleep(Duration::from_millis(120));
        }
    }

    pub fn enable_dialogs(&mut self) -> Result<(), String> {
        self.call("Page.enable", json!({}))?;
        Ok(())
    }

    /// Title, address, visible text and the named, clickable things on the page.
    pub fn snapshot(&mut self) -> Result<Value, String> {
        let script = r#"(() => {
            const out = [];
            const seen = new Set();
            const nodes = document.querySelectorAll('a,button,input,textarea,select,[role],[contenteditable=true],[onclick]');
            for (const el of nodes) {
                const r = el.getBoundingClientRect();
                if (r.width < 2 || r.height < 2) continue;
                const style = window.getComputedStyle(el);
                if (style.visibility === 'hidden' || style.display === 'none' || style.opacity === '0') continue;
                const tag = el.tagName.toLowerCase();
                const type = (el.getAttribute('type') || '').toLowerCase();
                const role = el.getAttribute('role') || ({a: 'link', button: 'button', input: type === 'checkbox' ? 'checkbox' : (type === 'radio' ? 'radio' : (type === 'submit' || type === 'button' ? 'button' : 'textbox')), textarea: 'textbox', select: 'combobox'}[tag] || (el.isContentEditable ? 'textbox' : 'generic'));
                const name = (el.getAttribute('aria-label') || el.getAttribute('placeholder') || el.getAttribute('title') || el.innerText || el.value || el.getAttribute('name') || el.id || '').trim().replace(/\s+/g, ' ').slice(0, 120);
                const key = role + '|' + name + '|' + Math.round(r.x) + '|' + Math.round(r.y);
                if (seen.has(key)) continue;
                seen.add(key);
                out.push({ role, name, tag, type, id: el.id || '', x: Math.round(r.x + r.width / 2), y: Math.round(r.y + r.height / 2), w: Math.round(r.width), h: Math.round(r.height) });
                if (out.length >= 150) break;
            }
            return {
                title: document.title,
                url: location.href,
                ready: document.readyState,
                text: (document.body ? document.body.innerText : '').slice(0, 6000),
                elements: out,
                scrollY: window.scrollY,
                height: document.documentElement.scrollHeight,
            };
        })()"#;
        self.eval(script)
    }

    /// Finds one element by role and/or words, scrolls it into view and returns its fresh place. `index` picks among
    /// several matches (1-based), so "the second result" works.
    pub fn locate(&mut self, role: Option<&str>, name: &str, index: usize) -> Result<Value, String> {
        let snap = self.snapshot()?;
        let wanted = name.trim().to_lowercase();
        let role = role.map(|r| r.to_lowercase());
        let mut matches: Vec<&Value> = snap["elements"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|e| {
                let r_ok = role.as_deref().is_none_or(|r| e["role"].as_str().unwrap_or("").eq_ignore_ascii_case(r));
                let n = e["name"].as_str().unwrap_or("").to_lowercase();
                let t = e["tag"].as_str().unwrap_or("");
                r_ok && (wanted.is_empty() || n == wanted || n.contains(&wanted) || (wanted.contains(&n) && n.len() > 2) || (wanted == "textbox" && (t == "input" || t == "textarea")))
            })
            .collect();
        if matches.is_empty() {
            return Err(format!("I don't see \"{name}\" on the page. I see: {}.", describe(&snap, 8)));
        }
        // Prefer the exact name over a partial one.
        matches.sort_by_key(|e| (e["name"].as_str().unwrap_or("").to_lowercase() != wanted) as u8);
        let at = if index == 0 { 0 } else { index - 1 };
        if at >= matches.len() {
            return Err(format!("There are only {} things like \"{name}\" on the page.", matches.len()));
        }
        let pick = matches[at];
        let id = pick["id"].as_str().unwrap_or("");
        let tag = pick["tag"].as_str().unwrap_or("");
        let exact = pick["name"].as_str().unwrap_or("").replace('\\', "\\\\").replace('\'', "\\'");
        let script = if !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || "-_:.".contains(c)) {
            format!("(() => {{ const el = document.getElementById('{id}'); if (!el) return null; el.scrollIntoView({{block:'center'}}); const r = el.getBoundingClientRect(); return {{ x: Math.round(r.x+r.width/2), y: Math.round(r.y+r.height/2), name: (el.getAttribute('aria-label')||el.innerText||el.value||el.id||'').trim().slice(0,120) }}; }})()")
        } else {
            format!("(() => {{ const all = [...document.querySelectorAll('{tag}')]; const el = all.find(e => (e.getAttribute('aria-label')||e.getAttribute('placeholder')||e.innerText||e.value||'').trim().replace(/\\s+/g,' ') === '{exact}') || all.find(e => (e.innerText||e.value||'').trim().toLowerCase().includes('{exact}'.toLowerCase())); if (!el) return null; el.scrollIntoView({{block:'center'}}); const r = el.getBoundingClientRect(); return {{ x: Math.round(r.x+r.width/2), y: Math.round(r.y+r.height/2), name: (el.getAttribute('aria-label')||el.innerText||el.value||'').trim().slice(0,120) }}; }})()")
        };
        let fresh = self.eval(&script)?;
        if fresh.is_null() {
            return Err(format!("I can't find \"{name}\" on the page any more; it may have moved."));
        }
        Ok(json!({ "x": fresh["x"], "y": fresh["y"], "name": fresh["name"], "role": pick["role"], "matches": matches.len() }))
    }

    /// Clicks at a place with the browser's own mouse input.
    pub fn click_at(&mut self, x: f64, y: f64) -> Result<(), String> {
        for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
            self.call("Input.dispatchMouseEvent", json!({ "type": kind, "x": x, "y": y, "button": if kind == "mouseMoved" { "none" } else { "left" }, "clickCount": if kind == "mouseMoved" { 0 } else { 1 } }))?;
            sleep(Duration::from_millis(40));
        }
        Ok(())
    }

    /// Focuses a text field, clears it and types into it. Falls back to the page's own value setter for fields that ignore keys.
    pub fn fill_at(&mut self, x: f64, y: f64, text: &str) -> Result<String, String> {
        self.click_at(x, y)?;
        let select = "(() => { const el = document.activeElement; if (!el) return 'none'; el.select && el.select(); return el.tagName.toLowerCase(); })()";
        self.eval(select)?;
        self.call("Input.insertText", json!({ "text": text }))?;
        let read = self.eval("(() => { const el = document.activeElement; return el ? (el.value !== undefined ? el.value : el.innerText) : ''; })()")
            .ok()
            .and_then(|v| v.as_str().map(String::from))
            .unwrap_or_default();
        if read != text {
            // Plain text areas and pages that block synthetic keys accept the value directly.
            let quoted = json!(text).to_string();
            let js = format!(
                "(() => {{ const el = document.activeElement || document.querySelector('input,textarea'); if (!el) return ''; const proto = el.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype; const set = Object.getOwnPropertyDescriptor(proto, 'value').set; set.call(el, {quoted}); el.dispatchEvent(new Event('input', {{bubbles:true}})); el.dispatchEvent(new Event('change', {{bubbles:true}})); return el.value !== undefined ? el.value : el.innerText; }})()"
            );
            let again = self.eval(&js)?;
            return Ok(again.as_str().unwrap_or("").to_string());
        }
        Ok(read)
    }

    pub fn scroll(&mut self, direction: &str, amount: i64) -> Result<Value, String> {
        let before = self.eval("window.scrollY")?.as_f64().unwrap_or(0.0);
        match direction {
            "down" => {
                self.eval(&format!("window.scrollBy({{top:{amount},behavior:'instant'}})"))?;
            }
            "up" => {
                self.eval(&format!("window.scrollBy({{top:-{amount},behavior:'instant'}})"))?;
            }
            "top" => {
                self.eval("window.scrollTo(0,0)")?;
            }
            "bottom" => {
                self.eval("window.scrollTo(0, document.documentElement.scrollHeight)")?;
            }
            _ => return Err("I can scroll up, down, to the top or to the bottom.".into()),
        }
        sleep(Duration::from_millis(120));
        let after = self.eval("window.scrollY")?.as_f64().unwrap_or(0.0);
        Ok(json!({ "before": before, "after": after, "moved": (after - before) as i64 }))
    }

    pub fn screenshot(&mut self, to: &Path) -> Result<Value, String> {
        let shot = self.call("Page.captureScreenshot", json!({ "format": "png", "captureBeyondViewport": false }))?;
        let data = shot["data"].as_str().ok_or("The browser sent no picture.")?;
        let bytes = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, data).map_err(|e| e.to_string())?;
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(to, &bytes).map_err(|e| e.to_string())?;
        Ok(json!({ "path": to.display().to_string(), "bytes": bytes.len(), "title": self.snapshot().map(|s| s["title"].clone()).unwrap_or(Value::Null) }))
    }
}

fn describe(snap: &Value, most: usize) -> String {
    let names: Vec<String> = snap["elements"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| e["name"].as_str().filter(|n| !n.trim().is_empty()).map(|n| format!("{} ({})", n, e["role"].as_str().unwrap_or("thing"))))
        .take(most)
        .collect();
    if names.is_empty() { "nothing with a name".into() } else { names.join(", ") }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_are_found_by_address_and_title_not_position() {
        let tabs = vec![
            json!({ "id": "AAA", "title": "New Tab", "url": "chrome://newtab/" }),
            json!({ "id": "BBB", "title": "Blender Tutorials - YouTube", "url": "https://www.youtube.com/results?search_query=blender" }),
            json!({ "id": "CCC", "title": "Docs", "url": "https://docs.google.com/document/d/1/edit" }),
        ];
        assert_eq!(wanted_tab(&tabs, "this").unwrap()["id"], "AAA");
        assert_eq!(wanted_tab(&tabs, "youtube").unwrap()["id"], "BBB", "by address");
        assert_eq!(wanted_tab(&tabs, "Blender Tutorials").unwrap()["id"], "BBB", "by title");
        assert_eq!(wanted_tab(&tabs, "docs.google.com").unwrap()["id"], "CCC");
        assert!(wanted_tab(&tabs, "figma").is_none());
        assert!(same_page("https://www.youtube.com/", "youtube.com"));
        assert!(!same_page("https://www.youtube.com/watch?v=1", "https://www.youtube.com/"));
    }

    #[test]
    fn real_chrome_can_be_driven_without_touching_the_owner_profile() {
        if discover().is_none() {
            return;
        }
        let folder = std::env::temp_dir().join(format!("jarvis-browser-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let (session, mut child) = match launch(&folder, true) {
            Ok(s) => s,
            Err(e) => panic!("headless browser did not start: {e}"),
        };
        let page_url = "data:text/html,<html><head><title>JARVIS test page</title></head><body><h1>Browser</h1><button id='go' onclick=\"document.getElementById('out').textContent='clicked'\">Run action</button><input id='name' placeholder='Your name'><p id='out'>waiting</p></body></html>";
        let opened = session.go(page_url).expect("open page");
        assert_eq!(opened["title"], "JARVIS test page");
        let id = opened["id"].as_str().unwrap().to_string();
        let mut page = session.page(&id).expect("page connection");
        page.enable_dialogs().ok();
        let snap = page.snapshot().expect("snapshot");
        assert!(snap["text"].as_str().unwrap().contains("Browser"));
        assert!(snap["elements"].as_array().unwrap().iter().any(|e| e["name"] == "Run action" && e["role"] == "button"), "semantic roles: {snap}");
        let at = page.locate(Some("button"), "Run action", 1).expect("find button");
        assert_eq!(at["name"], "Run action");
        page.click_at(at["x"].as_f64().unwrap(), at["y"].as_f64().unwrap()).expect("click");
        sleep(Duration::from_millis(250));
        let after = page.snapshot().expect("snapshot after click");
        assert!(after["text"].as_str().unwrap().contains("clicked"), "click had an effect: {after}");
        let field = page.locate(Some("textbox"), "Your name", 1).expect("find field");
        let typed = page.fill_at(field["x"].as_f64().unwrap(), field["y"].as_f64().unwrap(), "Sayem").expect("fill");
        assert_eq!(typed, "Sayem");
        let scroll = page.scroll("down", 200).expect("scroll");
        assert!(scroll.get("after").is_some());
        let shot = folder.join("shot.png");
        let saved = page.screenshot(&shot).expect("screenshot");
        assert!(Path::new(saved["path"].as_str().unwrap()).is_file());
        assert!(fs::read(&shot).unwrap().starts_with(b"\x89PNG"));
        // Dialogs are accepted and remembered.
        let dialog_url = "data:text/html,<html><head><title>Dialog</title></head><body><button id='b' onclick=\"alert('saved')\">Save</button></body></html>";
        let opened2 = session.go(dialog_url).expect("open dialog page");
        let id2 = opened2["id"].as_str().unwrap().to_string();
        let mut page2 = session.page(&id2).expect("page2");
        page2.enable_dialogs().ok();
        let at = page2.locate(Some("button"), "Save", 1).expect("find save");
        page2.call("Input.dispatchMouseEvent", json!({"type":"mousePressed","x":at["x"],"y":at["y"],"button":"left","clickCount":1})).ok();
        page2.call("Input.dispatchMouseEvent", json!({"type":"mouseReleased","x":at["x"],"y":at["y"],"button":"left","clickCount":1})).ok();
        sleep(Duration::from_millis(200));
        let _ = page2.eval("1+1");
        assert!(page2.dialogs.iter().any(|d| d == "saved"), "dialog message was recorded: {:?}", page2.dialogs);
        // Tabs keep their ids while titles change.
        let tabs = session.tabs().expect("tabs");
        assert!(tabs.iter().any(|t| t["id"] == id));
        assert!(tabs.iter().any(|t| t["id"] == id2));
        // Reusing the same address does not open a second tab.
        let again = session.go(dialog_url).expect("reuse");
        assert_eq!(again["reused"], true);
        let _ = child.kill();
        let _ = child.wait();
        let _ = fs::remove_dir_all(&folder);
    }
}
