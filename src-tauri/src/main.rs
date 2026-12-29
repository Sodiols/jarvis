#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use jarvis_core::{
    config::Config,
    desktop,
    engine::{Engine, Event},
    live::{End, Output},
    record,
    resources::Snapshot,
    screen,
    runs,
    store::{GoogleUse, Memory, Task, Todo},
    tools::{spoken_keys, Tool, TOOLS},
};
mod panels;
mod startup;

use serde::Serialize;
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex},
    time::{Duration, Instant},
};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_notification::NotificationExt;
use tauri::{
    ipc::{Channel, InvokeBody, InvokeResponseBody},
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

struct App {
    /// Holds the startup error instead of crashing, so the window can explain what went wrong.
    engine: Result<Arc<Engine>, String>,
    shortcut_problem: Option<String>,
    companion: Mutex<Companion>,
    /// Whether the small companion is on its way somewhere, or following the mouse.
    following: AtomicBool,
    /// Something in the companion waits for a click, so it must not move away.
    held: AtomicBool,
    /// Where he is working right now, and until when he stays there.
    errand: Mutex<Option<((i32, i32), Instant)>>,
}

/// Where the companion is, and why.
#[derive(Default)]
struct Companion {
    size: (f64, f64),
    /// The last position JARVIS chose. Any other one means the owner dragged it.
    put: Option<PhysicalPosition<i32>>,
    /// The middle of the screen it belongs on until it is hidden, so it doesn't jump while the owner works.
    screen: Option<(i32, i32)>,
}

impl App {
    fn engine(&self) -> Result<&Arc<Engine>, String> {
        self.engine.as_ref().map_err(Clone::clone)
    }

    /// Remembers that JARVIS moved the companion himself, not the owner.
    fn placed(&self, at: PhysicalPosition<i32>) {
        self.companion.lock().unwrap_or_else(|e| e.into_inner()).put = Some(at);
    }
}

#[derive(Serialize)]
struct Boot {
    config: Config,
    warning: Option<String>,
    tasks: Vec<Task>,
    tools: &'static [Tool],
    can_think: bool,
    can_hear: bool,
    can_wake: bool,
    has_google_key: bool,
    version: &'static str,
    build_ms: i64,
    folder: String,
    recording: Option<record::State>,
}

/// When this executable was built, read from its own file time.
fn exe_build_ms() -> i64 {
    std::env::current_exe()
        .ok()
        .and_then(|p| std::fs::metadata(p).ok())
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[tauri::command(async)]
fn boot(app: State<App>) -> Result<Boot, String> {
    let e = app.engine()?;
    let problems: Vec<_> = [&e.config_warning, &app.shortcut_problem].into_iter().flatten().cloned().collect();
    let warning = (!problems.is_empty()).then(|| problems.join(" "));
    Ok(Boot { config: e.config(), warning, tasks: e.tasks()?, tools: TOOLS, can_think: e.can_think(), can_hear: e.can_hear(), can_wake: e.can_wake(), has_google_key: e.has_google_key(), version: env!("CARGO_PKG_VERSION"), build_ms: exe_build_ms(), folder: e.folder(), recording: e.recording() })
}

#[tauri::command(async)]
fn submit(app: State<App>, request: String) -> Result<Option<Task>, String> {
    app.engine()?.typed(&request)
}

/// Stops what he is doing right now. The conversation and a recording go on.
#[tauri::command(async)]
fn stop_now(app: State<App>) -> Result<bool, String> {
    Ok(app.engine()?.stop_now())
}

#[tauri::command(async)]
fn decide(app: State<App>, id: i64, approved: bool) -> Result<Task, String> {
    app.engine()?.decide(id, approved)
}

#[tauri::command(async)]
fn cancel(app: State<App>, id: i64) -> Result<(), String> {
    app.engine()?.cancel(id)
}

#[tauri::command(async)]
fn set_paused(app: State<App>, handle: AppHandle, paused: bool) -> Result<(), String> {
    pause(app.engine()?, &handle, paused)
}

#[tauri::command(async)]
fn change_config(app: State<App>, handle: AppHandle, change: serde_json::Map<String, serde_json::Value>) -> Result<Config, String> {
    let engine = app.engine()?;
    let keys = |c: &Config| [c.key_open.clone(), c.key_talk.clone(), c.key_ask.clone(), c.key_stop.clone()];
    let before = engine.config();
    let config = engine.change_config(change)?;
    if keys(&before) != keys(&config) {
        if let Some(problem) = listen_for_keys(&handle, &config) {
            // Back to keys that worked, so nobody is left without any.
            let old = serde_json::Map::from_iter([("key_open", &before.key_open), ("key_talk", &before.key_talk), ("key_ask", &before.key_ask), ("key_stop", &before.key_stop)].map(|(k, v)| (k.to_string(), json!(v))));
            let _ = engine.change_config(old);
            listen_for_keys(&handle, &before);
            return Err(problem);
        }
    }
    if before.automatic_startup_enabled != config.automatic_startup_enabled {
        if let Err(problem) = startup::set(config.automatic_startup_enabled) {
            // The switch must not say something that isn't so.
            let _ = engine.change_config(serde_json::Map::from_iter([("automatic_startup_enabled".to_string(), json!(before.automatic_startup_enabled))]));
            return Err(problem);
        }
    }
    if before.hands_enabled && !config.hands_enabled {
        panels::hands(&handle, "off");
    }
    if before.companion_size != config.companion_size {
        app.held.store(false, Ordering::SeqCst);
        place_companion(&handle);
        panels::follow(&handle);
    }
    Ok(config)
}

/// The companion says whether something in it can be clicked right now. Next to the mouse it is click-through otherwise.
#[tauri::command(async)]
fn companion_hold(app: State<App>, handle: AppHandle, on: bool) {
    app.held.store(on, Ordering::SeqCst);
    if let Some(w) = handle.get_webview_window("companion") {
        let cursor = app.engine().is_ok_and(|e| e.config().companion_size == "cursor");
        let _ = w.set_ignore_cursor_events(cursor && !on);
    }
    if !on {
        panels::follow(&handle);
    }
}

/// Registers the shortcuts that work everywhere. Returns what went wrong, for the owner.
fn listen_for_keys(handle: &AppHandle, config: &Config) -> Option<String> {
    let keys = handle.global_shortcut();
    let _ = keys.unregister_all();
    let pressed = |e: &tauri_plugin_global_shortcut::ShortcutEvent| e.state() == ShortcutState::Pressed;
    let open = keys.on_shortcut(config.key_open.as_str(), move |handle, _, event| {
        if pressed(&event) {
            show(handle);
            let _ = handle.emit("focus", ());
        }
    });
    // Hold to talk. The window comes up first, so the microphone is never on without a visible sign.
    let talk = keys.on_shortcut(config.key_talk.as_str(), move |handle, _, event| {
        let down = pressed(&event);
        if down && !at_dashboard(handle) {
            show_companion(handle, true, false);
        }
        let _ = handle.emit("talk", down);
    });
    let ask = keys.on_shortcut(config.key_ask.as_str(), move |handle, _, event| {
        if pressed(&event) {
            let seen = handle.get_webview_window("companion").is_some_and(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false));
            show_companion(handle, !seen, true);
            let _ = handle.emit("companion", !seen);
        }
    });
    let stop = keys.on_shortcut(config.key_stop.as_str(), move |handle, _, event| {
        if pressed(&event) {
            panels::hands(handle, "off");
            if let Ok(engine) = handle.state::<App>().engine() {
                engine.halt();
            }
        }
    });
    let taken: Vec<String> = [(open, &config.key_open), (talk, &config.key_talk), (ask, &config.key_ask), (stop, &config.key_stop)].into_iter().filter(|(r, _)| r.is_err()).map(|(_, k)| spoken_keys(k)).collect();
    (!taken.is_empty()).then(|| format!("{} is used by another program, so it won't reach JARVIS.", taken.join(" and ")))
}

/// Adds a folder the owner picks in Windows' own dialog. Returns nothing when they cancel.
#[tauri::command(async)]
fn add_project_folder(app: State<App>, handle: AppHandle) -> Result<Option<Config>, String> {
    let engine = app.engine()?;
    let mut dialog = handle.dialog().file().set_title("Choose the folder that holds your projects");
    if let Some(window) = handle.get_webview_window("main") {
        dialog = dialog.set_parent(&window);
    }
    let Some(picked) = dialog.blocking_pick_folder() else { return Ok(None) };
    let folder = picked.into_path().map_err(|e| e.to_string())?.display().to_string();
    let mut config = engine.config();
    if !config.project_folders.contains(&folder) {
        config.project_folders.push(folder);
    }
    engine.set_config(config).map(Some)
}

/// Adds a folder of documents the owner picks.
#[tauri::command(async)]
fn add_knowledge_folder(app: State<App>, handle: AppHandle) -> Result<Option<Config>, String> {
    let engine = app.engine()?;
    let mut dialog = handle.dialog().file().set_title("Choose a folder of documents for JARVIS to read");
    if let Some(window) = handle.get_webview_window("main") {
        dialog = dialog.set_parent(&window);
    }
    let Some(picked) = dialog.blocking_pick_folder() else { return Ok(None) };
    let folder = picked.into_path().map_err(|e| e.to_string())?.display().to_string();
    let mut config = engine.config();
    if !config.knowledge_folders.contains(&folder) {
        config.knowledge_folders.push(folder);
    }
    engine.set_config(config).map(Some)
}

#[tauri::command(async)]
fn knowledge(app: State<App>) -> Result<Vec<jarvis_core::knowledge::Folder>, String> {
    app.engine()?.knowledge()
}

#[tauri::command(async)]
fn read_knowledge(app: State<App>) -> Result<jarvis_core::knowledge::Reading, String> {
    app.engine()?.read_knowledge()
}

#[tauri::command(async)]
fn open_document(app: State<App>, path: String) -> Result<(), String> {
    app.engine()?.open_document(&path)
}

#[tauri::command(async)]
fn voice_sample(app: State<App>, voice: String) -> Result<tauri::ipc::Response, String> {
    app.engine()?.voice_sample(&voice).map(tauri::ipc::Response::new)
}

/// Something he says, in his Google voice. Fails when Windows' voice should say it.
#[tauri::command(async)]
fn read_aloud(app: State<App>, task: Option<i64>, text: String) -> Result<tauri::ipc::Response, String> {
    app.engine()?.read_aloud(task, &text).map(tauri::ipc::Response::new)
}

#[tauri::command(async)]
fn warm(app: State<App>) -> Result<(), String> {
    app.engine()?.warm();
    Ok(())
}

/// Turns a recording, sent as raw bytes, into text.
#[tauri::command(async)]
fn hear(app: State<App>, request: tauri::ipc::Request) -> Result<String, String> {
    let InvokeBody::Raw(sound) = request.body() else { return Err("The recording did not arrive.".into()) };
    app.engine()?.hear(sound.clone())
}

/// Stores the Google key, or deletes it when none is given. There is no command to read it back.
#[tauri::command(async)]
fn set_google_key(app: State<App>, key: Option<String>) -> Result<Config, String> {
    app.engine()?.set_google_key(key.as_deref())
}

/// Starts talking through Google. The channel carries his voice as raw bytes and everything else as JSON.
#[tauri::command(async)]
fn live_start(app: State<App>, events: Channel<InvokeResponseBody>, called: bool) -> Result<(), String> {
    let send = |events: &Channel<InvokeResponseBody>, event: serde_json::Value| {
        let _ = events.send(InvokeResponseBody::Json(event.to_string()));
    };
    let last = events.clone();
    app.engine()?.go_live(
        called,
        move |output| match output {
            Output::Sound(pcm) => {
                let _ = events.send(InvokeResponseBody::Raw(pcm));
            }
            Output::Reconnecting => send(&events, json!({ "kind": "reconnecting" })),
            Output::Listening => send(&events, json!({ "kind": "listening" })),
            Output::Interrupted => send(&events, json!({ "kind": "interrupted" })),
            Output::Over => send(&events, json!({ "kind": "over" })),
            Output::Instead(said) => send(&events, json!({ "kind": "instead", "text": said })),
            Output::Said { owner, jarvis } => send(&events, json!({ "kind": "said", "owner": owner, "jarvis": jarvis })),
        },
        move |end| {
            let retry = !matches!(end, End::BadKey | End::Limit);
            send(&last, json!({ "kind": "ended", "message": end.message(), "retry": retry }));
        },
    )
}

/// Gets ready to hear his name, or stops.
#[tauri::command(async)]
fn listen_for_name(app: State<App>, on: bool) -> Result<(), String> {
    app.engine()?.listen_for_name(on)
}

/// Whether the first words after a silence, as raw sound, call him.
#[tauri::command(async)]
fn is_called(app: State<App>, request: tauri::ipc::Request) -> Result<bool, String> {
    let InvokeBody::Raw(pcm) = request.body() else { return Err("The sound did not arrive.".into()) };
    app.engine()?.is_called(pcm)
}

/// The request that followed his name, as text.
#[tauri::command(async)]
fn hear_called(app: State<App>, request: tauri::ipc::Request) -> Result<String, String> {
    let InvokeBody::Raw(sound) = request.body() else { return Err("The recording did not arrive.".into()) };
    app.engine()?.hear_called(sound.clone())
}

#[tauri::command(async)]
fn live_sound(app: State<App>, request: tauri::ipc::Request) -> Result<bool, String> {
    let InvokeBody::Raw(pcm) = request.body() else { return Err("The sound did not arrive.".into()) };
    Ok(app.engine()?.live_sound(pcm.clone()))
}

#[tauri::command(async)]
fn live_text(app: State<App>, text: String) -> Result<bool, String> {
    app.engine()?.live_text(&text)
}

#[tauri::command(async)]
fn live_stop(app: State<App>) -> Result<(), String> {
    app.engine()?.hang_up();
    Ok(())
}

#[tauri::command(async)]
fn memories(app: State<App>, query: String) -> Result<Vec<Memory>, String> {
    app.engine()?.memories(&query)
}

#[tauri::command(async)]
fn tasks(app: State<App>) -> Result<Vec<Task>, String> {
    app.engine()?.tasks()
}

#[tauri::command(async)]
fn todos(app: State<App>) -> Result<Vec<Todo>, String> {
    app.engine()?.todos()
}

#[tauri::command(async)]
fn google_use(app: State<App>) -> Result<Vec<GoogleUse>, String> {
    app.engine()?.google_use()
}

#[tauri::command(async)]
fn snapshot(app: State<App>) -> Result<Snapshot, String> {
    Ok(app.engine()?.snapshot())
}

/// The companion tells how much room it needs. The window is never larger, so it never covers anything it doesn't show.
#[tauri::command(async)]
fn companion_size(handle: AppHandle, width: f64, height: f64) -> Result<(), String> {
    if !(20.0..=1200.0).contains(&width) || !(20.0..=1200.0).contains(&height) {
        return Err("That size makes no sense.".into());
    }
    handle.state::<App>().companion.lock().unwrap_or_else(|e| e.into_inner()).size = (width, height);
    place_companion(&handle);
    Ok(())
}

/// Shows or hides the companion. `typing` also gives it the keyboard, which it otherwise never takes.
#[tauri::command(async)]
fn companion_show(handle: AppHandle, on: bool, typing: bool) {
    show_companion(&handle, on, typing);
}

#[tauri::command(async)]
fn open_dashboard(handle: AppHandle) {
    show(&handle);
}

/// Opens a link from an answer in the owner's browser. Only web addresses are accepted.
#[tauri::command(async)]
fn open_link(url: String) -> Result<(), String> {
    desktop::browse(&url)
}

fn show_companion(handle: &AppHandle, on: bool, typing: bool) {
    let Some(window) = handle.get_webview_window("companion") else { return };
    if !on {
        let _ = window.hide();
        handle.state::<App>().companion.lock().unwrap_or_else(|e| e.into_inner()).screen = None;
        return;
    }
    if !window.is_visible().unwrap_or(false) {
        place_companion(handle);
        let _ = window.show();
    }
    panels::follow(handle);
    let had = window.is_focused().unwrap_or(false);
    let _ = window.set_focusable(typing);
    if typing {
        let _ = window.set_focus();
    } else if let Some(back) = had.then(desktop::active).flatten() {
        // Done typing, so the keyboard goes back to the program the owner was in.
        desktop::focus(&back);
    }
}

/// Puts the companion where the owner wants it, on the screen they are working on.
pub(crate) fn place_companion(handle: &AppHandle) {
    let (Some(window), Some(app)) = (handle.get_webview_window("companion"), handle.try_state::<App>()) else { return };
    let Ok(engine) = app.engine() else { return };
    let config = engine.config();
    let following = config.companion_size == "cursor";
    let wanted = config.companion_place;
    // Asked before locking: the main thread answers these, and it may be waiting for the same lock after a shortcut.
    let screens = window.available_monitors().unwrap_or_default();
    let (primary, outer) = (window.primary_monitor().ok().flatten(), window.outer_position());
    let mut companion = app.companion.lock().unwrap_or_else(|e| e.into_inner());
    let middle = |r: windows::Win32::Foundation::RECT| ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
    let own: Option<(i32, i32)> = wanted.split_once(',').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)));
    let at = *companion.screen.get_or_insert_with(|| own.unwrap_or_else(|| desktop::active().and_then(|w| desktop::place(w.handle)).map_or((0, 0), middle)));
    let holds = |m: &&tauri::Monitor| {
        let (p, s) = (m.position(), m.size());
        (p.x..p.x + s.width as i32).contains(&at.0) && (p.y..p.y + s.height as i32).contains(&at.1)
    };
    let Some(screen) = screens.iter().find(holds).cloned().or(primary) else { return };
    let scale = screen.scale_factor();
    let used = companion.size;
    let (w, h) = ((companion.size.0 * scale).round() as i32, (companion.size.1 * scale).round() as i32);
    let area = screen.work_area();
    let (left, top, right, bottom) = (area.position.x, area.position.y, area.position.x + area.size.width as i32, area.position.y + area.size.height as i32);
    let gap = (14.0 * scale) as i32;
    let (x, y) = if config.companion_size == "notch" {
        // The dynamic notch meets the top edge of the screen, like the reference's MacBook-style notch.
        ((left + right - w) / 2, top)
    } else {
        match (own, wanted.as_str()) {
            // A dragged companion keeps the middle of its lower edge, so answers grow upwards from it.
            (Some((x, y)), _) => (x - w / 2, y - h),
            (_, "top") => ((left + right - w) / 2, top + gap),
            (_, "bottom_right") => (right - w - gap, bottom - h - gap),
            _ => ((left + right - w) / 2, bottom - h - gap),
        }
    };
    let put = PhysicalPosition { x: x.min(right - w).max(left), y: y.min(bottom - h).max(top) };
    // Beside the mouse only the size is set here; `follow` does the moving.
    let put = if following { outer.unwrap_or(put) } else { put };
    companion.put = Some(put);
    drop(companion);
    // Moving first lets Windows apply the new screen's scaling before the size is set.
    let _ = window.set_position(put);
    let _ = window.set_size(LogicalSize { width: w as f64 / scale, height: h as f64 / scale });
    let _ = window.set_position(put);
    // The size may have changed meanwhile, on another thread that was quicker. The newest one has to win.
    if app.companion.lock().unwrap_or_else(|e| e.into_inner()).size != used {
        place_companion(handle);
    }
}

