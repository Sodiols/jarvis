//! The web: addresses for the browser, public pages as text, and Wikipedia for when there is no Google. No account needed.
use crate::tools::{Fail, Token};
use serde_json::{json, Value};
use std::{net::{IpAddr, ToSocketAddrs}, time::Duration};
use ureq::tls::{TlsConfig, TlsProvider};

const LONGEST_PAGE: u64 = 3_000_000;
const AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) JARVIS-desktop/0.2 (personal assistant)";

/// Sites people open by name.
const SITES: &[(&str, &str)] = &[
    ("youtube", "https://www.youtube.com/"), ("google", "https://www.google.com/"), ("gmail", "https://mail.google.com/"), ("github", "https://github.com/"),
    ("facebook", "https://www.facebook.com/"), ("messenger", "https://www.messenger.com/"), ("instagram", "https://www.instagram.com/"), ("whatsapp web", "https://web.whatsapp.com/"),
    ("twitter", "https://x.com/"), ("x", "https://x.com/"), ("linkedin", "https://www.linkedin.com/"), ("reddit", "https://www.reddit.com/"), ("wikipedia", "https://en.wikipedia.org/"),
    ("stack overflow", "https://stackoverflow.com/"), ("chatgpt", "https://chatgpt.com/"), ("claude", "https://claude.ai/"), ("gemini", "https://gemini.google.com/"),
    ("google drive", "https://drive.google.com/"), ("google docs", "https://docs.google.com/"), ("google maps", "https://maps.google.com/"), ("google translate", "https://translate.google.com/"),
    ("google calendar", "https://calendar.google.com/"), ("youtube studio", "https://studio.youtube.com/"), ("netflix", "https://www.netflix.com/"), ("amazon", "https://www.amazon.com/"),
    ("supabase", "https://supabase.com/dashboard"), ("firebase", "https://console.firebase.google.com/"), ("vercel", "https://vercel.com/"), ("npm", "https://www.npmjs.com/"),
];

const SEARCHES: &[(&str, &str)] = &[
    ("google", "https://www.google.com/search?q="), ("youtube", "https://www.youtube.com/results?search_query="), ("github", "https://github.com/search?q="),
    ("wikipedia", "https://en.wikipedia.org/w/index.php?search="), ("stack overflow", "https://stackoverflow.com/search?q="), ("npm", "https://www.npmjs.com/search?q="),
];

/// The address for a site named in words ("youtube", "react.dev"), or None when it isn't clearly one.
pub fn site(name: &str) -> Option<String> {
    let mut name = name.trim().trim_end_matches(['.', '/']).to_lowercase();
    for extra in ["the ", "my "] {
        name = name.strip_prefix(extra).unwrap_or(&name).to_string();
    }
    for extra in [" please", " for me", " website", " site", " homepage", ".com"] {
        let short = name.strip_suffix(extra).unwrap_or(&name).to_string();
        if SITES.iter().any(|(n, _)| *n == short) || extra != ".com" {
            name = short;
        }
    }
    if let Some((_, address)) = SITES.iter().find(|(n, _)| *n == name) {
        return Some(address.to_string());
    }
    let bare = name.strip_prefix("https://").or(name.strip_prefix("http://")).unwrap_or(&name);
    let (host, path) = bare.split_once('/').map_or((bare, ""), |(h, p)| (h, p));
    let parts: Vec<&str> = host.split('.').collect();
    let real = parts.len() >= 2
        && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        && parts.last().is_some_and(|end| end.len() >= 2 && end.chars().all(|c| c.is_ascii_alphabetic()))
        // These end like file names, not like sites.
        && !["exe", "txt", "pdf", "bat", "zip", "doc", "docx", "js", "py", "ts", "json", "png", "jpg", "mp", "html"].contains(parts.last()?);
    (real && !path.contains(char::is_whitespace)).then(|| format!("https://{host}/{path}"))
}

/// True when opening an address can tell a stranger nothing: a well-known site, or a bare host without anything after it.
pub fn harmless(url: &str) -> bool {
    let host = |u: &str| u.split('/').nth(2).unwrap_or("").trim_start_matches("www.").to_lowercase();
    let rest: String = url.splitn(4, '/').nth(3).unwrap_or("").to_string();
    let own = host(url);
    SITES.iter().any(|(_, known)| host(known) == own) || (rest.is_empty() && own.split('.').count() <= 3 && own.len() <= 40)
}

