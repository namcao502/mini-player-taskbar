//! The band's child window and the UI state behind it. `Player` lives in the window's
//! GWLP_USERDATA from WM_NCCREATE to WM_NCDESTROY; paint and theme code are `impl Player`
//! blocks in the sibling modules.

mod input;
mod menu;
mod paint;
mod theme;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateFontW, DeleteObject, GetDC, GetTextMetricsW, HFONT, InvalidateRect, ReleaseDC, SelectObject, TEXTMETRICW,
};
use windows::Win32::UI::Controls::{BufferedPaintInit, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, HTCLIENT, IDC_HAND, LoadCursorW, SetCursor, WM_SETCURSOR, GetWindowLongPtrW, KillTimer, RegisterClassW, SW_HIDE,
    SW_SHOW, SetTimer, SetWindowLongPtrW, ShowWindow, UnregisterClassW, WINDOW_EX_STYLE, WM_CONTEXTMENU, WM_ERASEBKGND,
    WM_HOTKEY, WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCREATE, WM_NCDESTROY, WM_PAINT, WM_SIZE, WM_TIMER, WNDCLASSW, WS_CHILD, WS_CLIPSIBLINGS,
};
use windows_core::w;

use crate::dll_instance;
use crate::logic::layout::{Zone, scale_metric};
use crate::logic::timeline::Timeline;
use crate::sys::tooltip::ZoneTip;
use crate::smtc::{self, MediaSnapshot, MediaText, SmtcWorker, WM_APP_SNAPSHOT};

const CLASS_NAME: windows_core::PCWSTR = w!("MiniPlayerRustBand");
const TIMER_PROGRESS: usize = 1;
const TIMER_SCROLL: usize = 2;
const TIMER_RETRY: usize = 3;
const TIMER_CLEAR: usize = 4;
const TIMER_TIP: usize = 5;
const TIMER_READOUT: usize = 6;
const TIP_DELAY_MS: u32 = 500;
const READOUT_MS: u32 = 1200;
const PROGRESS_INTERVAL_MS: u32 = 1000;
const SCROLL_INTERVAL_MS: u32 = 16;
const RETRY_INTERVAL_MS: u32 = 500;
const RETRY_COUNT: u8 = 4;
/// A brief gap while skipping tracks must not flash "No media".
const CLEAR_DELAY_MS: u32 = 800;
const UNAVAILABLE_TEXT: &str = "SMTC unavailable";
/// Every Nth progress tick also re-samples the taskbar color, the net under the theme events.
const POLL_EVERY_TICKS: u32 = 5;
/// Private message the hidden listener posts to the band when the theme may have changed.
const WM_APP_THEME: u32 = 0x8000 + 1;
/// Posted by the update thread; LPARAM is a leaked `Box<Result<ReleaseVersion, String>>`.
const WM_APP_UPDATE_RESULT: u32 = 0x8000 + 3;

static CLASS_REGISTERED: AtomicBool = AtomicBool::new(false);

pub struct Player {
    hwnd: HWND,
    /// "title\nartist"; empty means no media.
    text: String,
    /// Volume/mute line shown on row 2 while the readout timer runs.
    readout: Option<String>,
    is_playing: bool,
    timeline: Timeline,
    anchor: Instant,
    background: u32,
    foreground: u32,
    foreground_dim: u32,
    is_hovered: bool,
    scroll_started: Instant,
    font: HFONT,
    line_height: i32,
    bar_height: i32,
    seek_height: i32,
    side_pad: i32,
    listener: HWND,
    retry_left: u8,
    ticks: u32,
    scroll_timer_on: bool,
    /// Written by the SMTC worker, read here on WM_APP_SNAPSHOT.
    shared: Arc<Mutex<MediaSnapshot>>,
    smtc: Option<SmtcWorker>,
    clear_pending: bool,
    hover_zone: Option<Zone>,
    tip: ZoneTip,
    is_checking_update: bool,
}

