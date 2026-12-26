//! Pressing, typing and keys in other programs. Controls are found by their own names and pressed through Windows'
//! accessibility tree, so the mouse is only needed for the few that can't be pressed that way.
//! Terminals, system tools and password boxes are off limits: typing there would be running commands or handling secrets.
use crate::{
    desktop::{self, Com, Window},
    screen::{self, Item, Pixels},
    tools::{Fail, Token},
};
use std::{thread::sleep, time::Duration};
use windows::{
    Win32::{
        Foundation::{HWND, POINT},
        System::Com::COINIT_MULTITHREADED,
        UI::{
            Accessibility::*,
            Input::KeyboardAndMouse::*,
            WindowsAndMessaging::{GetAncestor, GetCursorPos, SetCursorPos, WindowFromPoint, GA_ROOT},
        },
    },
};

/// Labels whose press can send, spend, delete or change who has access. These always need a yes.
const WEIGHTY: &[&str] = &[
    "send", "submit", "buy", "purchase", "pay", "order", "checkout", "donate", "transfer", "withdraw", "deposit", "trade", "sell", "bid", "book", "reserve", "delete", "remove", "erase", "clear", "discard",
    "trash", "empty", "format", "reset", "wipe", "uninstall", "install", "update", "upgrade", "post", "publish", "share", "reply", "tweet", "comment", "upload", "deploy", "merge", "push", "commit", "release",
    "allow", "accept", "agree", "approve", "authorize", "grant", "confirm", "enable", "disable", "deactivate", "subscribe", "unsubscribe", "follow", "unfollow", "block", "report", "invite", "join", "leave",
    "signin", "signup", "login", "logout", "register", "restart", "reboot", "shutdown", "overwrite", "replace", "revoke", "cancel", "call", "dial",
];
/// Words of two that mean the same. Compared as neighbours.
const WEIGHTY_PAIRS: &[(&str, &str)] = &[("sign", "in"), ("sign", "out"), ("sign", "up"), ("log", "in"), ("log", "out"), ("log", "on"), ("log", "off"), ("shut", "down"), ("turn", "off"), ("don", "t"), ("check", "out"), ("add", "account"), ("run", "anyway"), ("continue", "anyway")];
/// Answers that mean nothing without their question.
const ANSWERS: &[&str] = &["yes", "ok", "okay", "continue", "next", "finish", "proceed", "apply", "done"];

fn words(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

fn weighty_words(text: &str) -> bool {
    let w = words(text);
    w.iter().any(|x| WEIGHTY.contains(&x.as_str())) || w.windows(2).any(|p| WEIGHTY_PAIRS.contains(&(p[0].as_str(), p[1].as_str())))
}

/// Whether pressing something could do harm that is hard to undo. "OK" is judged by the question it answers.
pub fn weighty(label: &str, around: &[Item]) -> bool {
    let w = words(label);
    // No readable name means nobody can say what it does.
    w.is_empty() || weighty_words(label) || (w.iter().any(|x| ANSWERS.contains(&x.as_str())) && around.iter().any(|i| i.kind != "link" && weighty_words(&i.name)))
}

/// Why JARVIS won't touch a window, or None when he may.
pub fn off_limits(w: &Window) -> Option<&'static str> {
    const COMMANDS: &[&str] = &[
        "windowsterminal", "openconsole", "conhost", "cmd", "powershell", "powershell_ise", "pwsh", "wt", "wsl", "bash", "mintty", "git-bash", "git-cmd", "alacritty", "wezterm-gui", "putty",
        "searchhost", "searchapp", "startmenuexperiencehost", "powertoys.powerlauncher",
    ];
    const SYSTEM: &[&str] = &[
        "regedit", "mmc", "taskmgr", "consent", "credentialuibroker", "logonui", "lockapp", "securityhealthhost", "securityhealthsystray", "msconfig", "gpedit", "keepass", "keepassxc", "1password", "bitwarden", "diskpart", "cleanmgr", "psr",
    ];
    let program = w.program.rsplit('\\').next().unwrap_or("").to_lowercase();
    let program = program.trim_end_matches(".exe");
    let class = w.class.to_lowercase();
    if COMMANDS.contains(&program) || class == "consolewindowclass" || class.starts_with("cascadia_hosting") || (class == "#32770" && program == "explorer") {
        Some("It runs commands, and I never type or press there.")
    } else if SYSTEM.contains(&program) || w.app_id.to_lowercase().contains("sechealthui") || program.is_empty() {
        Some("It guards this computer or your passwords, so I leave it to you.")
    } else {
        None
    }
}

