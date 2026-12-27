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
        Foundation::{HWND, POINT, RECT},
        Graphics::Gdi::{
            BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject, SetStretchBltMode, StretchBlt, HALFTONE, BITMAPINFO, BITMAPINFOHEADER,
            CAPTUREBLT, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, SRCCOPY,
        },
        System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED},
        UI::{
            Accessibility::*,
            HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
            WindowsAndMessaging::{
                EnumWindows, GetCursorPos, GetWindowDisplayAffinity, GetWindowThreadProcessId, IsWindowVisible, SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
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

    /// A copy of a part of this picture.
    pub fn part(&self, r: RECT) -> Result<Canvas, String> {
        let copy = Canvas::new(r.right - r.left, r.bottom - r.top)?;
        unsafe { BitBlt(copy.dc, 0, 0, copy.width, copy.height, Some(self.dc), r.left, r.top, SRCCOPY) }.map_err(|e| e.message())?;
        Ok(copy)
    }

    /// Draws a ring around a point, in a colour that programs rarely use.
    fn ring(&self, x: i32, y: i32, radius: i32) {
        let reach = radius + 3;
        for (dx, dy) in (-reach..=reach).flat_map(|dy| (-reach..=reach).map(move |dx| (dx, dy))) {
            let (px, py, far) = (x + dx, y + dy, f64::from(dx * dx + dy * dy).sqrt() - f64::from(radius));
            if far.abs() < 2.5 && (0..self.width).contains(&px) && (0..self.height).contains(&py) {
                let i = ((py * self.width + px) * 4) as usize;
                unsafe { std::ptr::copy_nonoverlapping([255u8, 0, 255, 255].as_ptr(), self.bits.add(i), 4) };
            }
        }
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
    pub place: RECT,
    pub controls: Vec<Item>,
    pub lines: Vec<Item>,
    /// Where the owner is pointing, when that is in this window.
    pub pointer: Option<POINT>,
    /// The words the owner has selected, when the program shares them.
    pub selected: String,
    picture: Option<Canvas>,
}

fn oops(e: windows::core::Error) -> Fail {
    Fail::Error(format!("I couldn't read the screen: {}", e.message()), "Try again, or bring the window to the front.".into())
}

/// A window as it is drawn, even behind others, so nothing of another program can be in the picture. It moves nothing and
/// needs no hiding. None when the program doesn't draw itself this way.
fn print(window: &Window, place: &RECT) -> Option<Canvas> {
    use windows::Win32::{Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS}, UI::WindowsAndMessaging::GetWindowRect};
    let mut whole = RECT::default();
    unsafe { GetWindowRect(HWND(window.handle as *mut _), &mut whole) }.ok()?;
    let all = Canvas::new(whole.right - whole.left, whole.bottom - whole.top).ok()?;
    // 2 asks for everything the window shows, also what the graphics card draws.
    unsafe { PrintWindow(HWND(window.handle as *mut _), all.dc, PRINT_WINDOW_FLAGS(2)) }.as_bool().then_some(())?;
    let part = all.part(RECT { left: place.left - whole.left, top: place.top - whole.top, right: place.right - whole.left, bottom: place.bottom - whole.top }).ok()?;
    let first = part.pixels().get(..3)?;
    // One single colour is a window that wouldn't draw itself.
    part.pixels().chunks_exact(4).step_by(37).any(|p| (0..3).any(|c| p[c].abs_diff(first[c]) > 6)).then_some(part)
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
    let front = desktop::front() == window.handle || desktop::active().is_some_and(|w| w.handle == window.handle);
    // Behind another window the screen shows that one, so there the program is asked to draw itself.
    let (picture, blind) = if front {
        let picture = Canvas::new(place.right - place.left, place.bottom - place.top)?;
        let _hidden = Hidden::now();
        match picture.grab(place.left, place.top) {
            Ok(()) => (picture, None),
            // Windows refuses the screen at times, such as while it is locked. The program can still draw itself.
            Err(why) => print(&window, &place).map_or((picture, Some(why)), |own| (own, None)),
        }
    } else {
        match print(&window, &place) {
            Some(picture) => (picture, None),
            None => (Canvas::new(1, 1)?, Some("I can't see that window while another one covers it.".to_string())),
        }
    };
    token.check()?;
    let lines = if blind.is_some() { vec![] } else { text_in(&picture, place).map_err(oops)? };
    token.check()?;
    // Some programs have no accessibility tree. The text above still covers them.
    let controls = controls(&window).unwrap_or_default();
    // Without a picture, what the program says about itself is still enough to find things by name.
    if let Some(why) = blind.as_ref().filter(|_| controls.is_empty()) {
        return Err(why.clone().into());
    }
    let selected = selected(&window).unwrap_or_default();
    let pointer = pointer().filter(|p| front && holds(&place, *p));
    Ok(Seen { window, place, controls, lines, pointer, selected, picture: blind.is_none().then_some(picture) })
}

/// The mouse pointer in real pixels. The caller keeps this thread in real pixels.
pub fn pointer() -> Option<POINT> {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p) }.ok().map(|_| p)
}

