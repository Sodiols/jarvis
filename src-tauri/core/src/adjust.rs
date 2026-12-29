//! Gives controls in another program an exact value: reads what is there, changes it once, reads it back, and makes sure
//! nothing else moved. Every value is absolute by the time it is sent, so doing it again never adds up.
use crate::{
    desktop::{self, Com, Window},
    input::{self, Harm, Turn},
    intent::Intent,
    screen::{self, Item as Thing, Pixels},
    session::{number, trim, Edit, Item},
    tools::{ask_first, must_ask, working_window, Context, Fail, Output, Proof},
};
use serde_json::{json, Value};
use std::{
    thread::sleep,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT, WPARAM},
    System::Com::COINIT_MULTITHREADED,
    UI::{
        Accessibility::*,
        Input::KeyboardAndMouse::IsWindowEnabled,
        WindowsAndMessaging::{GetParent, GetWindowLongW, SendMessageTimeoutW, GWL_STYLE, SMTO_ABORTIFHUNG, WM_GETTEXT, WM_HSCROLL, WM_KILLFOCUS, WM_USER, WM_VSCROLL},
    },
};

/// How long a program may take to show a new value.
const SHOWS_WITHIN: Duration = Duration::from_secs(5);

/// How a control's value is reached.
enum Way {
    /// By the program's own description of the control.
    Named(IUIAutomationElement),
    /// A text field of Windows' own, which takes text the way it takes typing.
    Field(HWND),
    /// Windows' own old slider. Its description gives percents, so it is asked for its real position instead.
    Slider(HWND),
    /// Only as a number painted next to its label.
    Drawn,
}

struct Control {
    name: String,
    kind: &'static str,
    rect: RECT,
    value: String,
    range: Option<(f64, f64)>,
    way: Way,
}

fn oops(e: windows::core::Error) -> Fail {
    Fail::Error(format!("The program doesn't tell me its values: {}", e.message()), "Change it yourself, or point at it and ask again.".into())
}

fn flat(t: &str) -> String {
    t.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Whether two values mean the same: 25, 25.0 and "25 %" do.
fn same(a: &str, b: &str) -> bool {
    match (figure(a), figure(b)) {
        (Some(x), Some(y)) => (x - y).abs() < 0.0005,
        _ => a.trim() == b.trim(),
    }
}

/// The number in a value such as "25", "25%" or "1080 px".
fn figure(value: &str) -> Option<f64> {
    let value = value.trim().replace('\u{2212}', "-");
    let end = value.find(|c: char| !(c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | ','))).unwrap_or(value.len());
    let unit = value[end..].trim();
    let short = unit.chars().count() <= 3 && !unit.chars().any(|c| c.is_ascii_digit());
    if short { number(&value[..end]) } else { None }
}

unsafe fn value_of(e: &IUIAutomationElement) -> Option<String> {
    if let Ok(v) = e.GetCurrentPatternAs::<IUIAutomationRangeValuePattern>(UIA_RangeValuePatternId).and_then(|r| r.CurrentValue()) {
        return Some(trim(v));
    }
    e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).ok()?.CurrentValue().ok().map(|v| v.to_string())
}

/// Replaces the text of a field of Windows' own like somebody typing over it, then leaves the field, because many programs
/// only take a value then. Enter would do that too, but it can also press a dialog's OK.
fn fill(h: HWND, text: &str) -> bool {
    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let send = |message: u32, w: usize, l: isize| unsafe {
        let mut answer = 0usize;
        SendMessageTimeoutW(h, message, WPARAM(w), LPARAM(l), SMTO_ABORTIFHUNG, 1500, Some(&mut answer)).0 != 0
    };
    // EM_SETSEL and EM_REPLACESEL.
    send(0xB1, 0, -1) && send(0xC2, 1, text.as_ptr() as isize) && send(WM_KILLFOCUS, 0, 0)
}

/// Gives a field its whole new text without the keyboard. False when it can't take it that way, and then nothing was sent.
pub(crate) fn give(e: &IUIAutomationElement, text: &str, touch: impl Fn() -> Result<(), Fail>) -> Result<bool, Fail> {
    unsafe {
        let class = e.CurrentClassName().unwrap_or_default().to_string().to_lowercase();
        if let Some(h) = e.CurrentNativeWindowHandle().ok().filter(|h| !h.is_invalid()).filter(|_| class == "edit" || class.contains(".edit.") || class.starts_with("richedit")) {
            if GetWindowLongW(h, GWL_STYLE) & 0x800 != 0 {
                return Ok(false);
            }
            touch()?;
            return Ok(fill(h, text));
        }
        // Other toolkits may show a value given this way without having taken it.
        let takes = e.CurrentFrameworkId().is_ok_and(|f| ["Chrome", "Win32", "WinForm"].contains(&f.to_string().as_str()));
        let Ok(value) = e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) else { return Ok(false) };
        if !takes || !value.CurrentIsReadOnly().is_ok_and(|r| !r.as_bool()) {
            return Ok(false);
        }
        touch()?;
        Ok(value.SetValue(&text.into()).is_ok())
    }
}

