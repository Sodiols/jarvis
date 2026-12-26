//! Reads what is on the screen, on this computer: controls from Windows' accessibility tree and text from Windows' own
//! text recognition. Pictures stay in memory. Nothing here sends anything anywhere.
use crate::{
    desktop::{self, Com, Window},
    intent::looks_secret,
    tools::{Fail, Token},
};
use windows::{
    core::Interface,
    Graphics::Imaging::{BitmapAlphaMode, BitmapEncoder, BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream},
    Win32::{
        Foundation::{HWND, RECT},
        Graphics::Gdi::{
            BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER,
            CAPTUREBLT, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, SRCCOPY,
        },
        System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED},
        UI::{
            Accessibility::*,
            HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
            WindowsAndMessaging::{
                EnumWindows, GetWindowDisplayAffinity, GetWindowThreadProcessId, IsWindowVisible, SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
            },
        },
    },
};

/// Real pixels on this thread, whatever each monitor's scaling is.
pub struct Pixels(DPI_AWARENESS_CONTEXT);
impl Pixels {
    pub fn real() -> Pixels {
        Pixels(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) })
    }
}
impl Drop for Pixels {
    fn drop(&mut self) {
        unsafe { SetThreadDpiAwarenessContext(self.0) };
    }
}

/// A picture in memory: 4 bytes per pixel (blue, green, red, unused), top row first.
pub struct Canvas {
    pub dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    pub width: i32,
    pub height: i32,
}