fn oops(e: windows::core::Error) -> Fail {
    Fail::Error(format!("The program would not let me do that: {}", e.message()), "Do that step yourself, then ask me to go on.".into())
}

fn no(why: impl Into<String>, next: &str) -> Fail {
    Fail::Error(why.into(), next.into())
}

/// Brings a window forward, and refuses the ones that are off limits.
fn ready(window: &Window) -> Result<(), Fail> {
    if let Some(why) = off_limits(window) {
        return Err(no(format!("I can't work in {}. {why}", screen::program_name(window)), "Do that part yourself."));
    }
    if !desktop::focus(window) {
        return Err(no("I couldn't bring that window to the front.", "Click on it, then ask again."));
    }
    Ok(())
}

/// The pressable things that fit a description, in the order they are numbered on screen.
pub fn find(what: &str, controls: &[Item]) -> Vec<Item> {
    let usable: Vec<Item> = controls.iter().filter(|c| !matches!(c.kind, "text" | "image")).cloned().collect();
    screen::find(what, &usable, &[])
}

/// Presses one control. `on` asks for a state instead: ticked or not. Returns what was done, in words.
pub fn press(window: &Window, item: &Item, on: Option<bool>, token: &Token) -> Result<String, Fail> {
    let _pixels = Pixels::real();
    let _com = Com::start(COINIT_MULTITHREADED);
    ready(window)?;
    token.check()?;
    // The screen may have changed while the owner was deciding, so the control is looked up again just before.
    let gone = || no(format!("\"{}\" is no longer there.", item.name), "Look at the window and ask again.");
    let (_, e) = screen::elements(window).map_err(oops)?.into_iter()
        .filter(|(i, _)| i.name == item.name && i.kind == item.kind)
        .min_by_key(|(i, _)| i.rect.left.abs_diff(item.rect.left) + i.rect.top.abs_diff(item.rect.top)).ok_or_else(gone)?;
    unsafe {
        if !e.CurrentIsEnabled().map_err(oops)?.as_bool() {
            return Err(no(format!("\"{}\" is greyed out.", item.name), "Something else has to be filled in or chosen first."));
        }
        // In File Explorer, pressing an item would start it, whatever kind of file it is.
        if item.kind == "item" && matches!(window.class.as_str(), "CabinetWClass" | "Progman" | "WorkerW" | "#32770") {
            let pick: IUIAutomationSelectionItemPattern = e.GetCurrentPatternAs(UIA_SelectionItemPatternId).map_err(oops)?;
            pick.Select().map_err(oops)?;
            return Ok(format!("I selected {}.", item.name));
        }
        if let Ok(tick) = e.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) {
            let now = || tick.CurrentToggleState().map(|s| s == ToggleState_On);
            if on.is_some() && now().ok() == on {
                return Ok(format!("{} was already {}.", item.name, if on == Some(true) { "on" } else { "off" }));
            }
            tick.Toggle().or_else(late).map_err(oops)?;
            sleep(Duration::from_millis(150));
            let is = now().map_err(oops)?;
            return match on {
                Some(want) if want != is => Err(no(format!("{} did not change.", item.name), "Try it yourself.")),
                _ => Ok(format!("{} is {} now.", item.name, if is { "on" } else { "off" })),
            };
        }
        if on.is_some() {
            return Err(no(format!("{} isn't something that can be on or off.", item.name), "Say \"click\" instead."));
        }
        if item.kind == "field" {
            e.SetFocus().map_err(oops)?;
            return Ok(format!("{} is ready for typing.", item.name));
        }
        if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
            p.Invoke().or_else(late).map_err(oops)?;
        } else if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId) {
            p.Select().or_else(late).map_err(oops)?;
        } else if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId) {
            let open = p.CurrentExpandCollapseState().is_ok_and(|s| s == ExpandCollapseState_Expanded);
            if open { p.Collapse() } else { p.Expand() }.or_else(late).map_err(oops)?;
        } else {
            click(window, &e)?;
        }
    }
    Ok(format!("I pressed {}.", item.name))
}

