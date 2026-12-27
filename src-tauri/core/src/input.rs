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

/// How much a press can do.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Harm {
    None,
    /// Speaks or decides in the owner's name. Done when they said so in these words, and asked about when it is an AI's idea.
    Theirs,
    /// Takes away files or money. Always asked about.
    Lasting,
}
/// Labels that delete, overwrite or spend.
const LASTING: &[&str] = &["delete", "remove", "erase", "trash", "wipe", "format", "uninstall", "overwrite", "discard", "buy", "purchase", "pay", "order", "checkout", "donate", "transfer", "withdraw", "deposit", "trade", "sell", "bid"];
const LASTING_PAIRS: &[(&str, &str)] = &[("check", "out"), ("clear", "history"), ("clear", "data"), ("empty", "recycle"), ("factory", "reset"), ("don", "t")];
/// Labels that send, publish, agree, or change who has access.
const THEIRS: &[&str] = &[
    "send", "submit", "book", "reserve", "replace", "reset", "install", "post", "publish", "share", "reply", "tweet", "comment", "upload", "deploy", "merge", "push", "commit", "release",
    "allow", "accept", "agree", "approve", "authorize", "grant", "confirm", "deactivate", "subscribe", "unsubscribe", "follow", "unfollow", "block", "report", "invite", "join", "leave",
    "signin", "signup", "login", "logout", "register", "restart", "reboot", "shutdown", "revoke", "call", "dial",
];
/// Words of two that mean the same. Compared as neighbours.
const THEIRS_PAIRS: &[(&str, &str)] = &[("sign", "in"), ("sign", "out"), ("sign", "up"), ("log", "in"), ("log", "out"), ("log", "on"), ("log", "off"), ("shut", "down"), ("add", "account"), ("run", "anyway"), ("continue", "anyway")];
/// Answers that mean nothing without their question.
const ANSWERS: &[&str] = &["yes", "ok", "okay", "continue", "next", "finish", "proceed", "apply", "done"];

fn words(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

fn harm_in(text: &str) -> Harm {
    let w = words(text);
    let has = |single: &[&str], pairs: &[(&str, &str)]| w.iter().any(|x| single.contains(&x.as_str())) || w.windows(2).any(|p| pairs.contains(&(p[0].as_str(), p[1].as_str())));
    if has(LASTING, LASTING_PAIRS) { Harm::Lasting } else if has(THEIRS, THEIRS_PAIRS) { Harm::Theirs } else { Harm::None }
}

/// What pressing something can do, by its name. "OK" is judged by the question it answers.
pub fn harm(label: &str, around: &[Item]) -> Harm {
    let answers = words(label).iter().any(|x| ANSWERS.contains(&x.as_str()));
    let question = around.iter().filter(|i| answers && i.kind != "link").map(|i| harm_in(&i.name)).max();
    harm_in(label).max(question.unwrap_or(Harm::None))
}

/// Why nothing may be written into a field, by its name: address bars and terminals start things.
pub fn untouchable(field: &str, window: &Window) -> Option<&'static str> {
    let lower = field.to_lowercase();
    if lower.contains("address") && (lower.contains("bar") || window.class == "CabinetWClass") {
        Some("I don't type into an address bar, because that can start things.")
    } else if ["terminal", "xterm", "powershell", "command prompt", "debug console"].iter().any(|w| lower.contains(w)) {
        Some("That is a terminal, and I never type there.")
    } else {
        None
    }
}

/// Whether the owner said the telling words of a label: "click send" means "Send message" too.
pub fn told(label: &str, request: &str) -> bool {
    let (said, label) = (words(request), words(label));
    let telling: Vec<&String> = label.iter().filter(|w| THEIRS.contains(&w.as_str()) || ANSWERS.contains(&w.as_str())).collect();
    let all = if telling.is_empty() { label.iter().collect() } else { telling };
    !all.is_empty() && all.iter().all(|w| said.contains(w))
}

/// Pressing Enter sends the message or pays where there is a button for that.
pub fn enter_presses(controls: &[Item]) -> Option<&Item> {
    controls.iter().find(|c| c.kind == "button" && words(&c.name).first().is_some_and(|w| ["send", "pay", "buy", "purchase"].contains(&w.as_str())))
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

/// Only one part of JARVIS works the mouse, the keyboard or a control at a time.
static BUSY: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// JARVIS's turn at a window. Everything he sends to other programs goes through it, so a stop, a new instruction, the
/// owner's own hands or another window in front end it before the next key or click.
pub struct Turn<'a> {
    window: isize,
    front: bool,
    /// The owner's own window, when this turn took its place in front. They get it back at the end.
    theirs: Option<Window>,
    token: &'a Token,
    used: u64,
    watch: crate::human::Watch,
    /// Keeps the owner's window in front while something is changed behind it.
    keep: Option<Keep>,
    _mine: std::sync::MutexGuard<'static, ()>,
}

/// Some programs come forward when one of their controls is changed, although nobody asked them to. This gives the owner
/// their window back within milliseconds, for as long as it lives, unless they went there themselves.
struct Keep(std::sync::Arc<std::sync::atomic::AtomicBool>, Option<std::thread::JoinHandle<()>>);

impl Keep {
    fn front(theirs: Window, his: isize) -> Keep {
        use std::sync::atomic::Ordering::SeqCst;
        /// A program may come forward a moment after its control answered.
        const AFTER: Duration = Duration::from_millis(250);
        let over = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let ends = over.clone();
        Keep(over, Some(std::thread::spawn(move || {
            let mut left: Option<std::time::Instant> = None;
            while left.is_none_or(|at| at.elapsed() < AFTER) {
                if ends.load(SeqCst) {
                    left.get_or_insert_with(std::time::Instant::now);
                }
                // A click, Alt+Tab or the Windows key is how people change windows.
                if [VK_LBUTTON, VK_MENU, VK_LWIN, VK_RWIN].iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } != 0) {
                    return;
                }
                if desktop::front() == his {
                    desktop::focus(&theirs);
                }
                sleep(Duration::from_millis(4));
            }
        })))
    }
}