impl Canvas {
    pub fn new(width: i32, height: i32) -> Result<Canvas, String> {
        let oops = |e: windows::core::Error| format!("Windows would not make a picture: {}", e.message());
        if width <= 0 || height <= 0 {
            return Err("There is nothing to capture.".into());
        }
        unsafe {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: width, biHeight: -height, biPlanes: 1, biBitCount: 32, ..Default::default() },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).map_err(oops)?;
            let dc = CreateCompatibleDC(None);
            let old = SelectObject(dc, bitmap.into());
            Ok(Canvas { dc, bitmap, old, bits: bits.cast(), width, height })
        }
    }

    /// Copies a part of the desktop into this picture.
    pub fn grab(&self, x: i32, y: i32) -> Result<(), String> {
        unsafe {
            let screen = GetDC(None);
            let copied = BitBlt(self.dc, 0, 0, self.width, self.height, Some(screen), x, y, SRCCOPY | CAPTUREBLT);
            ReleaseDC(None, screen);
            copied.map_err(|e| format!("Windows would not let me see the screen: {}", e.message()))
        }
    }

    pub fn pixels(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.bits, (self.width * self.height * 4) as usize) }
    }

    pub fn bits(&self) -> *mut u8 {
        self.bits
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// Keeps JARVIS's own windows out of a picture while it is taken, so he never reads himself.
struct Hidden(Vec<HWND>);
impl Hidden {
    fn now() -> Hidden {
        unsafe extern "system" fn add(h: HWND, list: windows::Win32::Foundation::LPARAM) -> windows::core::BOOL {
            let (mut pid, mut now) = (0, 0);
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == std::process::id() && IsWindowVisible(h).as_bool() && GetWindowDisplayAffinity(h, &mut now).is_ok() && now == WDA_NONE.0 {
                (*(list.0 as *mut Vec<HWND>)).push(h);
            }
            true.into()
        }
        let mut own: Vec<HWND> = vec![];
        unsafe {
            let _ = EnumWindows(Some(add), windows::Win32::Foundation::LPARAM(&raw mut own as isize));
        }
        own.retain(|h| unsafe { SetWindowDisplayAffinity(*h, WDA_EXCLUDEFROMCAPTURE) }.is_ok());
        if !own.is_empty() {
            // The change shows from the next drawn frame.
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
        Hidden(own)
    }
}
impl Drop for Hidden {
    fn drop(&mut self) {
        for h in &self.0 {
            unsafe {
                let _ = SetWindowDisplayAffinity(*h, WDA_NONE);
            }
        }
    }
}

/// Something with words on it, and where it is in physical desktop pixels.
#[derive(Clone, Debug)]
pub struct Item {
    pub name: String,
    /// "button", "link" and so on. Empty for text found in the picture.
    pub kind: &'static str,
    pub rect: RECT,
}

pub struct Seen {
    pub window: Window,
    pub controls: Vec<Item>,
    pub lines: Vec<Item>,
    picture: Option<Canvas>,
}

fn oops(e: windows::core::Error) -> Fail {
    Fail::Error(format!("I couldn't read the screen: {}", e.message()), "Try again, or bring the window to the front.".into())
}

/// Reads the window the owner is working in.
pub fn read(token: &Token) -> Result<Seen, Fail> {
    let window = desktop::active().ok_or_else(|| Fail::Error("There is no window to look at.".into(), "Open the one you mean and ask again.".into()))?;
    look_at(window, token)
}

pub fn look_at(window: Window, token: &Token) -> Result<Seen, Fail> {
    let _pixels = Pixels::real();
    let _com = Com::start(COINIT_MULTITHREADED);
    let place = desktop::place(window.handle).ok_or_else(|| Fail::Error("That window can't be seen right now.".into(), "Bring it to the front and ask again.".into()))?;
    let picture = Canvas::new(place.right - place.left, place.bottom - place.top)?;
    {
        let _hidden = Hidden::now();
        picture.grab(place.left, place.top)?;
    }
    token.check()?;
    let lines = text_in(&picture, place).map_err(oops)?;
    token.check()?;
    // Some programs have no accessibility tree. The text above still covers them.
    let controls = controls(&window).unwrap_or_default();
    Ok(Seen { window, controls, lines, picture: Some(picture) })
}

/// The text in a picture, by Windows' own recogniser.
fn text_in(picture: &Canvas, place: RECT) -> windows::core::Result<Vec<Item>> {
    let limit = OcrEngine::MaxImageDimension()? as i32;
    let english = windows::Globalization::Language::CreateLanguage(&"en-US".into())?;
    let engine = OcrEngine::TryCreateFromLanguage(&english).or_else(|_| OcrEngine::TryCreateFromUserProfileLanguages())?;
    let writer = DataWriter::new()?;
    writer.WriteBytes(picture.pixels())?;
    let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(&writer.DetachBuffer()?, BitmapPixelFormat::Bgra8, picture.width, picture.height, BitmapAlphaMode::Ignore)?;
    if picture.width > limit || picture.height > limit {
        return Ok(vec![]);
    }
    let mut lines = vec![];
    for line in engine.RecognizeAsync(&bitmap)?.join()?.Lines()? {
        let mut r = RECT { left: i32::MAX, top: i32::MAX, right: 0, bottom: 0 };
        for word in line.Words()? {
            let b = word.BoundingRect()?;
            r.left = r.left.min(b.X as i32);
            r.top = r.top.min(b.Y as i32);
            r.right = r.right.max((b.X + b.Width) as i32);
            r.bottom = r.bottom.max((b.Y + b.Height) as i32);
        }
        let rect = RECT { left: r.left + place.left, top: r.top + place.top, right: r.right + place.left, bottom: r.bottom + place.top };
        lines.push(Item { name: line.Text()?.to_string(), kind: "", rect });
    }
    Ok(lines)
}

#[allow(non_upper_case_globals)]
fn kind(id: UIA_CONTROLTYPE_ID) -> &'static str {
    match id {
        UIA_ButtonControlTypeId | UIA_SplitButtonControlTypeId => "button",
        UIA_HyperlinkControlTypeId => "link",
        UIA_MenuItemControlTypeId => "menu item",
        UIA_TabItemControlTypeId => "tab",
        UIA_CheckBoxControlTypeId => "checkbox",
        UIA_RadioButtonControlTypeId => "option",
        UIA_ComboBoxControlTypeId => "list",
        UIA_EditControlTypeId => "field",
        UIA_ListItemControlTypeId | UIA_TreeItemControlTypeId => "item",
        UIA_ImageControlTypeId => "image",
        UIA_TextControlTypeId => "text",
        _ => "",
    }
}

/// Windows' accessibility service, set to give up on a frozen program instead of freezing with it.
pub fn automation() -> windows::core::Result<IUIAutomation> {
    unsafe {
        let automation: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        if let Ok(patient) = automation.cast::<IUIAutomation2>() {
            let _ = patient.SetConnectionTimeout(2000);
            let _ = patient.SetTransactionTimeout(4000);
        }
        Ok(automation)
    }
}

/// The named controls a window shows. Reads names only, never what was typed into a field.
pub fn controls(window: &Window) -> windows::core::Result<Vec<Item>> {
    let _com = Com::start(COINIT_MULTITHREADED);
    Ok(walk(window, AutomationElementMode_None)?.into_iter().map(|(item, _)| item).collect())
}

/// The same with a way to act on each one. The caller keeps COM ready for as long as it uses them.
pub fn elements(window: &Window) -> windows::core::Result<Vec<(Item, IUIAutomationElement)>> {
    walk(window, AutomationElementMode_Full)
}

/// Browser windows that were asked for their page and never described one, so they aren't waited for again.
static SILENT: std::sync::Mutex<Vec<isize>> = std::sync::Mutex::new(vec![]);

fn walk(window: &Window, mode: AutomationElementMode) -> windows::core::Result<Vec<(Item, IUIAutomationElement)>> {
    unsafe {
        let automation = automation()?;
        let root = automation.ElementFromHandle(HWND(window.handle as *mut _))?;
        let ask = automation.CreateCacheRequest()?;
        for property in [UIA_NamePropertyId, UIA_ControlTypePropertyId, UIA_BoundingRectanglePropertyId] {
            ask.AddProperty(property)?;
        }
        ask.SetAutomationElementMode(mode)?;
        let shown = automation.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &false.into())?;
        let wanted = automation.CreateAndCondition(&automation.ControlViewCondition()?, &shown)?;
        let mut items = vec![];
        // Browsers describe the page itself only a moment after somebody first asks. Until then there is just their frame.
        let browser = window.class.contains("Chrome");
        let silent = || SILENT.lock().unwrap_or_else(|e| e.into_inner());
        let tries = if browser && !silent().contains(&window.handle) { 14 } else { 1 };
        for attempt in 1..=tries {
            let found = root.FindAllBuildCache(TreeScope_Descendants, &wanted, &ask)?;
            items.clear();
            let (mut page, mut inside) = (false, false);
            for i in 0..found.Length()?.min(4000) {
                let e = found.GetElement(i)?;
                let name = e.CachedName().map(|n| n.to_string()).unwrap_or_default();
                let rect = e.CachedBoundingRectangle().unwrap_or_default();
                let sort = e.CachedControlType().unwrap_or_default();
                page |= sort == UIA_DocumentControlTypeId;
                let kind = kind(sort);
                if !name.trim().is_empty() && !kind.is_empty() && rect.right - rect.left > 2 && rect.bottom - rect.top > 2 {
                    inside |= page;
                    items.push((Item { name: name.trim().to_string(), kind, rect }, e));
                }
            }
            if inside || attempt == tries {
                if browser && !inside && tries > 1 {
                    silent().push(window.handle);
                } else if inside {
                    silent().retain(|w| *w != window.handle);
                }
                break;
            }
            // Chrome, Edge and apps built on them describe their page only to programs that ask what is at a point in it.
            // Tried on Chrome: the usual requests for the whole window are answered with the frame alone.
            if let Some(r) = desktop::place(window.handle) {
                let _ = automation.ElementFromPoint(windows::Win32::Foundation::POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 }).and_then(|e| e.CurrentName());
            }
            std::thread::sleep(std::time::Duration::from_millis(350));
        }
        Ok(items)
    }
}

