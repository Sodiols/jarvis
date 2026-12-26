//! A live view of another program's window inside one of JARVIS's own. Windows' compositor draws it, as it does for the
//! previews in the taskbar, so it costs next to nothing and is never a still picture.
use crate::{
    desktop::{self, Window},
    input::{self, How},
    screen::Pixels,
    tools::{Fail, Token},
};
use std::time::Duration;
use windows::{
    core::BOOL,
    Win32::{
        Foundation::{HWND, POINT, RECT},
        Graphics::Dwm::{
            DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail, DwmUpdateThumbnailProperties, DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_SOURCECLIENTAREAONLY,
            DWM_TNP_VISIBLE,
        },
        UI::WindowsAndMessaging::{GetWindowRect, IsIconic, IsWindow, ShowWindow, SW_SHOWNOACTIVATE},
    },
};

pub struct Mirror {
    id: isize,
    pub source: isize,
}

impl Mirror {
    /// Shows a window inside another. Nothing is visible until `place`.
    pub fn new(inside: isize, source: isize) -> Result<Mirror, String> {
        let (dest, from) = (HWND(inside as *mut _), HWND(source as *mut _));
        unsafe {
            if !IsWindow(Some(from)).as_bool() {
                return Err("That window is gone.".into());
            }
            // A minimized window has no picture. This brings it back without taking the keyboard.
            if IsIconic(from).as_bool() {
                let _ = ShowWindow(from, SW_SHOWNOACTIVATE);
            }
            let id = DwmRegisterThumbnail(dest, from).map_err(|e| format!("Windows would not show that window live: {}", e.message()))?;
            Ok(Mirror { id, source })
        }
    }

    /// The size of what is shown, in real pixels.
    pub fn size(&self) -> (i32, i32) {
        unsafe { DwmQueryThumbnailSourceSize(self.id) }.map_or((0, 0), |s| (s.cx, s.cy))
    }

    /// Where in the window it is drawn, in real pixels.
    pub fn place(&self, at: RECT, visible: bool) -> Result<(), String> {
        let how = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY | DWM_TNP_SOURCECLIENTAREAONLY,
            rcDestination: at,
            opacity: 255,
            fVisible: BOOL::from(visible),
            fSourceClientAreaOnly: false.into(),
            ..Default::default()
        };
        unsafe { DwmUpdateThumbnailProperties(self.id, &how) }.map_err(|e| e.message())
    }

    pub fn alive(&self) -> bool {
        unsafe { IsWindow(Some(HWND(self.source as *mut _))) }.as_bool()
    }
}

impl Drop for Mirror {
    fn drop(&mut self) {
        unsafe {
            let _ = DwmUnregisterThumbnail(self.id);
        }
    }
}

/// The real place behind a point in the live view, given as parts of its width and height from 0 to 1.
pub fn behind(source: isize, shown: (i32, i32), x: f64, y: f64) -> Option<POINT> {
    let mut whole = RECT::default();
    unsafe { GetWindowRect(HWND(source as *mut _), &mut whole) }.ok()?;
    let seen = desktop::place(source)?;
    // The view may or may not include the invisible border around a window. Its size tells which.
    let near = |r: &RECT| (r.right - r.left - shown.0).abs() + (r.bottom - r.top - shown.1).abs();
    let r = if near(&seen) <= near(&whole) { seen } else { whole };
    Some(POINT { x: r.left + (f64::from(r.right - r.left) * x.clamp(0.0, 1.0)) as i32, y: r.top + (f64::from(r.bottom - r.top) * y.clamp(0.0, 1.0)) as i32 })
}

/// Passes a click or a turn of the wheel in the live view on to the real window. The owner did this by hand, so it needs
/// no question, but the places that are off limits stay so.
pub fn act(source: isize, shown: (i32, i32), x: f64, y: f64, how: &str, steps: i32) -> Result<(), String> {
    let _pixels = Pixels::real();
    let window: Window = desktop::windows().into_iter().find(|w| w.handle == source).ok_or("That window is gone.")?;
    let how = How::read(how).filter(|h| !matches!(h, How::Drag)).ok_or("The live view can't do that.")?;
    let at = behind(source, shown, x, y).ok_or("That window can't be reached right now.")?;
    input::mouse(&window, at, &how, None, steps.clamp(1, 10), &Token::new(Duration::from_secs(5))).map_err(|e| match e {
        Fail::Error(why, next) => format!("{why} {next}"),
        _ => "It took too long.".into(),
    })
}
