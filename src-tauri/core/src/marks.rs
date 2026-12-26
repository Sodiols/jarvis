//! Highlights drawn over other programs. One small see-through window that never takes the mouse or keyboard.
use crate::{
    desktop::{self, Window},
    screen::{Canvas, Pixels},
};
use std::{
    result::Result::Ok,
    sync::{
        mpsc::{self, RecvTimeoutError, Sender},
        Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::w,
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
        Graphics::{
            Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION},
            GdiPlus::{self, *},
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, PeekMessageW, RegisterClassW, ShowWindow, UpdateLayeredWindow, MSG, PM_REMOVE,
            SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
        },
    },
};

const SHOWN_FOR: Duration = Duration::from_secs(15);
/// Room around the outlines for the label and arrow.
const ROOM: i32 = 64;

#[derive(Clone)]
pub struct Mark {
    pub rect: RECT,
    pub label: String,
}

enum Order {
    Keep,
    Clear,
}

/// Finds the marked things again. None means they are gone.
type Again = Box<dyn Fn() -> Option<Vec<Mark>> + Send>;

#[derive(Default)]
pub struct Marks(Mutex<Option<Sender<Order>>>);

impl Marks {
    /// Draws marks over a window, and follows it until they are cleared, gone or no longer needed.
    pub fn show(&self, window: &Window, marks: Vec<Mark>, again: Again) -> Result<(), String> {
        self.clear();
        let (send, orders) = mpsc::channel();
        let (ready, drawn) = mpsc::channel();
        let window = window.clone();
        thread::spawn(move || {
            let _pixels = Pixels::real();
            let mut layer = match Layer::new() {
                Ok(layer) => layer,
                Err(e) => return drop(ready.send(Err(e))),
            };
            let _ = ready.send(layer.draw(&marks));
            follow(&mut layer, &window, marks, &again, &orders);
        });
        drawn.recv_timeout(Duration::from_secs(3)).map_err(|_| "The highlight took too long to draw.".to_string())??;
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(send);
        Ok(())
    }

    /// Returns whether there was anything to clear.
    pub fn clear(&self) -> bool {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take().is_some_and(|s| s.send(Order::Clear).is_ok())
    }

    /// Leaves the marks up until they are cleared.
    pub fn keep(&self) -> bool {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.send(Order::Keep).is_ok())
    }
}

fn follow(layer: &mut Layer, window: &Window, mut marks: Vec<Mark>, again: &Again, orders: &mpsc::Receiver<Order>) {
    let mut until = Some(Instant::now() + SHOWN_FOR);
    let mut place = desktop::place(window.handle);
    let mut checked = Instant::now();
    loop {
        layer.pump();
        match orders.recv_timeout(Duration::from_millis(120)) {
            Ok(Order::Keep) => until = None,
            Ok(Order::Clear) | Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {}
        }
        if until.is_some_and(|end| Instant::now() > end) {
            return;
        }
        let front = desktop::active();
        let now = desktop::place(window.handle);
        let covered = front.is_none_or(|f| f.handle != window.handle);
        layer.visible(!covered && now.is_some());
        if covered {
            // Closed for good, rather than just behind something else.
            if now.is_none() { return } else { continue }
        }
        if let (Some(was), Some(is)) = (place, now) {
            let (dx, dy) = (is.left - was.left, is.top - was.top);
            if (dx, dy) != (0, 0) {
                for m in &mut marks {
                    m.rect = RECT { left: m.rect.left + dx, top: m.rect.top + dy, right: m.rect.right + dx, bottom: m.rect.bottom + dy };
                }
                let _ = layer.draw(&marks);
            }
        }
        place = now;
        // Scrolling moves things inside the window, so look again now and then.
        if checked.elapsed() > Duration::from_millis(1200) {
            match again() {
                Some(new) => {
                    if new.iter().map(|m| m.rect).ne(marks.iter().map(|m| m.rect)) {
                        marks = new;
                        let _ = layer.draw(&marks);
                    }
                }
                None => return,
            }
            checked = Instant::now();
        }
    }
}

struct Layer {
    window: HWND,
    shown: bool,
    gdiplus: usize,
}

unsafe extern "system" fn ignore(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    DefWindowProcW(h, m, w, l)
}

