// Master volume + mute through Core Audio directly, not the volume media key: that key
// pops the Windows OSD banner over the taskbar, which is where the band lives.

using System;
using System.Runtime.InteropServices;

namespace MiniPlayerBand
{
    static class SystemVolume
    {
        // Default render endpoint's volume control; caller releases via Marshal.ReleaseComObject.
        static IAudioEndpointVolume GetVolume()
        {
            var en = (IMMDeviceEnumerator)new MMDeviceEnumerator();
            if (en.GetDefaultAudioEndpoint(0 /*eRender*/, 0 /*eConsole*/, out var dev) != 0 || dev == null) return null;
            var iid = typeof(IAudioEndpointVolume).GUID;
            if (dev.Activate(ref iid, 1 /*CLSCTX_INPROC_SERVER*/, IntPtr.Zero, out var o) != 0 || o == null) return null;
            return (IAudioEndpointVolume)o;
        }

        // Snapped to whole percents: summing 0.02f steps drifts, and a 1e-7 residue reads
        // as "0%" while still being audible.
        internal static float NextLevelCore(float cur, float delta)
        {
            double next = Math.Round((cur + delta) * 100) / 100;
            return (float)Math.Max(0, Math.Min(1, next));
        }

        // Shift the master level and return the new percentage, or -1 on failure.
        internal static int Adjust(float delta)
        {
            var vol = GetVolume();
            if (vol == null) return -1;
            try
            {
                if (vol.GetMasterVolumeLevelScalar(out float cur) != 0) return -1;
                float next = NextLevelCore(cur, delta);
                var ctx = Guid.Empty;
                vol.SetMasterVolumeLevelScalar(next, ref ctx);
                // Scalar 0 is the device's minimum dB, not silence, so mute at 0 like the
                // Windows flyout does; undo only that auto-mute, not a middle-click one.
                if (next == 0f) vol.SetMute(true, ref ctx);
                else if (cur == 0f) vol.SetMute(false, ref ctx);
                return (int)Math.Round(next * 100);
            }
            catch { return -1; }
            finally { Marshal.ReleaseComObject(vol); }
        }

        // Flip the master mute; returns the new state, or null on failure.
        internal static bool? ToggleMute()
        {
            var vol = GetVolume();
            if (vol == null) return null;
            try
            {
                if (vol.GetMute(out bool cur) != 0) return null;
                var ctx = Guid.Empty;
                vol.SetMute(!cur, ref ctx);
                return !cur;
            }
            catch { return null; }
            finally { Marshal.ReleaseComObject(vol); }
        }
    }
}
