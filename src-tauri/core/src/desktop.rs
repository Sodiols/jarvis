//! Installed apps and open windows. Apps come from Windows' own list (the Start menu's), so nothing is hardcoded and
//! typed text only ever chooses from that list: it never becomes a path or a command.
use crate::tools::{Fail, Token};
use std::{
    path::Path,
    sync::Mutex,
    thread::sleep,
    time::{Duration, Instant},
};
use windows::{
    core::{Interface, BOOL, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, RECT, WPARAM},
        Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS},
        Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_Link_TargetParsingPath},
        Storage::Packaging::Appx::GetApplicationUserModelId,
        System::{
            Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT, COINIT_APARTMENTTHREADED},
            Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION},
        },
        UI::{
            Input::KeyboardAndMouse::{IsWindowEnabled, SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEINPUT},
            Shell::{
                BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItem2, PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow},
                SHGetKnownFolderItem, ShellExecuteW, KF_FLAG_DEFAULT, SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
            },
            WindowsAndMessaging::{
                EnumWindows, GetClassNameW, GetForegroundWindow, GetLastActivePopup, GetWindow, GetWindowLongW, GetWindowRect, IsHungAppWindow, SetWindowPos, GetWindowTextW, GetWindowThreadProcessId,
                IsIconic, IsWindow, IsWindowVisible, IsZoomed, PostMessageW, SetForegroundWindow, ShowWindow, GWL_EXSTYLE, SW_MAXIMIZE, SW_MINIMIZE,
                SW_RESTORE, SW_SHOWNOACTIVATE, SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, GW_OWNER, HWND_BOTTOM, WM_CLOSE, WS_EX_TOOLWINDOW,
            },
        },
    },
};

/// Keeps COM ready on this thread for as long as it lives.
pub struct Com(bool);
impl Com {
    pub fn start(kind: COINIT) -> Com {
        Com(unsafe { CoInitializeEx(None, kind) }.is_ok())
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}

fn take(text: windows::core::Result<PWSTR>) -> String {
    let Ok(text) = text else { return String::new() };
    unsafe {
        let copy = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0.cast()));
        copy
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct App {
    pub name: String,
    /// Windows' own identifier, used to start it.
    pub id: String,
    /// The program behind a Start menu shortcut. Empty for Store apps.
    pub program: String,
}

/// Other names people use. The right side is the start of the name in the Start menu.
const ALIASES: &[(&str, &str)] = &[
    ("chrome", "google chrome"), ("google", "google chrome"), ("vs code", "visual studio code"), ("vscode", "visual studio code"),
    ("code", "visual studio code"), ("visual studio", "visual studio code"), ("explorer", "file explorer"), ("files", "file explorer"), ("my files", "file explorer"),
    ("calc", "calculator"), ("notes", "notepad"), ("note pad", "notepad"), ("windows settings", "settings"), ("windows terminal", "terminal"), ("edge", "microsoft edge"),
    ("powershell", "windows powershell"), ("cmd", "command prompt"), ("ms word", "word"), ("microsoft word", "word"),
    ("microsoft excel", "excel"), ("microsoft powerpoint", "powerpoint"), ("teams", "microsoft teams"), ("ps", "adobe photoshop"),
    ("store", "microsoft store"), ("whats app", "whatsapp"),
];

/// The words that name the app in requests such as "the chrome browser for me please".
fn plain(name: &str) -> String {
    let mut name = name.trim().trim_matches('"').to_lowercase();
    loop {
        let before = name.len();
        for extra in ["the ", "my ", "up ", "a ", "an ", "installed "] {
            name = name.strip_prefix(extra).unwrap_or(&name).to_string();
        }
        for extra in [" please", " for me", " app", " application", " program", " browser", " again", " now", " window"] {
            name = name.strip_suffix(extra).unwrap_or(&name).trim().to_string();
        }
        if name.len() == before {
            return name;
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Match {
    One(App),
    /// Equally good choices, so the owner has to say which.
    Several(Vec<String>),
    /// Nothing fits; the closest names, if any.
    None(Vec<String>),
}

/// Chooses an app by name. Only a clear match counts: opening the wrong program is worse than asking.
pub fn choose(name: &str, apps: &[App]) -> Match {
    let wanted = plain(name);
    if wanted.is_empty() {
        return Match::None(vec![]);
    }
    let exact = |n: &str| apps.iter().find(|a| a.name.eq_ignore_ascii_case(n)).cloned();
    if let Some(app) = exact(&wanted) {
        return Match::One(app);
    }
    if let Some((_, full)) = ALIASES.iter().find(|(short, _)| *short == wanted) {
        if let Some(app) = exact(full).or_else(|| apps.iter().find(|a| a.name.to_lowercase().starts_with(full)).cloned()) {
            return Match::One(app);
        }
    }
    let words = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect::<Vec<_>>();
    let asked = words(&wanted);
    if asked.is_empty() {
        return Match::None(vec![]);
    }
    // Every word asked for must be in the name; the name with the fewest other words wins.
    let mut found: Vec<(usize, &App)> = apps
        .iter()
        .filter_map(|a| {
            let has = words(&a.name);
            asked.iter().all(|w| has.contains(w)).then_some((has.len(), a))
        })
        .collect();
    found.sort_by_key(|(size, _)| *size);
    if let Some((best, app)) = found.first() {
        let mut same: Vec<String> = found.iter().filter(|(size, _)| size == best).map(|(_, a)| a.name.clone()).collect();
        same.dedup();
        return if same.len() == 1 { Match::One((*app).clone()) } else { Match::Several(same) };
    }
    // Speech recognition and typing slip by a letter. One slip in a longer name is still clear, unless two names fit.
    let mut near: Vec<(usize, &App)> = apps
        .iter()
        .filter_map(|a| {
            let whole = distance(&wanted, &a.name.to_lowercase());
            let part = words(&a.name).iter().map(|w| distance(&wanted, w)).min().unwrap_or(99);
            let far = whole.min(part);
            (far <= 2 && wanted.len() >= 5).then_some((far, a))
        })
        .collect();
    near.sort_by_key(|(far, _)| *far);
    if let [(1, app), rest @ ..] = near.as_slice() {
        if rest.first().is_none_or(|(far, _)| *far > 1) {
            return Match::One((*app).clone());
        }
    }
    Match::None(near.into_iter().take(3).map(|(_, a)| a.name.clone()).collect())
}

/// How many letters must change to turn one word into the other.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let next = (corner + usize::from(x != *y)).min(row[j] + 1).min(row[j + 1] + 1);
            corner = std::mem::replace(&mut row[j + 1], next);
        }
    }
    row[b.len()]
}

/// The installed apps, remembered for a few minutes.
#[derive(Default)]
pub struct Apps(Mutex<Option<(Instant, Vec<App>)>>);

impl Apps {
    pub fn all(&self) -> Vec<App> {
        self.read(Duration::from_secs(300))
    }