pub fn holds(r: &RECT, p: POINT) -> bool {
    (r.left..r.right).contains(&p.x) && (r.top..r.bottom).contains(&p.y)
}

/// The words selected in a window, by the field or page that has the keyboard. Never from a password field.
fn selected(window: &Window) -> windows::core::Result<String> {
    unsafe {
        let automation = automation()?;
        let read = |e: &IUIAutomationElement| -> windows::core::Result<String> {
            if e.CurrentIsPassword()?.as_bool() {
                return Ok(String::new());
            }
            let ranges = e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)?.GetSelection()?;
            let mut all = String::new();
            for i in 0..ranges.Length()?.min(20) {
                all += &ranges.GetElement(i)?.GetText(4000)?.to_string();
            }
            Ok(all.trim().to_string())
        };
        let focused = automation.GetFocusedElement()?;
        if focused.CurrentProcessId()? as u32 != window.pid && !window.class.contains("Chrome") {
            return Ok(String::new());
        }
        let mine = read(&focused).unwrap_or_default();
        if !mine.is_empty() {
            return Ok(mine);
        }
        // In a browser the page holds the selection, not the thing with the keyboard.
        let page = automation.CreatePropertyCondition(UIA_ControlTypePropertyId, &UIA_DocumentControlTypeId.0.into())?;
        read(&automation.ElementFromHandle(HWND(window.handle as *mut _))?.FindFirst(TreeScope_Descendants, &page)?)
    }
}

/// How much of a picture has changed, from 0 to 1. Compares every fourth pixel in both directions.
pub fn changed(a: &Canvas, b: &Canvas) -> f64 {
    if (a.width, a.height) != (b.width, b.height) {
        return 1.0;
    }
    let (p, q, wide) = (a.pixels(), b.pixels(), a.width as usize * 4);
    let (mut differ, mut all) = (0usize, 0usize);
    for y in (0..a.height as usize).step_by(4) {
        for x in (0..wide).step_by(16) {
            let i = y * wide + x;
            all += 1;
            differ += usize::from((0..3).any(|c| p[i + c].abs_diff(q[i + c]) > 24));
        }
    }
    differ as f64 / all.max(1) as f64
}

/// Whether anything worth showing is different, down to a slider that moved by a pixel. A blinking cursor isn't: it is a
/// line no wider than three pixels.
fn differs(a: &Canvas, b: &Canvas) -> bool {
    if (a.width, a.height) != (b.width, b.height) {
        return true;
    }
    let (wide, mut left, mut right) = (a.width as usize * 4, usize::MAX, 0);
    // Whole rows are compared first, which takes next to nothing while nothing changes.
    for (p, q) in a.pixels().chunks_exact(wide).zip(b.pixels().chunks_exact(wide)).filter(|(p, q)| p != q) {
        for (x, _) in p.chunks_exact(4).zip(q.chunks_exact(4)).enumerate().filter(|(_, (p, q))| (0..3).any(|c| p[c].abs_diff(q[c]) > 24)) {
            (left, right) = (left.min(x), right.max(x));
        }
        if left != usize::MAX && right - left > 3 {
            return true;
        }
    }
    false
}