impl Seen {
    /// What the window shows, in words, short enough for an AI to read. Lines that look like secrets are left out.
    pub fn words(&self, limit: usize) -> String {
        let clean = |name: &str| !looks_secret(name);
        let mut text = format!("Program: {}\nWindow title: {}\n\nText on it:\n", program_name(&self.window), if clean(&self.window.title) { &self.window.title } else { "(left out)" });
        for line in self.lines.iter().filter(|l| clean(&l.name)) {
            if text.len() + line.name.len() > limit * 3 / 4 {
                text += "(more text below)\n";
                break;
            }
            text += &line.name;
            text.push('\n');
        }
        text += "\nThings to press: ";
        let mut said = std::collections::HashSet::new();
        for c in self.controls.iter().filter(|c| !matches!(c.kind, "text" | "image") && c.name.len() < 60 && clean(&c.name)) {
            if text.len() > limit {
                break;
            }
            if said.insert((&c.name, c.kind)) {
                text += &format!("{} ({}); ", c.name, c.kind);
            }
        }
        text
    }

    /// The picture as a JPEG no wider than 1280 pixels.
    pub fn jpeg(&self) -> Option<Vec<u8>> {
        // A picture can't have a line cut out of it, so one with a likely secret is not used at all.
        if self.lines.iter().any(|l| looks_secret(&l.name)) {
            return None;
        }
        jpeg(self.picture.as_ref()?).ok()
    }

    pub fn find(&self, what: &str) -> Vec<Item> {
        find(what, &self.controls, &self.lines)
    }
}

pub fn program_name(w: &Window) -> String {
    // Titles end with the program's proper name: "Budget - Excel".
    let last = w.title.rsplit([' ', '-', '\u{2014}']).next().unwrap_or("");
    let file = w.program.rsplit('\\').next().unwrap_or("").trim_end_matches(".exe").trim_end_matches(".EXE").to_string();
    let known = w.title.rsplit(" - ").next().unwrap_or("");
    if !last.is_empty() && known != w.title && known.len() < 40 { known.to_string() } else if file.is_empty() || file == "ApplicationFrameHost" { w.title.clone() } else { file }
}