    fn read(&self, oldest: Duration) -> Vec<App> {
        let mut kept = self.0.lock().unwrap_or_else(|e| e.into_inner());
        match &*kept {
            Some((when, apps)) if when.elapsed() < oldest => apps.clone(),
            _ => {
                let apps = installed().unwrap_or_default();
                *kept = Some((Instant::now(), apps.clone()));
                apps
            }
        }
    }

    pub fn choose(&self, name: &str) -> Match {
        match choose(name, &self.all()) {
            // It may have been installed a moment ago.
            Match::None(_) => choose(name, &self.read(Duration::from_secs(20))),
            found => found,
        }
    }
}

/// Reads the same list the Start menu shows, which includes Store apps.
fn installed() -> windows::core::Result<Vec<App>> {
    let _com = Com::start(COINIT_APARTMENTTHREADED);
    let mut apps = vec![];
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut next = [None];
            let mut got = 0;
            if items.Next(&mut next, Some(&mut got)).is_err() || got == 0 {
                break;
            }
            let Some(item) = next[0].take() else { break };
            let name = |kind: SIGDN| take(item.GetDisplayName(kind));
            let (title, id) = (name(SIGDN_NORMALDISPLAY), name(SIGDN_PARENTRELATIVEPARSING));
            let program = item.cast::<IShellItem2>().map(|i| take(i.GetString(&PKEY_Link_TargetParsingPath))).unwrap_or_default();
            if usable(&title, &id, &program) {
                apps.push(App { name: title, id, program });
            }
        }
    }
    apps.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(apps)
}

/// The Start menu also holds manuals, web links and uninstallers, which aren't apps to open by voice.
fn usable(name: &str, id: &str, program: &str) -> bool {
    let (name, id, program) = (name.to_lowercase(), id.to_lowercase(), program.to_lowercase());
    let document = [".url", ".htm", ".html", ".txt", ".pdf", ".chm", ".rtf", ".md"].iter().any(|e| id.ends_with(e) || program.ends_with(e));
    !name.is_empty() && !id.is_empty() && !id.starts_with("http") && !document && !name.starts_with("uninstall")
}