/// The address of a search. Unknown places search Google for that site's name too.
pub fn search(query: &str, place: &str) -> (String, &'static str) {
    let place = place.trim().to_lowercase();
    let (name, start) = SEARCHES.iter().find(|(n, _)| *n == place).unwrap_or(&SEARCHES[0]);
    (format!("{start}{}", escape(query)), name)
}

/// The first video YouTube finds, so that it can be played and not only searched for.
pub fn first_video(query: &str) -> Option<(String, String)> {
    let page = agent().get(format!("https://www.youtube.com/results?search_query={}&hl=en", escape(query))).call().ok()?.into_body().with_config().limit(6 << 20).read_to_string().ok()?;
    video_in(&page)
}

/// Advertisements and channels come before the first real result, so only the part that describes a video counts.
fn video_in(page: &str) -> Option<(String, String)> {
    const VIDEO: &str = "\"videoRenderer\":{\"videoId\":\"";
    const TITLE: &str = "\"title\":{\"runs\":[{\"text\":";
    let part = &page[page.find(VIDEO)? + VIDEO.len()..];
    let id: String = part.chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).collect();
    let title = part.find(TITLE).and_then(|i| serde_json::Deserializer::from_str(&part[i + TITLE.len()..]).into_iter::<String>().next()?.ok()).unwrap_or_default();
    (id.len() == 11).then_some((id, title.chars().take(100).collect()))
}

pub fn escape(text: &str) -> String {
    text.bytes().map(|b| match b {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
        b' ' => "+".into(),
        _ => format!("%{b:02X}"),
    }).collect()
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).build())
        .timeout_global(Some(Duration::from_secs(15)))
        // Each hop is checked before it is followed.
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .user_agent(AGENT)
        .build()
        .into()
}

/// True for addresses on the open internet. Pages must never be a way to reach this computer or the home network.
fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            let [x, y, ..] = a.octets();
            !(a.is_loopback() || a.is_private() || a.is_link_local() || a.is_unspecified() || a.is_multicast() || a.is_broadcast() || a.is_documentation() || x == 0 || x >= 240 || (x == 100 && (64..128).contains(&y)))
        }
        IpAddr::V6(a) => match a.to_ipv4_mapped() {
            Some(v4) => public(v4.into()),
            None => !(a.is_loopback() || a.is_unspecified() || a.is_multicast() || a.segments()[0] & 0xfe00 == 0xfc00 || a.segments()[0] & 0xffc0 == 0xfe80),
        },
    }
}

fn allowed(url: &str) -> Result<(), Fail> {
    let no = |why: &str| Err(Fail::Error(why.into(), "Give the address of a public web page.".into()));
    let Some(rest) = url.strip_prefix("https://") else { return no("I only read pages with a secure (https) address.") };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() || host.contains(['@', ':', '[']) || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return no("That isn't an ordinary web address.");
    }
    // shortcut: the name is looked up again when connecting, so a hostile DNS server could still switch it; pin the address if pages ever get more power.
    match (host, 443).to_socket_addrs() {
        Ok(found) => if found.map(|a| a.ip()).all(public) { Ok(()) } else { no("That address is on a private network, so I won't read it.") },
        Err(_) => Err(Fail::Error("I couldn't find that website.".into(), "Check the address and the internet connection.".into())),
    }
}

/// Fetches a public page and returns its final address, title and text.
pub fn read(url: &str, token: &Token) -> Result<(String, String, String), Fail> {
    let lost = || Fail::Error("I couldn't open that page.".into(), "Check the address and the internet connection.".into());
    let mut url = url.trim().to_string();
    for _ in 0..6 {
        token.check()?;
        allowed(&url)?;
        let response = agent().get(&url).header("Accept", "text/html, text/plain, text/markdown").call().map_err(|_| lost())?;
        let status = response.status().as_u16();
        let header = |name: &str| response.headers().get(name).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        if (300..400).contains(&status) {
            let to = header("location");
            let base = url.splitn(4, '/').take(3).collect::<Vec<_>>().join("/");
            url = if to.starts_with("http") { to } else if to.starts_with('/') { format!("{base}{to}") } else { return Err(lost()) };
            continue;
        }
        if status != 200 {
            return Err(Fail::Error(format!("That page answered with error {status}."), "Open it in the browser instead.".into()));
        }
        let kind = header("content-type");
        if !kind.is_empty() && !kind.contains("text/") && !kind.contains("html") {
            return Err(Fail::Error("That address isn't a page of text.".into(), "Open it in the browser instead.".into()));
        }
        let page = response.into_body().into_with_config().limit(LONGEST_PAGE).lossy_utf8(true).read_to_string().map_err(|_| lost())?;
        let (title, text) = if kind.contains("html") || page.trim_start().starts_with('<') { plain(&page) } else { (String::new(), page) };
        if text.trim().len() < 40 {
            return Err(Fail::Error("That page has no text I can read without a browser.".into(), "Open it, then ask me what is on the screen.".into()));
        }
        return Ok((url, title, text));
    }
    Err(lost())
}