fn written(h: HWND) -> Option<String> {
    let mut text = [0u16; 4096];
    let mut n = 0usize;
    unsafe { SendMessageTimeoutW(h, WM_GETTEXT, WPARAM(text.len()), LPARAM(text.as_mut_ptr() as isize), SMTO_ABORTIFHUNG, 1500, Some(&mut n)).0 != 0 }.then(|| String::from_utf16_lossy(&text[..n.min(text.len())]))
}

/// The real position and range of a slider of Windows' own.
fn position(h: HWND) -> Option<(f64, (f64, f64))> {
    // Numbers from Windows' headers: TBM_GETPOS, TBM_GETRANGEMIN and TBM_GETRANGEMAX.
    let ask = |message: u32| unsafe {
        let mut answer = 0usize;
        (SendMessageTimeoutW(h, message, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 1500, Some(&mut answer)).0 != 0).then_some(f64::from(answer as isize as i32))
    };
    let (at, low, high) = (ask(WM_USER)?, ask(WM_USER + 1)?, ask(WM_USER + 2)?);
    (high > low).then_some((at, (low, high)))
}

/// Moves such a slider and tells its program everything a real drag would: tracking, dropped, finished. Programs listen to
/// different ones of these, and one that heard none would show the new place without having taken the value.
fn slide(h: HWND, to: i32) -> bool {
    unsafe {
        let Ok(parent) = GetParent(h) else { return false };
        let upright = GetWindowLongW(h, GWL_STYLE) & 2 != 0;
        let send = |window: HWND, message: u32, w: usize, l: isize| {
            let mut answer = 0usize;
            SendMessageTimeoutW(window, message, WPARAM(w), LPARAM(l), SMTO_ABORTIFHUNG, 1500, Some(&mut answer)).0 != 0
        };
        let notice = if upright { WM_VSCROLL } else { WM_HSCROLL };
        let place = (to as u16 as usize) << 16;
        // TBM_SETPOS, then TB_THUMBTRACK, TB_THUMBPOSITION and TB_ENDTRACK.
        send(h, WM_USER + 5, 1, to as isize) && send(parent, notice, place | 5, h.0 as isize) && send(parent, notice, place | 4, h.0 as isize) && send(parent, notice, 8, h.0 as isize)
    }
}

/// Every control of a window that holds a value. One without a name gets the name of the label beside or above it.
fn read(window: &Window) -> Result<Vec<Control>, Fail> {
    unsafe {
        let automation = screen::automation().map_err(oops)?;
        let root = automation.ElementFromHandle(HWND(window.handle as *mut _)).map_err(oops)?;
        let is = |id: UIA_CONTROLTYPE_ID| automation.CreatePropertyCondition(UIA_ControlTypePropertyId, &id.0.into());
        let kinds = [(UIA_SliderControlTypeId, "slider"), (UIA_SpinnerControlTypeId, "number"), (UIA_EditControlTypeId, "field"), (UIA_ComboBoxControlTypeId, "list"), (UIA_CustomControlTypeId, "custom")];
        let mut any = is(kinds[0].0).map_err(oops)?;
        for (id, _) in &kinds[1..] {
            any = automation.CreateOrCondition(&any, &is(*id).map_err(oops)?).map_err(oops)?;
        }
        let shown = automation.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &false.into()).map_err(oops)?;
        // Everything is asked for at once: a question for each control and each of its facts takes seconds in a large window.
        let ask = automation.CreateCacheRequest().map_err(oops)?;
        for p in [UIA_NamePropertyId, UIA_ControlTypePropertyId, UIA_BoundingRectanglePropertyId, UIA_ClassNamePropertyId, UIA_NativeWindowHandlePropertyId, UIA_IsPasswordPropertyId, UIA_IsValuePatternAvailablePropertyId, UIA_ValueValuePropertyId,
            UIA_IsRangeValuePatternAvailablePropertyId, UIA_RangeValueValuePropertyId, UIA_RangeValueMinimumPropertyId, UIA_RangeValueMaximumPropertyId] {
            ask.AddProperty(p).map_err(oops)?;
        }
        let found = root.FindAllBuildCache(TreeScope_Descendants, &automation.CreateAndCondition(&any, &shown).map_err(oops)?, &ask).map_err(oops)?;
        let mut labels: Option<Vec<Thing>> = None;
        let mut out: Vec<Control> = vec![];
        for i in 0..found.Length().unwrap_or(0).min(400) {
            let Ok(e) = found.GetElement(i) else { continue };
            let fact = |p: UIA_PROPERTY_ID| e.GetCachedPropertyValue(p).ok();
            let yes = |p| fact(p).and_then(|v| bool::try_from(&v).ok()).unwrap_or(false);
            let figure_of = |p| fact(p).and_then(|v| f64::try_from(&v).ok());
            if yes(UIA_IsPasswordPropertyId) {
                continue;
            }
            let sort = e.CachedControlType().unwrap_or_default();
            let kind = kinds.iter().find(|(id, _)| *id == sort).map_or("custom", |(_, k)| *k);
            let class = e.CachedClassName().unwrap_or_default().to_string().to_lowercase();
            let native = e.CachedNativeWindowHandle().ok().filter(|h| !h.is_invalid());
            let slider = native.filter(|_| class.contains("msctls_trackbar32")).and_then(|h| Some((h, position(h)?)));
            let field = native.filter(|_| kind == "field" && (class == "edit" || class.contains(".edit.") || class.starts_with("richedit")));
            let (value, range) = if let Some((_, (at, range))) = slider { (trim(at), Some(range)) }
                else if yes(UIA_IsRangeValuePatternAvailablePropertyId) && figure_of(UIA_RangeValueValuePropertyId).is_some() {
                    (trim(figure_of(UIA_RangeValueValuePropertyId).unwrap_or_default()), figure_of(UIA_RangeValueMinimumPropertyId).zip(figure_of(UIA_RangeValueMaximumPropertyId)).filter(|(a, b)| b > a))
                } else if yes(UIA_IsValuePatternAvailablePropertyId) { (fact(UIA_ValueValuePropertyId).and_then(|v| windows::core::BSTR::try_from(&v).ok()).map(|v| v.to_string()).unwrap_or_default(), None) }
                else { continue };
            // Something of the program's own only counts when it holds a number.
            if kind == "custom" && figure(&value).is_none() {
                continue;
            }
            let rect = e.CachedBoundingRectangle().unwrap_or_default();
            if rect.right - rect.left < 2 || rect.bottom - rect.top < 2 {
                continue;
            }
            let mut name = e.CachedName().map(|n| n.to_string()).unwrap_or_default().trim().trim_end_matches(':').to_string();
            if name.is_empty() {
                let labels = labels.get_or_insert_with(|| screen::controls(window).unwrap_or_default().into_iter().filter(|c| c.kind == "text").collect());
                name = label_of(&rect, labels).unwrap_or_default();
            }
            // Not even read: these can start things, and are nobody's setting.
            if input::untouchable(&name, window).is_some() {
                continue;
            }
            if !name.is_empty() {
                out.push(Control { name, kind, rect, value, range, way: if let Some((h, _)) = slider { Way::Slider(h) } else if let Some(h) = field { Way::Field(h) } else { Way::Named(e) } });
            }
        }
        // Number boxes come as a shell without a value around the field that has it.
        let filled: Vec<String> = out.iter().filter(|c| !c.value.is_empty()).map(|c| flat(&c.name)).collect();
        out.retain(|c| !c.value.is_empty() || !filled.contains(&flat(&c.name)));
        Ok(out)
    }
}