impl Player {
    fn new(hwnd: HWND) -> Player {
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as i32;
        // Negative height = character height, the Windows way to ask for "9pt".
        let height = -((9 * dpi + 36) / 72);
        let font = unsafe {
            CreateFontW(height, 0, 0, 0, 400, 0, 0, 0, Default::default(), Default::default(), Default::default(), Default::default(), 0, w!("Segoe UI"))
        };
        let line_height = measure_line_height(hwnd, font);
        let now = Instant::now();
        Player {
            hwnd,
            text: String::new(),
            readout: None,
            is_playing: false,
            timeline: Timeline { start: 0, end: 0, position: 0, updated_unix_ms: None },
            anchor: now,
            background: 0x0020_2020,
            foreground: 0x00F0_F0F0,
            foreground_dim: 0x0078_7878,
            is_hovered: false,
            scroll_started: now,
            font,
            line_height,
            bar_height: scale_metric(2, line_height),
            seek_height: scale_metric(8, line_height),
            side_pad: scale_metric(2, line_height),
            listener: HWND::default(),
            retry_left: 0,
            ticks: 0,
            scroll_timer_on: false,
            shared: Arc::new(Mutex::new(MediaSnapshot::initial())),
            smtc: None,
            clear_pending: false,
            hover_zone: None,
            tip: ZoneTip::new(),
            is_checking_update: false,
        }
    }

    fn invalidate(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    fn set_hovered(&mut self, hovered: bool) {
        if hovered && !self.is_hovered {
            self.scroll_started = Instant::now();
        }
        if hovered != self.is_hovered {
            self.is_hovered = hovered;
            self.invalidate();
        }
    }

    fn set_timer(&self, id: usize, interval_ms: u32) {
        unsafe {
            SetTimer(Some(self.hwnd), id, interval_ms, None);
        }
    }

    fn kill_timer(&self, id: usize) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), id);
        }
    }

    fn on_timer(&mut self, id: usize) {
        match id {
            TIMER_PROGRESS => {
                self.ticks = self.ticks.wrapping_add(1);
                if self.ticks % POLL_EVERY_TICKS == 0 {
                    self.apply_theme();
                }
                self.invalidate();
            }
            TIMER_SCROLL => self.invalidate(),
            TIMER_RETRY => self.on_retry_tick(),
            TIMER_TIP => self.show_zone_tip(),
            TIMER_READOUT => self.end_readout(),
            TIMER_CLEAR => {
                self.cancel_clear();
                self.text.clear();
                self.invalidate();
            }
            _ => {}
        }
    }

    fn on_snapshot(&mut self) {
        let snapshot = match self.shared.lock() {
            Ok(shared) => shared.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        match snapshot.media {
            MediaText::Track { title, artist } => {
                self.cancel_clear();
                self.text = if artist.is_empty() { title } else { format!("{title}\n{artist}") };
            }
            MediaText::Keep => {}
            MediaText::NoMedia => {
                if !self.clear_pending && !self.text.is_empty() {
                    self.clear_pending = true;
                    self.set_timer(TIMER_CLEAR, CLEAR_DELAY_MS);
                }
            }
            MediaText::Unavailable => {
                self.cancel_clear();
                self.text = UNAVAILABLE_TEXT.to_string();
            }
        }
        self.is_playing = snapshot.is_playing;
        let old = self.timeline;
        let new = snapshot.timeline;
        // Re-anchor only on a new push; a plain re-read would snap interpolation back.
        if new.start != old.start || new.end != old.end || new.position != old.position {
            self.anchor = Instant::now();
        }
        self.timeline = new;
        self.invalidate();
    }

    fn cancel_clear(&mut self) {
        self.kill_timer(TIMER_CLEAR);
        self.clear_pending = false;
    }

    /// Stops the SMTC worker, every timer and the hidden listener; the window is going away.
    fn shutdown(&mut self) {
        self.unregister_hotkeys();
        self.tip.destroy();
        if let Some(mut worker) = self.smtc.take() {
            worker.stop();
        }
        for id in [TIMER_PROGRESS, TIMER_SCROLL, TIMER_RETRY, TIMER_CLEAR, TIMER_TIP, TIMER_READOUT] {
            self.kill_timer(id);
        }
        self.scroll_timer_on = false;
        theme::destroy_listener(self.listener);
        self.listener = HWND::default();
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.font.into());
        }
    }
}

fn measure_line_height(hwnd: HWND, font: HFONT) -> i32 {
    unsafe {
        let hdc = GetDC(Some(hwnd));
        if hdc.is_invalid() {
            return 15;
        }
        let old = SelectObject(hdc, font.into());
        let mut metrics = TEXTMETRICW::default();
        let ok = GetTextMetricsW(hdc, &mut metrics).as_bool();
        SelectObject(hdc, old);
        ReleaseDC(Some(hwnd), hdc);
        if ok && metrics.tmHeight > 0 { metrics.tmHeight } else { 15 }
    }
}