#[derive(Clone, Debug)]
pub struct Window {
    pub handle: isize,
    pub title: String,
    pub pid: u32,
    /// Full path of the program it belongs to.
    pub program: String,
    pub app_id: String,
    pub class: String,
    pub minimized: bool,
}

fn hwnd(handle: isize) -> HWND {
    HWND(handle as *mut _)
}

/// The windows a person would see in Alt+Tab, front to back. JARVIS's own are left out.
pub fn windows() -> Vec<Window> {
    unsafe extern "system" fn add(h: HWND, list: LPARAM) -> BOOL {
        (*(list.0 as *mut Vec<HWND>)).push(h);
        true.into()
    }
    let mut handles: Vec<HWND> = vec![];
    unsafe {
        let _ = EnumWindows(Some(add), LPARAM(&raw mut handles as isize));
    }
    handles.into_iter().filter_map(describe).collect()
}

/// The titles of JARVIS's own windows.
pub fn own_windows() -> Vec<String> {
    unsafe extern "system" fn add(h: HWND, list: LPARAM) -> BOOL {
        let (mut pid, mut text) = (0, [0u16; 256]);
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == std::process::id() && IsWindowVisible(h).as_bool() {
            let n = GetWindowTextW(h, &mut text) as usize;
            (*(list.0 as *mut Vec<String>)).push(String::from_utf16_lossy(&text[..n]));
        }
        true.into()
    }
    let mut titles: Vec<String> = vec![];
    unsafe {
        let _ = EnumWindows(Some(add), LPARAM(&raw mut titles as isize));
    }
    titles.retain(|t| !t.is_empty());
    titles
}

fn describe(h: HWND) -> Option<Window> {
    unsafe {
        if !IsWindowVisible(h).as_bool() || GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return None;
        }
        // Hidden Store apps count as visible but are "cloaked".
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
        let mut text = [0u16; 512];
        let n = GetWindowTextW(h, &mut text) as usize;
        let title = String::from_utf16_lossy(&text[..n]);
        let n = GetClassNameW(h, &mut text) as usize;
        let class = String::from_utf16_lossy(&text[..n]);
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if cloaked != 0 || title.is_empty() || pid == std::process::id() || class == "Progman" {
            return None;
        }
        Some(facts(h, title, class, pid))
    }
}

fn facts(h: HWND, title: String, class: String, pid: u32) -> Window {
    unsafe {
        let (program, process_id) = program(pid);
        let own = SHGetPropertyStoreForWindow::<IPropertyStore>(h).and_then(|s| s.GetValue(&PKEY_AppUserModel_ID)).map(|v| v.to_string()).unwrap_or_default();
        let app_id = if own.is_empty() { process_id } else { own };
        Window { handle: h.0 as isize, title, pid, program, app_id, class, minimized: IsIconic(h).as_bool() }
    }
}

/// The open dialog that has to be answered before a window can be used again. None when nothing is in the way.
pub fn in_the_way(handle: isize) -> Option<Window> {
    unsafe {
        if !IsWindow(Some(hwnd(handle))).as_bool() || IsWindowEnabled(hwnd(handle)).as_bool() {
            return None;
        }
        // A dialog can have one of its own, so the last one of the chain counts.
        let top = GetLastActivePopup(hwnd(handle));
        if top == hwnd(handle) || !IsWindowVisible(top).as_bool() || !IsWindowEnabled(top).as_bool() {
            return None;
        }
        let mut text = [0u16; 512];
        let n = GetWindowTextW(top, &mut text) as usize;
        let title = String::from_utf16_lossy(&text[..n]);
        let n = GetClassNameW(top, &mut text) as usize;
        let mut pid = 0;
        GetWindowThreadProcessId(top, Some(&mut pid));
        (pid != std::process::id()).then(|| facts(top, title, String::from_utf16_lossy(&text[..n]), pid))
    }
}

/// The window a dialog belongs to, or 0.
pub fn owner(handle: isize) -> isize {
    unsafe { GetWindow(hwnd(handle), GW_OWNER) }.map_or(0, |h| h.0 as isize)
}

/// Whether a program has stopped answering Windows.
pub fn frozen(handle: isize) -> bool {
    unsafe { IsHungAppWindow(hwnd(handle)) }.as_bool()
}

