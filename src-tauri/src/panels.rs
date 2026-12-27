//! The floating panels: answers and drawings, live web pages, live views of other windows, and pictures. Each is a real
//! window, so it can be moved, resized and layered like any other, and nothing invisible lies around it.
use crate::App;
use jarvis_core::{config::Config, desktop, mirror::{self, Mirror}, screen::Pixels};
use serde::Serialize;
use serde_json::{json, Value};
use std::{sync::Mutex, time::Duration};
use tauri::{ipc::Response, utils::{config::WindowEffectsConfig, WindowEffect}, AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use windows::Win32::Foundation::RECT;

/// More than this only hides the desktop, and each takes some memory.
const MOST: usize = 6;

pub struct Panel {
    label: String,
    content: Value,
    pinned: bool,
    /// The owner chose its size, so it no longer follows its content.
    sized: bool,
    mirror: Option<Mirror>,
}

#[derive(Default)]
pub struct Panels(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    next: u32,
    /// Oldest first; the last one is in front.
    list: Vec<Panel>,
    /// What was closed last, to bring it back.
    closed: Option<Value>,
    /// The size JARVIS last gave each window, to tell the owner's resizing from his own.
    given: std::collections::HashMap<String, (u32, u32)>,
}

impl Panels {
    /// Never ask a window anything while holding this: the main thread answers, and it may be waiting here because a panel
    /// has just closed. Then both wait for ever, and the whole app with them.
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[derive(Serialize)]
pub struct Shown {
    label: String,
    kind: String,
    title: String,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
}

/// The place where a new panel covers the least: not other panels, not what the owner points at.
pub fn spot(size: (i32, i32), area: RECT, taken: &[RECT], pointer: Option<(i32, i32)>) -> (i32, i32) {
    let gap = 18;
    let (left, top) = (area.left + gap, area.top + gap);
    let (right, bottom) = ((area.right - size.0 - gap).max(left), (area.bottom - size.1 - gap).max(top));
    let shared = |x: i32, y: i32, r: &RECT| i64::from((x + size.0).min(r.right) - x.max(r.left)).max(0) * i64::from((y + size.1).min(r.bottom) - y.max(r.top)).max(0);
    let near = pointer.map(|(x, y)| RECT { left: x - 160, top: y - 110, right: x + 160, bottom: y + 110 });
    let mut best = (i64::MAX, (left, top));
    for row in 0..=4 {
        for column in 0..=6 {
            let (x, y) = (left + (right - left) * column / 6, top + (bottom - top) * row / 4);
            let covered: i64 = taken.iter().map(|r| shared(x, y, r) * 4).sum::<i64>() + near.iter().map(|r| shared(x, y, r) * 6).sum::<i64>();
            // Edges before the middle, where the work is; left before right only to decide.
            let middle = i64::from((column - 3i32).abs());
            let cost = covered + (3 - middle) * 9000 + i64::from(row) * 2500 + i64::from(column) * 300;
            if cost < best.0 {
                best = (cost, (x, y));
            }
        }
    }
    best.1
}

fn rect(w: &WebviewWindow) -> Option<RECT> {
    let (p, s) = (w.outer_position().ok()?, w.outer_size().ok()?);
    w.is_visible().unwrap_or(false).then_some(RECT { left: p.x, top: p.y, right: p.x + s.width as i32, bottom: p.y + s.height as i32 })
}

/// The work area and scaling of the screen the owner is working on.
fn working_screen(handle: &AppHandle) -> Option<(RECT, f64)> {
    let _pixels = Pixels::real();
    let any = handle.get_webview_window("companion")?;
    let at = desktop::active().and_then(|w| desktop::place(w.handle)).map(|r| ((r.left + r.right) / 2, (r.top + r.bottom) / 2));
    let screens = any.available_monitors().ok()?;
    let inside = |m: &tauri::Monitor, (x, y): (i32, i32)| (m.position().x..m.position().x + m.size().width as i32).contains(&x) && (m.position().y..m.position().y + m.size().height as i32).contains(&y);
    let screen = at.and_then(|p| screens.iter().find(|m| inside(m, p)).cloned()).or_else(|| any.primary_monitor().ok().flatten())?;
    let a = screen.work_area();
    Some((RECT { left: a.position.x, top: a.position.y, right: a.position.x + a.size.width as i32, bottom: a.position.y + a.size.height as i32 }, screen.scale_factor()))
}

fn config(handle: &AppHandle) -> Option<Config> {
    handle.try_state::<App>()?.engine().ok().map(|e| e.config())
}

/// Opens a panel, or gives new content to the answer panel that isn't pinned.
pub fn open(handle: &AppHandle, content: Value) {
    let handle = handle.clone();
    // On its own thread, because making a window waits for the main one.
    std::thread::spawn(move || {
        if let Err(e) = make(&handle, content) {
            let _ = handle.emit("problem", format!("The panel could not be opened: {e}"));
        }
    });
}

fn make(handle: &AppHandle, content: Value) -> Result<(), String> {
    let kind = content["kind"].as_str().unwrap_or("answer").to_string();
    let title = format!("JARVIS panel: {}", content["title"].as_str().unwrap_or(""));
    let panels = handle.state::<Panels>();
    let mut inner = panels.lock();
    if kind == "answer" {
        if let Some(i) = inner.list.iter().position(|p| p.content["kind"] == "answer" && (!p.pinned || p.content["task"] == content["task"])) {
            let mut p = inner.list.remove(i);
            let same = p.content["task"] == content["task"];
            p.content = content.clone();
            let label = p.label.clone();
            inner.list.push(p);
            drop(inner);
            if !same {
                let _ = handle.emit_to(&label, "panel-content", content);
            }
            if let Some(w) = handle.get_webview_window(&label) {
                let _ = w.show();
            }
            return Ok(());
        }
    }
    let mut full = None;
    if inner.list.len() >= MOST {
        let old = inner.list.iter().position(|p| !p.pinned).ok_or("There are already six pinned panels. Close one first.")?;
        full = Some(inner.list.remove(old).label);
    }
    inner.next += 1;
    let label = format!("{}-{}", if kind == "web" { "web" } else { "panel" }, inner.next);
    let others: Vec<String> = inner.list.iter().map(|p| p.label.clone()).chain(["companion".to_string()]).collect();
    inner.list.push(Panel { label: label.clone(), content: content.clone(), pinned: kind != "answer", sized: kind != "answer", mirror: None });
    drop(inner);
    if let Some(w) = full.and_then(|l| handle.get_webview_window(&l)) {
        let _ = w.close();
    }
    let taken: Vec<RECT> = others.iter().filter_map(|l| rect(&handle.get_webview_window(l)?)).collect();

    let (area, scale) = working_screen(handle).ok_or("Windows lists no screen.")?;
    let (wide, high) = match kind.as_str() { "web" => (880.0, 620.0), "window" => (680.0, 430.0), "picture" => (560.0, 420.0), _ => (560.0, 300.0) };
    let (wide, high) = (f64::min(wide, f64::from(area.right - area.left) / scale - 40.0), f64::min(high, f64::from(area.bottom - area.top) / scale - 40.0));
    let pointer = { let _pixels = Pixels::real(); jarvis_core::screen::pointer() }.map(|p| (p.x, p.y));
    let (x, y) = spot(((wide * scale) as i32, (high * scale) as i32), area, &taken, pointer);
    let config = config(handle);
    fn look<'a>(b: WebviewWindowBuilder<'a, tauri::Wry, AppHandle>, title: &str, size: (f64, f64)) -> WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
        b.title(title).inner_size(size.0, size.1).min_inner_size(220.0, 60.0).always_on_top(true).skip_taskbar(true).visible(false).focused(false).theme(Some(tauri::Theme::Dark))
    }
    let window = if kind == "web" {
        let url: tauri::Url = content["url"].as_str().unwrap_or("").parse().map_err(|_| "That isn't a web address.")?;
        let popups = handle.clone();
        // A page gets nothing of JARVIS: this label is in no capability, and it can only go to web addresses.
        look(WebviewWindowBuilder::new(handle, &label, WebviewUrl::External(url)), &title, (wide, high))
            .on_navigation(|to| matches!(to.scheme(), "https" | "http" | "about"))
            .on_new_window(move |to, _| {
                open(&popups, json!({ "kind": "web", "url": to.to_string(), "title": to.host_str().unwrap_or("") }));
                tauri::webview::NewWindowResponse::Deny
            })
            .build()
    } else {
        let glass = config.as_ref().is_some_and(|c| c.glass && c.performance != "low");
        let mut b = look(WebviewWindowBuilder::new(handle, &label, WebviewUrl::App("index.html?panel".into())), &title, (wide, high)).decorations(false).transparent(true).shadow(false).focusable(kind != "answer");
        if glass {
            b = b.effects(WindowEffectsConfig { effects: vec![WindowEffect::Acrylic], state: None, radius: None, interactive: false, color: Some(tauri::window::Color(5, 13, 25, 178)) });
        }
        b.build()
    };
    let window = window.map_err(|e| {
        panels.lock().list.retain(|p| p.label != label);
        e.to_string()
    })?;
    give(handle, &window, (x, y), ((wide * scale) as u32, (high * scale) as u32));
    if kind == "web" {
        let _ = window.show();
    }
    Ok(())
}