/// The label that belongs to an unnamed field: on the same line to its left, or right above it.
fn label_of(r: &RECT, labels: &[Thing]) -> Option<String> {
    let far = |l: &Thing| -> Option<i32> {
        let l = &l.rect;
        let middle = (l.top + l.bottom) / 2;
        if (r.top..r.bottom).contains(&middle) && l.right <= r.left + 4 {
            return Some(r.left - l.right).filter(|d| *d < 320);
        }
        (l.bottom <= r.top + 4 && l.left < r.right && r.left < l.right).then_some((r.top - l.bottom).max(0) + 60).filter(|d| *d < 110)
    };
    labels.iter().filter_map(|l| Some((far(l)?, l))).min_by_key(|(d, _)| *d).map(|(_, l)| l.name.trim_end_matches(':').trim().to_string())
}

/// What is selected in a window, such as a clip or a row, when it says so. Tabs and options don't count.
fn selected(window: &Window) -> Option<String> {
    unsafe {
        let automation = screen::automation().ok()?;
        let on = automation.CreatePropertyCondition(UIA_SelectionItemIsSelectedPropertyId, &true.into()).ok()?;
        let all = automation.ElementFromHandle(HWND(window.handle as *mut _)).ok()?.FindAll(TreeScope_Descendants, &on).ok()?;
        let names: Vec<String> = (0..all.Length().ok()?.min(20)).filter_map(|i| all.GetElement(i).ok())
            .filter(|e| e.CurrentControlType().is_ok_and(|t| [UIA_ListItemControlTypeId, UIA_DataItemControlTypeId, UIA_TreeItemControlTypeId, UIA_CustomControlTypeId].contains(&t)))
            .filter_map(|e| e.CurrentName().ok()).map(|n| n.to_string()).filter(|n| !n.trim().is_empty()).collect();
        (!names.is_empty()).then(|| names.join(", "))
    }
}

/// A number painted next to a label, in a program that draws everything itself.
fn drawn(window: &Window, name: &str, cx: &Context) -> Result<Option<Control>, Fail> {
    let place = desktop::place(window.handle).ok_or_else(|| Fail::Error("That window can't be seen right now.".into(), "Bring it to the front and ask again.".into()))?;
    let seen = screen::look_at(window.clone(), cx.token)?;
    let wanted = flat(name);
    let labels: Vec<&Thing> = seen.lines.iter().filter(|l| { let l = flat(&l.name); l == wanted || l.strip_prefix(&wanted).is_some_and(|m| m.starts_with(' ') && m.split_whitespace().count() <= 2) }).collect();
    let [label] = labels.as_slice() else { return Ok(None) };
    row(window, name, label.rect, &place)
}

