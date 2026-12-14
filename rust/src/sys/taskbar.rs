//! Taskbar geometry and background color sampling.

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BitBlt, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDC, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect, ReleaseDC, SRCCOPY,
    SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowRect};
use windows_core::w;

use crate::logic::color::{ScreenRect, is_fully_on_screen, mode_color};

const SAMPLE_STEP: usize = 8;
const SAMPLE_MARGIN: usize = 4;

fn tray_window() -> Option<(HWND, RECT)> {
    unsafe {
        let tray = FindWindowW(w!("Shell_TrayWnd"), None).ok()?;
        let mut rect = RECT::default();
        GetWindowRect(tray, &mut rect).ok()?;
        Some((tray, rect))
    }
}

/// Height of a horizontal taskbar; `None` for a vertical or missing one.
pub fn taskbar_height() -> Option<i32> {
    let (_, rect) = tray_window()?;
    let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
    (height > 0 && width > height).then_some(height)
}

/// Most common color of the taskbar's middle row as `0x00BBGGRR`. `None` means "could not
/// read it" (locked screen, auto-hidden taskbar), never a color.
pub fn sample_taskbar_color() -> Option<u32> {
    let (_, tray) = tray_window()?;
    let width = tray.right - tray.left;
    if width <= 0 || tray.bottom <= tray.top {
        return None;
    }
    unsafe {
        let monitor = MonitorFromRect(&tray, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        let to_screen = |r: &RECT| ScreenRect { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
        if !is_fully_on_screen(&to_screen(&tray), &to_screen(&info.rcMonitor)) {
            return None;
        }
        let row = capture_row(tray.left, (tray.top + tray.bottom) / 2, width)?;
        let pixels: Vec<u32> = row
            .iter()
            .enumerate()
            .skip(SAMPLE_MARGIN)
            .take(row.len().saturating_sub(2 * SAMPLE_MARGIN))
            .filter(|(index, _)| index % SAMPLE_STEP == 0)
            .map(|(_, bgra)| rgb_to_colorref(*bgra))
            .collect();
        mode_color(&pixels)
    }
}

/// DIB pixels are 0x00RRGGBB; COLORREF wants 0x00BBGGRR.
fn rgb_to_colorref(pixel: u32) -> u32 {
    let (r, g, b) = ((pixel >> 16) & 0xFF, (pixel >> 8) & 0xFF, pixel & 0xFF);
    r | (g << 8) | (b << 16)
}

/// Copies one screen row into a 32bpp DIB and returns its pixels; `None` if any GDI step fails.
unsafe fn capture_row(x: i32, y: i32, width: i32) -> Option<Vec<u32>> {
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return None;
        }
        let memory = CreateCompatibleDC(Some(screen));
        let result = if memory.is_invalid() { None } else { blit_row(screen, memory, x, y, width) };
        if !memory.is_invalid() {
            let _ = DeleteDC(memory);
        }
        ReleaseDC(None, screen);
        result
    }
}

unsafe fn blit_row(screen: windows::Win32::Graphics::Gdi::HDC, memory: windows::Win32::Graphics::Gdi::HDC, x: i32, y: i32, width: i32) -> Option<Vec<u32>> {
    unsafe {
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -1,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(screen), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let old = SelectObject(memory, bitmap.into());
        let copied = BitBlt(memory, 0, 0, width, 1, Some(screen), x, y, SRCCOPY).is_ok();
        let pixels = if copied && !bits.is_null() {
            Some(std::slice::from_raw_parts(bits as *const u32, width as usize).to_vec())
        } else {
            None
        };
        SelectObject(memory, old);
        let _ = DeleteObject(bitmap.into());
        pixels
    }
}
