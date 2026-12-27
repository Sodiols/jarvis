//! Notices the owner's own hands on the mouse and keyboard while JARVIS uses them. Only that something was used is
//! counted, never which key, and only while JARVIS is acting.
use std::sync::{atomic::{AtomicI32, AtomicU64, Ordering::SeqCst}, mpsc, Mutex, OnceLock};
use windows::{
    core::w,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Input::{GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTDEVICE_FLAGS, RAWINPUTHEADER, RIDEV_INPUTSINK, RIDEV_REMOVE, RID_INPUT, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE},
            WindowsAndMessaging::{CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW, HWND_MESSAGE, MSG, WINDOW_EX_STYLE, WM_INPUT, WNDCLASSW, WS_POPUP},
        },
    },
};

/// Every press and movement JARVIS makes carries this mark, so it is never taken for the owner's.
pub const OURS: usize = 0x4A52_5653;
/// How far the mouse has to go before it counts. A bump of the table doesn't.
const NUDGE: i32 = 10;

static USED: AtomicU64 = AtomicU64::new(0);
static MOVED: AtomicI32 = AtomicI32::new(0);
static WATCHERS: Mutex<usize> = Mutex::new(0);

/// How often the owner has used the mouse or keyboard while somebody watched.
pub fn used() -> u64 {
    USED.load(SeqCst)
}

/// Counts for as long as it lives.
pub struct Watch(bool);

impl Watch {
    pub fn start() -> Watch {
        let mut n = WATCHERS.lock().unwrap_or_else(|e| e.into_inner());
        *n += 1;
        Watch(*n > 1 || window().is_some_and(|w| register(RIDEV_INPUTSINK, HWND(w as *mut _))))
    }
    /// False when Windows won't tell, as on a desktop nobody sees.
    pub fn works(&self) -> bool {
        self.0
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let mut n = WATCHERS.lock().unwrap_or_else(|e| e.into_inner());
        *n -= 1;
        if *n == 0 {
            register(RIDEV_REMOVE, HWND::default());
        }
    }
}

fn register(flags: RAWINPUTDEVICE_FLAGS, window: HWND) -> bool {
    // Mouse and keyboard, by their numbers in the USB standard.
    let devices = [2u16, 6].map(|usage| RAWINPUTDEVICE { usUsagePage: 1, usUsage: usage, dwFlags: flags, hwndTarget: window });
    unsafe { RegisterRawInputDevices(&devices, size_of::<RAWINPUTDEVICE>() as u32) }.is_ok()
}

/// The hidden window that Windows reports to. Made once.
fn window() -> Option<isize> {
    static WINDOW: OnceLock<Option<isize>> = OnceLock::new();
    *WINDOW.get_or_init(|| {
        let (ready, made) = mpsc::channel();
        std::thread::spawn(move || unsafe {
            let instance = GetModuleHandleW(None).unwrap_or_default();
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(notice), hInstance: instance.into(), lpszClassName: w!("JarvisHands"), ..Default::default() });
            let window = CreateWindowExW(WINDOW_EX_STYLE(0), w!("JarvisHands"), w!(""), WS_POPUP, 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(instance.into()), None);
            let _ = ready.send(window.ok().map(|w| w.0 as isize));
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                DispatchMessageW(&m);
            }
        });
        made.recv().ok().flatten()
    })
}

unsafe extern "system" fn notice(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_INPUT {
        let (mut raw, mut size) = (RAWINPUT::default(), size_of::<RAWINPUT>() as u32);
        let got = GetRawInputData(HRAWINPUT(l.0 as *mut _), RID_INPUT, Some((&raw mut raw).cast()), &mut size, size_of::<RAWINPUTHEADER>() as u32);
        if got != u32::MAX && got > 0 {
            count(&raw);
        }
    }
    DefWindowProcW(h, m, w, l)
}

unsafe fn count(raw: &RAWINPUT) {
    if raw.header.dwType == RIM_TYPEKEYBOARD.0 {
        let key = raw.data.keyboard;
        // Letting go of a key isn't a new act: the owner has just pressed Enter to ask for this.
        if key.ExtraInformation as usize != OURS && key.Flags & 1 == 0 {
            USED.fetch_add(1, SeqCst);
        }
    } else if raw.header.dwType == RIM_TYPEMOUSE.0 {
        let mouse = raw.data.mouse;
        if mouse.ulExtraInformation as usize == OURS {
            return;
        }
        let pressed = mouse.Anonymous.Anonymous.usButtonFlags != 0;
        let far = MOVED.fetch_add(mouse.lLastX.saturating_abs().saturating_add(mouse.lLastY.saturating_abs()).min(1000), SeqCst);
        if pressed || far > NUDGE {
            MOVED.store(0, SeqCst);
            USED.fetch_add(1, SeqCst);
        }
    }
}

/// Starts counting movement from nothing.
pub fn settle() {
    MOVED.store(0, SeqCst);
}