/// Reads the number on a label's own line.
fn row(window: &Window, name: &str, label: RECT, place: &RECT) -> Result<Option<Control>, Fail> {
    let grow = (label.bottom - label.top) / 2 + 4;
    let part = RECT { left: label.left.max(place.left), top: (label.top - grow).max(place.top), right: place.right.min(label.left + 760), bottom: (label.bottom + grow).min(place.bottom) };
    let words = screen::words_in(window, part).map_err(|e| Fail::Error(e, "Bring the window to the front and ask again.".into()))?;
    let middle = (label.top + label.bottom) / 2;
    // The letters that look like digits, in what is otherwise a number.
    let digits = |t: &str| if t.chars().any(|c| c.is_ascii_digit()) { t.replace(['O', 'o'], "0").replace(['l', 'I', '|'], "1") } else { t.to_string() };
    let last = flat(name).split(' ').count();
    let on_line: Vec<&Thing> = words.iter().filter(|w| (w.rect.top..w.rect.bottom).contains(&middle)).collect();
    let found = on_line.iter().skip(last).find_map(|w| figure(&digits(&w.name)).map(|_| (digits(&w.name), w.rect)));
    Ok(found.map(|(value, rect)| Control { name: name.to_string(), kind: "drawn", rect, value, range: None, way: Way::Drawn }))
}

/// The control with a name. A slider and its number field share one name and are one thing.
fn pick<'a>(name: &str, all: &'a [Control]) -> Result<Vec<&'a Control>, Vec<String>> {
    let wanted = flat(name);
    let exact: Vec<&Control> = all.iter().filter(|c| flat(&c.name) == wanted).collect();
    let fits = if exact.is_empty() {
        let things: Vec<Thing> = all.iter().map(|c| Thing { name: c.name.clone(), kind: c.kind, rect: c.rect }).collect();
        let names: Vec<String> = screen::find(name, &things, &[]).into_iter().map(|t| t.name).collect();
        all.iter().filter(|c| names.contains(&c.name)).collect()
    } else { exact };
    let agree = fits.windows(2).all(|p| flat(&p[0].name) == flat(&p[1].name) && same(&p[0].value, &p[1].value));
    if agree { Ok(fits) } else { Err(fits.iter().map(|c| format!("{} ({})", c.name, c.value)).collect()) }
}

/// Reads one control again, wherever it is now.
fn again(window: &Window, name: &str, drawn_too: bool, cx: &Context) -> Option<String> {
    if drawn_too { drawn(window, name, cx).ok()??.value.into() } else { pick(name, &read(window).ok()?).ok()?.first().map(|c| c.value.clone()) }
}

pub fn set(args: &Value, cx: &Context) -> Result<Output, Fail> {
    let _pixels = Pixels::real();
    let _com = Com::start(COINIT_MULTITHREADED);
    // "Actually, five" is about the change just made, also when the owner is somewhere else by now.
    let mut named = args.clone();
    if args["correct"] == true && args["window"].is_null() && args["unstarted"] != true {
        let last = cx.desk.session.lock().unwrap_or_else(|e| e.into_inner()).recent_edit().map(|e| (e.window, e.pid));
        if let Some((w, _)) = last.filter(|(w, pid)| desktop::windows().iter().any(|x| x.handle == *w && x.pid == *pid)) {
            named["window"] = json!(w);
        }
    }
    let args = &named;
    let window = working_window(args)?;
    if must_ask(args, cx, "change a value", Harm::None) {
        return Ok(ask_first("input.set", args, &window, None));
    }
    let mut tries = 0;
    loop {
        match once(args, &window, cx) {
            // The owner had the mouse for a moment. Everything is read again before going on, because they may have changed it.
            Err(Fail::Taken(why)) if tries < 3 && desktop::windows().iter().any(|w| w.handle == window.handle) => {
                tries += 1;
                (cx.progress)(format!("{why} Going on when you're done"));
                sleep(Duration::from_millis(250));
            }
            other => return other,
        }
    }
}

struct Change {
    name: String,
    was: String,
    target: String,
    drawn: bool,
}

