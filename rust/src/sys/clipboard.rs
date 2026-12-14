//! Plain-text clipboard write. The clipboard owns the memory after a successful SetClipboardData.

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};

const CF_UNICODETEXT: u32 = 13;
const OPEN_ATTEMPTS: u32 = 5;
const OPEN_RETRY_MS: u64 = 20;

/// Returns false when the clipboard was busy or any step failed; nothing is raised.
pub fn set_text(owner: HWND, text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    unsafe {
        let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * size_of::<u16>()) else { return false };
        if !fill(memory, &wide) {
            let _ = GlobalFree(Some(memory));
            return false;
        }
        // Another process can hold the clipboard for a moment (history, sync tools): retry briefly.
        let mut opened = false;
        for _ in 0..OPEN_ATTEMPTS {
            if OpenClipboard(Some(owner)).is_ok() {
                opened = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(OPEN_RETRY_MS));
        }
        if !opened {
            let _ = GlobalFree(Some(memory));
            return false;
        }
        let stored = EmptyClipboard().is_ok() && SetClipboardData(CF_UNICODETEXT, Some(HANDLE(memory.0))).is_ok();
        let _ = CloseClipboard();
        if !stored {
            let _ = GlobalFree(Some(memory));
        }
        stored
    }
}

unsafe fn fill(memory: HGLOBAL, wide: &[u16]) -> bool {
    unsafe {
        let target = GlobalLock(memory) as *mut u16;
        if target.is_null() {
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), target, wide.len());
        let _ = GlobalUnlock(memory);
    }
    true
}