impl Drop for Keep {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(guard) = self.1.take() { let _ = guard.join(); }
    }
}

/// Whether he is waiting for the owner to pause, because the next step needs their mouse or keyboard.
static WAITS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn waits() -> bool {
    WAITS.load(std::sync::atomic::Ordering::Relaxed)
}

struct Waiting;
impl Drop for Waiting {
    fn drop(&mut self) {
        WAITS.store(false, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Where the owner works, when that is another window than his.
fn elsewhere(window: isize) -> Option<Window> {
    desktop::active().filter(|w| w.handle != window && w.handle == desktop::front())
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        // Only if his window is still in front: whatever came forward since then was wanted.
        if let Some(theirs) = self.theirs.take().filter(|_| desktop::front() == self.window) {
            desktop::focus(&theirs);
        }
    }
}

impl<'a> Turn<'a> {
    /// Waits for whoever works there now, and until the owner has let go of the mouse and keyboard. `front` also brings the
    /// window forward, which only keys and clicks need. Refuses windows that are off limits.
    pub fn take(window: &Window, front: bool, token: &'a Token) -> Result<Turn<'a>, Fail> {
        /// How long the owner's hands must be still.
        const STILL: Duration = Duration::from_millis(260);
        const PATIENCE: Duration = Duration::from_secs(20);
        /// The same when his window isn't the one they are using: coming forward would interrupt them, so they have to be
        /// really away from the keyboard, not just reading.
        const AWAY: Duration = Duration::from_secs(7);
        const LONG_PATIENCE: Duration = Duration::from_secs(5 * 60);
        if let Some(why) = off_limits(window) {
            return Err(no(format!("I can't work in {}. {why}", screen::program_name(window)), "Do that part yourself."));
        }
        let mine = loop {
            token.hold()?;
            token.check()?;
            match BUSY.try_lock() {
                Ok(guard) => break guard,
                Err(std::sync::TryLockError::Poisoned(e)) => break e.into_inner(),
                Err(std::sync::TryLockError::WouldBlock) => sleep(Duration::from_millis(10)),
            }
        };
        let began = std::time::Instant::now();
        while desktop::frozen(window.handle) {
            token.check()?;
            if began.elapsed() > Duration::from_secs(8) {
                return Err(no(format!("{} isn't responding right now.", screen::program_name(window)), "Wait until it answers again, then ask me once more."));
            }
            sleep(Duration::from_millis(100));
        }
        let watch = crate::human::Watch::start();
        let mut turn = Turn { window: window.handle, front: false, theirs: None, keep: None, token, used: crate::human::used(), watch, _mine: mine };
        let (began, _waiting) = (std::time::Instant::now(), Waiting);
        loop {
            // A control in a window they aren't using can be changed directly while they work on.
            let away = elsewhere(window.handle).is_some();
            if (away && !front) || owner_active().is_none_or(|idle| idle >= if away { AWAY } else { STILL }) {
                break;
            }
            token.check()?;
            WAITS.store(away, std::sync::atomic::Ordering::Relaxed);
            if began.elapsed() > if away { LONG_PATIENCE } else { PATIENCE } {
                return Err(Fail::Taken(if away { format!("{} needs the mouse or keyboard for this step, and you are using them.", screen::program_name(window)) } else { "You are using the mouse and keyboard, so I haven't started.".into() }));
            }
            // Their time doesn't count against his. Added in small parts, so that waiting never ends the task.
            token.spare(Duration::from_millis(20));
            sleep(Duration::from_millis(20));
        }
        crate::human::settle();
        turn.used = crate::human::used();
        if front {
            turn.come(window)?;
        } else if let Some(theirs) = elsewhere(window.handle) {
            turn.keep = Some(Keep::front(theirs, window.handle));
        }
        Ok(turn)
    }

    fn come(&mut self, window: &Window) -> Result<(), Fail> {
        self.keep = None;
        if desktop::front() != window.handle {
            self.theirs = elsewhere(window.handle);
            if !desktop::focus(window) {
                return Err(no("I couldn't bring that window to the front.", "Click on it, then ask again."));
            }
        }
        self.front = true;
        Ok(())
    }

    /// Brings the window forward after all, for the rare control that only takes a real click.
    fn bring(&mut self, window: &Window) -> Result<(), Fail> {
        self.go()?;
        if elsewhere(window.handle).is_some() && owner_active().is_some_and(|idle| idle < Duration::from_secs(2)) {
            return Err(Fail::Taken(format!("This step in {} needs the mouse, and you are using it.", screen::program_name(window))));
        }
        self.come(window)
    }

    /// Whether he may go on. Asked right before everything that is sent.
    pub fn go(&self) -> Result<(), Fail> {
        self.token.hold()?;
        self.token.check()?;
        if desktop::in_the_way(self.window).is_some() {
            return Err(Fail::Taken("A dialog opened in front of it, so I stopped.".into()));
        }
        // What they do in another window is no business of a change that needs neither mouse nor keyboard.
        let here = self.front || elsewhere(self.window).is_none();
        let theirs = if here && self.watch.works() { crate::human::used() != self.used } else { false };
        if theirs {
            return Err(Fail::Taken("You took over, so I let go.".into()));
        }
        // While windows change places there is none in front for a moment. Nothing is sent until it is clear which one is.
        let began = std::time::Instant::now();
        while self.front && desktop::front() == 0 && began.elapsed() < Duration::from_millis(400) {
            sleep(Duration::from_millis(5));
        }
        if self.front && desktop::front() != self.window {
            return Err(Fail::Taken("Another window came forward, so I stopped.".into()));
        }
        Ok(())
    }

    /// Sends keys or mouse events, all of them or none.
    fn emit(&self, inputs: &[INPUT]) -> Result<bool, Fail> {
        self.go()?;
        self.token.touch()?;
        Ok(emit(inputs))
    }

    /// Writes down that a control is about to be changed directly.
    pub fn touch(&self) -> Result<(), Fail> {
        self.go()?;
        self.token.touch()
    }

    /// Puts text where the cursor is, instead of what is selected or written there when `over`.
    pub fn write(&self, text: &str, over: bool) -> Result<(), Fail> {
        hands_off(self.token)?;
        let mut keys = if over { vec![key(VK_CONTROL, false), key(VK_A, false), key(VK_A, true), key(VK_CONTROL, true)] } else { vec![] };
        keys.extend(text.encode_utf16().flat_map(|u| [letter(u, false), letter(u, true)]));
        if self.emit(&keys)? { Ok(()) } else { Err(no("Windows blocked the typing.", "The program may be running as administrator. Type it yourself.")) }
    }

    pub fn enter(&self) -> Result<(), Fail> {
        self.emit(&[key(VK_RETURN, false), key(VK_RETURN, true)]).map(|_| ())
    }

    pub fn tab(&self) -> Result<(), Fail> {
        self.emit(&[key(VK_TAB, false), key(VK_TAB, true)]).map(|_| ())
    }

    /// A click at a point, after looking that nothing covers it. The pointer goes back where it was.
    pub fn click(&self, at: POINT) -> Result<(), Fail> {
        if unsafe { GetAncestor(WindowFromPoint(at), GA_ROOT) } != HWND(self.window as *mut _) {
            return Err(no("Something else is covering it.", "Move that out of the way and ask again."));
        }
        self.go()?;
        let mut before = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut before);
            SetCursorPos(at.x, at.y).map_err(oops)?;
        }
        let sent = self.emit(&[wheel(MOUSEEVENTF_LEFTDOWN, 0), wheel(MOUSEEVENTF_LEFTUP, 0)]);
        sleep(Duration::from_millis(60));
        unsafe {
            let _ = SetCursorPos(before.x, before.y);
        }
        if sent? { Ok(()) } else { Err(no("Windows blocked the click.", "The program may be running as administrator. Click it yourself.")) }
    }
}

/// The pressable things that fit a description, in the order they are numbered on screen.
pub fn find(what: &str, controls: &[Item]) -> Vec<Item> {
    let usable: Vec<Item> = controls.iter().filter(|c| !matches!(c.kind, "text" | "image")).cloned().collect();
    screen::find(what, &usable, &[])
}

/// What came of a press.
pub struct Pressed {
    pub said: String,
    /// Whether the control itself reports that it is now as it should be.
    pub known: bool,
}

/// Presses one control. `on` asks for a state instead: ticked or not.
pub fn press(window: &Window, item: &Item, on: Option<bool>, token: &Token) -> Result<Pressed, Fail> {
    let known = |said: String| Ok(Pressed { said, known: true });
    let _pixels = Pixels::real();
    let _com = Com::start(COINIT_MULTITHREADED);
    // Controls are pressed directly, so the owner's own window can stay in front.
    let mut turn = Turn::take(window, false, token)?;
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
            turn.touch()?;
            pick.Select().map_err(oops)?;
            return known(format!("I selected {}.", item.name));
        }
        if let Ok(tick) = e.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) {
            let now = || tick.CurrentToggleState().map(|s| s == ToggleState_On);
            if on.is_some() && now().ok() == on {
                return known(format!("{} was already {}.", item.name, if on == Some(true) { "on" } else { "off" }));
            }
            turn.touch()?;
            tick.Toggle().or_else(late).map_err(oops)?;
            // Some programs take a moment. Pressing again would only undo it.
            let is = match on {
                Some(want) => desktop::wait_for(token, Duration::from_millis(1500), || (now().ok() == Some(want)).then_some(want))?.map_or_else(|| now().map_err(oops), Ok)?,
                None => { sleep(Duration::from_millis(150)); now().map_err(oops)? }
            };
            return match on {
                Some(want) if want != is => Err(no(format!("{} did not change.", item.name), "Try it yourself.")),
                _ => known(format!("{} is {} now.", item.name, if is { "on" } else { "off" })),
            };
        }
        if on.is_some() {
            return Err(no(format!("{} isn't something that can be on or off.", item.name), "Say \"click\" instead."));
        }
        if matches!(item.kind, "field" | "number" | "slider") {
            turn.touch()?;
            e.SetFocus().map_err(oops)?;
            return known(format!("{} is ready for typing.", item.name));
        }
        // In a list of Windows' own, invoking an entry is a double click, which opens it. A click selects it.
        let choice = matches!(item.kind, "item" | "option" | "tab").then(|| e.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId).ok()).flatten();
        let web = e.CurrentFrameworkId().is_ok_and(|f| f == "Chrome");
        if let (Ok(p), true) = (e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId), choice.is_none() || web) {
            turn.touch()?;
            if turn.keep.is_none() || !tell_clicked(&e) {
                p.Invoke().or_else(late).map_err(oops)?;
            }
            if let Some(p) = choice {
                if desktop::wait_for(token, Duration::from_millis(800), || p.CurrentIsSelected().is_ok_and(|s| s.as_bool()).then_some(()))?.is_some() {
                    return known(format!("{} is selected.", item.name));
                }
            }
        } else if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId) {
            turn.touch()?;
            // Choosing through the accessibility service would bring the program forward.
            if turn.keep.is_none() || !choose_quietly(&p, &item.name) {
                p.Select().or_else(late).map_err(oops)?;
            }
            let heard = tell_chosen(&p);
            if desktop::wait_for(token, Duration::from_millis(1500), || p.CurrentIsSelected().is_ok_and(|s| s.as_bool()).then_some(()))?.is_some() && heard {
                return known(format!("{} is selected.", item.name));
            }
        } else if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId) {
            let open = p.CurrentExpandCollapseState().is_ok_and(|s| s == ExpandCollapseState_Expanded);
            turn.touch()?;
            if open { p.Collapse() } else { p.Expand() }.or_else(late).map_err(oops)?;
            let is = || p.CurrentExpandCollapseState().is_ok_and(|s| (s == ExpandCollapseState_Expanded) != open);
            if desktop::wait_for(token, Duration::from_millis(1500), || is().then_some(()))?.is_some() {
                return known(format!("{} is {} now.", item.name, if open { "closed" } else { "open" }));
            }
        } else {
            turn.bring(window)?;
            let r = e.CurrentBoundingRectangle().map_err(oops)?;
            turn.click(POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 })?;
        }
    }
    Ok(Pressed { said: format!("I pressed {}.", item.name), known: false })
}