/// Opens a minimized window again behind everything else, because only an open one describes and draws itself.
pub fn unfold_behind(handle: isize) {
    unsafe {
        // Before it shows as well, or it would appear in front for a moment.
        let down = || SetWindowPos(hwnd(handle), Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        let _ = down();
        let _ = ShowWindow(hwnd(handle), SW_SHOWNOACTIVATE);
        let _ = down();
    }
}

/// The path and app identifier of a process, each empty when Windows won't say.
fn program(pid: u32) -> (String, String) {
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return Default::default() };
        let mut text = [0u16; 1024];
        let mut n = text.len() as u32;
        let path = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(text.as_mut_ptr()), &mut n)
            .map(|_| String::from_utf16_lossy(&text[..n as usize])).unwrap_or_default();
        let mut n = text.len() as u32;
        let known = GetApplicationUserModelId(process, &mut n, Some(PWSTR(text.as_mut_ptr()))).is_ok();
        let id = if known { String::from_utf16_lossy(&text[..(n as usize).saturating_sub(1)]) } else { String::new() };
        let _ = CloseHandle(process);
        (path, id)
    }
}

/// The window the owner is working in: the frontmost one that isn't JARVIS.
pub fn active() -> Option<Window> {
    let front = unsafe { GetForegroundWindow() };
    describe(front).or_else(|| windows().into_iter().find(|w| !w.minimized))
}

/// Windows names no front window for a moment while one is changing, and then none is: keys sent now could land in either.
/// Only on a desktop nobody sees, where there never is one, the topmost counts.
pub fn front() -> isize {
    static SEEN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let front = unsafe { GetForegroundWindow() };
    if front.is_invalid() && !*SEEN.get_or_init(is_seen) { windows().into_iter().find(|w| !w.minimized).map_or(0, |w| w.handle) } else { front.0 as isize }
}

fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or("")
}

/// True when a window belongs to an app, judged by identity rather than by what its title says.
fn belongs(w: &Window, app: &App) -> bool {
    let same = |a: &str, b: &str| !a.is_empty() && a.eq_ignore_ascii_case(b);
    if app.name.eq_ignore_ascii_case("File Explorer") {
        return w.class == "CabinetWClass";
    }
    same(&w.app_id, &app.id)
        || same(&w.program, &app.program)
        // Many shortcuts carry their folder as a code, so compare the program's own name.
        || (app.id.to_lowercase().ends_with(".exe") && same(file_name(&w.program), file_name(&app.id)))
}

pub fn windows_of(app: &App) -> Vec<Window> {
    windows().into_iter().filter(|w| belongs(w, app)).collect()
}

/// Starts something through Windows. Private, so every caller has to be one of the checked functions below.
fn shell_open(target: &str) -> Result<(), String> {
    let _com = Com::start(COINIT_APARTMENTTHREADED);
    let code = unsafe { ShellExecuteW(None, windows::core::w!("open"), &HSTRING::from(target), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    // Windows' own rule: anything above 32 worked.
    if code.0 as isize > 32 { Ok(()) } else { Err(format!("Windows would not open it (code {}).", code.0 as isize)) }
}

pub fn start(app: &App) -> Result<(), String> {
    shell_open(&format!("shell:AppsFolder\\{}", app.id))
}

/// Opens a web page in the owner's usual browser.
pub fn browse(url: &str) -> Result<(), String> {
    let safe = (url.starts_with("https://") || url.starts_with("http://")) && !url.chars().any(|c| c.is_whitespace() || c.is_control());
    if safe { shell_open(url) } else { Err("That isn't a web address.".into()) }
}

/// File types that only show something. Programs, scripts and shortcuts are not on the list, so they can't be started.
const VIEWABLE: &[&str] = &[
    "pdf", "txt", "md", "csv", "log", "json", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "rtf", "png", "jpg", "jpeg", "gif", "webp",
    "bmp", "heic", "tif", "tiff", "mp4", "mkv", "mov", "avi", "webm", "mp3", "wav", "m4a", "flac", "psd", "zip",
];

pub fn viewable(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| VIEWABLE.contains(&e.to_lowercase().as_str()))
}

/// Opens a folder, or a file that can only be looked at.
pub fn show_path(path: &Path) -> Result<(), String> {
    if path.is_dir() || (path.is_file() && viewable(path)) {
        shell_open(&path.display().to_string())
    } else {
        Err("I only open folders, documents, pictures, sound and video.".into())
    }
}

/// Whether JARVIS runs on the desktop the owner sees. Tests may run on another one.
pub fn is_seen() -> bool {
    use windows::Win32::System::{StationsAndDesktops::{CloseDesktop, GetThreadDesktop, GetUserObjectInformationW, OpenInputDesktop, DESKTOP_ACCESS_FLAGS, DESKTOP_CONTROL_FLAGS, UOI_NAME}, Threading::GetCurrentThreadId};
    unsafe {
        let name = |h: windows::Win32::Foundation::HANDLE| {
            let mut text = [0u16; 128];
            GetUserObjectInformationW(h, UOI_NAME, Some(text.as_mut_ptr().cast()), size_of_val(&text) as u32, None).is_ok().then(|| String::from_utf16_lossy(&text).trim_end_matches('\0').to_string())
        };
        let Ok(input) = OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_ACCESS_FLAGS(1)) else { return true };
        let shown = name(windows::Win32::Foundation::HANDLE(input.0));
        let _ = CloseDesktop(input);
        let ours = GetThreadDesktop(GetCurrentThreadId()).ok().and_then(|d| name(windows::Win32::Foundation::HANDLE(d.0)));
        shown.is_none() || ours.is_none() || shown == ours
    }
}

