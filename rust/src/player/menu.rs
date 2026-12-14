//! Right-click menu (built fresh on every open, so enable states are read at that moment),
//! copy helpers and the update check. Nothing here may panic: it runs inside Explorer.

use std::ffi::c_void;
use std::thread;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, HMENU, IDYES, MB_ICONINFORMATION, MB_ICONQUESTION, MB_ICONWARNING,
    MB_OK, MB_YESNO, MENU_ITEM_FLAGS, MESSAGEBOX_STYLE, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MessageBoxW, PostMessageW,
    SetForegroundWindow, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
};
use windows_core::{HSTRING, PCWSTR, w};

use super::{Player, WM_APP_UPDATE_RESULT};
use crate::logic::version::{ReleaseVersion, is_newer_release};
use crate::smtc::{MediaSnapshot, SmtcRequest, Transport};
use crate::sys::{clipboard, update};

const CAPTION: PCWSTR = w!("Mini Player");
const ID_PREVIOUS: usize = 1;
const ID_PLAY_PAUSE: usize = 2;
const ID_NEXT: usize = 3;
const ID_COPY_BOTH: usize = 5;
const ID_COPY_TITLE: usize = 6;
const ID_COPY_ARTIST: usize = 7;
const ID_UPDATE: usize = 8;

/// "title\nartist" -> "title - artist"; empty text copies nothing.
fn joined_part(text: &str) -> Option<String> {
    if text.is_empty() { None } else { Some(text.replace('\n', " - ")) }
}

fn title_part(text: &str) -> Option<String> {
    if text.is_empty() { None } else { Some(text.split('\n').next().unwrap_or("").to_string()) }
}

fn artist_part(text: &str) -> Option<String> {
    text.split_once('\n').map(|(_, artist)| artist.to_string())
}

fn flags(enabled: bool) -> MENU_ITEM_FLAGS {
    if enabled { MF_STRING } else { MF_STRING | MF_GRAYED }
}

fn append(menu: HMENU, enabled: bool, id: usize, label: PCWSTR) {
    unsafe {
        let _ = AppendMenuW(menu, flags(enabled), id, label);
    }
}

fn append_separator(menu: HMENU) {
    unsafe {
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    }
}

/// Builds the menu; the Copy submenu is owned by it and goes with DestroyMenu.
fn build_menu(snapshot: &MediaSnapshot, has_text: bool, has_artist: bool, checking_update: bool) -> Option<HMENU> {
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        let copy = match CreatePopupMenu() {
            Ok(copy) => copy,
            Err(_) => {
                let _ = DestroyMenu(menu);
                return None;
            }
        };
        let can_copy = snapshot.has_session && has_text;
        append(menu, snapshot.can_previous, ID_PREVIOUS, w!("Previous"));
        append(menu, snapshot.has_session, ID_PLAY_PAUSE, w!("Play / Pause"));
        append(menu, snapshot.can_next, ID_NEXT, w!("Next"));
        append_separator(menu);
        append(copy, can_copy, ID_COPY_BOTH, w!("Title and artist"));
        append(copy, can_copy, ID_COPY_TITLE, w!("Title only"));
        append(copy, can_copy && has_artist, ID_COPY_ARTIST, w!("Artist only"));
        let _ = AppendMenuW(menu, flags(can_copy) | MF_POPUP, copy.0 as usize, w!("Copy"));
        append_separator(menu);
        append(menu, !checking_update, ID_UPDATE, w!("Check for updates"));
        Some(menu)
    }
}

