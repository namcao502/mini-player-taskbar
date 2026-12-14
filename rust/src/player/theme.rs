//! Taskbar-matched colors: sampling, the retry/poll safety nets, and the hidden top-level
//! window that hears the broadcasts a child window never receives.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification};
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetWindowLongPtrW, PostMessageW, RegisterClassW,
    SetWindowLongPtrW, UnregisterClassW, WINDOW_EX_STYLE, WM_NCCREATE, WM_SETTINGCHANGE, WM_THEMECHANGED,
    WM_WTSSESSION_CHANGE, WNDCLASSW, WS_POPUP, WTS_CONSOLE_CONNECT, WTS_SESSION_UNLOCK,
};
use windows_core::w;

use super::{Player, RETRY_COUNT, RETRY_INTERVAL_MS, TIMER_RETRY, WM_APP_THEME};
use crate::dll_instance;
use crate::logic::color::is_light;
use crate::sys::taskbar::sample_taskbar_color;

const LISTENER_CLASS: windows_core::PCWSTR = w!("MiniPlayerRustThemeListener");
const WM_DWMCOLORIZATIONCOLORCHANGED: u32 = 0x0320;

static LISTENER_CLASS_REGISTERED: AtomicBool = AtomicBool::new(false);

impl Player {
    /// A failed sample (`None`) keeps the current colors and schedules a retry.
    pub(super) fn apply_theme(&mut self) {
        let Some(background) = sample_taskbar_color() else {
            if self.retry_left == 0 {
                self.retry_theme();
            }
            return;
        };
        let light = is_light(background);
        let (foreground, foreground_dim) = if light { (0x0010_1010, 0x0069_6969) } else { (0x00F0_F0F0, 0x0078_7878) };
        if (background, foreground) != (self.background, self.foreground) {
            self.background = background;
            self.foreground = foreground;
            self.foreground_dim = foreground_dim;
            self.invalidate();
        }
    }

    /// The taskbar repaints after its notification, so sample a few times, 500ms apart.
    pub(super) fn retry_theme(&mut self) {
        self.retry_left = RETRY_COUNT;
        self.set_timer(TIMER_RETRY, RETRY_INTERVAL_MS);
    }

    pub(super) fn on_retry_tick(&mut self) {
        self.retry_left = self.retry_left.saturating_sub(1);
        if self.retry_left == 0 {
            self.kill_timer(TIMER_RETRY);
        }
        self.apply_theme();
    }
}

/// Creates the hidden (never shown) top-level window; `band` is stored in its USERDATA.
pub(super) fn create_listener(band: HWND) -> HWND {
    unsafe {
        if !LISTENER_CLASS_REGISTERED.swap(true, Ordering::SeqCst) {
            let class = WNDCLASSW { lpfnWndProc: Some(listener_proc), hInstance: dll_instance(), lpszClassName: LISTENER_CLASS, ..Default::default() };
            RegisterClassW(&class);
        }
        let listener = CreateWindowExW(WINDOW_EX_STYLE(0), LISTENER_CLASS, None, WS_POPUP, 0, 0, 0, 0, None, None, Some(dll_instance()), Some(band.0 as *const core::ffi::c_void));
        match listener {
            Ok(listener) => {
                let _ = WTSRegisterSessionNotification(listener, NOTIFY_FOR_THIS_SESSION);
                listener
            }
            Err(_) => HWND::default(),
        }
    }
}

pub(super) fn destroy_listener(listener: HWND) {
    if listener.is_invalid() {
        return;
    }
    unsafe {
        let _ = WTSUnRegisterSessionNotification(listener);
        let _ = DestroyWindow(listener);
    }
}

pub(super) fn unregister_listener_class() {
    if LISTENER_CLASS_REGISTERED.swap(false, Ordering::SeqCst) {
        unsafe {
            let _ = UnregisterClassW(LISTENER_CLASS, Some(dll_instance()));
        }
    }
}

unsafe extern "system" fn listener_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let handled = catch_unwind(AssertUnwindSafe(|| listen(hwnd, msg, wparam, lparam)));
    match handled {
        Ok(true) => LRESULT(0),
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Returns true when the message was consumed.
fn listen(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
    if msg == WM_NCCREATE {
        let create = lparam.0 as *const CREATESTRUCTW;
        if let Some(create) = unsafe { create.as_ref() } {
            unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize) };
        }
        return false;
    }
    let theme_may_have_changed = match msg {
        WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED => true,
        WM_WTSSESSION_CHANGE => wparam.0 as u32 == WTS_SESSION_UNLOCK || wparam.0 as u32 == WTS_CONSOLE_CONNECT,
        _ => false,
    };
    if !theme_may_have_changed {
        return false;
    }
    let band = HWND(unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut core::ffi::c_void);
    if !band.is_invalid() {
        unsafe {
            let _ = PostMessageW(Some(band), WM_APP_THEME, WPARAM(0), LPARAM(0));
        }
    }
    true
}