/// Sets place and size, and remembers that JARVIS did it.
fn give(handle: &AppHandle, w: &WebviewWindow, at: (i32, i32), size: (u32, u32)) {
    handle.state::<Panels>().lock().given.insert(w.label().into(), size);
    let _ = w.set_position(PhysicalPosition { x: at.0, y: at.1 });
    let _ = w.set_size(PhysicalSize { width: size.0, height: size.1 });
    let _ = w.set_position(PhysicalPosition { x: at.0, y: at.1 });
}

/// The screen a window is on.
fn area_of(w: &WebviewWindow) -> Option<(RECT, f64)> {
    let m = w.current_monitor().ok().flatten()?;
    let a = m.work_area();
    Some((RECT { left: a.position.x, top: a.position.y, right: a.position.x + a.size.width as i32, bottom: a.position.y + a.size.height as i32 }, m.scale_factor()))
}

/// Does something to the panel in front. Returns false when there is none, or it isn't about panels.
pub fn act(handle: &AppHandle, what: &str) -> bool {
    let panels = handle.state::<Panels>();
    match what {
        "again" => {
            let closed = panels.lock().closed.clone();
            return closed.map(|content| open(handle, content)).is_some();
        }
        "hide" | "close all" | "tile" => {
            let labels: Vec<String> = panels.lock().list.iter().filter(|p| what != "hide" || !p.pinned).map(|p| p.label.clone()).collect();
            let windows: Vec<WebviewWindow> = labels.iter().filter_map(|l| handle.get_webview_window(l)).collect();
            if what != "tile" {
                windows.iter().for_each(|w| drop(w.close()));
            } else if let Some((a, _)) = windows.first().and_then(area_of) {
                let n = windows.len() as i32;
                let columns = if n <= 1 { 1 } else if n <= 4 { 2 } else { 3 };
                let (cw, ch) = ((a.right - a.left) / columns, (a.bottom - a.top) / ((n + columns - 1) / columns));
                for (i, w) in windows.iter().enumerate() {
                    let i = i as i32;
                    panels.lock().list.iter_mut().filter(|p| p.label == w.label()).for_each(|p| p.sized = true);
                    give(handle, w, (a.left + i % columns * cw + 8, a.top + i / columns * ch + 8), ((cw - 16) as u32, (ch - 16) as u32));
                }
            }
            return !labels.is_empty();
        }
        _ => {}
    }
    let front = panels.lock().list.last().map(|p| p.label.clone());
    front.is_some_and(|label| act_on(handle, &label, what))
}