/// A button that opens a dialog often answers only once the dialog closes. It was pressed all the same.
fn late(e: windows::core::Error) -> windows::core::Result<()> {
    const UIA_E_TIMEOUT: i32 = 0x8013_1505_u32 as i32;
    if e.code().0 == UIA_E_TIMEOUT { Ok(()) } else { Err(e) }
}

/// A real mouse click, for controls that offer no other way. The pointer goes back where it was.
unsafe fn click(window: &Window, e: &IUIAutomationElement) -> Result<(), Fail> {
    let r = e.CurrentBoundingRectangle().map_err(oops)?;
    let middle = POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 };
    if GetAncestor(WindowFromPoint(middle), GA_ROOT) != HWND(window.handle as *mut _) {
        return Err(no("Something else is covering it.", "Move that out of the way and ask again."));
    }
    let mut before = POINT::default();
    let _ = GetCursorPos(&mut before);
    SetCursorPos(middle.x, middle.y).map_err(oops)?;
    let mouse = |flags| INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: flags, ..Default::default() } } };
    let sent = SendInput(&[mouse(MOUSEEVENTF_LEFTDOWN), mouse(MOUSEEVENTF_LEFTUP)], size_of::<INPUT>() as i32);
    sleep(Duration::from_millis(60));
    let _ = SetCursorPos(before.x, before.y);
    if sent == 2 { Ok(()) } else { Err(no("Windows blocked the click.", "The program may be running as administrator. Click it yourself.")) }
}

fn key(code: VIRTUAL_KEY, up: bool) -> INPUT {
    // Arrows, Home, Page Down and the like share numbers with the number pad and need this mark.
    let extended = matches!(code, VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END | VK_PRIOR | VK_NEXT | VK_DELETE);
    let mut flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: code, dwFlags: flags, ..Default::default() } } }
}

fn letter(unit: u16, up: bool) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wScan: unit, dwFlags: if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE }, ..Default::default() } } }
}

/// Waits until no Ctrl, Alt, Shift or Windows key is held, so letters can't turn into shortcuts.
fn hands_off(token: &Token) -> Result<(), Fail> {
    let held = || [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN].iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0);
    desktop::wait_for(token, Duration::from_secs(3), || (!held()).then_some(()))?.ok_or_else(|| no("You are holding a key down.", "Let go of it and ask again."))
}

/// The keys JARVIS may press: (name, keys, whether it only makes sense in a browser).
const KEYS: &[(&str, &[VIRTUAL_KEY], bool)] = &[
    ("enter", &[VK_RETURN], false), ("escape", &[VK_ESCAPE], false), ("tab", &[VK_TAB], false), ("backspace", &[VK_BACK], false), ("space", &[VK_SPACE], false),
    ("up", &[VK_UP], false), ("down", &[VK_DOWN], false), ("left", &[VK_LEFT], false), ("right", &[VK_RIGHT], false),
    ("page down", &[VK_NEXT], false), ("page up", &[VK_PRIOR], false), ("home", &[VK_HOME], false), ("end", &[VK_END], false),
    ("copy", &[VK_CONTROL, VK_C], false), ("undo", &[VK_CONTROL, VK_Z], false), ("redo", &[VK_CONTROL, VK_Y], false), ("select all", &[VK_CONTROL, VK_A], false), ("save", &[VK_CONTROL, VK_S], false), ("find", &[VK_CONTROL, VK_F], false),
    ("new tab", &[VK_CONTROL, VK_T], true), ("close tab", &[VK_CONTROL, VK_W], true), ("next tab", &[VK_CONTROL, VK_TAB], true), ("previous tab", &[VK_CONTROL, VK_SHIFT, VK_TAB], true), ("reopen tab", &[VK_CONTROL, VK_SHIFT, VK_T], true),
    ("back", &[VK_MENU, VK_LEFT], true), ("forward", &[VK_MENU, VK_RIGHT], true), ("refresh", &[VK_F5], true),
];

