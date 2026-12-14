// UI strings, hand-rolled rather than .resx: the band ships as one RegAsm-registered DLL
// and satellite probing is a burden. The Vietnamese literals need this file to stay UTF-8.

using System;
using System.Globalization;
using System.IO;

namespace MiniPlayerBand
{
    static class Loc
    {
        // Language names are shown as endonyms in both languages (standard practice).
        public const string EnglishName = "English";
        public const string VietnameseName = "Tiếng Việt";
        public const string AppName = "Mini Player";  // product name, not translated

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
            Language = "Language",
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
            CheatMenu = "Right-click  =  menu (transport, copy title / artist)",
            CheatHotkeys = "Ctrl + Left / Right  =  previous / next;  Ctrl + Up / Down  =  volume",
            Ok = "OK",
        };

        static readonly Strings Vi = new Strings
        {
            Previous = "Bài trước",
            PlayPause = "Phát / Tạm dừng",
            Next = "Bài sau",
            Stop = "Dừng",
            Copy = "Sao chép",
            TitleAndArtist = "Tên bài và nghệ sĩ",
            TitleOnly = "Chỉ tên bài",
            ArtistOnly = "Chỉ nghệ sĩ",
            About = "Giới thiệu / Cách dùng",
            Language = "Ngôn ngữ",
            CheckUpdates = "Kiểm tra cập nhật",
            UpToDate = "Bạn đang dùng phiên bản mới nhất ({0}).",
            UpdateAvailable = "Đã có phiên bản {0} (bạn đang dùng {1}).\n\nCài ngay? Cửa sổ PowerShell sẽ xin quyền quản trị và khởi động lại Explorer.",
            UpdateFailed = "Không kiểm tra được cập nhật: {0}",

            NoMedia = "Không có nội dung",
            SmtcUnavailable = "SMTC không khả dụng",
            VolumePrefix = "Âm lượng  ",
            Muted = "Đã tắt tiếng",
            Unmuted = "Đã bật tiếng",

            AboutDesc = "Hiển thị ứng dụng đang phát (trình duyệt, Spotify, v.v.) qua Windows SMTC.",
            ZonePrev = "Bài trước",
            ZonePlay = "Phát / Dừng",
            ZoneNext = "Bài sau",
            FracLeft = "trái 1/4",
            FracMiddle = "giữa 1/2",
            FracRight = "phải 1/4",
            CheatVolume = "Lăn chuột trên trình phát  =  âm lượng",
            CheatMute = "Nhấn chuột giữa  =  tắt / bật tiếng",
            CheatSeek = "Nhấn mép dưới  =  tua trong bài",
            CheatMenu = "Nhấn chuột phải  =  menu (điều khiển, sao chép tên / nghệ sĩ)",
            CheatHotkeys = "Ctrl + Trái / Phải  =  bài trước / sau;  Ctrl + Lên / Xuống  =  âm lượng",
            Ok = "OK",
        };

        static Lang _current = Load();

        // Current language. Setting it persists the choice immediately.
        public static Lang Current
        {
            get => _current;
            set { _current = value; Save(value); }
        }

        // The active string table.
        public static Strings S => _current == Lang.Vi ? Vi : En;

        // ---- persistence: %AppData%\MiniPlayer\lang.txt holding "en" / "vi" ----

        static string Dir =>
            Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "MiniPlayer");
        static string FilePath => Path.Combine(Dir, "lang.txt");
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

        // Saved choice if present, else the Windows display language (vi -> Vietnamese).
        static Lang Load()
        {
            try
            {
                if (File.Exists(FilePath) && File.ReadAllText(FilePath).Trim().Equals("vi", StringComparison.OrdinalIgnoreCase))
                    return Lang.Vi;
                if (File.Exists(FilePath))
                    return Lang.En;
            }
            catch { }
            try
            {
                if (CultureInfo.CurrentUICulture.TwoLetterISOLanguageName.Equals("vi", StringComparison.OrdinalIgnoreCase))
                    return Lang.Vi;
            }
            catch { }
            return Lang.En;
        }

        static void Save(Lang lang)
        {
            try
            {
                Directory.CreateDirectory(Dir);
                File.WriteAllText(FilePath, lang == Lang.Vi ? "vi" : "en");
            }
            catch { }  // a failed write just means the choice isn't remembered
        }
    }
}