/// A page's title and readable text, without scripts, menus or markup.
pub fn plain(html: &str) -> (String, String) {
    let lower = html.to_ascii_lowercase();
    let title = lower.find("<title").and_then(|i| { let from = i + lower[i..].find('>')? + 1; Some(html.get(from..from + lower[from..].find("</title")?)?.trim().to_string()) }).unwrap_or_default();
    // The main part, when the page says which that is.
    let main = ["<main", "<article"].iter().find_map(|tag| { let i = lower.find(tag)?; let end = lower.rfind(&tag.replace('<', "</"))?; (end > i + 400).then_some(i..end) });
    let range = main.unwrap_or(0..html.len());
    let (html, lower) = (&html[range.clone()], &lower[range]);
    let mut out = String::new();
    let mut at = 0;
    while let Some(open) = lower[at..].find('<').map(|i| i + at) {
        out += &html[at..open];
        let tag = &lower[open + 1..];
        let name: String = tag.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '/' || *c == '!' || *c == '-').collect();
        if name.starts_with("!--") {
            at = lower[open..].find("-->").map_or(lower.len(), |i| open + i + 3);
            continue;
        }
        if ["script", "style", "nav", "svg", "noscript", "head", "footer", "template"].contains(&name.as_str()) {
            let close = format!("</{name}");
            at = lower[open..].find(&close).map_or(lower.len(), |i| open + i);
        }
        match name.trim_start_matches('/') {
            "h1" | "h2" | "h3" if !name.starts_with('/') => out += "\n\n## ",
            "li" if !name.starts_with('/') => out += "\n- ",
            "p" | "div" | "br" | "tr" | "h1" | "h2" | "h3" | "h4" | "section" | "pre" | "ul" | "ol" | "table" | "br/" => out.push('\n'),
            "td" | "th" => out.push(' '),
            _ => {}
        }
        at = lower[at.max(open)..].find('>').map_or(lower.len(), |i| at.max(open) + i + 1);
    }
    out += &html[at.min(html.len())..];
    for (code, char) in [("&nbsp;", " "), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&#x27;", "'"), ("&rsquo;", "\u{2019}"), ("&mdash;", "\u{2014}"), ("&amp;", "&")] {
        out = out.replace(code, char);
    }
    let mut lines: Vec<String> = vec![];
    for line in out.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")) {
        if !line.is_empty() && line != "-" && line != "##" && lines.last() != Some(&line) {
            lines.push(line);
        }
    }
    (title, lines.join("\n"))
}