pub fn jpeg(picture: &Canvas) -> windows::core::Result<Vec<u8>> {
    let stream = InMemoryRandomAccessStream::new()?;
    let encoder = BitmapEncoder::CreateAsync(BitmapEncoder::JpegEncoderId()?, &stream)?.join()?;
    let (w, h) = (picture.width as u32, picture.height as u32);
    encoder.SetPixelData(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Ignore, w, h, 96.0, 96.0, picture.pixels())?;
    if w > 1280 {
        encoder.BitmapTransform()?.SetScaledWidth(1280)?;
        encoder.BitmapTransform()?.SetScaledHeight(h * 1280 / w)?;
    }
    encoder.FlushAsync()?.join()?;
    let size = stream.Size()? as u32;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    reader.LoadAsync(size)?.join()?;
    let mut bytes = vec![0; size as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(bytes)
}

/// The things on screen that fit a description such as "the settings button". Empty when nothing fits well enough;
/// more than one when they fit equally well.
pub fn find(what: &str, controls: &[Item], lines: &[Item]) -> Vec<Item> {
    const KINDS: &[(&str, &str)] = &[
        ("button", "button"), ("link", "link"), ("tab", "tab"), ("menu", "menu item"), ("checkbox", "checkbox"), ("field", "field"), ("box", "field"), ("bar", "field"),
    ];
    const FILLER: &[&str] = &["where", "which", "the", "a", "an", "button", "link", "tab", "menu", "icon", "option", "field", "box", "section", "is", "on", "in", "this", "page", "screen", "my", "of", "for", "to", "that"];
    let split = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect::<Vec<_>>();
    let all = split(what);
    let kind = KINDS.iter().find(|(word, _)| all.iter().any(|w| w == word)).map(|(_, kind)| *kind);
    let mut words: Vec<String> = all.iter().filter(|w| !FILLER.contains(&w.as_str())).cloned().collect();
    if words.is_empty() {
        words = all.into_iter().filter(|w| KINDS.iter().any(|(k, _)| k == w)).collect();
    }
    if words.is_empty() {
        return vec![];
    }
    let score = |item: &Item| -> f64 {
        let has = split(&item.name);
        let hit = words.iter().filter(|w| has.contains(w)).count() as f64 / words.len() as f64;
        if hit < 0.75 {
            return 0.0;
        }
        // A short label that says exactly this beats a sentence that mentions it.
        let tight = words.len() as f64 / has.len().max(words.len()) as f64;
        let pressable = !item.kind.is_empty() && item.kind != "text";
        hit + 0.6 * tight + if kind.is_some_and(|k| k == item.kind) { 0.4 } else { 0.0 } + if pressable { 0.15 } else { 0.0 }
    };
    let mut found: Vec<(f64, &Item)> = controls.iter().chain(lines).map(|i| (score(i), i)).filter(|(s, _)| *s >= 0.95).collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let Some(&(best, _)) = found.first() else { return vec![] };
    let mut picked: Vec<Item> = vec![];
    for (_, item) in found.into_iter().take_while(|(s, _)| best - s < 0.05) {
        let overlaps = |o: &Item| o.rect.left < item.rect.right && item.rect.left < o.rect.right && o.rect.top < item.rect.bottom && item.rect.top < o.rect.bottom;
        if !picked.iter().any(overlaps) {
            picked.push(item.clone());
        }
    }
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, kind: &'static str, y: i32) -> Item {
        Item { name: name.into(), kind, rect: RECT { left: 0, top: y, right: 80, bottom: y + 20 } }
    }

    #[test]
    fn finds_what_was_described_and_admits_when_it_cannot() {
        let controls = [item("Settings", "button", 0), item("Download", "link", 40), item("Download for Windows", "button", 80), item("OK", "button", 120), item("OK", "button", 160), item("Address and search bar", "field", 200)];
        let lines = [item("Open the settings to change your download folder.", "", 300), item("Chapter 2: Thinking in React", "", 340)];
        let names = |what: &str| find(what, &controls, &lines).into_iter().map(|i| (i.name, i.rect.top)).collect::<Vec<_>>();
        assert_eq!(names("the settings button"), [("Settings".into(), 0)]);
        // A link that says exactly "Download" and a button that says a little more fit equally well, so both are shown.
        assert_eq!(names("where the download button is").len(), 2);
        assert_eq!(names("search bar"), [("Address and search bar".into(), 200)]);
        assert_eq!(names("thinking in react"), [("Chapter 2: Thinking in React".into(), 340)]);
        assert_eq!(names("ok button").len(), 2);
        assert!(names("checkout button").is_empty() && names("").is_empty() && names("the").is_empty());
    }

    /// Reads whatever window is in front: `cargo test -p jarvis-core --lib -- --ignored looks --nocapture`.
    #[test]
    #[ignore = "looks at the real screen"]
    fn looks_at_the_real_screen() {
        let began = std::time::Instant::now();
        let seen = read(&Token::new(std::time::Duration::from_secs(20))).ok().expect("a window");
        println!("{:?}: {} controls, {} lines, picture {:?} bytes", began.elapsed(), seen.controls.len(), seen.lines.len(), seen.jpeg().map(|j| j.len()));
        assert!(!seen.lines.is_empty() || !seen.controls.is_empty());
    }
}