/// A picture of a window as it is now, without JARVIS in it.
pub fn picture_of(window: &Window) -> Result<Canvas, String> {
    let _pixels = Pixels::real();
    let place = desktop::place(window.handle).ok_or("That window can't be seen right now.")?;
    if desktop::active().is_none_or(|w| w.handle != window.handle) {
        return print(window, &place).ok_or_else(|| "That window can't be seen while another one covers it.".into());
    }
    let picture = Canvas::new(place.right - place.left, place.bottom - place.top)?;
    let _hidden = Hidden::now();
    picture.grab(place.left, place.top)?;
    Ok(picture)
}

/// Single words and numbers in a part of a window that draws its own text, enlarged, because small digits are easily missed.
pub fn words_in(window: &Window, part: RECT) -> Result<Vec<Item>, String> {
    const LARGER: i32 = 3;
    let picture = {
        let _pixels = Pixels::real();
        let small = Canvas::new(part.right - part.left, part.bottom - part.top)?;
        let _hidden = Hidden::now();
        if desktop::place(window.handle).is_none() {
            return Err("That window can't be seen right now.".into());
        }
        small.grab(part.left, part.top)?;
        let large = Canvas::new(small.width * LARGER, small.height * LARGER)?;
        unsafe {
            SetStretchBltMode(large.dc, HALFTONE);
            let _ = StretchBlt(large.dc, 0, 0, large.width, large.height, Some(small.dc), 0, 0, small.width, small.height, SRCCOPY);
        }
        large
    };
    let found = read_text(&picture, true).map_err(|e| e.message())?;
    let at = |v: i32, from: i32| v / LARGER + from;
    Ok(found.into_iter().map(|i| Item { rect: RECT { left: at(i.rect.left, part.left), top: at(i.rect.top, part.top), right: at(i.rect.right, part.left), bottom: at(i.rect.bottom, part.top) }, ..i }).collect())
}

/// How a window looks now, for showing it as it changes.
pub enum Glimpse {
    /// It looks the same as last time.
    Same,
    /// It must not be shown: it guards secrets, keeps itself from being seen, or seems to show a password or key.
    Private,
    New(Vec<u8>),
}

/// Keeps an eye on a window, many times a second. Only looking costs a few milliseconds; reading and packing a picture is
/// left for when it is really shown. Pictures stay in memory, and only the newest is kept.
#[derive(Default)]
pub struct View {
    now: Option<(Window, Canvas)>,
    /// Something changed that hasn't been shown yet, and since when.
    news: Option<std::time::Instant>,
    /// When the window last changed.
    moved: Option<std::time::Instant>,
}

impl View {
    /// Looks again. Returns whether something has changed that nobody was shown yet.
    pub fn look(&mut self, window: &Window) -> Result<bool, String> {
        let mut hidden = 0;
        // What a program hides from pictures isn't read out in another way either.
        if crate::input::off_limits(window).is_some() || looks_secret(&window.title) || (unsafe { GetWindowDisplayAffinity(HWND(window.handle as *mut _), &mut hidden) }.is_ok() && hidden != WDA_NONE.0) {
            *self = View::default();
            return Ok(false);
        }
        let now = {
            let _pixels = Pixels::real();
            // The window draws itself, so JARVIS's own panels in front of it neither show nor have to be hidden.
            desktop::place(window.handle).filter(|_| !window.minimized).and_then(|p| print(window, &p)).map_or_else(|| picture_of(window), Ok)?
        };
        if self.now.as_ref().is_none_or(|(w, old)| w.handle != window.handle || differs(old, &now)) {
            let at = std::time::Instant::now();
            self.moved = Some(at);
            self.news.get_or_insert(at);
        }
        self.now = Some((window.clone(), now));
        Ok(self.news.is_some())
    }