/// Tells a program that one of Windows' own buttons was clicked, in the words the button itself uses. Pressing it through
/// the accessibility service would bring the program forward. False when it isn't such a button.
fn tell_clicked(e: &IUIAutomationElement) -> bool {
    use windows::Win32::{Foundation::{LPARAM, WPARAM}, UI::WindowsAndMessaging::{GetDlgCtrlID, GetParent, PostMessageW, WM_COMMAND}};
    unsafe {
        let class = e.CurrentClassName().unwrap_or_default().to_string().to_lowercase();
        let Some(button) = e.CurrentNativeWindowHandle().ok().filter(|h| !h.is_invalid()).filter(|_| class == "button" || class.contains(".button.")) else { return false };
        let Ok(parent) = GetParent(button) else { return false };
        // BN_CLICKED is 0, so the upper half stays empty.
        PostMessageW(Some(parent), WM_COMMAND, WPARAM(GetDlgCtrlID(button) as u16 as usize), LPARAM(button.0 as isize)).is_ok()
    }
}

/// Chooses an entry of one of Windows' own lists by its words. False when that can't be done for certain.
fn choose_quietly(p: &IUIAutomationSelectionItemPattern, name: &str) -> bool {
    use windows::Win32::{Foundation::{LPARAM, WPARAM}, UI::WindowsAndMessaging::{SendMessageTimeoutW, LB_FINDSTRINGEXACT, LB_SETCURSEL, SMTO_ABORTIFHUNG}};
    unsafe {
        let Ok(list) = p.CurrentSelectionContainer() else { return false };
        let class = list.CurrentClassName().unwrap_or_default().to_string().to_lowercase();
        let Some(h) = list.CurrentNativeWindowHandle().ok().filter(|h| !h.is_invalid() && (class == "listbox" || class.contains(".listbox."))) else { return false };
        let words: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let send = |message: u32, w: usize, l: isize| { let mut answer = 0usize; (SendMessageTimeoutW(h, message, WPARAM(w), LPARAM(l), SMTO_ABORTIFHUNG, 1500, Some(&mut answer)).0 != 0).then_some(answer as isize as i32) };
        let find = |after: i32| send(LB_FINDSTRINGEXACT, after as isize as usize, words.as_ptr() as isize).filter(|i| *i >= 0);
        let Some(at) = find(-1) else { return false };
        // The search goes round, so with a single such entry it comes back to the same one.
        find(at) == Some(at) && send(LB_SETCURSEL, at as usize, 0) == Some(at)
    }
}

