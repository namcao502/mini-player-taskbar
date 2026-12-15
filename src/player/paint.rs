//! WM_PAINT: background, one or two text rows (ellipsis or marquee), progress bar.
//! Everything goes through a buffered paint with alpha forced to 255, or the composited
//! taskbar renders it nearly invisible.

use std::time::{SystemTime, UNIX_EPOCH};

use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DT_CALCRECT, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteObject, DRAW_TEXT_FORMAT, DrawTextW,
    EndPaint, FillRect, HDC, IntersectClipRect, PAINTSTRUCT, RestoreDC, SaveDC, SelectObject, SetBkMode, SetTextColor,
    TRANSPARENT,
};
use windows::Win32::UI::Controls::{BPBF_TOPDOWNDIB, BPPF_ERASE, BP_PAINTPARAMS, BeginBufferedPaint, BufferedPaintSetAlpha, EndBufferedPaint};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

use super::{Player, SCROLL_INTERVAL_MS, TIMER_SCROLL};
use crate::logic::color::shade;
use crate::logic::layout::{marquee_offset, split_rows};
use crate::logic::timeline::{current_position, progress_fraction};

const NO_MEDIA: &str = "No media";
const MIN_MARQUEE_GAP: i32 = 16;
const PROGRESS_REMAINDER_SHADE: i32 = 24;

struct TextLayout {
    area: RECT,
    rows: Vec<Vec<u16>>,
    widths: Vec<i32>,
}

impl TextLayout {
    fn widest(&self) -> i32 {
        self.widths.iter().copied().max().unwrap_or(0)
    }

    fn area_width(&self) -> i32 {
        self.area.right - self.area.left
    }

    fn overflows(&self) -> bool {
        self.widest() > self.area_width()
    }
}

impl Player {
    /// What the rows say: the title (or "No media"), with the readout replacing row 2.
    fn display_text(&self) -> String {
        let title = self.text.split('\n').next().unwrap_or("");
        let title = if title.is_empty() { NO_MEDIA } else { title };
        let artist = self.text.split('\n').nth(1).unwrap_or("");
        match &self.readout {
            Some(readout) => format!("{title}\n{readout}"),
            None if self.text.is_empty() => title.to_string(),
            None => format!("{title}\n{artist}"),
        }
    }

    /// Text area = client minus side padding and the bottom seek strip. Font must be selected.
    fn measure(&self, hdc: HDC, client: &RECT) -> TextLayout {
        let area = RECT { left: client.left + self.side_pad, top: client.top, right: client.right - self.side_pad, bottom: client.bottom - self.seek_height };
        let rows: Vec<Vec<u16>> = split_rows(&self.display_text(), area.bottom - area.top, self.line_height)
            .iter()
            .map(|row| row.encode_utf16().collect())
            .collect();
        let widths = rows
            .iter()
            .map(|row| {
                // Measured with the same DrawTextW call that draws the row, so "overflows" matches what is drawn.
                let mut rect = RECT::default();
                let mut text = row.clone();
                draw_row(hdc, &mut text, &mut rect, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
                rect.right - rect.left
            })
            .collect();
        TextLayout { area, rows, widths }
    }

    pub(super) fn paint(&mut self) {
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(self.hwnd, &mut ps);
            let mut client = RECT::default();
            let _ = GetClientRect(self.hwnd, &mut client);
            let params = BP_PAINTPARAMS { cbSize: size_of::<BP_PAINTPARAMS>() as u32, dwFlags: BPPF_ERASE, ..Default::default() };
            let mut mem = Default::default();
            let buffer = BeginBufferedPaint(hdc, &client, BPBF_TOPDOWNDIB, Some(&params), &mut mem);
            let mut scrolling = false;
            if buffer != 0 {
                fill(mem, &client, self.background);
                scrolling = self.draw_text(mem, &client);
                self.draw_progress(mem, &client);
                let _ = BufferedPaintSetAlpha(buffer, None, 255);
                let _ = EndBufferedPaint(buffer, true);
            }
            let _ = EndPaint(self.hwnd, &ps);
            self.set_scroll_timer(scrolling);
        }
    }