fn act_on(handle: &AppHandle, label: &str, what: &str) -> bool {
    let panels = handle.state::<Panels>();
    let Some(w) = handle.get_webview_window(label) else { return false };
    let content = panels.lock().list.iter().find(|p| p.label == label).map(|p| p.content.clone()).unwrap_or_default();
    match what {
        "close" => drop(w.close()),
        "keep" | "unpin" => {
            let on = what == "keep";
            panels.lock().list.iter_mut().filter(|p| p.label == label).for_each(|p| p.pinned = on);
            if content["kind"] == "web" {
                let _ = w.set_always_on_top(on);
            }
            let _ = handle.emit_to(label, "panel-pinned", on);
        }
        "full screen" => drop(w.set_fullscreen(!w.is_fullscreen().unwrap_or(false))),
        "smaller" if w.is_fullscreen().unwrap_or(false) => drop(w.set_fullscreen(false)),
        "bigger" | "smaller" | "left" | "right" | "top" | "bottom" | "middle" => {
            let (Some(r), Some((a, _))) = (rect(&w), area_of(&w)) else { return true };
            let grow = match what { "bigger" => 1.25, "smaller" => 0.8, _ => 1.0 };
            let (wide, high) = ((f64::from(r.right - r.left) * grow) as i32, (f64::from(r.bottom - r.top) * grow) as i32);
            let (wide, high) = (wide.min(a.right - a.left - 16), high.min(a.bottom - a.top - 16));
            let (cx, cy) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
            let (x, y) = match what {
                "left" => (a.left + 18, r.top),
                "right" => (a.right - wide - 18, r.top),
                "top" => (r.left, a.top + 18),
                "bottom" => (r.left, a.bottom - high - 18),
                "middle" => ((a.left + a.right - wide) / 2, (a.top + a.bottom - high) / 2),
                _ => (cx - wide / 2, cy - high / 2),
            };
            if grow != 1.0 {
                panels.lock().list.iter_mut().filter(|p| p.label == label).for_each(|p| p.sized = true);
                let _ = handle.emit_to(label, "panel-do", what);
            }
            give(handle, &w, (x.clamp(a.left, (a.right - wide).max(a.left)), y.clamp(a.top, (a.bottom - high).max(a.top))), (wide as u32, high as u32));
        }
        "back" | "forward" if content["kind"] == "web" => drop(w.eval(format!("history.{what}()"))),
        "return" => {
            match content["kind"].as_str() {
                Some("web") => drop(desktop::browse(w.url().ok().as_ref().map_or("", |u| u.as_str()))),
                Some("window") => {
                    let source = content["handle"].as_i64().unwrap_or(0) as isize;
                    if let Some(s) = desktop::windows().into_iter().find(|s| s.handle == source) {
                        desktop::focus(&s);
                    }
                }
                _ => return true,
            }
            let _ = w.close();
        }
        "copy" | "collapse" | "expand" => drop(handle.emit_to(label, "panel-do", what)),
        _ => return false,
    }
    true
}

