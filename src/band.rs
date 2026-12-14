//! The deskband COM object: the IDeskBand2 / IObjectWithSite / IPersistStream set Explorer
//! needs before it will host a band. The window itself lives in player/.

use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, E_NOINTERFACE, E_NOTIMPL, HWND, POINTL, RECT, S_FALSE};
use windows::Win32::System::Com::{IPersist_Impl, IPersistStream, IPersistStream_Impl, IStream};
use windows::Win32::System::Ole::{IObjectWithSite, IObjectWithSite_Impl, IOleWindow, IOleWindow_Impl};
use windows::Win32::UI::Shell::{
    DBIM_ACTUAL, DBIM_MAXSIZE, DBIM_MINSIZE, DBIM_MODEFLAGS, DBIM_TITLE, DBIMF_NORMAL, DBIMF_VARIABLEHEIGHT,
    DESKBANDINFO, IDeskBand, IDeskBand_Impl, IDeskBand2, IDeskBand2_Impl, IDockingWindow, IDockingWindow_Impl,
};
use windows_core::{BOOL, GUID, HRESULT, IUnknown, Interface, Ref, implement};

use crate::{CLSID_BAND, object_created, object_destroyed, player, sys};

const MIN_WIDTH: i32 = 150;
const DEFAULT_HEIGHT: i32 = 30;

/// The site pointer is only ever touched on Explorer's STA thread, which is also the only
/// thread that calls this band; windows-rs still demands Send + Sync of every field.
struct ApartmentBound(IUnknown);
unsafe impl Send for ApartmentBound {}
unsafe impl Sync for ApartmentBound {}

#[implement(IDeskBand2, IDeskBand, IDockingWindow, IOleWindow, IObjectWithSite, IPersistStream)]
pub struct Band {
    site: Mutex<Option<ApartmentBound>>,
    hwnd: AtomicIsize,
    composited: AtomicBool,
}

impl Band {
    pub fn new() -> Self {
        object_created();
        Band { site: Mutex::new(None), hwnd: AtomicIsize::new(0), composited: AtomicBool::new(true) }
    }

    fn hwnd(&self) -> HWND {
        HWND(self.hwnd.load(Ordering::SeqCst) as *mut c_void)
    }

    fn destroy_window(&self) {
        let hwnd = HWND(self.hwnd.swap(0, Ordering::SeqCst) as *mut c_void);
        if !hwnd.is_invalid() {
            player::destroy(hwnd);
        }
    }

    fn set_site(&self, site: Option<IUnknown>) {
        if let Ok(mut guard) = self.site.lock() {
            *guard = site.map(ApartmentBound);
        }
    }
}

impl Drop for Band {
    fn drop(&mut self) {
        self.destroy_window();
        object_destroyed();
    }
}

impl IOleWindow_Impl for Band_Impl {
    fn GetWindow(&self) -> windows_core::Result<HWND> {
        Ok(self.hwnd())
    }

    fn ContextSensitiveHelp(&self, _enter: BOOL) -> windows_core::Result<()> {
        Err(E_NOTIMPL.into())
    }
}

impl IDockingWindow_Impl for Band_Impl {
    fn ShowDW(&self, show: BOOL) -> windows_core::Result<()> {
        player::show(self.hwnd(), show.as_bool());
        Ok(())
    }

    fn CloseDW(&self, _reserved: u32) -> windows_core::Result<()> {
        self.destroy_window();
        Ok(())
    }

    fn ResizeBorderDW(&self, _border: *const RECT, _site: Ref<IUnknown>, _reserved: BOOL) -> windows_core::Result<()> {
        Err(E_NOTIMPL.into())
    }
}

impl IDeskBand_Impl for Band_Impl {
    fn GetBandInfo(&self, _band_id: u32, _view_mode: u32, info: *mut DESKBANDINFO) -> windows_core::Result<()> {
        let Some(info) = (unsafe { info.as_mut() }) else {
            return Err(E_INVALIDARG.into());
        };
        let height = sys::taskbar::taskbar_height().unwrap_or(DEFAULT_HEIGHT);
        if info.dwMask & DBIM_MINSIZE != 0 {
            info.ptMinSize = POINTL { x: MIN_WIDTH, y: height };
        }
        if info.dwMask & DBIM_MAXSIZE != 0 {
            info.ptMaxSize = POINTL { x: -1, y: -1 };
        }
        if info.dwMask & DBIM_ACTUAL != 0 {
            info.ptActual = POINTL { x: MIN_WIDTH, y: height };
        }
        // Clearing DBIM_TITLE tells the taskbar not to draw a caption beside the band;
        // the Toolbars menu takes its name from the registry, not from here.
        info.dwMask &= !DBIM_TITLE;
        if info.dwMask & DBIM_MODEFLAGS != 0 {
            info.dwModeFlags = DBIMF_NORMAL | DBIMF_VARIABLEHEIGHT;
        }
        Ok(())
    }
}

impl IDeskBand2_Impl for Band_Impl {
    fn CanRenderComposited(&self) -> windows_core::Result<BOOL> {
        Ok(BOOL(1))
    }

    fn SetCompositionState(&self, enabled: BOOL) -> windows_core::Result<()> {
        self.composited.store(enabled.as_bool(), Ordering::SeqCst);
        player::repaint(self.hwnd());
        Ok(())
    }

    fn GetCompositionState(&self) -> windows_core::Result<BOOL> {
        Ok(BOOL::from(self.composited.load(Ordering::SeqCst)))
    }
}

impl IObjectWithSite_Impl for Band_Impl {
    /// A null site means "go away"; a real one hands over the taskbar window to parent into.
    fn SetSite(&self, site: Ref<IUnknown>) -> windows_core::Result<()> {
        self.destroy_window();
        self.set_site(None);
        let Some(site) = site.as_ref() else {
            return Ok(());
        };
        let parent = site.cast::<IOleWindow>()?;
        let parent_hwnd = unsafe { parent.GetWindow()? };
        let hwnd = player::create(parent_hwnd).ok_or_else(|| windows_core::Error::from(E_FAIL))?;
        self.hwnd.store(hwnd.0 as isize, Ordering::SeqCst);
        self.set_site(Some(site.clone()));
        Ok(())
    }

    fn GetSite(&self, riid: *const GUID, ppv: *mut *mut c_void) -> windows_core::Result<()> {
        let guard = self.site.lock().map_err(|_| windows_core::Error::from(E_FAIL))?;
        match guard.as_ref() {
            Some(site) => unsafe { site.0.query(riid, ppv).ok() },
            None => {
                unsafe { *ppv = std::ptr::null_mut() };
                Err(E_NOINTERFACE.into())
            }
        }
    }
}

impl IPersist_Impl for Band_Impl {
    fn GetClassID(&self) -> windows_core::Result<GUID> {
        Ok(CLSID_BAND)
    }
}

impl IPersistStream_Impl for Band_Impl {
    fn IsDirty(&self) -> HRESULT {
        S_FALSE
    }

    fn Load(&self, _stream: Ref<IStream>) -> windows_core::Result<()> {
        Ok(())
    }

    fn Save(&self, _stream: Ref<IStream>, _clear_dirty: BOOL) -> windows_core::Result<()> {
        Ok(())
    }

    fn GetSizeMax(&self) -> windows_core::Result<u64> {
        Ok(0)
    }
}
