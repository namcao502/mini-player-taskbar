//! Mouse gestures, hover tooltip, hotkeys and the volume readout. Nothing on the band looks
//! clickable: the text is three invisible zones, and the bottom strip seeks.

use windows::Win32::Foundation::{LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, RegisterHotKey, UnregisterHotKey};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

use super::{Player, TIMER_READOUT, TIMER_TIP, TIP_DELAY_MS, READOUT_MS};
use crate::logic::input::{HotkeyCommand, hotkey_for, hotkey_volume_notches};
use crate::logic::layout::{Zone, scale_metric, zone_at, zone_left};
use crate::smtc::{SmtcRequest, Transport};
use crate::sys::volume::{adjust_volume, toggle_mute};

const HOTKEYS: [HotkeyCommand; 4] =
    [HotkeyCommand::Previous, HotkeyCommand::Next, HotkeyCommand::VolumeUp, HotkeyCommand::VolumeDown];
/// +/- 2 units on the 0-100 scale per wheel notch.
const VOLUME_STEP: f32 = 0.02;
const WHEEL_NOTCH: i32 = 120;

/// Signed client coords packed in an LPARAM (GET_X_LPARAM / GET_Y_LPARAM).
pub fn point_from_lparam(lparam: LPARAM) -> (i32, i32) {
    (i32::from(lparam.0 as i16), i32::from((lparam.0 >> 16) as i16))
}

impl Player {
    fn client_size(&self) -> (i32, i32) {
        let mut rect = RECT::default();
        if unsafe { GetClientRect(self.hwnd, &mut rect) }.is_err() {
            return (0, 0);
        }
        (rect.right - rect.left, rect.bottom - rect.top)
    }

    /// Zone under `x`, measured on the text area; the side margins count as its edges.
    fn zone_for_x(&self, x: i32) -> Option<Zone> {
        let (width, _) = self.client_size();
        let text_width = width - 2 * self.side_pad;
        if text_width <= 0 {
            return None;
        }
        zone_at((x - self.side_pad).clamp(0, text_width - 1), text_width)
    }

    pub(super) fn on_mouse_move(&mut self, x: i32) {
        if !self.is_hovered {
            super::track_mouse_leave(self.hwnd);
        }
        self.set_hovered(true);
        let zone = self.zone_for_x(x);
        if zone == self.hover_zone {
            return;
        }
        self.hover_zone = zone;
        self.tip.hide();
        self.kill_timer(TIMER_TIP);
        self.set_timer(TIMER_TIP, TIP_DELAY_MS);
    }

    pub(super) fn on_mouse_leave(&mut self) {
        // Re-entering the same zone must re-arm the tooltip.
        self.hover_zone = None;
        self.kill_timer(TIMER_TIP);
        self.tip.hide();
        self.set_hovered(false);
    }

    pub(super) fn show_zone_tip(&mut self) {
        self.kill_timer(TIMER_TIP);
        let Some(zone) = self.hover_zone else {
            return;
        };
        let name = match zone {
            Zone::Previous => "Prev",
            Zone::PlayPause => "Play / Pause",
            Zone::Next => "Next",
        };
        let (width, _) = self.client_size();
        let mut origin = POINT { x: 0, y: 0 };
        if !unsafe { ClientToScreen(self.hwnd, &mut origin) }.as_bool() {
            return;
        }
        // The tip's left edge marks the zone boundary, its bottom sits just above the band.
        let x = origin.x + self.side_pad + zone_left(zone, width - 2 * self.side_pad);
        self.tip.show(name, self.hwnd, x, origin.y - scale_metric(4, self.line_height));
    }

    /// Left click, counted on release: the strip owns the screen's bottom pixel row, so a
    /// mouse slammed at the edge must not seek by accident.
    pub(super) fn on_left_up(&mut self, x: i32, y: i32) {
        let (width, height) = self.client_size();
        if y >= height - self.seek_height {
            self.seek_to(x, width);
            return;
        }
        let transport = match self.zone_for_x(x) {
            Some(Zone::Previous) => Transport::Previous,
            Some(Zone::PlayPause) => Transport::PlayPause,
            Some(Zone::Next) => Transport::Next,
            None => return,
        };
        self.send(SmtcRequest::Transport(transport));
    }

    fn seek_to(&self, x: i32, width: i32) {
        let duration = self.timeline.end - self.timeline.start;
        if duration <= 0 || width <= 0 {
            return;
        }
        let fraction = f64::from(x.clamp(0, width)) / f64::from(width);
        self.send(SmtcRequest::Seek(self.timeline.start + (duration as f64 * fraction) as i64));
    }

    fn send(&self, request: SmtcRequest) {
        if let Some(worker) = &self.smtc {
            worker.send(request);
        }
    }

    pub(super) fn on_middle_up(&mut self) {
        if let Some(muted) = toggle_mute() {
            self.show_readout(if muted { "Muted" } else { "Sound on" });
        }
    }

    /// `wheel_delta` is the raw signed WHEEL_DELTA multiple.
    pub(super) fn on_wheel(&mut self, wheel_delta: i32) {
        self.adjust_volume_and_show(wheel_delta / WHEEL_NOTCH);
    }

    fn adjust_volume_and_show(&mut self, notches: i32) {
        if notches == 0 {
            return;
        }
        if let Some(percent) = adjust_volume(VOLUME_STEP * notches as f32) {
            self.show_readout(&format!("Volume  {percent}%"));
        }
    }

    /// Status on row 2, track title kept on row 1; each new one restarts the countdown.
    fn show_readout(&mut self, text: &str) {
        self.readout = Some(text.to_string());
        self.set_timer(TIMER_READOUT, READOUT_MS);
        self.invalidate();
    }

    pub(super) fn end_readout(&mut self) {
        self.kill_timer(TIMER_READOUT);
        self.readout = None;
        self.invalidate();
    }

    pub(super) fn on_hotkey(&mut self, id: usize) {
        let Some(command) = HOTKEYS.into_iter().find(|command| *command as usize == id) else {
            return;
        };
        let notches = hotkey_volume_notches(command);
        if notches != 0 {
            self.adjust_volume_and_show(notches);
            return;
        }
        match command {
            HotkeyCommand::Previous => self.send(SmtcRequest::Transport(Transport::Previous)),
            HotkeyCommand::Next => self.send(SmtcRequest::Transport(Transport::Next)),
            HotkeyCommand::VolumeUp | HotkeyCommand::VolumeDown => {}
        }
    }

    /// Fails silently when another window holds a combo (the .NET band during the transition).
    pub(super) fn register_hotkeys(&self) {
        for command in HOTKEYS {
            let hotkey = hotkey_for(command);
            unsafe {
                let _ = RegisterHotKey(Some(self.hwnd), command as i32, HOT_KEY_MODIFIERS(hotkey.modifiers), hotkey.virtual_key);
            }
        }
    }

    pub(super) fn unregister_hotkeys(&self) {
        for command in HOTKEYS {
            unsafe {
                let _ = UnregisterHotKey(Some(self.hwnd), command as i32);
            }
        }
    }
}