/// Windows' own lists show a new choice without telling their program, which then goes on with the old one. This tells it.
/// False when it can't be told, so nobody may say that it was chosen.
fn tell_chosen(p: &IUIAutomationSelectionItemPattern) -> bool {
    use windows::Win32::{Foundation::{LPARAM, WPARAM}, UI::WindowsAndMessaging::{GetDlgCtrlID, GetParent, SendMessageTimeoutW, SMTO_ABORTIFHUNG, WM_COMMAND}};
    unsafe {
        let Ok(list) = p.CurrentSelectionContainer() else { return true };
        let class = list.CurrentClassName().unwrap_or_default().to_string().to_lowercase();
        let Some(h) = list.CurrentNativeWindowHandle().ok().filter(|h| !h.is_invalid()) else { return true };
        if class.contains("systabcontrol32") {
            return false;
        }
        // Newer lists do it themselves.
        if !(class == "listbox" || class.contains(".listbox.")) {
            return true;
        }
        let Ok(parent) = GetParent(h) else { return false };
        const LBN_SELCHANGE: usize = 1;
        let mut answer = 0usize;
        SendMessageTimeoutW(parent, WM_COMMAND, WPARAM(LBN_SELCHANGE << 16 | GetDlgCtrlID(h) as u16 as usize), LPARAM(h.0 as isize), SMTO_ABORTIFHUNG, 1500, Some(&mut answer)).0 != 0
    }
}

/// A button that opens a dialog often answers only once the dialog closes. It was pressed all the same.
fn late(e: windows::core::Error) -> windows::core::Result<()> {
    const UIA_E_TIMEOUT: i32 = 0x8013_1505_u32 as i32;
    if e.code().0 == UIA_E_TIMEOUT { Ok(()) } else { Err(e) }
}