fn once(args: &Value, window: &Window, cx: &Context) -> Result<Output, Fail> {
    let program = screen::program_name(window);
    let wants = args["set"].as_array().cloned().unwrap_or_default();
    let revision = args["revision"].as_u64();
    let session = || cx.desk.session.lock().unwrap_or_else(|e| e.into_inner());
    let correct = args["correct"] == true;
    let object = selected(window);
    let known = session().recent_edit().filter(|e| e.window == window.handle && e.pid == window.pid).cloned();
    if correct && args["unstarted"] != true && known.is_none() && session().recent_edit().is_some_and(|e| e.window != window.handle || e.pid != window.pid) {
        return Err(Fail::Ask("The window I was changing is no longer the same one.".into(), "Open it again, and tell me the value you want.".into()));
    }
    // "From the original" only makes sense for the thing whose original is known.
    if let Some(e) = known.as_ref().filter(|e| e.object.is_some() && e.object != object && (correct || wants.iter().any(|w| matches!(w["from"].as_str(), Some("original" | "before"))))) {
        let name = |o: &Option<String>| o.clone().unwrap_or_else(|| "nothing".into());
        let was = e.items.iter().map(|i| format!("{} was {}", i.control, i.original)).collect::<Vec<_>>().join(", ");
        return Err(Fail::Ask(format!("The selection changed from {} to {}, so I haven't touched it.", name(&e.object), name(&object)), format!("Before that, {was} on {}. Select it again and say \"continue\", or tell me the value for {}.", name(&e.object), name(&object))));
    }
    // A selection that couldn't be read before isn't one that changed.
    let known = known.filter(|e| e.object.is_none() || e.object == object);
    let mut all = read(window)?;
    // What an earlier request sent may still be on its way. It has to arrive before anything is worked out from it.
    if let Some(late) = known.as_ref().and_then(|e| e.items.iter().find(|i| i.sent && i.seen.is_none())) {
        let arrived = desktop::wait_for(cx.token, Duration::from_secs(4), || again(window, &late.control, false, cx).filter(|v| same(v, &late.target)))?.is_some();
        if arrived {
            if let Some(i) = session().edit.as_mut().and_then(|e| e.items.iter_mut().find(|i| i.control == late.control)) {
                i.seen = Some(late.target.clone());
            }
        }
        all = read(window)?;
    }

    let mut changes: Vec<Change> = vec![];
    let mut items: Vec<Item> = vec![];
    for want in &wants {
        let list = || { let mut n: Vec<String> = vec![]; for c in &all { if !n.contains(&c.name) { n.push(c.name.clone()); } } n.truncate(6); n.join(", ") };
        let Some(name) = want["control"].as_str().filter(|n| !n.is_empty()) else {
            let mut args = args.clone();
            args["window"] = json!(window.handle);
            session().asked = Some((args, Instant::now()));
            return Err(Fail::Ask(format!("Which one should I change in {program}?"), if all.is_empty() { "Tell me its name.".into() } else { format!("I see {}.", list()) }));
        };
        let found = pick(name, &all).map_err(|names| Fail::Ask(format!("More than one fits \"{name}\": {}. Which one?", names.join(", ")), "Tell me its full name.".into()))?;
        let (real, value, range, is_drawn) = match found.first() {
            Some(c) => (c.name.clone(), c.value.clone(), found.iter().find_map(|c| c.range), false),
            None => match drawn(window, name, cx)? {
                Some(c) => (name.to_string(), c.value.clone(), None, true),
                // It may not be about this window at all, such as the brightness of the screen. Google can find out.
                None if cx.key.is_some() && !cx.for_google && !correct => return Ok(Output { text: String::new(), data: Value::Null, plan: Some((Intent { tool: "chat", args: json!({}) }, false)) }),
                None => return Err(Fail::Ask(format!("I can't find \"{name}\" in {program}, or I can't read its value, so I changed nothing."), if all.is_empty() { "Bring it into view, or change it yourself.".into() } else { format!("I can read {}.", list()) })),
            },
        };
        let past = known.as_ref().and_then(|e| e.items.iter().find(|i| flat(&i.control) == flat(&real)));
        // Somebody else changed it: then neither "the original" nor the target means what the owner thinks.
        if let Some(p) = past.filter(|p| want.get("by").is_some() && matches!(want["from"].as_str(), Some("original" | "before")) && ![Some(&p.original), Some(&p.before), Some(&p.target), p.seen.as_ref()].into_iter().flatten().any(|v| same(v, &value))) {
            return Err(Fail::Ask(format!("{real} says {value} now, and I left it at {}. Something else changed it, so I haven't touched it.", p.seen.as_ref().unwrap_or(&p.target)), format!("It was {} at first. Tell me the value you want.", p.original)));
        }
        let base = match want["from"].as_str() {
            Some("original") => past.map_or(&value, |p| &p.original),
            Some("before") if args["unstarted"] != true => past.map_or(&value, |p| &p.before),
            _ => &value,
        }.clone();
        let target = match (want["by"].as_f64(), want["to"].as_str()) {
            _ if want["times"].is_f64() => trim(figure(&base).ok_or_else(|| Fail::Ask(format!("{real} says \"{value}\", which isn't a number."), "Tell me the exact value.".into()))? * want["times"].as_f64().unwrap_or(1.0)),
            (Some(by), _) => trim(figure(&base).ok_or_else(|| Fail::Ask(format!("{real} says \"{value}\", which isn't a number I can count from."), "Tell me the exact value.".into()))? + by),
            (None, Some(to)) => to.to_string(),
            _ => return Err(Fail::Ask(format!("I don't know what {real} should become."), "Say the value.".into())),
        };
        if let (Some((low, high)), Some(n)) = (range, figure(&target)) {
            if n < low || n > high {
                return Err(Fail::Ask(format!("{real} only goes from {} to {}, so I can't make it {target}. It is still {value}.", trim(low), trim(high)), "Tell me a value in between.".into()));
            }
        }
        let before = if correct && args["unstarted"] != true { past.map_or(&value, |p| &p.before) } else { &value }.clone();
        items.push(Item { control: real.clone(), original: past.map_or(value.clone(), |p| p.original.clone()), before, target: target.clone(), step: want["by"].is_number(), seen: None, sent: false });
        changes.push(Change { name: real, was: value, target, drawn: is_drawn });
    }

    // Written down before anything is sent: what was there, what it should become, and what must stay.
    let keep: Vec<String> = args["keep"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
    let keep = {
        let mut s = session();
        if revision.is_some_and(|r| r != s.revision) {
            return Err(Fail::Cancelled);
        }
        let untouched: Vec<String> = all.iter().filter(|c| !changes.iter().any(|ch| flat(&ch.name) == flat(&c.name))).map(|c| c.name.clone()).collect();
        for k in keep {
            if k == "*" {
                // "Only change the background": every other control is checked to stay the same.
                for name in &untouched {
                    if !s.keep.iter().any(|x| flat(x) == flat(name)) { s.keep.push(name.clone()); }
                }
                continue;
            }
            if !s.keep.iter().any(|x| flat(x) == flat(&k)) { s.keep.push(k); }
        }
        if let Some(c) = changes.iter().find(|c| s.keep.iter().any(|k| flat(k) == flat(&c.name)) && !same(&c.was, &c.target)) {
            // Asking for it by name is a newer wish than leaving it alone, unless both came together.
            let name = flat(&c.name);
            s.keep.retain(|k| flat(k) != name);
        }
        let mut merged = items.clone();
        if let Some(e) = s.edit.as_ref().filter(|e| e.window == window.handle && e.pid == window.pid && (e.object.is_none() || e.object == object)) {
            merged = e.items.iter().filter(|o| !items.iter().any(|i| i.control == o.control)).cloned().chain(merged).collect();
        }
        s.edit = Some(Edit { window: window.handle, pid: window.pid, object: object.clone(), items: merged, at: Instant::now() });
        let mut left = args.clone();
        left["set"] = changes.iter().map(|c| json!({ "control": c.name, "to": c.target })).collect();
        left["window"] = json!(window.handle);
        s.left = Some(left);
        s.starting = false;
        s.keep.clone()
    };
    let mark = |name: &str, edit: &dyn Fn(&mut Item)| {
        if let Some(i) = session().edit.as_mut().filter(|e| e.window == window.handle).and_then(|e| e.items.iter_mut().find(|i| i.control == name)) { edit(i); }
    };
    let state = |step: &str| json!({ "window": window.title, "object": object, "items": changes.iter().map(|c| json!({ "control": c.name, "from": c.was, "to": c.target })).collect::<Vec<_>>(), "now": step });
    let changed_name = |n: &str| changes.iter().any(|c| flat(&c.name) == flat(n));
    let others: Vec<(String, String)> = all.iter().filter(|c| !changed_name(&c.name)).map(|c| (c.name.clone(), c.value.clone())).collect();
    // A painted value to look after has to be read as a picture too.
    let painted: Vec<(String, String)> = keep.iter().filter(|k| pick(k, &all).is_ok_and(|f| f.is_empty())).filter_map(|k| Some((k.clone(), drawn(window, k, cx).ok()??.value))).collect();

    for c in &changes {
        if same(&c.was, &c.target) {
            mark(&c.name, &|i| i.seen = Some(c.was.clone()));
            continue;
        }
        (cx.keep)(&state(&format!("changing {} from {} to {}", c.name, c.was, c.target)));
        let sent = || mark(&c.name, &|i| i.sent = true);
        apply(window, c, false, revision, &sent, std::mem::take(&mut all), cx)?;
        let began = Instant::now();
        let mut second = false;
        let seen = loop {
            let now = again(window, &c.name, c.drawn, cx);
            if now.as_ref().is_some_and(|v| same(v, &c.target)) {
                break now;
            }
            if began.elapsed() > SHOWS_WITHIN {
                break None;
            }
            // Some fields ignore a value that wasn't typed. The same value again, another way, can't add up.
            if !second && !c.drawn && began.elapsed() > Duration::from_millis(2600) && now.as_ref().is_some_and(|v| same(v, &c.was)) {
                second = true;
                let _ = apply(window, c, true, revision, &sent, vec![], cx).or_else(|e| if matches!(e, Fail::Error(..)) { Ok(()) } else { Err(e) })?;
            }
            cx.token.hold()?;
            cx.token.check()?;
            sleep(Duration::from_millis(if c.drawn { 200 } else { 50 }));
        };
        if let Some(v) = seen {
            mark(&c.name, &|i| i.seen = Some(v.clone()));
        }
    }

    // One last look at everything together, since a program can still move things a moment later.
    sleep(Duration::from_millis(120));
    let after = read(window)?;
    let now = |name: &str, is_drawn: bool| if is_drawn { drawn(window, name, cx).ok().flatten().map(|c| c.value) } else { pick(name, &after).ok().and_then(|f| f.first().map(|c| c.value.clone())) };
    let result: Vec<Value> = changes.iter().map(|c| json!({ "control": c.name, "from": c.was, "to": c.target, "now": now(&c.name, c.drawn) })).collect();
    let moved: Vec<Value> = others.iter().filter_map(|(n, was)| { let is = now(n, false)?; (!same(&is, was)).then(|| json!({ "control": n, "from": was, "now": is })) })
        .chain(painted.iter().filter_map(|(n, was)| { let is = now(n, true)?; (!same(&is, was)).then(|| json!({ "control": n, "from": was, "now": is })) })).collect();
    let value_of = |k: &str| pick(k, &after).ok().and_then(|f| f.first().map(|c| (c.name.clone(), c.value.clone()))).or_else(|| painted.iter().find(|(n, _)| n == k).and_then(|(n, _)| Some((n.clone(), now(n, true)?))));
    let kept: Vec<Value> = keep.iter().map(|k| match value_of(k) { Some((n, v)) => json!({ "control": n, "now": v }), None => json!({ "control": k, "now": null }) }).collect();
    let good = result.iter().filter(|r| r["now"].as_str().is_some_and(|n| same(n, r["to"].as_str().unwrap_or("")))).count();
    let same_object = object.is_none() || selected(window) == object;
    if good == result.len() {
        session().left = None;
    }
    let line = |r: &Value| {
        let (name, to, now) = (r["control"].as_str().unwrap_or(""), r["to"].as_str().unwrap_or(""), r["now"].as_str());
        match now {
            Some(n) if same(n, to) && r["from"].as_str().is_some_and(|f| same(f, to)) => format!("{name} is already {to}"),
            Some(n) if same(n, to) => format!("{name} is now {to}"),
            Some(n) if r["from"].as_str().is_some_and(|f| same(f, n)) => format!("I set {name} to {to}, but it still says {n}"),
            // Programs correct what is out of range by themselves.
            Some(n) => format!("I set {name} to {to}, but it says {n} instead of {}", r["from"].as_str().unwrap_or("what it was")),
            None => format!("I set {name} to {to}, but I can't read it any more"),
        }
    };
    let mut said = result.iter().map(line).collect::<Vec<_>>().join(", and ") + ".";
    for m in &moved {
        said += &format!(" {} also went from {} to {}.", m["control"].as_str().unwrap_or(""), m["from"].as_str().unwrap_or(""), m["now"].as_str().unwrap_or(""));
    }
    for k in kept.iter().filter(|k| k["now"].is_null()) {
        said += &format!(" I can't see {} in {program}, so I couldn't check that it stayed the same.", k["control"].as_str().unwrap_or("it"));
    }
    if !same_object {
        said += " The selection changed while I worked, so check which one was changed.";
    }
    Ok(Output::new(said, json!({ "program": program, "object": object, "items": result, "moved": moved, "kept": kept, "good": good, "same_object": same_object })))
}

fn range_of(e: &IUIAutomationElement) -> Option<IUIAutomationRangeValuePattern> {
    unsafe { e.GetCurrentPatternAs(UIA_RangeValuePatternId).ok() }
}

/// Sends one value, the direct way or as if typed.
/// `all` is what was read a moment ago; empty when the window may have changed since.
fn apply(window: &Window, c: &Change, typed: bool, revision: Option<u64>, sent: &dyn Fn(), all: Vec<Control>, cx: &Context) -> Result<(), Fail> {
    let all = if c.drawn || !all.is_empty() { all } else { read(window)? };
    let gone = || Fail::Error(format!("{} is no longer there.", c.name), "Bring it back into view and ask again.".into());
    let current = || revision.is_none_or(|r| cx.desk.session.lock().unwrap_or_else(|e| e.into_inner()).revision == r);
    let by_hand = |turn: &Turn, r: &RECT, double: bool| -> Result<(), Fail> {
        let middle = POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 };
        turn.click(middle)?;
        if double {
            turn.click(middle)?;
        }
        sleep(Duration::from_millis(120));
        turn.write(&c.target, true)?;
        // Leaving a field makes it take the value. Enter could press a button, so only what is painted gets it.
        if double { turn.enter() } else { turn.tab() }
    };
    if c.drawn {
        let turn = Turn::take(window, true, cx.token)?;
        let at = drawn(window, &c.name, cx)?.ok_or_else(gone)?;
        if !current() { return Err(Fail::Cancelled); }
        if !same(&at.value, &c.was) { return Err(Fail::Taken(format!("{} just changed.", c.name))); }
        sent();
        return by_hand(&turn, &at.rect, true);
    }
    let found = pick(&c.name, &all).map_err(|_| gone())?;
    let direct = |k: &&&Control| !matches!(k.way, Way::Drawn) && k.kind != "custom";
    let best = if typed { found.iter().find(|k| matches!(k.kind, "field" | "number")) } else { found.iter().filter(direct).min_by_key(|k| match k.kind { "number" => 0, "field" => 1, "slider" => 2, _ => 3 }) };
    let Some(control) = best.or(found.first()) else { return Err(gone()) };
    if let Way::Slider(h) = control.way {
        let turn = Turn::take(window, false, cx.token)?;
        if !current() { return Err(Fail::Cancelled); }
        if !position(h).is_some_and(|(at, _)| same(&trim(at), &c.was)) { return Err(Fail::Taken(format!("{} just changed.", c.name))); }
        if !unsafe { IsWindowEnabled(h) }.as_bool() {
            return Err(Fail::Error(format!("{} is greyed out.", c.name), "Something else has to be chosen first.".into()));
        }
        let to = figure(&c.target).ok_or_else(|| Fail::Error(format!("{} only takes numbers.", c.name), "Tell me a number.".into()))?;
        turn.touch()?;
        sent();
        return if slide(h, to.round() as i32) { Ok(()) } else { Err(Fail::Error(format!("{} didn't take the value.", c.name), "Move it yourself.".into())) };
    }
    if let (Way::Field(h), false) = (&control.way, typed) {
        let turn = Turn::take(window, false, cx.token)?;
        if !current() { return Err(Fail::Cancelled); }
        if !written(*h).is_some_and(|now| same(&now, &c.was)) { return Err(Fail::Taken(format!("{} just changed.", c.name))); }
        // ES_READONLY
        if !unsafe { IsWindowEnabled(*h) }.as_bool() || unsafe { GetWindowLongW(*h, GWL_STYLE) } & 0x800 != 0 {
            return Err(Fail::Error(format!("{} is greyed out.", c.name), "Something else has to be chosen first.".into()));
        }
        turn.touch()?;
        sent();
        return if fill(*h, &c.target) { Ok(()) } else { Err(Fail::Error(format!("{} didn't take the value.", c.name), "Type it yourself.".into())) };
    }
    let Way::Named(e) = &control.way else {
        let turn = Turn::take(window, true, cx.token)?;
        if !current() { return Err(Fail::Cancelled); }
        sent();
        return by_hand(&turn, &control.rect, false);
    };
    if input::in_terminal(e) {
        return Err(Fail::Error("That is a terminal, and I never type there.".into(), "Do that part yourself.".into()));
    }
    // Some toolkits show a value given this way without the program ever hearing of it. There it is typed.
    let typed = typed || (range_of(e).is_none() && !unsafe { e.CurrentFrameworkId() }.is_ok_and(|f| ["Chrome", "Win32", "WinForm"].contains(&f.to_string().as_str())));
    let turn = Turn::take(window, typed, cx.token)?;
    if !current() {
        return Err(Fail::Cancelled);
    }
    // Between looking and acting the owner may have moved it themselves.
    if let Some(now) = unsafe { value_of(e) }.filter(|v| !same(v, &c.was)) {
        if same(&now, &c.target) { return Ok(()); }
        return Err(Fail::Taken(format!("{} just changed.", c.name)));
    }
    unsafe {
        if !e.CurrentIsEnabled().map_err(oops)?.as_bool() {
            return Err(Fail::Error(format!("{} is greyed out.", c.name), "Something else has to be chosen first.".into()));
        }
        if !typed {
            if let (Some(range), Some(n)) = (range_of(e), figure(&c.target)) {
                if range.CurrentIsReadOnly().is_ok_and(|r| !r.as_bool()) {
                    turn.touch()?;
                    sent();
                    if range.SetValue(n).is_ok() {
                        return Ok(());
                    }
                }
            }
            if let Ok(value) = e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
                if value.CurrentIsReadOnly().is_ok_and(|r| !r.as_bool()) {
                    turn.touch()?;
                    sent();
                    if value.SetValue(&c.target.as_str().into()).is_ok() {
                        return Ok(());
                    }
                }
            }
            drop(turn);
            return apply(window, c, true, revision, sent, vec![], cx);
        }
    }
    sent();
    by_hand(&turn, &control.rect, false)
}