    /// The newest picture, if it may be shown, and how long its change has waited.
    pub fn show(&mut self) -> Result<Glimpse, String> {
        let (Some((window, now)), Some(_)) = (self.now.as_ref(), self.news.take()) else { return Ok(Glimpse::Same) };
        let place = desktop::place(window.handle).unwrap_or_default();
        if text_in(now, place).map_err(|e| e.message())?.iter().any(|l| looks_secret(&l.name)) {
            return Ok(Glimpse::Private);
        }
        jpeg(now).map(Glimpse::New).map_err(|e| e.message())
    }

    /// How long until the next look: often while things move, seldom while nothing does.
    pub fn pause(&self) -> std::time::Duration {
        let still = self.moved.map_or(std::time::Duration::MAX, |at| at.elapsed());
        std::time::Duration::from_millis(match still.as_millis() { 0..2000 => 60, 2000..8000 => 120, _ => 250 })
    }
}

/// The text in a picture, line by line, by Windows' own recogniser.
fn text_in(picture: &Canvas, place: RECT) -> windows::core::Result<Vec<Item>> {
    let shift = |r: RECT| RECT { left: r.left + place.left, top: r.top + place.top, right: r.right + place.left, bottom: r.bottom + place.top };
    Ok(read_text(picture, false)?.into_iter().map(|i| Item { rect: shift(i.rect), ..i }).collect())
}

fn read_text(picture: &Canvas, single: bool) -> windows::core::Result<Vec<Item>> {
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
            if single {
                let rect = RECT { left: b.X as i32, top: b.Y as i32, right: (b.X + b.Width) as i32, bottom: (b.Y + b.Height) as i32 };
                lines.push(Item { name: word.Text()?.to_string(), kind: "", rect });
                continue;
            }
            r.left = r.left.min(b.X as i32);
            r.top = r.top.min(b.Y as i32);
            r.right = r.right.max((b.X + b.Width) as i32);
            r.bottom = r.bottom.max((b.Y + b.Height) as i32);
        }
        if !single {
            lines.push(Item { name: line.Text()?.to_string(), kind: "", rect: r });
        }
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
        UIA_SliderControlTypeId => "slider",
        UIA_SpinnerControlTypeId => "number",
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

/// What a browser's address bar says. Nothing else that is written in a field is read here.
pub fn address(window: &Window) -> Option<String> {
    let _com = Com::start(COINIT_MULTITHREADED);
    unsafe {
        let automation = automation().ok()?;
        let field = automation.CreatePropertyCondition(UIA_ControlTypePropertyId, &UIA_EditControlTypeId.0.into()).ok()?;
        let all = automation.ElementFromHandle(HWND(window.handle as *mut _)).ok()?.FindAll(TreeScope_Descendants, &field).ok()?;
        (0..all.Length().ok()?.min(12)).filter_map(|i| all.GetElement(i).ok()).find(|e| e.CurrentName().is_ok_and(|n| n.to_string().to_lowercase().contains("address")))
            .and_then(|e| e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).ok()?.CurrentValue().ok()).map(|v| v.to_string()).filter(|v| !v.is_empty())
    }
}

/// Whether a window shows some words: in its title, on a control, or as text it draws itself.
pub fn shows(window: &Window, words: &str) -> bool {
    let flat = |t: &str| t.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let wanted = flat(words);
    let has = |t: &str| format!(" {} ", flat(t)).contains(&format!(" {wanted} "));
    let title = desktop::windows().into_iter().find(|w| w.handle == window.handle).map_or(String::new(), |w| w.title);
    let named = controls(window).unwrap_or_default();
    has(&title) || named.iter().any(|c| has(&c.name))
        // Programs with a proper description of themselves need no reading of the picture.
        || (named.iter().filter(|c| c.kind == "text").count() < 3 && look_at(window.clone(), &Token::new(std::time::Duration::from_secs(6))).is_ok_and(|s| s.lines.iter().any(|l| has(&l.name))))
}