/// What to do with the mouse.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum How {
    Move,
    Click,
    Double,
    Right,
    Drag,
    /// Down and across, in steps of the wheel.
    Scroll(i32, i32),
}

impl How {
    pub fn read(name: &str) -> Option<How> {
        Some(match name.trim().to_lowercase().replace(['-', '_'], " ").as_str() {
            "move" | "hover" => How::Move,
            "click" | "left click" | "press" => How::Click,
            "double click" | "double" => How::Double,
            "right click" | "right" => How::Right,
            "drag" => How::Drag,
            "scroll down" | "scroll" => How::Scroll(1, 0),
            "scroll up" => How::Scroll(-1, 0),
            "scroll right" => How::Scroll(0, 1),
            "scroll left" => How::Scroll(0, -1),
            _ => return None,
        })
    }
}

fn wheel(flags: MOUSE_EVENT_FLAGS, data: i32) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: flags, mouseData: data as u32, dwExtraInfo: crate::human::OURS, ..Default::default() } } }
}

/// How fast the pointer travels, in percent. Set from the owner's settings.
pub static SPEED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(100);

/// When JARVIS last pressed or moved something, on Windows' own clock.
static LAST_OURS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn emit(inputs: &[INPUT]) -> bool {
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) } as usize == inputs.len();
    LAST_OURS.store(unsafe { windows::Win32::System::SystemInformation::GetTickCount() }, std::sync::atomic::Ordering::SeqCst);
    sent
}

/// How long ago the owner used the mouse or keyboard, when that was after JARVIS did.
pub fn owner_active() -> Option<Duration> {
    // Their hands are only here when this is the desktop they see.
    static SEEN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*SEEN.get_or_init(desktop::is_seen) {
        return None;
    }
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe {
        GetLastInputInfo(&mut last).as_bool().then_some(())?;
        let ours = LAST_OURS.load(std::sync::atomic::Ordering::SeqCst);
        // The clock starts again after 49 days, so differences wrap.
        let after = last.dwTime.wrapping_sub(ours) as i32;
        (ours == 0 || after > 120).then(|| Duration::from_millis(u64::from(windows::Win32::System::SystemInformation::GetTickCount().wrapping_sub(last.dwTime))))
    }
}

/// The mouse at a point, in real pixels. The pointer goes back afterwards, except after moving or dragging it.
pub fn mouse(window: &Window, at: POINT, how: &How, to: Option<POINT>, steps: i32, token: &Token) -> Result<(), Fail> {
    let _pixels = Pixels::real();
    let turn = Turn::take(window, true, token)?;
    let clear = |p: POINT| unsafe { GetAncestor(WindowFromPoint(p), GA_ROOT) } == HWND(window.handle as *mut _);
    if ![Some(at), to].into_iter().flatten().all(clear) {
        return Err(no("Something else is covering it.", "Move that out of the way and ask again."));
    }
    hands_off(token)?;
    let mut before = POINT::default();
    let glide = |from: POINT, to: POINT, parts: i32| -> Result<(), Fail> {
        // In steps, because programs only notice a drag that passes through the places in between.
        let parts = (parts * 100 / SPEED.load(std::sync::atomic::Ordering::Relaxed).max(25) as i32).max(2);
        for i in 1..=parts {
            turn.go()?;
            let part = |a: i32, b: i32| a + (b - a) * i / parts;
            unsafe { SetCursorPos(part(from.x, to.x), part(from.y, to.y)) }.map_err(oops)?;
            // Only looking around so far, which changes nothing.
            emit(&[wheel(MOUSEEVENTF_MOVE, 0)]);
            sleep(Duration::from_millis(12));
        }
        Ok(())
    };
    unsafe {
        let _ = GetCursorPos(&mut before);
    }
    glide(before, at, 8)?;
    let (down, up) = (wheel(MOUSEEVENTF_LEFTDOWN, 0), wheel(MOUSEEVENTF_LEFTUP, 0));
    let sent = match how {
        How::Move => true,
        How::Click => turn.emit(&[down, up])?,
        How::Double => turn.emit(&[down, up, down, up])?,
        How::Right => turn.emit(&[wheel(MOUSEEVENTF_RIGHTDOWN, 0), wheel(MOUSEEVENTF_RIGHTUP, 0)])?,
        How::Drag => {
            let to = to.ok_or_else(|| no("I don't know where to drag it.", "Say where it should go."))?;
            let took = turn.emit(&[down])?;
            sleep(Duration::from_millis(90));
            // Whatever happens on the way, the button must not stay down.
            let went = glide(at, to, 24);
            sleep(Duration::from_millis(120));
            let left = emit(&[up]);
            went?;
            took && left
        }
        How::Scroll(y, x) => {
            let mut all = true;
            for _ in 0..steps {
                all &= if *y != 0 { turn.emit(&[wheel(MOUSEEVENTF_WHEEL, -y * 120)])? } else { turn.emit(&[wheel(MOUSEEVENTF_HWHEEL, x * 120)])? };
                sleep(Duration::from_millis(28));
            }
            all
        }
    };
    if !matches!(how, How::Move | How::Drag) {
        sleep(Duration::from_millis(70));
        let _ = unsafe { SetCursorPos(before.x, before.y) };
        LAST_OURS.store(unsafe { windows::Win32::System::SystemInformation::GetTickCount() }, std::sync::atomic::Ordering::SeqCst);
    }
    if sent { Ok(()) } else { Err(no("Windows blocked the mouse.", "The program may be running as administrator. Do that step yourself.")) }
}