pub fn knows_key(name: &str) -> bool {
    KEYS.iter().any(|(n, ..)| *n == name)
}

pub fn is_browser(w: &Window) -> bool {
    let program = w.program.rsplit('\\').next().unwrap_or("").to_lowercase();
    ["chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe"].contains(&program.as_str())
}

pub fn press_key(window: &Window, name: &str, token: &Token) -> Result<(), Fail> {
    let _com = Com::start(COINIT_MULTITHREADED);
    let (_, keys, browser) = KEYS.iter().find(|(n, ..)| *n == name).ok_or_else(|| no(format!("I don't press \"{name}\"."), "I can press enter, escape, tab, the arrows, page up and down, and common shortcuts such as save or undo."))?;
    if *browser && !is_browser(window) {
        return Err(no(format!("{} isn't a browser.", screen::program_name(window)), "Bring your browser to the front first."));
    }
    ready(window)?;
    // Keys go to whatever has the keyboard, and in an editor that can be its terminal.
    if focused().is_some_and(|e| in_terminal(&e)) {
        return Err(no("The keyboard is in a terminal, and I never press keys there.", "Click somewhere else in the window first."));
    }
    hands_off(token)?;
    let all: Vec<INPUT> = keys.iter().map(|k| key(*k, false)).chain(keys.iter().rev().map(|k| key(*k, true))).collect();
    if unsafe { SendInput(&all, size_of::<INPUT>() as i32) } as usize == all.len() { Ok(()) } else { Err(no("Windows blocked the key.", "The program may be running as administrator. Press it yourself.")) }
}

fn focused() -> Option<IUIAutomationElement> {
    unsafe { screen::automation().ok()?.GetFocusedElement().ok() }
}

/// True for a terminal inside another program, such as VS Code's.
fn in_terminal(e: &IUIAutomationElement) -> bool {
    let says = |e: &IUIAutomationElement| unsafe {
        let text = format!("{} {} {}", e.CurrentName().unwrap_or_default(), e.CurrentClassName().unwrap_or_default(), e.CurrentAutomationId().unwrap_or_default()).to_lowercase();
        ["terminal", "xterm", "powershell", "command prompt", "debug console"].iter().any(|w| text.contains(w))
    };
    let Ok(walker) = screen::automation().and_then(|a| unsafe { a.ControlViewWalker() }) else { return true };
    let mut at = Some(e.clone());
    // The window's own title is the last step up and may mention a file called "terminal", so stop before it.
    for _ in 0..6 {
        let Some(e) = at else { break };
        if unsafe { e.CurrentControlType() }.is_ok_and(|t| t == UIA_WindowControlTypeId || t == UIA_PaneControlTypeId) {
            break;
        }
        if says(&e) {
            return true;
        }
        at = unsafe { walker.GetParentElement(&e) }.ok();
    }
    false
}

/// What is written in a field, when its program shares that.
fn value(e: &IUIAutomationElement) -> Option<String> {
    unsafe {
        if let Ok(v) = e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
            if let Ok(text) = v.CurrentValue() {
                return Some(text.to_string());
            }
        }
        let t: IUIAutomationTextPattern = e.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
        Some(t.DocumentRange().ok()?.GetText(200_000).ok()?.to_string())
    }
}