/// Remembers where the owner dropped the companion.
fn companion_moved(handle: &AppHandle, to: PhysicalPosition<i32>) {
    let handle = handle.clone();
    std::thread::spawn(move || {
        // Dragging reports every step on the way. Only the last one counts.
        std::thread::sleep(Duration::from_millis(500));
        let (Some(window), Some(app)) = (handle.get_webview_window("companion"), handle.try_state::<App>()) else { return };
        let (Ok(now), Ok(size), Ok(engine)) = (window.outer_position(), window.outer_size(), app.engine()) else { return };
        let visible = window.is_visible().unwrap_or(false);
        let mut companion = app.companion.lock().unwrap_or_else(|e| e.into_inner());
        let ours = companion.put.is_some_and(|p| (p.x - now.x).abs() < 3 && (p.y - now.y).abs() < 3);
        if now != to || ours || !visible || app.following.load(Ordering::SeqCst) {
            return;
        }
        companion.put = Some(now);
        companion.screen = Some((now.x + size.width as i32 / 2, now.y + size.height as i32 / 2));
        drop(companion);
        let place = format!("{},{}", now.x + size.width as i32 / 2, now.y + size.height as i32);
        if let Ok(config) = engine.change_config(serde_json::Map::from_iter([("companion_place".to_string(), json!(place))])) {
            let _ = handle.emit("config", config);
        }
    });
}