impl Player {
    fn snapshot(&self) -> MediaSnapshot {
        match self.shared.lock() {
            Ok(shared) => shared.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    fn transport(&self, transport: Transport) {
        if let Some(worker) = &self.smtc {
            worker.send(SmtcRequest::Transport(transport));
        }
    }

    fn copy_text(&self, text: Option<String>) {
        if let Some(text) = text {
            clipboard::set_text(self.hwnd, &text);
        }
    }

    /// `lparam` is the screen position from WM_CONTEXTMENU, or -1,-1 for the keyboard.
    pub(super) fn on_context_menu(&mut self, lparam: LPARAM) {
        let (mut x, mut y) = super::input::point_from_lparam(lparam);
        if x == -1 && y == -1 {
            let mut cursor = POINT::default();
            if unsafe { GetCursorPos(&mut cursor) }.is_err() {
                return;
            }
            (x, y) = (cursor.x, cursor.y);
        }
        let snapshot = self.snapshot();
        let has_artist = artist_part(&self.text).is_some();
        let Some(menu) = build_menu(&snapshot, !self.text.is_empty(), has_artist, self.is_checking_update) else { return };
        // Without the foreground window the menu would not close on a click elsewhere.
        let command = unsafe {
            let _ = SetForegroundWindow(self.hwnd);
            let picked = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, x, y, None, self.hwnd, None);
            let _ = DestroyMenu(menu);
            picked.0 as usize
        };
        self.run_command(command);
    }

    fn run_command(&mut self, command: usize) {
        match command {
            ID_PREVIOUS => self.transport(Transport::Previous),
            ID_PLAY_PAUSE => self.transport(Transport::PlayPause),
            ID_NEXT => self.transport(Transport::Next),
            ID_COPY_BOTH => self.copy_text(joined_part(&self.text)),
            ID_COPY_TITLE => self.copy_text(title_part(&self.text)),
            ID_COPY_ARTIST => self.copy_text(artist_part(&self.text)),
            ID_UPDATE => self.start_update_check(),
            _ => {}
        }
    }

    fn start_update_check(&mut self) {
        if self.is_checking_update {
            return;
        }
        self.is_checking_update = true;
        // HWND is not Send; carry the raw value across.
        let hwnd_raw = self.hwnd.0 as isize;
        // Counts as a live object so DllCanUnloadNow keeps the DLL mapped while the thread runs.
        crate::object_created();
        let spawned = thread::Builder::new().name("update-check".to_string()).spawn(move || {
            let outcome: Box<Result<ReleaseVersion, String>> = Box::new(update::fetch_latest_release());
            let raw = Box::into_raw(outcome);
            let target = HWND(hwnd_raw as *mut c_void);
            let posted = unsafe { PostMessageW(Some(target), WM_APP_UPDATE_RESULT, WPARAM(0), LPARAM(raw as isize)) };
            if posted.is_err() {
                // The window is gone: nobody will reclaim the result.
                drop(unsafe { Box::from_raw(raw) });
            }
            crate::object_destroyed();
        });
        if spawned.is_err() {
            crate::object_destroyed();
            self.is_checking_update = false;
        }
    }

    /// `lparam` carries the `Box<Result<..>>` the update thread leaked; reclaimed here.
    pub(super) fn on_update_result(&mut self, lparam: LPARAM) {
        self.is_checking_update = false;
        if lparam.0 == 0 {
            return;
        }
        let outcome = unsafe { Box::from_raw(lparam.0 as *mut Result<ReleaseVersion, String>) };
        match *outcome {
            Err(error) => {
                self.message(&format!("Could not check for updates: {error}"), MB_OK | MB_ICONWARNING);
            }
            Ok(latest) => self.report_release(latest),
        }
    }

    fn report_release(&self, latest: ReleaseVersion) {
        let current = update::current_version();
        if !is_newer_release(&latest, &current) {
            self.message(&format!("You have the latest version ({current})."), MB_OK | MB_ICONINFORMATION);
            return;
        }
        let prompt = format!(
            "Version {latest} is available (you have {current}).\n\nInstall it now? A PowerShell window will restart Explorer."
        );
        if self.message(&prompt, MB_YESNO | MB_ICONQUESTION) == IDYES.0 {
            if let Err(error) = update::run_installer(self.hwnd) {
                self.message(&format!("Could not check for updates: {error}"), MB_OK | MB_ICONWARNING);
            }
        }
    }

    fn message(&self, text: &str, style: MESSAGEBOX_STYLE) -> i32 {
        unsafe { MessageBoxW(Some(self.hwnd), &HSTRING::from(text), CAPTION, style).0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_parts_split_at_first_newline() {
        assert_eq!(joined_part("Song\nBand"), Some("Song - Band".to_string()));
        assert_eq!(title_part("Song\nBand"), Some("Song".to_string()));
        assert_eq!(artist_part("Song\nBand"), Some("Band".to_string()));
        assert_eq!(artist_part("Song"), None);
        assert_eq!(title_part(""), None);
        assert_eq!(joined_part(""), None);
    }
}