pub fn create(parent: HWND) -> Option<HWND> {
    unsafe {
        let _ = BufferedPaintInit();
        if !CLASS_REGISTERED.swap(true, Ordering::SeqCst) {
            let class = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: dll_instance(), lpszClassName: CLASS_NAME, ..Default::default() };
            RegisterClassW(&class);
        }
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), CLASS_NAME, None, WS_CHILD | WS_CLIPSIBLINGS, 0, 0, 150, 30, Some(parent), None, Some(dll_instance()), None).ok()?;
        if let Some(player) = player_mut(hwnd) {
            // First sample happens before the window is shown, so it never flashes a wrong color.
            player.apply_theme();
            player.listener = theme::create_listener(hwnd);
            player.register_hotkeys();
            player.set_timer(TIMER_PROGRESS, PROGRESS_INTERVAL_MS);
            player.smtc = Some(smtc::start(hwnd, player.shared.clone()));
        }
        Some(hwnd)
    }
}

pub fn destroy(hwnd: HWND) {
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
}

pub fn show(hwnd: HWND, visible: bool) {
    if !hwnd.is_invalid() {
        unsafe {
            let _ = ShowWindow(hwnd, if visible { SW_SHOW } else { SW_HIDE });
        }
    }
}

pub fn repaint(hwnd: HWND) {
    if !hwnd.is_invalid() {
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }
}

/// Called from DllCanUnloadNow: both classes belong to this module's HINSTANCE.
pub fn unregister_class() {
    if CLASS_REGISTERED.swap(false, Ordering::SeqCst) {
        unsafe {
            let _ = UnregisterClassW(CLASS_NAME, Some(dll_instance()));
        }
    }
    theme::unregister_listener_class();
}

fn player_mut<'a>(hwnd: HWND) -> Option<&'a mut Player> {
    unsafe { (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Player).as_mut() }
}

fn track_mouse_leave(hwnd: HWND) {
    let mut event = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
    unsafe {
        let _ = TrackMouseEvent(&mut event);
    }
}

/// A panic must not unwind into Explorer's message loop; fall back to the default handler.
unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let handled = catch_unwind(AssertUnwindSafe(|| handle(hwnd, msg, wparam, lparam)));
    match handled {
        Ok(Some(result)) => result,
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn handle(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    if msg == WM_NCCREATE {
        let player = Box::into_raw(Box::new(Player::new(hwnd)));
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, player as isize) };
        return None;
    }
    if msg == WM_NCDESTROY {
        let raw = unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) } as *mut Player;
        if !raw.is_null() {
            let mut player = unsafe { Box::from_raw(raw) };
            player.shutdown();
        }
        return None;
    }
    let player = player_mut(hwnd)?;
    match msg {
        WM_PAINT => {
            player.paint();
            Some(LRESULT(0))
        }
        WM_ERASEBKGND => Some(LRESULT(1)),
        WM_SIZE => {
            player.invalidate();
            None
        }
        WM_TIMER => {
            player.on_timer(wparam.0);
            Some(LRESULT(0))
        }
        // The band has no visible buttons: the hand cursor is what says it can be clicked.
        WM_SETCURSOR if (lparam.0 & 0xFFFF) as u32 == HTCLIENT => {
            unsafe {
                if let Ok(hand) = LoadCursorW(None, IDC_HAND) {
                    SetCursor(Some(hand));
                }
            }
            Some(LRESULT(1))
        }
        WM_MOUSEMOVE => {
            player.on_mouse_move(input::point_from_lparam(lparam).0);
            None
        }
        WM_MOUSELEAVE => {
            player.on_mouse_leave();
            None
        }
        WM_LBUTTONUP => {
            let (x, y) = input::point_from_lparam(lparam);
            player.on_left_up(x, y);
            Some(LRESULT(0))
        }
        WM_MBUTTONUP => {
            player.on_middle_up();
            Some(LRESULT(0))
        }
        WM_MOUSEWHEEL => {
            player.on_wheel(i32::from((wparam.0 >> 16) as u16 as i16));
            Some(LRESULT(0))
        }
        WM_HOTKEY => {
            player.on_hotkey(wparam.0);
            Some(LRESULT(0))
        }
        WM_APP_THEME => {
            player.retry_theme();
            Some(LRESULT(0))
        }
        WM_CONTEXTMENU => {
            player.on_context_menu(lparam);
            Some(LRESULT(0))
        }
        WM_APP_UPDATE_RESULT => {
            player.on_update_result(lparam);
            Some(LRESULT(0))
        }
        WM_APP_SNAPSHOT => {
            player.on_snapshot();
            Some(LRESULT(0))
        }
        _ => None,
    }
}