fn pause(engine: &Engine, handle: &AppHandle, paused: bool) -> Result<(), String> {
    let saved = engine.set_paused(paused).map(|_| ());
    let _ = handle.emit("config", engine.config());
    saved
}

/// Opens the command center. It is closed for real when not in use, which frees its memory.
fn show(handle: &AppHandle) {
    let front = |window: &WebviewWindow| {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    };
    if let Some(window) = handle.get_webview_window("main") {
        return front(&window);
    }
    let handle = handle.clone();
    // On its own thread, because making a window waits for the thread this is called on.
    std::thread::spawn(move || {
        let config = handle.config().app.windows[0].clone();
        match WebviewWindowBuilder::from_config(&handle, &config).and_then(|b| b.build()) {
            Ok(window) => front(&window),
            Err(e) => {
                let _ = handle.emit("problem", format!("Windows would not open the command center: {e}"));
            }
        }
    });
}

/// True while the owner is looking at the command center, which shows everything the companion would.
fn at_dashboard(handle: &AppHandle) -> bool {
    handle.get_webview_window("main").is_some_and(|w| w.is_focused().unwrap_or(false))
}

/// The provider catalog, for Settings and for the `providers` command. Says whether a key is stored for the
/// services that use the owner's own key; never returns the key itself.
#[tauri::command(async)]
fn providers(app: State<App>) -> Vec<jarvis_core::providers::ProviderStatus> {
    let mut list = jarvis_core::providers::probe_all();
    if let Ok(engine) = app.engine() {
        let free_only = engine.config().free_only;
        for p in &mut list {
            if let Some(kind) = jarvis_core::providers::ProviderKind::from_id(&p.id) {
                if kind.is_byok() {
                    p.key_set = engine.has_provider_key(&p.id);
                    if free_only {
                        p.models.retain(|m| kind.model_is_free(&m.id));
                    }
                }
            }
        }
    }
    list
}