    /// Returns whether the rows are scrolling, so the caller can run the 16ms timer only then.
    unsafe fn draw_text(&self, hdc: HDC, client: &RECT) -> bool {
        unsafe {
            // The clip below must not outlive the text: the progress bar is drawn after it.
            let saved = SaveDC(hdc);
            let old_font = SelectObject(hdc, self.font.into());
            SetBkMode(hdc, TRANSPARENT);
            SetTextColor(hdc, COLORREF(if self.is_playing { self.foreground } else { self.foreground_dim }));
            let layout = self.measure(hdc, client);
            let scrolling = self.is_hovered && layout.overflows();
            let row_count = layout.rows.len().max(1) as i32;
            let band_height = (layout.area.bottom - layout.area.top) / row_count;
            IntersectClipRect(hdc, layout.area.left, layout.area.top, layout.area.right, layout.area.bottom);
            let period = layout.widest().max(layout.area_width()) + MIN_MARQUEE_GAP.max(self.line_height * 3);
            let offset = if scrolling { marquee_offset(self.scroll_started.elapsed().as_millis() as u64, period) } else { 0 };
            for (index, row) in layout.rows.iter().enumerate() {
                let top = layout.area.top + band_height * index as i32;
                let mut row = row.clone();
                // Only a row wider than the area scrolls; a short one (the volume readout) stays put.
                let row_overflows = layout.widths.get(index).is_some_and(|width| *width > layout.area_width());
                if scrolling && row_overflows {
                    for shift in [-offset, -offset + period] {
                        let mut rect = RECT { left: layout.area.left + shift, top, right: layout.area.left + shift + period, bottom: top + band_height };
                        draw_row(hdc, &mut row, &mut rect, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
                    }
                } else {
                    let mut rect = RECT { left: layout.area.left, top, right: layout.area.right, bottom: top + band_height };
                    draw_row(hdc, &mut row, &mut rect, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
                }
            }
            SelectObject(hdc, old_font);
            let _ = RestoreDC(hdc, saved);
            scrolling
        }
    }

    /// Played part in the text color, the rest a shade off the background; nothing when the
    /// duration is unknown (the background already covers it).
    unsafe fn draw_progress(&self, hdc: HDC, client: &RECT) {
        let now_unix_ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        let anchor_ms = self.anchor.elapsed().as_millis() as i64;
        let position = current_position(&self.timeline, self.is_playing, now_unix_ms, anchor_ms);
        let Some(fraction) = progress_fraction(&self.timeline, position) else {
            return;
        };
        let width = client.right - client.left;
        let split = client.left + (f64::from(width) * fraction) as i32;
        let top = client.bottom - self.bar_height;
        fill(hdc, &RECT { left: client.left, top, right: split, bottom: client.bottom }, self.foreground);
        fill(hdc, &RECT { left: split, top, right: client.right, bottom: client.bottom }, shade(self.background, PROGRESS_REMAINDER_SHADE));
    }

    fn set_scroll_timer(&mut self, on: bool) {
        if on == self.scroll_timer_on {
            return;
        }
        self.scroll_timer_on = on;
        if on {
            self.set_timer(TIMER_SCROLL, SCROLL_INTERVAL_MS);
        } else {
            self.kill_timer(TIMER_SCROLL);
        }
    }
}

fn fill(hdc: HDC, rect: &RECT, color: u32) {
    unsafe {
        let brush = CreateSolidBrush(COLORREF(color));
        FillRect(hdc, rect, brush);
        let _ = DeleteObject(brush.into());
    }
}

/// DrawTextW with a length: an empty Rust slice has a dangling pointer, which user32 still
/// reads even at length 0 -- that crashed Explorer in a loop on an empty artist row.
fn draw_row(hdc: HDC, text: &mut [u16], rect: &mut RECT, format: DRAW_TEXT_FORMAT) -> i32 {
    if text.is_empty() {
        return 0;
    }
    unsafe { DrawTextW(hdc, text, rect, format) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Gdi::{CreateCompatibleDC, DeleteDC};

    #[test]
    fn empty_row_is_not_passed_to_draw_text() {
        unsafe {
            let hdc = CreateCompatibleDC(None);
            let mut rect = RECT { left: 0, top: 0, right: 100, bottom: 20 };
            let mut empty: Vec<u16> = Vec::new();
            assert_eq!(draw_row(hdc, &mut empty, &mut rect, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX), 0);
            assert_eq!(draw_row(hdc, &mut empty, &mut rect, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS), 0);
            let _ = DeleteDC(hdc);
        }
    }
}