/// Types into a field: the named one, or the one with the keyboard. Returns the field's name and whether the text was
/// read back from it afterwards.
pub fn type_text(window: &Window, text: &str, into: Option<&str>, token: &Token) -> Result<(String, bool), Fail> {
    let _pixels = Pixels::real();
    let _com = Com::start(COINIT_MULTITHREADED);
    ready(window)?;
    let name = screen::program_name(window);
    if let Some(into) = into {
        let all = screen::elements(window).map_err(oops)?;
        let fields: Vec<Item> = all.iter().map(|(i, _)| i).filter(|i| matches!(i.kind, "field" | "list")).cloned().collect();
        // A window with a single field needs no better description than that.
        let found = match (screen::find(into, &fields, &[]), fields.as_slice()) {
            (found, [only]) if found.is_empty() && ["field", "box", "text field", "text box", "the field", "the box", "the text box"].contains(&into.trim()) => vec![only.clone()],
            (found, _) => found,
        };
        let [field] = found.as_slice() else {
            let known: Vec<&str> = fields.iter().map(|f| f.name.as_str()).take(6).collect();
            let help = if known.is_empty() { "Click into the field yourself, then say \"type\" and the text.".to_string() } else { format!("The fields I see: {}.", known.join(", ")) };
            return Err(no(format!("{} \"{into}\" in {name}.", if found.is_empty() { "I can't find a field called" } else { "More than one field fits" }), &help));
        };
        let (_, e) = all.iter().find(|(i, _)| i.name == field.name && i.rect == field.rect).expect("it came from this list");
        unsafe { e.SetFocus() }.map_err(oops)?;
        sleep(Duration::from_millis(120));
    }
    // Windows gives the keyboard back to a window a moment after the window itself comes forward.
    let e = desktop::wait_for(token, Duration::from_millis(900), || focused().filter(|e| writable(e)))?
        .ok_or_else(|| no(format!("No text field in {name} has the keyboard."), "Click into the field, or tell me its name: type hello into the search box."))?;
    let field = unsafe {
        if e.CurrentIsPassword().map_err(oops)?.as_bool() {
            return Err(no("That is a password field, and I never fill those in.", "Type it yourself, or use your password manager."));
        }
        if e.CurrentProcessId().map_err(oops)? as u32 != window.pid && !is_browser(window) && window.class != "ApplicationFrameWindow" {
            return Err(no("The keyboard is in another program.", "Click into the field and ask again."));
        }
        e.CurrentName().unwrap_or_default().to_string()
    };
    if in_terminal(&e) {
        return Err(no("That is a terminal, and I never type there.", "Copy the text and paste it yourself."));
    }
    let lower = field.to_lowercase();
    if lower.contains("address") && (lower.contains("bar") || window.class == "CabinetWClass") {
        return Err(no("I don't type into an address bar, because that can start things.", "Say \"open\" and the site, or \"search for\" something."));
    }
    let before = value(&e).unwrap_or_default();
    hands_off(token)?;
    let mut done = 0;
    let units: Vec<char> = text.chars().filter(|c| *c == '\n' || *c == '\t' || !c.is_control()).collect();
    for piece in units.chunks(20) {
        token.check()?;
        if desktop::front() != window.handle {
            return Err(no(format!("Another window came forward, so I stopped after {done} of {} letters.", units.len()), "Go back to the field and ask me to type the rest."));
        }
        let mut keys = vec![];
        for c in piece {
            match c {
                '\n' => keys.extend([key(VK_RETURN, false), key(VK_RETURN, true)]),
                // A tab would jump to the next field.
                '\t' => keys.extend((0..4).flat_map(|_| [letter(32, false), letter(32, true)])),
                c => keys.extend(c.encode_utf16(&mut [0; 2]).iter().flat_map(|u| [letter(*u, false), letter(*u, true)])),
            }
        }
        if unsafe { SendInput(&keys, size_of::<INPUT>() as i32) } as usize != keys.len() {
            return Err(no(format!("Windows blocked the typing after {done} letters."), "The program may be running as administrator. Type it yourself."));
        }
        done += piece.len();
        sleep(Duration::from_millis(15));
    }
    let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let (wanted, had) = (flat(text), flat(&before));
    let read = desktop::wait_for(token, Duration::from_secs(2), || value(&e).map(|v| flat(&v)).filter(|v| v.contains(&wanted) && (*v != had || wanted.is_empty())))?.is_some();
    Ok((if field.trim().is_empty() { "the field".into() } else { field }, read))
}