/// A local stand-in address used by automated tests. Empty means the vendor's real address.
fn provider_base_url(id: &str) -> String {
    let specific = format!("JARVIS_PROVIDER_BASE_URL_{}", id.to_ascii_uppercase());
    std::env::var(&specific)
        .or_else(|_| std::env::var("JARVIS_PROVIDER_BASE_URL"))
        .unwrap_or_default()
        .trim()
        .to_string()
}

/// The model the Test button uses: the chosen model for this provider, or its first model allowed by Free Only.
fn test_model(kind: jarvis_core::providers::ProviderKind, config: &Config, id: &str) -> String {
    if config.provider == id && !config.provider_model.trim().is_empty() {
        return config.provider_model.trim().to_string();
    }
    let models = jarvis_core::providers::fallback_models(kind);
    models
        .iter()
        .find(|m| !config.free_only || kind.model_is_free(&m.id))
        .or_else(|| models.first())
        .map_or(String::new(), |m| m.id.clone())
}

/// Stores or deletes the owner's key for one of the HTTP providers. The key never goes back to the window.
#[tauri::command(async)]
fn set_provider_key(app: State<App>, id: String, key: Option<String>) -> Result<jarvis_core::config::Config, String> {
    app.engine()?.set_provider_key(&id, key.as_deref())
}