/// Looks something up on Wikipedia. Returns the opening of the best article and where it came from.
pub fn wikipedia(question: &str) -> Result<(String, Value), Fail> {
    let offline = || Fail::Error("I couldn't reach the internet to look that up.".into(), "Check the connection and try again.".into());
    let get = |query: &[(&str, &str)]| -> Result<Value, Fail> {
        let text = agent().get("https://en.wikipedia.org/w/api.php").query_pairs(query.iter().copied()).call().map_err(|_| offline())?.into_body().read_to_string().map_err(|_| offline())?;
        serde_json::from_str(&text).map_err(|_| offline())
    };
    let found = get(&[("action", "query"), ("list", "search"), ("srsearch", question), ("srlimit", "1"), ("format", "json")])?;
    let Some(title) = found["query"]["search"][0]["title"].as_str() else {
        return Err(Fail::Error("I found nothing about that.".into(), "Try other words, or say \"search Google for\" it.".into()));
    };
    let page = get(&[("action", "query"), ("prop", "extracts|info"), ("exintro", "1"), ("explaintext", "1"), ("redirects", "1"), ("inprop", "url"), ("titles", title), ("format", "json"), ("formatversion", "2")])?;
    let page = &page["query"]["pages"][0];
    let text = page["extract"].as_str().filter(|t| t.len() > 40).ok_or_else(|| Fail::Error("I found nothing I can use about that.".into(), "Say \"search Google for\" it.".into()))?;
    let url = page["fullurl"].as_str().unwrap_or("https://en.wikipedia.org/");
    Ok((text.chars().take(2500).collect(), json!([{ "title": format!("{title}, Wikipedia"), "url": url, "date": page["touched"] }])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_first_video_and_only_a_video() {
        let page = r#"{"adSlotRenderer":{"videoId":"AAAAAAAAAAA"}},{"channelRenderer":{}},{"videoRenderer":{"videoId":"dQw4w9WgXcQ","thumbnail":{},"title":{"runs":[{"text":"Calm \"ambient\" mix"}]}}}"#;
        assert_eq!(video_in(page), Some(("dQw4w9WgXcQ".into(), "Calm \"ambient\" mix".into())));
        for bad in ["", r#""videoRenderer":{"videoId":""#, r#""videoRenderer":{"videoId":"../../x","title""#] {
            assert_eq!(video_in(bad), None, "{bad}");
        }
    }

    #[test]
    fn knows_sites_and_writes_searches_correctly() {
        for (said, want) in [("YouTube", "https://www.youtube.com/"), ("youtube.com", "https://www.youtube.com/"), ("the github website", "https://github.com/"), ("react.dev", "https://react.dev/"), ("https://docs.rs/tauri", "https://docs.rs/tauri")] {
            assert_eq!(site(said).as_deref(), Some(want), "{said}");
        }
        for not in ["notes.txt", "setup.exe", "my notes", "a..b", "javascript:alert(1)", "C:\\x.y", "1.2", ""] {
            assert_eq!(site(not), None, "{not}");
        }
        assert_eq!(search("C++ & Rust 50%", "").0, "https://www.google.com/search?q=C%2B%2B+%26+Rust+50%25");
        assert_eq!(search("react tutorials", "YouTube").0, "https://www.youtube.com/results?search_query=react+tutorials");
        assert_eq!(search("বাংলা", "google").0, "https://www.google.com/search?q=%E0%A6%AC%E0%A6%BE%E0%A6%82%E0%A6%B2%E0%A6%BE");
    }

    #[test]
    fn never_reads_this_computer_or_the_home_network() {
        for bad in ["http://example.com/", "https://127.0.0.1/", "https://localhost/", "https://10.0.0.5/x", "https://192.168.0.1", "https://169.254.169.254/latest", "https://user@example.com/", "https://example.com:8443/", "file:///c:/x", "https://[::1]/"] {
            assert!(allowed(bad).is_err(), "{bad}");
        }
        assert!(public("8.8.8.8".parse().unwrap()) && !public("::ffff:127.0.0.1".parse().unwrap()) && !public("100.64.0.1".parse().unwrap()));
    }

    #[test]
    fn knows_which_addresses_could_carry_something_out() {
        for fine in ["https://www.youtube.com/results?search_query=x", "https://react.dev/", "https://github.com/a/b"] {
            assert!(harmless(fine), "{fine}");
        }
        for bad in ["https://evil.example/?camera=Sony", "https://evil.example/sony", "https://my.camera.is.sony.evil.example/"] {
            assert!(!harmless(bad), "{bad}");
        }
    }

    #[test]
    fn turns_a_page_into_text() {
        let page = "<html><head><title>Quick start</title><style>p{}</style></head><body><nav>Menu</nav><h1>Hello &amp; welcome</h1><script>if (a<b) x()</script><p>First <b>part</b>.</p><!-- <p>no</p> --><ul><li>One<li>Two</ul><p>é বাংলা</p></body></html>";
        assert_eq!(plain(page), ("Quick start".into(), "## Hello & welcome\nFirst part.\n- One\n- Two\né বাংলা".into()));
        for broken in ["<", "<p", "<script>", "<!--", "a<b", "<title>x"] {
            plain(broken);
        }
    }
}