/// A panel's window is gone, however that came about.
pub fn gone(handle: &AppHandle, label: &str) {
    if label == "hands" {
        jarvis_core::input::hand_gone();
        let _ = handle.emit("stage", false);
        return;
    }
    if let Some(panels) = handle.try_state::<Panels>() {
        let mut inner = panels.lock();
        if let Some(i) = inner.list.iter().position(|p| p.label == label) {
            let p = inner.list.remove(i);
            inner.closed = Some(p.content);
        }
        inner.given.remove(label);
    }
}

pub fn resized(handle: &AppHandle, label: &str, size: PhysicalSize<u32>) {
    if let Some(panels) = handle.try_state::<Panels>() {
        let mut inner = panels.lock();
        // A few pixels off is rounding, not a hand.
        let own = inner.given.get(label).is_none_or(|g| g.0.abs_diff(size.width) < 4 && g.1.abs_diff(size.height) < 4);
        if !own {
            inner.list.iter_mut().filter(|p| p.label == label).for_each(|p| p.sized = true);
        }
    }
}

pub fn fronted(handle: &AppHandle, label: &str) {
    if let Some(panels) = handle.try_state::<Panels>() {
        let mut inner = panels.lock();
        if let Some(i) = inner.list.iter().position(|p| p.label == label) {
            let p = inner.list.remove(i);
            inner.list.push(p);
        }
    }
}