#[tauri::command(async)]
fn mcp_servers(app: State<App>) -> Result<Vec<serde_json::Value>, String> {
    Ok(jarvis_core::mcp_client::public_list(std::path::Path::new(&app.engine()?.folder())))
}

#[tauri::command(async)]
fn mcp_presets(app: State<App>) -> Result<Vec<serde_json::Value>, String> {
    Ok(jarvis_core::mcp_client::presets(std::path::Path::new(&app.engine()?.folder())))
}

#[tauri::command(async)]
fn mcp_add(app: State<App>, server: serde_json::Value) -> Result<Vec<serde_json::Value>, String> {
    let s = jarvis_core::mcp_client::Server::from_value(&server)?;
    jarvis_core::mcp_client::add(std::path::Path::new(&app.engine()?.folder()), &s)
}

#[tauri::command(async)]
fn mcp_remove(app: State<App>, id: String) -> Result<Vec<serde_json::Value>, String> {
    jarvis_core::mcp_client::remove(std::path::Path::new(&app.engine()?.folder()), &id)
}

#[tauri::command(async)]
fn mcp_update(app: State<App>, id: String, change: serde_json::Value) -> Result<Vec<serde_json::Value>, String> {
    jarvis_core::mcp_client::update(std::path::Path::new(&app.engine()?.folder()), &id, &change)
}

#[tauri::command(async)]
fn mcp_set_token(app: State<App>, id: String, token: Option<String>) -> Result<bool, String> {
    jarvis_core::mcp_client::set_token(std::path::Path::new(&app.engine()?.folder()), &id, token.as_deref())
}

#[tauri::command(async)]
fn mcp_test(app: State<App>, id: String) -> Result<serde_json::Value, String> {
    let folder = app.engine()?.folder();
    let folder = std::path::Path::new(&folder);
    let server = jarvis_core::mcp_client::find(folder, &id).ok_or_else(|| format!("There is no MCP server called {id}."))?;
    jarvis_core::mcp_client::discover(&server, folder)
}

