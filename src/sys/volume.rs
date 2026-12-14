//! Master volume and mute through Core Audio directly: the volume media key would pop the
//! Windows OSD banner over the taskbar. Runs on the UI thread, whose STA Explorer already set up.

use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};

use crate::logic::input::next_volume_level;

fn endpoint_volume() -> Option<IAudioEndpointVolume> {
    unsafe {
        let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()
    }
}

/// Shifts the master level by `delta` (0..1 scale) and returns the new percentage.
pub fn adjust_volume(delta: f32) -> Option<i32> {
    let volume = endpoint_volume()?;
    unsafe {
        let current = volume.GetMasterVolumeLevelScalar().ok()?;
        let next = next_volume_level(current, delta);
        volume.SetMasterVolumeLevelScalar(next, std::ptr::null()).ok()?;
        // Scalar 0 is the device minimum, not silence: mute there, and undo only that auto-mute.
        if next == 0.0 {
            let _ = volume.SetMute(true, std::ptr::null());
        } else if current == 0.0 {
            let _ = volume.SetMute(false, std::ptr::null());
        }
        Some((next * 100.0).round() as i32)
    }
}

/// Flips the master mute and returns the new state.
pub fn toggle_mute() -> Option<bool> {
    let volume = endpoint_volume()?;
    unsafe {
        let muted = volume.GetMute().ok()?.as_bool();
        volume.SetMute(!muted, std::ptr::null()).ok()?;
        Some(!muted)
    }
}
