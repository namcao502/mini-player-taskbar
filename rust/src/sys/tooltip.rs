//! A tracking tooltip driven straight through comctl32. WinForms' ToolTip cannot place one
//! under a taskbar band, and the shell's own automatic placement lands it inside the band.

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::Controls::{
    TOOLTIPS_CLASSW, TTF_ABSOLUTE, TTF_TRACK, TTM_ADDTOOLW, TTM_TRACKACTIVATE, TTM_TRACKPOSITION, TTM_UPDATETIPTEXTW,
    TTS_ALWAYSTIP, TTS_NOPREFIX, TTTOOLINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetWindowRect, SendMessageW, WINDOW_STYLE, WS_EX_TOPMOST, WS_POPUP,
};
use windows_core::PWSTR;

/// One line of tip at 96dpi; only used before the first measurement.
const FALLBACK_HEIGHT: i32 = 20;
const TOOL_ID: usize = 1;

pub struct ZoneTip {
    hwnd: HWND,
    info: TTTOOLINFOW,
    height: i32,
}

impl ZoneTip {
    pub fn new() -> ZoneTip {
        ZoneTip { hwnd: HWND::default(), info: TTTOOLINFOW::default(), height: FALLBACK_HEIGHT }
    }

    fn ensure(&mut self, owner: HWND) -> bool {
        if !self.hwnd.is_invalid() {
            return true;
        }
        unsafe {
            let created = CreateWindowExW(WS_EX_TOPMOST, TOOLTIPS_CLASSW, None, WS_POPUP | WINDOW_STYLE(TTS_NOPREFIX | TTS_ALWAYSTIP), 0, 0, 0, 0, Some(owner), None, None, None);
            let Ok(tip) = created else {
                return false;
            };
            // Pre-Vista size (no lpReserved): every comctl32 version accepts it, v6 or not.
            let info = TTTOOLINFOW {
                cbSize: (size_of::<TTTOOLINFOW>() - size_of::<*mut core::ffi::c_void>()) as u32,
                uFlags: TTF_TRACK | TTF_ABSOLUTE,
                hwnd: owner,
                uId: TOOL_ID,
                ..Default::default()
            };
            let added = SendMessageW(tip, TTM_ADDTOOLW, None, Some(LPARAM(&info as *const TTTOOLINFOW as isize)));
            if added.0 == 0 {
                let _ = DestroyWindow(tip);
                return false;
            }
            self.hwnd = tip;
            self.info = info;
        }
        true
    }

    /// `bottom_y` is where the tip's lower edge should land. TTF_ABSOLUTE anchors the top-left,
    /// so the height is needed up front; TTM_GETBUBBLESIZE under-reports it, so the shown window
    /// is measured and reused.
    pub fn show(&mut self, text: &str, owner: HWND, screen_x: i32, bottom_y: i32) {
        if !self.ensure(owner) {
            return;
        }
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        wide.push(0);
        self.info.lpszText = PWSTR(wide.as_mut_ptr());
        unsafe {
            SendMessageW(self.hwnd, TTM_UPDATETIPTEXTW, None, Some(self.info_param()));
            self.move_to(screen_x, bottom_y - self.height);
            SendMessageW(self.hwnd, TTM_TRACKACTIVATE, Some(WPARAM(1)), Some(self.info_param()));
            let mut rect = RECT::default();
            if GetWindowRect(self.hwnd, &mut rect).is_err() {
                return;
            }
            let measured = rect.bottom - rect.top;
            if measured > 0 && measured != self.height {
                self.height = measured;
                self.move_to(screen_x, bottom_y - measured);
            }
        }
        // The tip copied the text; do not leave a dangling pointer behind.
        self.info.lpszText = PWSTR::null();
    }

    fn info_param(&self) -> LPARAM {
        LPARAM(&self.info as *const TTTOOLINFOW as isize)
    }

    /// Screen coords packed as MAKELPARAM(x, y).
    fn move_to(&self, x: i32, y: i32) {
        let packed = ((y & 0xFFFF) << 16) | (x & 0xFFFF);
        unsafe {
            SendMessageW(self.hwnd, TTM_TRACKPOSITION, None, Some(LPARAM(packed as isize)));
        }
    }

    pub fn hide(&self) {
        if self.hwnd.is_invalid() {
            return;
        }
        unsafe {
            SendMessageW(self.hwnd, TTM_TRACKACTIVATE, None, Some(self.info_param()));
        }
    }

    pub fn destroy(&mut self) {
        if self.hwnd.is_invalid() {
            return;
        }
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
        self.hwnd = HWND::default();
    }
}
