// UI strings in one table, plus the first-run marker. English only; every string still goes
// through Loc.S so the text lives in one place.

using System;
using System.IO;

namespace MiniPlayerBand
{
    static class Loc
    {
        public const string AppName = "Mini Player";

        static readonly Strings En = new Strings
        {
            Previous = "Previous",
            PlayPause = "Play / Pause",
            Next = "Next",
            Stop = "Stop",
            Copy = "Copy",
            TitleAndArtist = "Title and artist",
            TitleOnly = "Title only",
            ArtistOnly = "Artist only",
            About = "About / How to use",
            CheckUpdates = "Check for updates",
            UpToDate = "You have the latest version ({0}).",
            UpdateAvailable = "Version {0} is available (you have {1}).\n\nInstall it now? A PowerShell window will ask for administrator rights and restart Explorer.",
            UpdateFailed = "Could not check for updates: {0}",

            NoMedia = "No media",
            SmtcUnavailable = "SMTC unavailable",
            VolumePrefix = "Volume  ",
            Muted = "Muted",
            Unmuted = "Sound on",

            AboutDesc = "Follows whatever app is currently playing (browser, Spotify, etc.) via Windows SMTC.",
            ZonePrev = "Prev",
            ZonePlay = "Play / Pause",
            ZoneNext = "Next",
            FracLeft = "left 1/4",
            FracMiddle = "middle half",
            FracRight = "right 1/4",
            CheatVolume = "Scroll the wheel over the player  =  volume",
            CheatMute = "Middle-click  =  mute / unmute",
            CheatSeek = "Click the bottom edge  =  seek within the track",
            CheatMenu = "Right-click  =  menu (transport, copy title / artist, check for updates)",
            CheatHotkeysTrack = "Ctrl + Left / Right  =  previous / next track (anywhere in Windows)",
            CheatHotkeysVolume = "Ctrl + Up / Down  =  volume (anywhere in Windows; hold to repeat)",
            Ok = "OK",
        };

        // The active string table.
        public static Strings S => En;

        // ---- %AppData%\MiniPlayer\seen.txt: the About dialog has been shown once ----

        static string Dir =>
            Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "MiniPlayer");
        static string SeenPath => Path.Combine(Dir, "seen.txt");

        // Pure check, deliberately split from MarkSeen: writing here would spend the one
        // unprompted About even when the band dies before the dialog ever opens.
        public static bool IsFirstRun() => !File.Exists(SeenPath);

        // Call only once the dialog has actually been dismissed.
        public static void MarkSeen()
        {
            try
            {
                Directory.CreateDirectory(Dir);
                File.WriteAllText(SeenPath, "1");
            }
            catch { }  // can't record it -> it shows again, which beats crashing
        }
    }
}