#[tauri::command(async)]
pub fn open_panel(handle: AppHandle, task: i64, title: String) {
    open(&handle, json!({ "kind": "answer", "task": task, "title": title.chars().take(60).collect::<String>() }));
}

/// What the calling panel should show.
#[tauri::command(async)]
pub fn panel_info(window: WebviewWindow, handle: AppHandle) -> Result<Value, String> {
    let panels = handle.state::<Panels>();
    let inner = panels.lock();
    let p = inner.list.iter().find(|p| p.label == window.label()).ok_or("This panel is closed.")?;
    Ok(json!({ "content": p.content, "pinned": p.pinned, "glass": config(&handle).is_some_and(|c| c.glass && c.performance != "low") }))
}

/// The panel tells how much room its content needs. It follows until the owner has chosen a size.
#[tauri::command(async)]
pub fn panel_fit(window: WebviewWindow, handle: AppHandle, height: f64) -> Result<(), String> {
    let panels = handle.state::<Panels>();
    let free = panels.lock().list.iter().any(|p| p.label == window.label() && !p.sized);
    let (Some((a, scale)), Ok(at), Ok(size)) = (area_of(&window), window.outer_position(), window.outer_size()) else { return Ok(()) };
    if free && height.is_finite() {
        let high = ((height.clamp(60.0, 4000.0) * scale) as i32).min((a.bottom - a.top) * 4 / 5);
        // Grows downwards, and up again when it would leave the screen.
        give(&handle, &window, (at.x, at.y.min(a.bottom - high - 12).max(a.top + 8)), (size.width, high as u32));
    }
    if !window.is_visible().unwrap_or(true) {
        let _ = window.show();
    }
    Ok(())
}

#[tauri::command(async)]
pub fn panel_act(window: WebviewWindow, handle: AppHandle, what: String) -> bool {
    act_on(&handle, window.label(), &what)
}

#[tauri::command(async)]
pub fn panel_front(window: WebviewWindow, handle: AppHandle) {
    fronted(&handle, window.label());
}

/// Places the live view inside the calling panel. Returns the size of what it shows, or nothing when that window is gone.
#[tauri::command(async)]
pub fn panel_mirror(window: WebviewWindow, handle: AppHandle, x: f64, y: f64, w: f64, h: f64, visible: bool) -> Result<Option<(i32, i32)>, String> {
    let scale = window.scale_factor().map_err(|e| e.to_string())?;
    let own = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
    let panels = handle.state::<Panels>();
    let mut inner = panels.lock();
    let p = inner.list.iter_mut().find(|p| p.label == window.label()).ok_or("This panel is closed.")?;
    if p.mirror.is_none() {
        p.mirror = Mirror::new(own, p.content["handle"].as_i64().unwrap_or(0) as isize).ok();
    }
    let Some(m) = p.mirror.as_ref().filter(|m| m.alive()) else { return Ok(None) };
    let px = |v: f64| (v * scale).round() as i32;
    m.place(RECT { left: px(x), top: px(y), right: px(x + w), bottom: px(y + h) }, visible)?;
    Ok(Some(m.size()))
}

/// A click or a turn of the wheel in the live view, at parts of its width and height.
#[tauri::command(async)]
pub fn panel_touch(window: WebviewWindow, handle: AppHandle, x: f64, y: f64, how: String, steps: i32) -> Result<(), String> {
    let (source, size) = {
        let panels = handle.state::<Panels>();
        let inner = panels.lock();
        let m = inner.list.iter().find(|p| p.label == window.label()).and_then(|p| p.mirror.as_ref()).ok_or("There is no live view here.")?;
        (m.source, m.size())
    };
    // The panel lies on top of everything, also of the window it shows.
    let covers = { let _pixels = Pixels::real(); mirror::behind(source, size, x, y).zip(rect(&window)).is_some_and(|(p, r)| jarvis_core::screen::holds(&r, p)) };
    if covers {
        let _ = window.set_ignore_cursor_events(true);
    }
    let done = mirror::act(source, size, x, y, &how, steps);
    if covers {
        let _ = window.set_ignore_cursor_events(false);
    }
    done
}