/// The named controls a window shows. Reads names only, never what was typed into a field.
pub fn controls(window: &Window) -> windows::core::Result<Vec<Item>> {
    let _com = Com::start(COINIT_MULTITHREADED);
    Ok(patiently(|| walk(window, AutomationElementMode_None))?.into_iter().map(|(item, _)| item).collect())
}

/// The same with a way to act on each one. The caller keeps COM ready for as long as it uses them.
pub fn elements(window: &Window) -> windows::core::Result<Vec<(Item, IUIAutomationElement)>> {
    patiently(|| walk(window, AutomationElementMode_Full))
}

/// Looks a second time when a busy program took too long to describe itself. Looking changes nothing, so that is safe.
fn patiently<T>(look: impl Fn() -> windows::core::Result<T>) -> windows::core::Result<T> {
    const UIA_E_TIMEOUT: i32 = 0x8013_1505_u32 as i32;
    look().or_else(|e| if e.code().0 == UIA_E_TIMEOUT { look() } else { Err(e) })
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
        let mut text = format!("Program: {}\nWindow title: {}\n{}\nText on it:\n", program_name(&self.window), if clean(&self.window.title) { &self.window.title } else { "(left out)" }, self.focus());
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

    /// A number for how a small part of the window looks, coarse enough to survive a blinking cursor nearby.
    pub fn print(&self, r: &RECT) -> Option<u64> {
        use std::hash::{Hash, Hasher};
        let whole = self.picture.as_ref()?;
        let part = whole.part(RECT { left: (r.left - self.place.left).max(0), top: (r.top - self.place.top).max(0), right: (r.right - self.place.left).min(whole.width), bottom: (r.bottom - self.place.top).min(whole.height) }).ok()?;
        let mut all = [0u64; 3];
        for p in part.pixels().chunks_exact(4) {
            for (sum, c) in all.iter_mut().zip(p) { *sum += u64::from(*c); }
        }
        let mut h = std::hash::DefaultHasher::new();
        all.map(|s| s / (part.width * part.height) as u64 / 24).hash(&mut h);
        // Kept small enough for JSON readers that use floating point.
        Some(h.finish() >> 12)
    }

    /// The control or line of text under a point, the smallest one that holds it.
    pub fn at(&self, p: POINT) -> Option<&Item> {
        let size = |i: &&Item| i64::from(i.rect.right - i.rect.left) * i64::from(i.rect.bottom - i.rect.top);
        self.controls.iter().filter(|i| holds(&i.rect, p)).min_by_key(size).or_else(|| self.lines.iter().filter(|i| holds(&i.rect, p)).min_by_key(size))
    }

    /// Where the owner points and what they have selected, in words.
    pub fn focus(&self) -> String {
        let mut text = String::new();
        if let Some(p) = self.pointer {
            let part = |at: i32, from: i32, to: i32| (at - from) * 100 / (to - from).max(1);
            text += &format!("The mouse pointer is {}% from the left and {}% from the top", part(p.x, self.place.left, self.place.right), part(p.y, self.place.top, self.place.bottom));
            text += &match self.at(p) {
                Some(i) if !looks_secret(&i.name) => format!(", over: {}{}. ", i.name.chars().take(120).collect::<String>(), if i.kind.is_empty() { String::new() } else { format!(" ({})", i.kind) }),
                _ => ". ".into(),
            };
            text += "\"This\" and \"here\" mean what the pointer is on, marked with a pink ring in the pictures.\n";
        }
        if !self.selected.is_empty() && !looks_secret(&self.selected) {
            text += &format!("Selected text: \"{}\"\n", self.selected.chars().take(1500).collect::<String>());
        }
        text
    }

    fn secret(&self) -> bool {
        // A picture can't have a line cut out of it, so one with a likely secret is not used at all.
        self.lines.iter().any(|l| looks_secret(&l.name))
    }

    /// What an AI gets to see: the whole window, and a close look at what the owner points at.
    pub fn pictures(&self) -> Vec<Vec<u8>> {
        let Some(whole) = self.picture.as_ref().filter(|_| !self.secret()) else { return vec![] };
        let Some(p) = self.pointer else { return jpeg(whole).into_iter().collect() };
        let (x, y) = (p.x - self.place.left, p.y - self.place.top);
        let (w, h) = (whole.width.min(560), whole.height.min(400));
        let (left, top) = ((x - w / 2).clamp(0, whole.width - w), (y - h / 2).clamp(0, whole.height - h));
        let ringed = |part: RECT, radius: i32| -> Option<Vec<u8>> {
            let copy = whole.part(part).ok()?;
            copy.ring(x - part.left, y - part.top, radius);
            jpeg(&copy).ok()
        };
        let all = ringed(RECT { left: 0, top: 0, right: whole.width, bottom: whole.height }, 26);
        all.into_iter().chain(ringed(RECT { left, top, right: left + w, bottom: top + h }, 30)).collect()
    }

    /// The picture as a JPEG no wider than 1280 pixels.
    pub fn jpeg(&self) -> Option<Vec<u8>> {
        if self.secret() {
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

    fn seen(pointer: Option<POINT>) -> Seen {
        let window = Window { handle: 0, title: "Zoo".into(), pid: 0, program: "zoo.exe".into(), app_id: String::new(), class: String::new(), minimized: false };
        let picture = Canvas::new(800, 600).unwrap();
        Seen { window, place: RECT { left: -800, top: 100, right: 0, bottom: 700 }, controls: vec![Item { name: "Animals".into(), kind: "item", rect: RECT { left: -800, top: 100, right: 0, bottom: 700 } }, Item { name: "Pig".into(), kind: "image", rect: RECT { left: -420, top: 380, right: -380, bottom: 420 } }],
            lines: vec![], pointer, selected: "curly tail".into(), picture: Some(picture) }
    }

    #[test]
    fn knows_what_the_owner_points_at_on_a_screen_to_the_left() {
        let s = seen(Some(POINT { x: -400, y: 400 }));
        assert_eq!(s.at(s.pointer.unwrap()).unwrap().name, "Pig", "the smallest thing under the pointer");
        assert!(s.focus().contains("50% from the left and 50% from the top, over: Pig (image)") && s.focus().contains("curly tail"), "{}", s.focus());
        assert!(s.words(5000).contains("over: Pig"));
        assert_eq!(s.pictures().len(), 2, "the window and a close look");
        assert_eq!(seen(None).pictures().len(), 1);
        let ringed = s.picture.as_ref().unwrap().part(RECT { left: 0, top: 0, right: 800, bottom: 600 }).unwrap();
        ringed.ring(790, 5, 26);
        assert!(changed(&ringed, s.picture.as_ref().unwrap()) > 0.0 && changed(&ringed, &ringed) == 0.0);
        let mut secret = seen(Some(POINT { x: -400, y: 400 }));
        secret.lines.push(Item { name: "my password is hunter2".into(), kind: "", rect: RECT::default() });
        assert!(secret.pictures().is_empty(), "a picture with a secret in it goes nowhere");
    }

    #[test]
    fn a_small_change_counts_and_a_blinking_cursor_does_not() {
        let (a, b) = (Canvas::new(200, 100).unwrap(), Canvas::new(200, 100).unwrap());
        let paint = |c: &Canvas, x: i32, y: i32| unsafe { std::ptr::copy_nonoverlapping([255u8; 4].as_ptr(), c.bits().add(((y * c.width + x) * 4) as usize), 4) };
        assert!(!differs(&a, &b));
        for y in 20..40 { paint(&b, 50, y); paint(&b, 51, y); }
        assert!(!differs(&a, &b), "a cursor");
        for x in 120..126 { paint(&b, x, 70); }
        assert!(differs(&a, &b), "a slider that moved a little");
        assert!(differs(&a, &Canvas::new(201, 100).unwrap()));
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