/// Answers a command-line request before any window is made. Returns true when the request was one of ours.
fn command_line(args: &[String]) -> bool {
    let Some(cmd) = args.first().map(String::as_str) else { return false };
    match cmd {
        "providers" => {
            for p in jarvis_core::providers::probe_all() {
                let state = if p.installed { "installed" } else { "missing" };
                let login = match p.signed_in { Some(true) => "signed in", Some(false) => "not signed in", None => "sign-in unknown" };
                println!("{} ({}) - {}, {}, {}", p.label, p.id, state, login, p.protocol);
                if let Some(path) = &p.executable_path { println!("  {path}"); }
                for m in p.models.iter().take(4) { println!("  model: {} ({})", m.name, m.id); }
            }
            true
        }
        "uia-dump" => {
            match desktop::active() {
                Some(w) => {
                    println!("window: {} \"{}\" ({})", screen::program_name(&w), w.title, w.handle);
                    for c in screen::controls(&w).unwrap_or_default() {
                        println!("  {} | {}", c.kind, c.name);
                    }
                }
                None => println!("No window is in front."),
            }
            true
        }
        "net-check" => {
            for (name, addr) in [("Google", "142.250.72.14:443"), ("Cloudflare", "1.1.1.1:443")] {
                match std::net::TcpStream::connect_timeout(&addr.parse().unwrap(), Duration::from_secs(3)) {
                    Ok(_) => println!("{name}: reachable"),
                    Err(e) => println!("{name}: {e}"),
                }
            }
            true
        }
        "mcp" => {
            // Read-only tools over standard input and output, for another program on this computer. Off unless asked for.
            let folder = std::env::var_os("JARVIS_DATA_DIR").map(PathBuf::from).unwrap_or_else(|| {
                let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
                base.join("com.sodiol.jarvis")
            });
            match Engine::open(&folder, Box::new(|_| {})) {
                Ok(engine) => jarvis_core::mcp::serve(&engine),
                Err(e) => eprintln!("JARVIS MCP server could not start: {e}"),
            }
            true
        }
        "mcp-list" => {
            let folder = std::env::var_os("JARVIS_DATA_DIR").map(PathBuf::from).unwrap_or_else(|| {
                let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
                base.join("com.sodiol.jarvis")
            });
            for s in jarvis_core::mcp_client::public_list(&folder) {
                println!("{} ({}) - {}{}", s["name"], s["id"], if s["enabled"] == true { "enabled" } else { "disabled" }, if s["has_token"] == true { ", token saved" } else { "" });
            }
            true
        }
        "help" | "--help" => {
            println!("JARVIS commands: providers, uia-dump, net-check, mcp, mcp-list, help");
            true
        }
        _ => false,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if command_line(&args) {
        return;
    }
    let mut app = tauri::Builder::default();
    // A second launch brings the first window forward instead of opening the same database twice. A test with a folder of its own may run beside it.
    if std::env::var_os("JARVIS_BESIDE").is_none() {
        app = app.plugin(tauri_plugin_single_instance::init(|handle, _, _| show(handle)));
    }
    app
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let folder = match std::env::var_os("JARVIS_DATA_DIR") {
                Some(dir) => PathBuf::from(dir),
                None => app.path().app_data_dir()?,
            };
            let _ = std::fs::create_dir_all(&folder);
            runs::started(&folder);
            let (usual, notes) = (std::panic::take_hook(), folder.clone());
            std::panic::set_hook(Box::new(move |what| {
                runs::note(&notes, &format!("something broke: {}", what.location().map(|l| l.to_string()).unwrap_or_default()));
                usual(what);
            }));
            let handle = app.handle().clone();
            let engine = Engine::open(&folder, Box::new(move |event| match event {
                Event::Task(task) => {
                    let _ = handle.emit("task", task);
                }
                Event::Due(todo) => {
                    let _ = handle.emit("due", todo);
                    // Needed because Windows can have notifications switched off, and then drops a pop-up without an error.
                    show_companion(&handle, true, false);
                    let shown = handle.notification().builder().title("JARVIS reminder").body(&todo.text).show();
                    if let Err(e) = shown {
                        let _ = handle.emit("problem", format!("Windows would not show a notification: {e}"));
                    }
                }
                Event::Panel(what) => {
                    if let Some(content) = what.strip_prefix("open:").and_then(|c| serde_json::from_str(c).ok()) {
                        return panels::open(&handle, content);
                    }
                    if let Some(sight) = what.strip_prefix("sight:") {
                        let _ = handle.emit("sight", sight == "on");
                        return;
                    }
                    if let Some(mode) = what.strip_prefix("hands:") {
                        return panels::hands(&handle, mode);
                    }
                    if let Some(place) = what.strip_prefix("at:") {
                        let at: Vec<i32> = place.splitn(3, ',').take(2).filter_map(|n| n.parse().ok()).collect();
                        let label = place.splitn(3, ',').nth(2).unwrap_or("");
                        if let (Some(app), &[x, y]) = (handle.try_state::<App>(), at.as_slice()) {
                            *app.errand.lock().unwrap_or_else(|e| e.into_inner()) = Some(((x, y), Instant::now() + Duration::from_millis(2600)));
                            panels::follow(&handle);
                            let _ = handle.emit("cursor", json!({ "x": x, "y": y, "label": label, "hide": false }));
                        } else {
                            let _ = handle.emit("cursor", json!({ "hide": true }));
                        }
                        let _ = handle.emit("at", label);
                        return;
                    }
                    // A panel in front is meant before the answer above the companion.
                    let done = !matches!(what, "quiet" | "hush") && panels::act(&handle, what);
                    if !done || what == "hide" {
                        let _ = handle.emit("panel", what);
                    }
                }
                Event::Recording(state) => {
                    // Never record without a visible sign.
                    if state.is_some() {
                        show_companion(&handle, true, false);
                    }
                    let _ = handle.emit("recording", state);
                }
            }));
            // In an isolated test run, the owner's own JARVIS keeps the global shortcuts; the test uses its own.
            let shortcut_problem = if std::env::var_os("JARVIS_TEST_MODE").is_some() {
                None
            } else {
                listen_for_keys(app.handle(), &engine.as_ref().map(|e| e.config()).unwrap_or_default())
            };
            app.manage(panels::Panels::default());
            app.manage(App { engine, shortcut_problem, companion: Mutex::default(), following: AtomicBool::new(false), held: AtomicBool::new(false), errand: Mutex::default() });
            WebviewWindowBuilder::new(app, "companion", WebviewUrl::App("index.html?companion".into()))
                .title("JARVIS companion")
                .inner_size(420.0, 80.0)
                .transparent(true)
                .decorations(false)
                .shadow(false)
                .resizable(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .focusable(false)
                .focused(false)
                .visible(false)
                .build()?;
            // The floating agent pointer: shows where an action is aimed, on top of every program, click-through.
            WebviewWindowBuilder::new(app, "cursor", WebviewUrl::App("index.html?cursor".into()))
                .title("JARVIS pointer")
                .inner_size(280.0, 96.0)
                .transparent(true)
                .decorations(false)
                .shadow(false)
                .resizable(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .focusable(false)
                .focused(false)
                .visible(false)
                .build()?;
            if let Some(pointer) = app.get_webview_window("cursor") {
                let _ = pointer.set_ignore_cursor_events(true);
            }
            // Watches for a newly installed Codex or Claude program, and tells the Settings window at once.
            let watch = app.handle().clone();
            std::thread::spawn(move || {
                let mut last = String::new();
                loop {
                    let list = jarvis_core::providers::probe_all();
                    let signature: String = list.iter().map(|p| format!("{}:{}:{:?}", p.id, p.installed, p.signed_in)).collect::<Vec<_>>().join("|");
                    if last.is_empty() {
                        last = signature;
                    } else if signature != last {
                        last = signature;
                        let _ = watch.emit("providers", ());
                    }
                    std::thread::sleep(Duration::from_secs(20));
                }
            });

            let ask = MenuItem::with_id(app, "ask", "Ask JARVIS", true, None::<&str>)?;
            let open = MenuItem::with_id(app, "open", "Open the command center", true, None::<&str>)?;
            let stop = MenuItem::with_id(app, "pause", "Pause and cancel everything", true, None::<&str>)?;
            let resume = MenuItem::with_id(app, "resume", "Resume", true, None::<&str>)?;
            let exit = MenuItem::with_id(app, "exit", "Exit", true, None::<&str>)?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().ok_or("The app icon is missing")?.clone())
                .tooltip("JARVIS")
                .menu(&Menu::with_items(app, &[&ask, &open, &stop, &resume, &exit])?)
                .on_menu_event(|handle, event| match event.id().as_ref() {
                    "open" => show(handle),
                    "ask" => {
                        show_companion(handle, true, true);
                        let _ = handle.emit("companion", true);
                    }
                    "exit" => {
                        // Finishes a recording and ends running work, so nothing is left half done.
                        if let Ok(engine) = handle.state::<App>().engine() {
                            engine.wind_down();
                            runs::note(Path::new(&engine.folder()), "closed: Exit in the tray");
                        }
                        handle.exit(0)
                    }
                    id @ ("pause" | "resume") => {
                        if let Ok(engine) = handle.state::<App>().engine() {
                            if let Err(e) = pause(engine, handle, id == "pause") {
                                let _ = handle.emit("problem", e);
                                show(handle);
                            }
                        }
                    }
                    _ => {}
                })
                .build(app)?;

            let engine = app.state::<App>().inner().engine().ok().cloned();
            // Written again at each start, so that it still points here after JARVIS was moved.
            if engine.as_ref().is_some_and(|e| e.config().automatic_startup_enabled) {
                if let Err(e) = startup::set(true) {
                    eprintln!("{e}");
                }
            }
            // Started by Windows he only takes his place on the desktop, unless there is something to explain.
            if engine.is_none() || !std::env::args().any(|a| a == startup::QUIETLY) {
                show(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            // The command center closes for real. The companion stays, so JARVIS keeps running in the tray.
            WindowEvent::CloseRequested { api, .. } if window.label() == "companion" => {
                api.prevent_close();
                let _ = window.hide();
            }
            WindowEvent::Destroyed => panels::gone(window.app_handle(), window.label()),
            WindowEvent::Resized(size) => panels::resized(window.app_handle(), window.label(), *size),
            WindowEvent::Focused(true) => panels::fronted(window.app_handle(), window.label()),
            WindowEvent::Moved(to) if window.label() == "companion" => companion_moved(window.app_handle(), *to),
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            boot, providers, set_provider_key, submit, stop_now, decide, cancel, set_paused, change_config, add_project_folder, set_google_key, live_start, live_sound, listen_for_name, is_called, hear_called, live_text,
            live_stop, companion_size, companion_show, open_dashboard, open_link, warm, hear, memories, tasks, todos, google_use, snapshot, add_knowledge_folder, knowledge, read_knowledge, open_document, voice_sample, read_aloud,
            companion_hold, panels::open_panel, panels::panel_info, panels::panel_fit, panels::panel_act, panels::panel_front, panels::panel_mirror, panels::panel_touch, panels::panel_picture, panels::panels, panels::panel_move, panels::panel_close, panels::hands_open, panels::hands_close, panels::hand_mouse,
            mcp_servers, mcp_presets, mcp_add, mcp_remove, mcp_update, mcp_set_token, mcp_test, test_provider, provider_health, provider_models
        ])
        .build(tauri::generate_context!())
        .expect("JARVIS could not start its window")
        .run(|handle, event| {
            if let (tauri::RunEvent::ExitRequested { code: None, .. }, Some(app)) = (event, handle.try_state::<App>()) {
                if let Ok(engine) = app.engine() {
                    runs::note(Path::new(&engine.folder()), "closed: every window was closed");
                }
            }
        });
}

/// Tests one provider with one minimal request. Returns the result without exposing any key.
#[derive(serde::Serialize)]
struct ProviderTestResult {
    id: String,
    ok: bool,
    latency_ms: u64,
    model: String,
    error: Option<String>,
}

#[tauri::command(async)]
fn test_provider(app: State<App>, id: String) -> Result<ProviderTestResult, String> {
    let engine = app.engine()?;
    let config = engine.config();
    let folder_owned = engine.folder();
    let folder = std::path::Path::new(&folder_owned);
    let kind = jarvis_core::providers::ProviderKind::from_id(&id)
        .ok_or_else(|| "Unknown provider.".to_string())?;
    if config.disabled_providers.contains(&id) {
        return Ok(ProviderTestResult { id, ok: false, latency_ms: 0, model: String::new(), error: Some("Provider is disabled in Settings.".into()) });
    }
    if config.free_only && !kind.is_free() {
        return Ok(ProviderTestResult { id, ok: false, latency_ms: 0, model: String::new(), error: Some("This provider is paid, and Free Only mode is on. Choose a free provider or turn Free Only off in Settings.".into()) });
    }
    if jarvis_core::providers::in_cooldown(folder, &id) {
        let left = jarvis_core::providers::cooldown_remaining(folder, &id).unwrap_or(0);
        return Ok(ProviderTestResult { id, ok: false, latency_ms: 0, model: String::new(), error: Some(format!("Provider is cooling down after a rate limit ({left}s left). Try again later.")) });
    }
    let started = Instant::now();
    if kind.is_byok() {
        let key = match jarvis_core::secrets::read(&jarvis_core::provider_think::key_name(&id, folder)) {
            Some(k) => k,
            None => return Ok(ProviderTestResult { id, ok: false, latency_ms: started.elapsed().as_millis() as u64, model: String::new(), error: Some("No API key stored. Paste your key in Settings and save it.".into()) }),
        };
        let model = test_model(kind, &config, &id);
        if model.is_empty() {
            return Ok(ProviderTestResult { id, ok: false, latency_ms: started.elapsed().as_millis() as u64, model, error: Some("No model is available for this provider. Turn Free Only off or choose another model.".into()) });
        }
        if config.free_only && !kind.model_is_free(&model) {
            return Ok(ProviderTestResult { id, ok: false, latency_ms: started.elapsed().as_millis() as u64, error: Some(format!("Model \"{model}\" is not free, and Free Only mode is on. Choose a free model or turn Free Only off.")), model });
        }
        let http = jarvis_core::providers::HttpProvider {
            kind,
            model: model.clone(),
            key,
            effort: "medium".into(),
            base_url: provider_base_url(&id),
        };
        match http.complete_with_timeout("Reply with OK only.", "OK", std::time::Duration::from_secs(20)) {
            Ok(_) => {
                jarvis_core::providers::record_success(folder, &id, started.elapsed().as_millis() as u64);
                Ok(ProviderTestResult { id, ok: true, latency_ms: started.elapsed().as_millis() as u64, model, error: None })
            }
            Err(e) => {
                let why = jarvis_core::providers::explain_failure(kind, &model, &e);
                let retry = if e.status == Some(429) { Some(e.retry_after_secs.unwrap_or(60)) } else { None };
                jarvis_core::providers::record_failure(folder, &id, &why, retry);
                Ok(ProviderTestResult { id, ok: false, latency_ms: started.elapsed().as_millis() as u64, model, error: Some(why) })
            }
        }
    } else {
        let installed = jarvis_core::providers::resolve_executable(kind.command()).is_some();
        Ok(ProviderTestResult {
            id,
            ok: installed,
            latency_ms: started.elapsed().as_millis() as u64,
            model: String::new(),
            error: if installed { None } else { Some("Not installed.".into()) },
        })
    }
}

/// Reads the stored health for every provider in this data folder.
#[tauri::command(async)]
fn provider_health(app: State<App>) -> Result<Vec<jarvis_core::providers::ProviderHealth>, String> {
    let folder = app.engine()?.folder();
    let folder = std::path::Path::new(&folder);
    Ok(jarvis_core::providers::all_health(folder))
}

/// Discovers the models a provider offers, using the owner's stored key. Returns the list, or an error.
#[tauri::command(async)]
fn provider_models(app: State<App>, id: String) -> Result<Vec<jarvis_core::providers::ModelInfo>, String> {
    let engine = app.engine()?;
    let config = engine.config();
    let kind = jarvis_core::providers::ProviderKind::from_id(&id).ok_or_else(|| "Unknown provider.".to_string())?;
    if !kind.is_byok() {
        return Ok(jarvis_core::providers::fallback_models(kind));
    }
    let key = engine.provider_key(&id).ok_or_else(|| "No API key stored. Paste your key in Settings and save it.".to_string())?;
    let model = if config.provider == id && !config.provider_model.trim().is_empty() { config.provider_model.clone() } else { String::new() };
    let http = jarvis_core::providers::HttpProvider { kind, model, key, effort: "medium".into(), base_url: provider_base_url(&id) };
    let mut list = http.discover_models().unwrap_or_else(|_| jarvis_core::providers::fallback_models(kind));
    if config.free_only {
        list.retain(|m| kind.model_is_free(&m.id));
    }
    if list.is_empty() {
        return Err(format!("{} has no models allowed by Free Only. Turn Free Only off to see all models.", kind.display_name()));
    }
    Ok(list)
}