impl Layer {
    fn new() -> Result<Layer, String> {
        unsafe {
            let mut gdiplus = 0;
            let start = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
            if GdiplusStartup(&mut gdiplus, &start, std::ptr::null_mut()) != GdiPlus::Ok {
                return Err("Windows would not start drawing.".into());
            }
            let instance = GetModuleHandleW(None).map_err(|e| e.message())?;
            // Registering twice fails harmlessly.
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(ignore), hInstance: instance.into(), lpszClassName: w!("JarvisMarks"), ..Default::default() });
            let window = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("JarvisMarks"), w!("JARVIS highlight"), WS_POPUP, 0, 0, 1, 1, None, None, Some(instance.into()), None,
            ).map_err(|e| e.message())?;
            Ok(Layer { window, shown: false, gdiplus })
        }
    }

    fn pump(&self) {
        unsafe {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, Some(self.window), 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
        }
    }

    fn visible(&mut self, on: bool) {
        if on != self.shown {
            unsafe {
                let _ = ShowWindow(self.window, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
            self.shown = on;
        }
    }

    fn draw(&mut self, marks: &[Mark]) -> Result<(), String> {
        let edge = |f: fn(&RECT) -> i32, max: bool| marks.iter().map(|m| f(&m.rect)).reduce(|a, b| if max { a.max(b) } else { a.min(b) });
        let (Some(l), Some(t), Some(r), Some(b)) = (edge(|r| r.left, false), edge(|r| r.top, false), edge(|r| r.right, true), edge(|r| r.bottom, true)) else {
            return Err("There is nothing to highlight.".into());
        };
        // Wide enough for a label next to a tiny icon.
        let (x, y, width, height) = (l - ROOM, t - ROOM, (r - l + 2 * ROOM).max(360), b - t + 2 * ROOM);
        let canvas = Canvas::new(width, height)?;
        unsafe {
            let (mut bitmap, mut g) = (std::ptr::null_mut(), std::ptr::null_mut());
            GdipCreateBitmapFromScan0(width, height, width * 4, PIXEL_FORMAT_PARGB, Some(canvas.bits()), &mut bitmap);
            GdipGetImageGraphicsContext(bitmap.cast(), &mut g);
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);
            for m in marks {
                let b = RectF { X: (m.rect.left - x - 5) as f32, Y: (m.rect.top - y - 5) as f32, Width: (m.rect.right - m.rect.left + 10) as f32, Height: (m.rect.bottom - m.rect.top + 10) as f32 };
                outline(g, b, 9.0, 0x5569DDF5);
                outline(g, b, 3.0, 0xFF69DDF5);
                // The label goes below, or above when the thing is near the bottom of the screen area.
                label(g, &m.label, b);
            }
            GdipDeleteGraphics(g);
            GdipDisposeImage(bitmap.cast());
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
            UpdateLayeredWindow(self.window, None, Some(&POINT { x, y }), Some(&SIZE { cx: width, cy: height }), Some(canvas.dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA)
                .map_err(|e| format!("The highlight could not be drawn: {}", e.message()))?;
        }
        self.visible(true);
        Ok(())
    }
}

/// GDI+'s number for 32-bit colour with transparency already multiplied in, which layered windows need.
const PIXEL_FORMAT_PARGB: i32 = 0x000E_200B;

unsafe fn outline(g: *mut GpGraphics, b: RectF, thick: f32, color: u32) {
    let (mut path, mut pen) = (std::ptr::null_mut(), std::ptr::null_mut());
    let d = 14f32.min(b.Width).min(b.Height);
    GdipCreatePath(FillModeAlternate, &mut path);
    GdipAddPathArc(path, b.X, b.Y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, b.X + b.Width - d, b.Y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, b.X + b.Width - d, b.Y + b.Height - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, b.X, b.Y + b.Height - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    GdipCreatePen1(color, thick, UnitPixel, &mut pen);
    GdipDrawPath(g, pen, path);
    GdipDeletePen(pen);
    GdipDeletePath(path);
}

/// A small sign under the outline, with an arrow pointing up at it.
unsafe fn label(g: *mut GpGraphics, text: &str, b: RectF) {
    let words: Vec<u16> = text.chars().take(40).collect::<String>().encode_utf16().collect();
    if words.is_empty() {
        return;
    }
    let (mut family, mut font, mut dark, mut light, mut edge) = (std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
    GdipCreateFontFamilyFromName(w!("Segoe UI"), std::ptr::null_mut(), &mut family);
    GdipCreateFont(family, 16.0, FontStyleBold.0, UnitPixel, &mut font);
    GdipCreateSolidFill(0xF2061222, &mut dark);
    GdipCreateSolidFill(0xFFEAF2F8, &mut light);
    GdipCreateSolidFill(0xFF69DDF5, &mut edge);
    let mut size = RectF::default();
    let whole = RectF { X: 0.0, Y: 0.0, Width: 600.0, Height: 40.0 };
    GdipMeasureString(g, windows::core::PCWSTR(words.as_ptr()), words.len() as i32, font, &whole, std::ptr::null(), &mut size, std::ptr::null_mut(), std::ptr::null_mut());
    let (x, y) = (b.X.max(4.0), b.Y + b.Height + 16.0);
    let tip = x + 18.0;
    let arrow = [PointF { X: tip - 9.0, Y: y }, PointF { X: tip, Y: y - 12.0 }, PointF { X: tip + 9.0, Y: y }];
    GdipFillPolygon(g, edge.cast(), arrow.as_ptr(), 3, FillModeAlternate);
    GdipFillRectangle(g, edge.cast(), x - 1.5, y - 1.5, size.Width + 15.0, 31.0);
    GdipFillRectangle(g, dark.cast(), x, y, size.Width + 12.0, 28.0);
    let at = RectF { X: x + 6.0, Y: y + 3.0, Width: size.Width + 6.0, Height: 26.0 };
    GdipDrawString(g, windows::core::PCWSTR(words.as_ptr()), words.len() as i32, font, &at, std::ptr::null(), light.cast());
    for brush in [dark, light, edge] {
        GdipDeleteBrush(brush.cast());
    }
    GdipDeleteFont(font);
    GdipDeleteFontFamily(family);
}

impl Drop for Layer {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.window);
            GdiplusShutdown(self.gdiplus);
        }
    }
}