/// Whether a hand in the air is holding the mouse button down.
static HAND_DOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The mouse, worked by the owner's own hand in front of the camera. Not for an AI: only the hand window calls this.
pub fn by_hand(at: POINT, act: &str) -> Result<(), String> {
    use std::sync::atomic::Ordering::SeqCst;
    let _pixels = Pixels::real();
    unsafe { SetCursorPos(at.x, at.y) }.map_err(|e| format!("Windows would not move the pointer: {}", e.message()))?;
    let done = match act {
        "move" => true,
        // Programs only notice a drag when movement is reported too.
        "drag" => emit(&[wheel(MOUSEEVENTF_MOVE, 0)]),
        "down" => HAND_DOWN.swap(true, SeqCst) || emit(&[wheel(MOUSEEVENTF_LEFTDOWN, 0)]),
        "up" => !HAND_DOWN.swap(false, SeqCst) || emit(&[wheel(MOUSEEVENTF_LEFTUP, 0)]),
        "scroll up" => emit(&[wheel(MOUSEEVENTF_WHEEL, 120)]),
        "scroll down" => emit(&[wheel(MOUSEEVENTF_WHEEL, -120)]),
        _ => return Err("A hand can't do that.".into()),
    };
    if done { Ok(()) } else { Err("Windows blocked the hand. The program in front may be running as administrator.".into()) }
}

/// Lets go of the button if a hand still held it, such as when the camera is switched off in the middle of a drag.
pub fn hand_gone() {
    if HAND_DOWN.swap(false, std::sync::atomic::Ordering::SeqCst) {
        emit(&[wheel(MOUSEEVENTF_LEFTUP, 0)]);
    }
}

/// Opens the clipboard. Another program may hold it for a moment, as Windows' clipboard history does after every copy.
fn open_clipboard() -> bool {
    (0..20).any(|n| {
        if n > 0 { sleep(Duration::from_millis(25)); }
        unsafe { windows::Win32::System::DataExchange::OpenClipboard(None) }.is_ok()
    })
}

/// The text on the clipboard. Only read when the owner asks to paste, and to put it back after a paste of our own.
pub fn clipboard() -> Option<String> {
    use windows::Win32::System::{DataExchange::{CloseClipboard, GetClipboardData}, Memory::{GlobalLock, GlobalSize, GlobalUnlock}};
    const UNICODE_TEXT: u32 = 13;
    unsafe {
        if !open_clipboard() {
            return None;
        }
        let words = GetClipboardData(UNICODE_TEXT).ok().and_then(|h| {
            let memory = windows::Win32::Foundation::HGLOBAL(h.0);
            let from = GlobalLock(memory).cast::<u16>();
            if from.is_null() {
                return None;
            }
            let all = std::slice::from_raw_parts(from, GlobalSize(memory) / 2);
            let text = String::from_utf16_lossy(&all[..all.iter().position(|c| *c == 0).unwrap_or(all.len())]);
            let _ = GlobalUnlock(memory);
            Some(text)
        });
        let _ = CloseClipboard();
        words.filter(|w| !w.trim().is_empty())
    }
}

/// Puts text on the clipboard.
fn set_clipboard(text: &str) -> bool {
    use windows::Win32::{Foundation::HANDLE, System::{DataExchange::{CloseClipboard, EmptyClipboard, SetClipboardData}, Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE}}};
    let wide: Vec<u16> = text.replace("\r\n", "\n").replace('\n', "\r\n").encode_utf16().chain([0]).collect();
    unsafe {
        let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) else { return false };
        let to = GlobalLock(memory).cast::<u16>();
        if to.is_null() {
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), to, wide.len());
        let _ = GlobalUnlock(memory);
        if !open_clipboard() {
            return false;
        }
        // From here on the memory belongs to Windows.
        let done = EmptyClipboard().is_ok() && SetClipboardData(13, Some(HANDLE(memory.0))).is_ok();
        let _ = CloseClipboard();
        done
    }
}

/// Selects words that a program shows, and returns what is selected afterwards.
pub fn select_text(window: &Window, words: &str, token: &Token) -> Result<String, Fail> {
    let _pixels = Pixels::real();
    let _com = Com::start(COINIT_MULTITHREADED);
    let turn = Turn::take(window, true, token)?;
    let missing = || no(format!("I can't find those words in {}, or it doesn't let me select them.", screen::program_name(window)), "Select them yourself, then ask me again.");
    unsafe {
        let automation = screen::automation().map_err(oops)?;
        let root = automation.ElementFromHandle(HWND(window.handle as *mut _)).map_err(oops)?;
        let kinds = [UIA_DocumentControlTypeId, UIA_EditControlTypeId].map(|k| automation.CreatePropertyCondition(UIA_ControlTypePropertyId, &k.0.into()));
        let [Ok(page), Ok(field)] = kinds else { return Err(missing()) };
        let either = automation.CreateOrCondition(&page, &field).map_err(oops)?;
        let places = root.FindAll(TreeScope_Descendants, &either).map_err(oops)?;
        for e in focused().into_iter().chain((0..places.Length().unwrap_or(0).min(40)).filter_map(|i| places.GetElement(i).ok())) {
            token.check()?;
            if e.CurrentIsPassword().is_ok_and(|p| p.as_bool()) || in_terminal(&e) {
                continue;
            }
            let Ok(text) = e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) else { continue };
            let Ok(range) = text.DocumentRange().and_then(|d| d.FindText(&words.into(), false, true)) else { continue };
            turn.touch()?;
            if range.Select().is_err() {
                continue;
            }
            let _ = range.ScrollIntoView(true);
            sleep(Duration::from_millis(80));
            let now = text.GetSelection().and_then(|s| s.GetElement(0)).and_then(|r| r.GetText(4000)).map(|t| t.to_string()).unwrap_or_default();
            if now.trim().eq_ignore_ascii_case(words.trim()) {
                return Ok(now);
            }
        }
    }
    Err(missing())
}