/// The picture of a picture panel.
#[tauri::command(async)]
pub fn panel_picture(window: WebviewWindow, handle: AppHandle) -> Result<Response, String> {
    let path = handle.state::<Panels>().lock().list.iter().find(|p| p.label == window.label()).and_then(|p| p.content["path"].as_str().map(std::path::PathBuf::from)).ok_or("There is no picture here.")?;
    let size = std::fs::metadata(&path).map_err(|_| "That picture is gone.")?.len();
    if size > 40 << 20 || !desktop::viewable(&path) {
        return Err("That picture is too large to show here.".into());
    }
    std::fs::read(path).map(Response::new).map_err(|e| format!("The picture could not be read: {e}"))
}

/// Every panel with its place, for moving them by hand in the air.
#[tauri::command(async)]
pub fn panels(handle: AppHandle) -> Vec<Shown> {
    let list: Vec<(String, Value)> = handle.state::<Panels>().lock().list.iter().map(|p| (p.label.clone(), p.content.clone())).collect();
    list.into_iter().filter_map(|(label, c)| {
        let r = rect(&handle.get_webview_window(&label)?)?;
        Some(Shown { label, kind: c["kind"].as_str()?.into(), title: c["title"].as_str().unwrap_or("").into(), x: r.left, y: r.top, w: (r.right - r.left) as u32, h: (r.bottom - r.top) as u32 })
    }).collect()
}

/// Moves and resizes a panel from the hand window. Only panels can be moved this way.
#[tauri::command(async)]
pub fn panel_move(handle: AppHandle, label: String, x: i32, y: i32, w: u32, h: u32) -> Result<(), String> {
    let known = { let panels = handle.state::<Panels>(); let mut inner = panels.lock(); inner.list.iter_mut().find(|p| p.label == label).map(|p| p.sized = true).is_some() };
    let window = handle.get_webview_window(&label).filter(|_| known).ok_or("That panel is closed.")?;
    let size = window.outer_size().map_err(|e| e.to_string())?;
    if (size.width, size.height) != (w, h) {
        give(&handle, &window, (x, y), (w.clamp(160, 6000), h.clamp(80, 4000)));
    } else {
        let _ = window.set_position(PhysicalPosition { x, y });
    }
    Ok(())
}

#[tauri::command(async)]
pub fn panel_close(handle: AppHandle, label: String) -> bool {
    let known = handle.state::<Panels>().lock().list.iter().any(|p| p.label == label);
    known && act_on(&handle, &label, "close")
}