pub fn proof(out: &Output) -> Result<Proof, Fail> {
    let d = &out.data;
    let (good, all) = (d["good"].as_u64().unwrap_or(0), d["items"].as_array().map_or(0, Vec::len) as u64);
    let clean = d["moved"].as_array().is_some_and(Vec::is_empty) && d["same_object"] == true && !d["kept"].as_array().into_iter().flatten().any(|k| k["now"].is_null());
    let list = |key: &str| d[key].as_array().into_iter().flatten().map(|i| format!("{} {}", i["control"].as_str().unwrap_or(""), i["now"].as_str().unwrap_or("?"))).collect::<Vec<_>>().join(", ");
    let kept = if d["kept"].as_array().is_some_and(|k| !k.is_empty()) { format!(" Left alone: {}.", list("kept")) } else { String::new() };
    let read = format!("Read back from {}: {}.{kept}", d["program"].as_str().unwrap_or("the window"), list("items"));
    Ok(if good == all && clean { Proof::Seen(read) } else if good > 0 { Proof::Partly(read) } else { Proof::Unsure(out.text.clone(), read) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_compared_as_what_they_mean() {
        assert!(same("25", "25.0") && same("25%", "25") && same("1080 px", "1080") && same("\u{2212}5", "-5") && same("Hello", " Hello "));
        assert!(!same("25", "20") && !same("Hello", "hello") && !same("2 of 5", "2") && figure("Clip 2").is_none() && figure("").is_none());
    }

    #[test]
    fn a_label_belongs_to_the_field_beside_or_below_it() {
        let at = |name: &str, left, top| Thing { name: name.into(), kind: "text", rect: RECT { left, top, right: left + 60, bottom: top + 16 } };
        let labels = [at("Contrast", 10, 12), at("Exposure:", 10, 42), at("Title", 200, 90)];
        assert_eq!(label_of(&RECT { left: 90, top: 10, right: 150, bottom: 30 }, &labels).as_deref(), Some("Contrast"));
        assert_eq!(label_of(&RECT { left: 90, top: 40, right: 150, bottom: 60 }, &labels).as_deref(), Some("Exposure"));
        assert_eq!(label_of(&RECT { left: 200, top: 110, right: 400, bottom: 130 }, &labels).as_deref(), Some("Title"));
        assert_eq!(label_of(&RECT { left: 700, top: 300, right: 800, bottom: 320 }, &labels), None);
    }
}