fn key(code: VIRTUAL_KEY, up: bool) -> INPUT {
    // Arrows, Home, Page Down and the like share numbers with the number pad and need this mark.
    let extended = matches!(code, VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END | VK_PRIOR | VK_NEXT | VK_DELETE);
    let mut flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: code, dwFlags: flags, dwExtraInfo: crate::human::OURS, ..Default::default() } } }
}

fn letter(unit: u16, up: bool) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wScan: unit, dwFlags: if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE }, dwExtraInfo: crate::human::OURS, ..Default::default() } } }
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
    ("copy", &[VK_CONTROL, VK_C], false), ("paste", &[VK_CONTROL, VK_V], false), ("undo", &[VK_CONTROL, VK_Z], false), ("redo", &[VK_CONTROL, VK_Y], false), ("select all", &[VK_CONTROL, VK_A], false), ("save", &[VK_CONTROL, VK_S], false), ("find", &[VK_CONTROL, VK_F], false),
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
    let turn = Turn::take(window, true, token)?;
    // Keys go to whatever has the keyboard, and in an editor that can be its terminal.
    if focused().is_some_and(|e| in_terminal(&e)) {
        return Err(no("The keyboard is in a terminal, and I never press keys there.", "Click somewhere else in the window first."));
    }
    if name == "paste" && focused().is_some_and(|e| unsafe { e.CurrentIsPassword() }.is_ok_and(|p| p.as_bool())) {
        return Err(no("That is a password field, and I never fill those in.", "Paste it yourself."));
    }
    hands_off(token)?;
    let all: Vec<INPUT> = keys.iter().map(|k| key(*k, false)).chain(keys.iter().rev().map(|k| key(*k, true))).collect();
    if turn.emit(&all)? { Ok(()) } else { Err(no("Windows blocked the key.", "The program may be running as administrator. Press it yourself.")) }
}

fn focused() -> Option<IUIAutomationElement> {
    unsafe { screen::automation().ok()?.GetFocusedElement().ok() }
}

