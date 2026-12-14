//! Per-user COM registration under HKCU\Software\Classes: no administrator needed. Whether
//! Explorer accepts a deskband registered only there is one of the prototype's questions.

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, MAX_PATH, WIN32_ERROR};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey, RegCreateKeyExW,
    RegDeleteTreeW, RegSetValueExW,
};
use windows_core::{HSTRING, PCWSTR};

use crate::{BAND_TITLE, CLSID_BAND, dll_instance};

const CATID_DESKBAND: &str = "{00021492-0000-0000-C000-000000000046}";

fn clsid_key() -> String {
    format!("Software\\Classes\\CLSID\\{{{:?}}}", CLSID_BAND)
}

fn check(status: WIN32_ERROR) -> windows_core::Result<()> {
    if status == ERROR_SUCCESS { Ok(()) } else { Err(status.to_hresult().into()) }
}

/// Creates (or opens) HKCU\<path> and sets its default value, or `name` when given.
fn set_value(path: &str, name: Option<&str>, value: &str) -> windows_core::Result<()> {
    let mut key = HKEY::default();
    unsafe {
        check(RegCreateKeyExW(HKEY_CURRENT_USER, &HSTRING::from(path), None, None, REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut key, None))?;
        let data: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 2);
        let name_h = name.map(HSTRING::from);
        let name_p = name_h.as_ref().map(|h| PCWSTR(h.as_ptr())).unwrap_or(PCWSTR::null());
        let result = check(RegSetValueExW(key, name_p, None, REG_SZ, Some(bytes)));
        let _ = RegCloseKey(key);
        result
    }
}

fn delete_tree(path: &str) -> windows_core::Result<()> {
    let status = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(path)) };
    if status == ERROR_FILE_NOT_FOUND { Ok(()) } else { check(status) }
}

/// Explorer caches the CATID_DeskBand member list; drop it so the Toolbars menu re-reads it.
fn drop_category_cache() -> windows_core::Result<()> {
    let base = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Discardable\\PostSetup";
    delete_tree(&format!("{base}\\Component Categories\\{CATID_DESKBAND}"))?;
    delete_tree(&format!("{base}\\Component Categories64\\{CATID_DESKBAND}"))
}

pub fn register() -> windows_core::Result<()> {
    let mut buffer = [0u16; MAX_PATH as usize];
    let length = unsafe { GetModuleFileNameW(Some(dll_instance().into()), &mut buffer) } as usize;
    let dll_path = String::from_utf16_lossy(&buffer[..length]);

    let key = clsid_key();
    set_value(&key, None, BAND_TITLE)?;
    set_value(&format!("{key}\\InprocServer32"), None, &dll_path)?;
    set_value(&format!("{key}\\InprocServer32"), Some("ThreadingModel"), "Apartment")?;
    set_value(&format!("{key}\\Implemented Categories\\{CATID_DESKBAND}"), None, "")?;
    drop_category_cache()
}

pub fn unregister() -> windows_core::Result<()> {
    delete_tree(&clsid_key())?;
    drop_category_cache()
}