/// Opens the hand window, or closes it, which also turns the camera off.
pub fn hands(handle: &AppHandle, mode: &str) {
    let (handle, mode) = (handle.clone(), mode.to_string());
    std::thread::spawn(move || {
        if let Some(old) = handle.get_webview_window("hands") {
            let _ = old.close();
            // The camera has to be let go of before another window can take it.
            for _ in 0..40 {
                if handle.get_webview_window("hands").is_none() { break }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        if mode == "off" || !config(&handle).is_some_and(|c| c.hands_enabled) {
            return;
        }
        let air = mode == "air";
        let Some((area, scale)) = working_screen(&handle) else { return };
        let b = WebviewWindowBuilder::new(&handle, "hands", WebviewUrl::App(format!("index.html?hands-{mode}").into()))
            .title("JARVIS hands").decorations(false).skip_taskbar(!air).always_on_top(!air).focusable(air).focused(air).theme(Some(tauri::Theme::Dark))
            .inner_size(if air { 1280.0 } else { 248.0 }, if air { 800.0 } else { 186.0 }).visible(false);
        match b.build() {
            Ok(w) => {
                let small = ((248.0 * scale) as i32, (186.0 * scale) as i32);
                let _ = w.set_position(PhysicalPosition { x: area.left + if air { 0 } else { 14 }, y: if air { area.top } else { area.bottom - small.1 - 14 } });
                if air { let _ = w.set_fullscreen(true); }
                let _ = w.show();
            }
            Err(e) => drop(handle.emit("problem", format!("The hand window could not be opened: {e}"))),
        }
    });
}

#[tauri::command(async)]
pub fn hands_open(handle: AppHandle, mode: String) {
    hands(&handle, if mode == "air" { "air" } else { "desk" });
}

#[tauri::command(async)]
pub fn hands_close(handle: AppHandle) {
    hands(&handle, "off");
}

/// Moves the mouse to a part of the screen, from 0 to 1. Works only for the hand window, and only while hand control is on.
#[tauri::command(async)]
pub fn hand_mouse(window: WebviewWindow, handle: AppHandle, x: f64, y: f64, act: String) -> Result<(i32, i32), String> {
    if window.label() != "hands" || !config(&handle).is_some_and(|c| c.hands_enabled && !c.automation_paused) {
        return Err("Hand control is off.".into());
    }
    let m = window.current_monitor().ok().flatten().ok_or("Windows lists no screen.")?;
    let part = |v: f64, from: i32, size: u32| from + (v.clamp(0.0, 1.0) * f64::from(size - 1)) as i32;
    let (px, py) = (part(x, m.position().x, m.size().width), part(y, m.position().y, m.size().height));
    jarvis_core::input::by_hand(windows::Win32::Foundation::POINT { x: px, y: py }, &act)?;
    Ok((px, py))
}

/// The nearest place where a window lies wholly inside an area.
fn within(at: PhysicalPosition<i32>, size: PhysicalSize<u32>, area: tauri::PhysicalRect<i32, u32>) -> PhysicalPosition<i32> {
    let keep = |v: i32, len: u32, from: i32, room: u32| v.min(from + room as i32 - len as i32).max(from);
    PhysicalPosition { x: keep(at.x, size.width, area.position.x, area.size.width), y: keep(at.y, size.height, area.position.y, area.size.height) }
}

/// Lets a small companion glide to a point and back, or follow the mouse. Runs only while it is needed.
pub fn follow(handle: &AppHandle) {
    let handle = handle.clone();
    std::thread::spawn(move || {
        let _pixels = Pixels::real();
        let app = handle.state::<App>();
        if app.following.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        let mut at: Option<(f64, f64)> = None;
        let mut still = 0u32;
        loop {
            let (Some(w), Some(c)) = (handle.get_webview_window("companion"), config(&handle)) else { break };
            let errand = app.errand.lock().unwrap_or_else(|e| e.into_inner()).filter(|(_, until)| *until > std::time::Instant::now() && c.companion_size != "full").map(|(p, _)| p);
            let mouse = c.companion_size == "cursor";
            let visible = w.is_visible().unwrap_or(false);
            if !visible || (!mouse && errand.is_none()) || app.held.load(std::sync::atomic::Ordering::SeqCst) {
                if mouse && visible {
                    // Something in it waits for a click, so it stays where it is, with all its buttons on the screen.
                    if let (Ok(p), Ok(s)) = (w.outer_position(), w.outer_size()) {
                        // The screen its corner is on, which is where the owner is looking, even if a card has made it reach into the next one.
                        let here = |m: &tauri::Monitor| (m.position().x..m.position().x + m.size().width as i32).contains(&p.x) && (m.position().y..m.position().y + m.size().height as i32).contains(&p.y);
                        let screen = w.available_monitors().unwrap_or_default().into_iter().find(here).or_else(|| w.current_monitor().ok().flatten());
                        if let Some(put) = screen.map(|m| within(p, s, *m.work_area())).filter(|put| *put != p) {
                            app.placed(put);
                            let _ = w.set_position(put);
                        }
                    }
                    std::thread::sleep(Duration::from_millis(120));
                    at = None;
                    continue;
                }
                break;
            }
            let (Ok(p), Ok(s)) = (w.outer_position(), w.outer_size()) else { break };
            let scale = w.scale_factor().unwrap_or(1.0);
            let from = at.unwrap_or((f64::from(p.x), f64::from(p.y)));
            let Some(aim) = errand.or_else(|| jarvis_core::screen::pointer().map(|p| (p.x, p.y))) else {
                // Windows hides the mouse while it asks for an administrator or is locked. It comes back.
                std::thread::sleep(Duration::from_millis(250));
                continue;
            };
            // Beside the pointer, on the side with room.
            let (dx, dy) = (18.0 * scale, 16.0 * scale);
            let mut to = (f64::from(aim.0) + dx, f64::from(aim.1) + dy);
            if let Some(m) = w.available_monitors().unwrap_or_default().iter().find(|m| (m.position().x..m.position().x + m.size().width as i32).contains(&aim.0) && (m.position().y..m.position().y + m.size().height as i32).contains(&aim.1)) {
                let (right, bottom) = (f64::from(m.position().x + m.size().width as i32), f64::from(m.position().y + m.size().height as i32));
                if to.0 + f64::from(s.width) > right { to.0 = f64::from(aim.0) - dx - f64::from(s.width); }
                if to.1 + f64::from(s.height) > bottom { to.1 = f64::from(aim.1) - dy - f64::from(s.height); }
            }
            let next = (from.0 + (to.0 - from.0) * 0.28, from.1 + (to.1 - from.1) * 0.28);
            let moved = (next.0 - from.0).abs() + (next.1 - from.1).abs();
            if moved > 0.4 {
                app.placed(PhysicalPosition { x: next.0.round() as i32, y: next.1.round() as i32 });
                let _ = w.set_position(PhysicalPosition { x: next.0.round() as i32, y: next.1.round() as i32 });
                still = 0;
            } else {
                still += 1;
            }
            at = Some(next);
            // A resting mouse needs no 60 looks a second.
            std::thread::sleep(Duration::from_millis(if still > 40 { 60 } else { 15 }));
        }
        app.following.store(false, std::sync::atomic::Ordering::SeqCst);
        // Home again after an errand.
        if config(&handle).is_some_and(|c| c.companion_size == "small") {
            crate::place_companion(&handle);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_waiting_companion_has_all_its_buttons_on_the_screen() {
        let area = tauri::PhysicalRect { position: PhysicalPosition { x: -1920, y: 0 }, size: PhysicalSize { width: 1920, height: 1040 } };
        let at = |x, y| { let p = within(PhysicalPosition { x, y }, PhysicalSize { width: 500, height: 200 }, area); (p.x, p.y) };
        assert_eq!(at(-900, 300), (-900, 300));
        assert_eq!(at(-40, 1030), (-500, 840));
        assert_eq!(at(-2000, -10), (-1920, 0));
    }

    #[test]
    fn a_new_panel_stays_clear_of_the_others_and_of_the_mouse() {
        let area = RECT { left: 0, top: 0, right: 1920, bottom: 1160 };
        let size = (560, 420);
        let mut taken = vec![RECT { left: 740, top: 1080, right: 1180, bottom: 1150 }];
        let over = |a: &RECT, b: &RECT| a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
        for n in 0..4 {
            let (x, y) = spot(size, area, &taken, Some((960, 500)));
            let r = RECT { left: x, top: y, right: x + size.0, bottom: y + size.1 };
            assert!(x >= 0 && y >= 0 && r.right <= 1920 && r.bottom <= 1160);
            assert!(!taken.iter().any(|t| over(t, &r)), "panel {n} at {x},{y} covers another");
            assert!(!(r.left..r.right).contains(&960) || !(r.top..r.bottom).contains(&500), "panel {n} is under the mouse");
            taken.push(r);
        }
        // A screen to the left, and a panel larger than the screen.
        let (x, _) = spot((3000, 2000), RECT { left: -1280, top: 0, right: 0, bottom: 700 }, &[], None);
        assert_eq!(x, -1262);
    }
}