/// Whether the computer is locked. Then nobody can see what he does, and it may not be the owner who speaks.
pub fn locked() -> bool {
    use windows::Win32::System::RemoteDesktop::{WTSFreeMemory, WTSQuerySessionInformationW, WTSSessionInfoEx, WTSINFOEXW, WTS_CURRENT_SESSION};
    unsafe {
        let (mut info, mut size) = (PWSTR::null(), 0);
        if WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut info, &mut size).is_err() || (size as usize) < size_of::<WTSINFOEXW>() {
            return true;
        }
        // 0 is locked, 1 is unlocked.
        let state = (*info.0.cast::<WTSINFOEXW>()).Data.WTSInfoExLevel1.SessionFlags;
        WTSFreeMemory(info.0.cast());
        state == 0
    }
}

/// Brings a window to the front. Returns whether Windows really did.
pub fn focus(w: &Window) -> bool {
    let h = hwnd(w.handle);
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        for _ in 0..20 {
            if GetForegroundWindow() == h {
                return true;
            }
            // Windows only lets the program that got the last input change the front window. This empty input counts.
            SendInput(&[INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwExtraInfo: crate::human::OURS, ..Default::default() } } }], size_of::<INPUT>() as i32);
            let _ = SetForegroundWindow(h);
            sleep(Duration::from_millis(50));
        }
        GetForegroundWindow() == h
    }
}

pub fn arrange(w: &Window, how: &str) {
    let h = hwnd(w.handle);
    unsafe {
        match how {
            "minimize" => drop(ShowWindow(h, SW_MINIMIZE)),
            "maximize" => drop(ShowWindow(h, SW_MAXIMIZE)),
            // The same as pressing its X, so it can still ask about unsaved work.
            "close" => drop(PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0))),
            _ => drop(ShowWindow(h, SW_RESTORE)),
        }
    }
}

/// Whether a window has taken on the state `arrange` asked for.
pub fn arranged(w: &Window, how: &str) -> bool {
    let h = hwnd(w.handle);
    unsafe {
        match how {
            "minimize" => IsIconic(h).as_bool(),
            "close" => !IsWindow(Some(h)).as_bool() || !IsWindowVisible(h).as_bool(),
            "maximize" => IsZoomed(h).as_bool() && !IsIconic(h).as_bool(),
            _ => !IsIconic(h).as_bool(),
        }
    }
}

pub fn minimized(handle: isize) -> bool {
    unsafe { IsIconic(hwnd(handle)) }.as_bool()
}

/// Where a window is on the desktop, in physical pixels, without its invisible border.
pub fn place(handle: isize) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe {
        DwmGetWindowAttribute(hwnd(handle), DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut r).cast(), size_of::<RECT>() as u32)
            .or_else(|_| GetWindowRect(hwnd(handle), &mut r)).ok()?;
    }
    (r.right > r.left && r.bottom > r.top).then_some(r)
}

