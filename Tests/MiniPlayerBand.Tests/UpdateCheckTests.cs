using System;
using MiniPlayerBand;
using Xunit;

namespace MiniPlayerBand.Tests
{
    public class UpdateCheckTests
    {
        [Fact]
        public void ParseReleaseVersion_ReturnsVersion_FromTagRedirect()
        {
            var version = PlayerControl.ParseReleaseVersion("https://github.com/namcao502/mini-player-taskbar/releases/tag/v1.2.3");

            Assert.Equal(new Version(1, 2, 3, 0), version);
        }

        [Fact]
        public void ParseReleaseVersion_ReturnsVersion_WhenTagHasNoVPrefix()
        {
            Assert.Equal(new Version(2, 0, 0, 0), PlayerControl.ParseReleaseVersion("https://github.com/o/r/releases/tag/2.0"));
        }

        [Theory]
        [InlineData(null)]
        [InlineData("")]
        [InlineData("https://github.com/namcao502/mini-player-taskbar/releases")]
        [InlineData("https://github.com/o/r/releases/tag/nightly")]
        public void ParseReleaseVersion_ReturnsNull_WhenNoVersionTag(string location)
        {
            Assert.Null(PlayerControl.ParseReleaseVersion(location));
        }

        [Theory]
        [InlineData("1.0.1.0", "1.0.0.0", true)]
        [InlineData("1.1.0.0", "1.0.9.0", true)]
        [InlineData("1.0.0.0", "1.0.0.0", false)]
        [InlineData("1.0.0.0", "1.2.0.0", false)]
        public void IsNewerRelease_ComparesVersions(string latest, string current, bool expected)
        {
            Assert.Equal(expected, PlayerControl.IsNewerRelease(new Version(latest), new Version(current)));
        }
    }
}
