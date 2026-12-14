// "Check for updates": compare the running assembly with the latest GitHub release and,
// on request, run the same one-line installer the README documents.

using System;
using System.Diagnostics;
using System.Net;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace MiniPlayerBand
{
    partial class PlayerControl
    {
        const string LatestReleaseUrl = "https://github.com/namcao502/mini-player-taskbar/releases/latest";
        const string InstallCommand = "irm " + LatestReleaseUrl + "/download/install.ps1 | iex";
        const string TagMarker = "/tag/";

        // ".../releases/tag/v1.2.3" -> 1.2.3.0; null when the URL carries no version tag.
        internal static Version ParseReleaseVersion(string location)
        {
            if (string.IsNullOrEmpty(location)) return null;
            int at = location.LastIndexOf(TagMarker, StringComparison.Ordinal);
            if (at < 0) return null;
            string tag = location.Substring(at + TagMarker.Length).TrimStart('v', 'V');
            if (!Version.TryParse(tag, out var parsed)) return null;
            // Pad to four parts: an unset part is -1 and would sort below the assembly's 0.
            return new Version(parsed.Major, parsed.Minor, Math.Max(parsed.Build, 0), Math.Max(parsed.Revision, 0));
        }

        internal static bool IsNewerRelease(Version latest, Version current) => latest.CompareTo(current) > 0;

        // The redirect target of /releases/latest names the newest tag; no API call, no JSON.
        static Version FetchLatestReleaseVersion()
        {
            // explorer.exe has no .NET config, so the CLR defaults to SSL3/TLS 1.0, which GitHub
            // rejects. Add TLS 1.2 rather than assign, so nothing else in Explorer loses a protocol.
            ServicePointManager.SecurityProtocol |= SecurityProtocolType.Tls12;
            var request = (HttpWebRequest)WebRequest.Create(LatestReleaseUrl);
            request.Method = "HEAD";
            request.AllowAutoRedirect = false;
            request.UserAgent = "MiniPlayer-UpdateCheck";
            request.Timeout = 10000;
            using (var response = (HttpWebResponse)request.GetResponse())
            {
                var version = ParseReleaseVersion(response.Headers["Location"]);
                if (version == null) throw new InvalidOperationException("no release found (HTTP " + (int)response.StatusCode + ")");
                return version;
            }
        }

        async Task CheckForUpdatesAsync()
        {
            _miUpdate.Enabled = false;
            var current = typeof(PlayerControl).Assembly.GetName().Version;
            Version latest = null;
            string error = null;
            try { latest = await Task.Run(FetchLatestReleaseVersion); }
            catch (Exception ex) { error = ex.Message; }
            // No SynchronizationContext in Explorer: the await resumes off the UI thread.
            UiPost(() =>
            {
                _miUpdate.Enabled = true;
                if (error != null)
                {
                    MessageBox.Show(this, string.Format(Loc.S.UpdateFailed, error), Loc.AppName, MessageBoxButtons.OK, MessageBoxIcon.Warning);
                    return;
                }
                if (!IsNewerRelease(latest, current))
                {
                    MessageBox.Show(this, string.Format(Loc.S.UpToDate, current.ToString(3)), Loc.AppName, MessageBoxButtons.OK, MessageBoxIcon.Information);
                    return;
                }
                string prompt = string.Format(Loc.S.UpdateAvailable, latest.ToString(3), current.ToString(3));
                if (MessageBox.Show(this, prompt, Loc.AppName, MessageBoxButtons.YesNo, MessageBoxIcon.Question) == DialogResult.Yes)
                    RunInstaller();
            });
        }

        // A visible window: the installer asks for UAC and restarts Explorer, which takes
        // this band down with it, so the console is where the user reads the outcome.
        void RunInstaller()
        {
            try
            {
                Process.Start(new ProcessStartInfo("powershell.exe", "-NoProfile -NoExit -ExecutionPolicy Bypass -Command \"" + InstallCommand + "\"")
                {
                    UseShellExecute = true,
                });
            }
            catch (Exception ex)
            {
                MessageBox.Show(this, string.Format(Loc.S.UpdateFailed, ex.Message), Loc.AppName, MessageBoxButtons.OK, MessageBoxIcon.Warning);
            }
        }
    }
}