/// True for a terminal inside another program, such as VS Code's.
pub(crate) fn in_terminal(e: &IUIAutomationElement) -> bool {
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

/// Puts text into a named field of a window behind the owner's, without the keyboard. None when that can't be done there,
/// so that it has to be typed.
fn quietly(window: &Window, text: &str, into: &str, token: &Token) -> Result<Option<(String, bool)>, Fail> {
    if text.contains('\n') {
        return Ok(None);
    }
    let all = screen::elements(window).map_err(oops)?;
    let fields: Vec<Item> = all.iter().map(|(i, _)| i).filter(|i| i.kind == "field").cloned().collect();
    let [field] = screen::find(into, &fields, &[]).try_into().unwrap_or_else(|_| [Item { name: String::new(), kind: "", rect: Default::default() }]);
    let Some((_, e)) = all.iter().find(|(i, _)| !field.name.is_empty() && i.name == field.name && i.rect == field.rect) else { return Ok(None) };
    if untouchable(&field.name, window).is_some() || in_terminal(e) || !writable(e) {
        return Ok(None);
    }
    let before = unsafe {
        if e.CurrentIsPassword().map_err(oops)?.as_bool() || !e.CurrentIsEnabled().map_err(oops)?.as_bool() {
            return Ok(None);
        }
        match value(e) { Some(v) => v, None => return Ok(None) }
    };
    let whole = format!("{before}{text}");
    let turn = Turn::take(window, false, token)?;
    if !crate::adjust::give(e, &whole, || turn.touch())? {
        return Ok(None);
    }
    let read = desktop::wait_for(token, Duration::from_secs(2), || value(e).filter(|v| *v == whole))?.is_some();
    Ok(Some((field.name, read)))
}

/// Types into a field: the named one, or the one with the keyboard. Returns the field's name and whether the text was
/// read back from it afterwards.
pub fn type_text(window: &Window, text: &str, into: Option<&str>, token: &Token) -> Result<(String, bool), Fail> {
    let _pixels = Pixels::real();
    let _com = Com::start(COINIT_MULTITHREADED);
    if let Some(done) = into.filter(|_| elsewhere(window.handle).is_some()).and_then(|into| quietly(window, text, into, token).transpose()) {
        return done;
    }
    let turn = Turn::take(window, true, token)?;
    let name = screen::program_name(window);
    if let Some(into) = into {
        let all = screen::elements(window).map_err(oops)?;
        let fields: Vec<Item> = all.iter().map(|(i, _)| i).filter(|i| matches!(i.kind, "field" | "list" | "number")).cloned().collect();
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
    let ready = desktop::wait_for(token, Duration::from_millis(900), || focused().filter(|e| writable(e)))?;
    if let (None, Some(into)) = (&ready, into) {
        // It wouldn't take the keyboard. Nothing is typed yet, so it can still be filled directly.
        drop(turn);
        return quietly(window, text, into, token)?.ok_or_else(|| no(format!("\"{into}\" in {name} doesn't take the keyboard."), "Click into it yourself, then ask again."));
    }
    let e = ready.ok_or_else(|| no(format!("No text field in {name} has the keyboard."), "Click into the field, or tell me its name: type hello into the search box."))?;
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
    if let Some(why) = untouchable(&field, window) {
        return Err(no(why, "Say \"open\" and the site, or \"search for\" something."));
    }
    let before = value(&e).unwrap_or_default();
    hands_off(token)?;
    // Editors add their own indentation to typed lines, so longer texts go in at once, and the clipboard is put back.
    if text.contains('\n') || text.chars().count() > 280 {
        let kept = clipboard();
        // Something that isn't text, such as a picture, or that couldn't be read, couldn't be put back either.
        let safe = kept.is_some() || unsafe { windows::Win32::System::DataExchange::CountClipboardFormats() } == 0;
        if safe && set_clipboard(text) {
            let sent = turn.emit(&[key(VK_CONTROL, false), key(VK_V, false), key(VK_V, true), key(VK_CONTROL, true)]);
            // The owner's clipboard comes back whatever happened.
            let sent = match sent { Ok(sent) => sent, Err(e) => { set_clipboard(kept.as_deref().unwrap_or("")); return Err(e); } };
            let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
            let (wanted, had) = (flat(text), flat(&before));
            let read = sent && desktop::wait_for(token, Duration::from_millis(1800), || value(&e).map(|v| flat(&v)).filter(|v| v.contains(&wanted) && *v != had))?.is_some();
            // Programs read the clipboard a moment after the key.
            sleep(Duration::from_millis(250));
            set_clipboard(kept.as_deref().unwrap_or(""));
            if !sent {
                return Err(no("Windows blocked the typing.", "The program may be running as administrator. Type it yourself."));
            }
            return Ok((if field.trim().is_empty() { "the field".into() } else { field }, read));
        }
    }
    // How many were sent, and how many the field has shown.
    let (mut done, mut shown) = (0, 0);
    let mut written = before.chars().count();
    // Reading a whole long document after every few letters would take longer than typing them.
    let watched = value(&e).is_some() && written < 4000;
    let units: Vec<char> = text.chars().filter(|c| *c == '\n' || *c == '\t' || !c.is_control()).collect();
    // In small pieces: Windows can't tie keys to a window, so a piece sent in the very moment another one comes forward
    // lands there.
    for piece in units.chunks(6) {
        turn.go().map_err(|e| match e {
            Fail::Taken(why) if watched && shown < done => Fail::Taken(format!("{why} {shown} of {} letters are typed. {} more may have gone to the other window, so look there.", units.len(), done - shown)),
            Fail::Taken(why) => Fail::Taken(format!("{why} {done} of {} letters are typed.", units.len())),
            other => other,
        })?;
        let mut keys = vec![];
        for c in piece {
            match c {
                '\n' => keys.extend([key(VK_RETURN, false), key(VK_RETURN, true)]),
                // A tab would jump to the next field.
                '\t' => keys.extend((0..4).flat_map(|_| [letter(32, false), letter(32, true)])),
                c => keys.extend(c.encode_utf16(&mut [0; 2]).iter().flat_map(|u| [letter(*u, false), letter(*u, true)])),
            }
        }
        if !turn.emit(&keys)? {
            return Err(no(format!("Windows blocked the typing after {done} letters."), "The program may be running as administrator. Type it yourself."));
        }
        done += piece.len();
        // At the pace of the program: letters that wait in its queue would still appear after a stop, and can come out double.
        if watched {
            let so_far = written;
            written = desktop::wait_for(token, Duration::from_millis(900), || value(&e).map(|v| v.chars().count()).filter(|n| *n >= so_far + piece.len()).or_else(|| (desktop::front() != window.handle).then_some(so_far)))?.unwrap_or(so_far);
            if written > so_far { shown = done; }
        } else {
            sleep(Duration::from_millis(15));
        }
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
        for label in ["Place order", "Buy it now", "Delete account", "Don't save", "Pay $5", "Confirm and pay", "Clear history"] {
            assert_eq!(harm(label, &[]), Harm::Lasting, "{label}");
        }
        for label in ["Send", "Send now", "Sign in", "Log out", "Post", "Allow", "Install", "Unsubscribe"] {
            assert_eq!(harm(label, &[]), Harm::Theirs, "{label}");
        }
        for label in ["Settings", "Search", "Bold", "Next page", "Zoom in", "File", "Show details", "Ascending", "OK", "Yes", "Clear", "Clear entry", "Five", "Equals", "Cancel", "Turn off", ""] {
            assert_eq!(harm(label, &[item("Zoom level", "text")]), Harm::None, "{label}");
        }
        assert!(told("Send message", "write hello to Sam and send it") && told("Post", "click post") && !told("Post", "open my blog") && !told("Send", "what does this page say"));
        assert_eq!(enter_presses(&[item("Share", "button"), item("Send now", "button")]).map(|i| i.name.as_str()), Some("Send now"));
        assert!(enter_presses(&[item("Share", "button"), item("Search", "button"), item("Send feedback", "link")]).is_none());
        let question = [item("Do you want to delete 12 files?", "text"), item("OK", "button")];
        assert_eq!([harm("OK", &question), harm("Yes", &question), harm("Zoom", &question)], [Harm::Lasting, Harm::Lasting, Harm::None]);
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
    fn nothing_is_written_where_it_could_start_something() {
        let browser = window(r"C:\x\chrome.exe", "Chrome_WidgetWin_1");
        for bad in ["Address and search bar", "Terminal input", "Terminal 1, powershell"] {
            assert!(untouchable(bad, &browser).is_some(), "{bad}");
        }
        assert!(untouchable("Address", &window(r"C:\Windows\explorer.exe", "CabinetWClass")).is_some());
        for fine in ["Contrast", "Street address", "Title 1", "Search"] {
            assert!(untouchable(fine, &browser).is_none(), "{fine}");
        }
    }

    #[test]
    fn only_listed_keys_can_be_pressed() {
        assert!(knows_key("enter") && knows_key("new tab"));
        for bad in ["win+r", "ctrl+alt+delete", "alt+f4", "delete", "windows"] {
            assert!(!knows_key(bad), "{bad}");
        }
    }
}
