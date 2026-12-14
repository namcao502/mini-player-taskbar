//! "Check for updates": the redirect target of /releases/latest names the newest tag, so one
//! HEAD request replaces an API call. WinHTTP uses the system TLS stack, unlike the old .NET path.

use std::ffi::c_void;

use windows::Win32::Foundation::HWND;
use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_DISABLE_REDIRECTS, WINHTTP_FLAG_SECURE, WINHTTP_OPTION_DISABLE_FEATURE,
    WINHTTP_QUERY_LOCATION, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows_core::{HSTRING, PCWSTR, w};

use crate::logic::version::{ReleaseVersion, parse_release_version};

const HOST: PCWSTR = w!("github.com");
const LATEST_PATH: PCWSTR = w!("/namcao502/mini-player-taskbar/releases/latest");
const INSTALL_URL: &str = "https://github.com/namcao502/mini-player-taskbar/releases/latest/download/install.ps1";
const TIMEOUT_MS: i32 = 10_000;
/// Longest Location header read; a release URL is ~80 characters.
const LOCATION_CAP: usize = 1024;

/// The running version: the CI tag when set, else the crate version.
pub fn current_version() -> ReleaseVersion {
    let raw = option_env!("MINIPLAYER_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
    parse_release_version(&format!("/tag/{raw}")).unwrap_or(ReleaseVersion(0, 0, 0))
}

/// Closes a WinHTTP handle when dropped, so every early return releases it.
struct Handle(*mut c_void);

impl Handle {
    fn open(raw: *mut c_void, what: &str) -> Result<Handle, String> {
        if raw.is_null() { Err(format!("{what} failed")) } else { Ok(Handle(raw)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

/// Blocking; call from a worker thread only. Bounded by the 10s per-phase timeouts.
pub fn fetch_latest_release() -> Result<ReleaseVersion, String> {
    unsafe {
        let session = Handle::open(
            WinHttpOpen(w!("MiniPlayer-UpdateCheck"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0),
            "WinHttpOpen",
        )?;
        WinHttpSetTimeouts(session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS).map_err(|e| e.message())?;
        let connection = Handle::open(WinHttpConnect(session.0, HOST, 443, 0), "WinHttpConnect")?;
        let request = Handle::open(
            WinHttpOpenRequest(connection.0, w!("HEAD"), LATEST_PATH, PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE),
            "WinHttpOpenRequest",
        )?;
        // The redirect target is the answer; following it would fetch the whole release page.
        let no_redirects = WINHTTP_DISABLE_REDIRECTS.to_ne_bytes();
        WinHttpSetOption(Some(request.0 as *const c_void), WINHTTP_OPTION_DISABLE_FEATURE, Some(&no_redirects)).map_err(|e| e.message())?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(|e| e.message())?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|e| e.message())?;
        let location = read_location(&request)?;
        parse_release_version(&location).ok_or_else(|| "no release found".to_string())
    }
}

fn read_location(request: &Handle) -> Result<String, String> {
    let mut buffer = [0u16; LOCATION_CAP];
    let mut bytes = (buffer.len() * size_of::<u16>()) as u32;
    unsafe {
        WinHttpQueryHeaders(request.0, WINHTTP_QUERY_LOCATION, PCWSTR::null(), Some(buffer.as_mut_ptr() as *mut c_void), &mut bytes, std::ptr::null_mut())
            .map_err(|_| "no release found".to_string())?;
    }
    let units = (bytes as usize / size_of::<u16>()).min(buffer.len());
    Ok(String::from_utf16_lossy(&buffer[..units]))
}

fn installer_parameters() -> String {
    format!("-NoProfile -NoExit -ExecutionPolicy Bypass -Command \"irm {INSTALL_URL} | iex\"")
}

/// Opens a visible PowerShell: the installer asks for UAC and restarts Explorer.
pub fn run_installer(owner: HWND) -> Result<(), String> {
    let parameters = HSTRING::from(installer_parameters());
    let result = unsafe { ShellExecuteW(Some(owner), w!("open"), w!("powershell.exe"), &parameters, PCWSTR::null(), SW_SHOWNORMAL) };
    // ShellExecute reports success with a value above 32.
    if result.0 as usize > 32 { Ok(()) } else { Err("could not start PowerShell".to_string()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installer_parameters_pipe_the_release_script() {
        let text = installer_parameters();
        assert!(text.ends_with("releases/latest/download/install.ps1 | iex\""));
        assert!(text.starts_with("-NoProfile -NoExit"));
    }

    #[test]
    fn current_version_is_parsed() {
        assert_ne!(current_version(), ReleaseVersion(0, 0, 0));
    }
}