/// True for something that takes text. A web page as a whole has the keyboard too, but letters there are shortcuts.
fn writable(e: &IUIAutomationElement) -> bool {
    unsafe {
        let locked = e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).ok().and_then(|v| v.CurrentIsReadOnly().ok()).map(|r| r.as_bool());
        match e.CurrentControlType().unwrap_or_default() {
            t if t == UIA_EditControlTypeId || t == UIA_ComboBoxControlTypeId || t == UIA_DocumentControlTypeId => locked != Some(true),
            _ => locked == Some(false),
        }
    }
}

/// A short description of a window, to see whether a press changed anything.
pub fn look(window: &Window) -> (String, usize, Vec<String>) {
    let controls = screen::controls(window).unwrap_or_default();
    let title = desktop::active().map_or(String::new(), |w| format!("{} {}", w.handle, w.title));
    (title, controls.len(), controls.into_iter().map(|c| c.name).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::RECT;

    fn item(name: &str, kind: &'static str) -> Item {
        Item { name: name.into(), kind, rect: RECT::default() }
    }
    fn window(program: &str, class: &str) -> Window {
        Window { handle: 0, title: "x".into(), pid: 0, program: program.into(), app_id: String::new(), class: class.into(), minimized: false }
    }

    #[test]
    fn knows_what_needs_a_yes() {
        for label in ["Send", "Send now", "Place order", "Buy it now", "Delete account", "Sign in", "Log out", "Don't save", "Pay $5", "Post", "Allow", "Install", "Confirm and pay", "", "...", "Unsubscribe", "Turn off"] {
            assert!(weighty(label, &[]), "{label}");
        }
        for label in ["Settings", "Search", "Bold", "Next page", "Zoom in", "File", "Show details", "Ascending", "OK", "Yes"] {
            assert!(!weighty(label, &[item("Zoom level", "text")]), "{label}");
        }
        let question = [item("Do you want to delete 12 files?", "text"), item("OK", "button")];
        assert!(weighty("OK", &question) && weighty("Yes", &question) && !weighty("Zoom", &question));
    }

    #[test]
    fn stays_out_of_terminals_and_system_tools() {
        for (program, class) in [
            (r"C:\Program Files\WindowsApps\x\WindowsTerminal.exe", "CASCADIA_HOSTING_WINDOW_CLASS"), (r"C:\Windows\System32\cmd.exe", "ConsoleWindowClass"), (r"C:\x\unknown.exe", "ConsoleWindowClass"),
            (r"C:\Windows\explorer.exe", "#32770"), (r"C:\Windows\regedit.exe", "RegEdit_RegEdit"), (r"C:\Windows\System32\Taskmgr.exe", "x"), (r"C:\x\SearchHost.exe", "x"), ("", "x"),
        ] {
            assert!(off_limits(&window(program, class)).is_some(), "{program}");
        }
        for (program, class) in [(r"C:\x\chrome.exe", "Chrome_WidgetWin_1"), (r"C:\Windows\explorer.exe", "CabinetWClass"), (r"C:\x\WINWORD.EXE", "OpusApp")] {
            assert!(off_limits(&window(program, class)).is_none(), "{program}");
        }
    }

    #[test]
    fn only_listed_keys_can_be_pressed() {
        assert!(knows_key("enter") && knows_key("new tab"));
        for bad in ["win+r", "ctrl+alt+delete", "alt+f4", "delete", "windows", "paste"] {
            assert!(!knows_key(bad), "{bad}");
        }
    }
}
