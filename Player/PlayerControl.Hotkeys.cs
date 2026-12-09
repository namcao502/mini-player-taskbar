// Global Ctrl+arrow hotkeys: Left/Right skip tracks, Up/Down change volume. They are
// system-wide, so they also replace word-jump (Ctrl+Left/Right) in every other app.

using System;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace MiniPlayerBand
{
    partial class PlayerControl
    {
        // Doubles as the RegisterHotKey id, so it must stay nonzero and unique.
        public enum HotkeyCommand { Previous = 1, Next = 2, VolumeUp = 3, VolumeDown = 4 }

        const int WM_HOTKEY = 0x0312;
        const uint MOD_CONTROL = 0x0002;
        const uint MOD_NOREPEAT = 0x4000;

        [DllImport("user32.dll", SetLastError = true)] static extern bool RegisterHotKey(IntPtr hwnd, int id, uint modifiers, uint vk);
        [DllImport("user32.dll")] static extern bool UnregisterHotKey(IntPtr hwnd, int id);

        internal static Keys HotkeyKey(HotkeyCommand command)
        {
            switch (command)
            {
                case HotkeyCommand.Previous: return Keys.Left;
                case HotkeyCommand.Next: return Keys.Right;
                case HotkeyCommand.VolumeUp: return Keys.Up;
                default: return Keys.Down;
            }
        }

        // Holding a volume key ramps it; holding a skip key must not skip a dozen tracks.
        internal static uint HotkeyModifiers(HotkeyCommand command)
        {
            bool isTrackSkip = command == HotkeyCommand.Previous || command == HotkeyCommand.Next;
            return isTrackSkip ? MOD_CONTROL | MOD_NOREPEAT : MOD_CONTROL;
        }

        internal static int HotkeyVolumeNotches(HotkeyCommand command)
        {
            if (command == HotkeyCommand.VolumeUp) return 1;
            if (command == HotkeyCommand.VolumeDown) return -1;
            return 0;
        }

        // Fails silently when another window holds the combo -- e.g. the band already does
        // and this is AboutForm's demo player, which then just has no hotkeys.
        void RegisterHotkeys()
        {
            foreach (HotkeyCommand command in Enum.GetValues(typeof(HotkeyCommand)))
                RegisterHotKey(Handle, (int)command, HotkeyModifiers(command), (uint)HotkeyKey(command));
        }

        void UnregisterHotkeys()
        {
            foreach (HotkeyCommand command in Enum.GetValues(typeof(HotkeyCommand)))
                UnregisterHotKey(Handle, (int)command);
        }

        protected override void OnHandleDestroyed(EventArgs e)
        {
            UnregisterHotkeys();
            base.OnHandleDestroyed(e);
        }

        protected override void WndProc(ref Message m)
        {
            if (m.Msg == WM_HOTKEY)
            {
                RunHotkey((HotkeyCommand)m.WParam.ToInt32());
                return;
            }
            base.WndProc(ref m);
        }

        void RunHotkey(HotkeyCommand command)
        {
            int notches = HotkeyVolumeNotches(command);
            if (notches != 0) { AdjustVolumeAndShow(notches); return; }
            RunZone(command == HotkeyCommand.Previous ? 0 : 2);
        }
    }
}