/// Reads or changes the volume. Returns the level from 0 to 100 and whether the sound is off.
pub fn volume(set: Option<i32>, mute: Option<bool>) -> Result<(i32, bool), String> {
    use windows::Win32::{
        Media::Audio::{eConsole, eRender, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator},
        System::Com::{CoCreateInstance, CLSCTX_ALL, COINIT_MULTITHREADED},
    };
    let _com = Com::start(COINIT_MULTITHREADED);
    let work = || -> windows::core::Result<(i32, bool)> {
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let knob: IAudioEndpointVolume = devices.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None)?;
            if let Some(level) = set {
                knob.SetMasterVolumeLevelScalar(level.clamp(0, 100) as f32 / 100.0, std::ptr::null())?;
            }
            if let Some(off) = mute {
                knob.SetMute(off, std::ptr::null())?;
            }
            Ok(((knob.GetMasterVolumeLevelScalar()? * 100.0).round() as i32, knob.GetMute()?.as_bool()))
        }
    };
    work().map_err(|e| format!("Windows would not change the volume: {}", e.message()))
}

/// Waits until a check gives an answer, or gives up after a while.
pub fn wait_for<T>(token: &Token, limit: Duration, mut check: impl FnMut() -> Option<T>) -> Result<Option<T>, Fail> {
    let end = Instant::now() + limit;
    loop {
        if let Some(found) = check() {
            return Ok(Some(found));
        }
        token.check()?;
        if Instant::now() > end {
            return Ok(None);
        }
        // Quick answers are seen quickly; slow ones aren't asked for all the time.
        sleep(Duration::from_millis(if end.saturating_duration_since(Instant::now()) + Duration::from_millis(300) > limit { 10 } else { 80 }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apps() -> Vec<App> {
        ["Google Chrome", "Visual Studio Code", "Visual Studio Installer", "Word", "Notepad", "Calculator", "Outlook", "Outlook (classic)", "Adobe Photoshop 2022", "Windows PowerShell", "Windows PowerShell (x86)", "Roblox", "Roblox Studio", "Paint", "File Explorer", "Discord"]
            .map(|n| App { name: n.into(), id: format!("id.{n}"), program: String::new() }).to_vec()
    }

    #[test]
    fn finds_apps_by_the_names_people_use() {
        for (said, want) in [
            ("Chrome", "Google Chrome"), ("google chrome", "Google Chrome"), ("the Chrome browser for me please", "Google Chrome"), ("vs code", "Visual Studio Code"),
            ("photoshop", "Adobe Photoshop 2022"), ("powershell", "Windows PowerShell"), ("outlook", "Outlook"), ("roblox", "Roblox"),
            ("my files", "File Explorer"), ("calculater", "Calculator"), ("crome", "Google Chrome"), ("discord app", "Discord"),
        ] {
            assert!(matches!(choose(said, &apps()), Match::One(a) if a.name == want), "{said}: {:?}", choose(said, &apps()));
        }
    }

    #[test]
    fn asks_or_refuses_instead_of_guessing() {
        assert_eq!(choose("studio", &apps()), Match::One(apps()[12].clone()));
        assert_eq!(choose("spotify", &apps()), Match::None(vec![]));
        for nonsense in ["", "cmd /c del", r"C:\Windows\System32\cmd.exe", "..", "the"] {
            assert!(matches!(choose(nonsense, &apps()), Match::None(_)), "{nonsense}");
        }
        let two = [App { name: "Blue Editor".into(), id: "a".into(), program: String::new() }, App { name: "Red Editor".into(), id: "b".into(), program: String::new() }];
        assert_eq!(choose("editor", &two), Match::Several(vec!["Blue Editor".into(), "Red Editor".into()]));
    }

    #[test]
    fn windows_lists_the_installed_apps() {
        let began = Instant::now();
        let found = installed().unwrap();
        println!("{} apps in {:?}", found.len(), began.elapsed());
        assert!(found.iter().any(|a| a.name == "Calculator") && found.iter().any(|a| a.name == "File Explorer"));
        assert!(found.iter().all(|a| !a.id.starts_with("http") && !a.name.to_lowercase().starts_with("uninstall")));
    }

    #[test]
    fn only_opens_things_that_can_be_looked_at() {
        for bad in ["a.exe", "a.bat", "a.lnk", "a.ps1", "a.js", "a.html", "a", "a.pdf.exe"] {
            assert!(!viewable(Path::new(bad)), "{bad}");
        }
        assert!(viewable(Path::new("a.PDF")));
        for bad in ["file:///C:/x.exe", "calc.exe", "https://a b", "shell:startup", "ms-settings:"] {
            assert!(browse(bad).is_err(), "{bad}");
        }
    }
}
