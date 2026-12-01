using System.Drawing;
using MiniPlayerBand;
using Xunit;

namespace MiniPlayerBand.Tests
{
    public class IsFullyOnScreenTests
    {
        static readonly Rectangle Screen1080 = new Rectangle(0, 0, 1920, 1080);

        [Fact]
        public void IsFullyOnScreen_ReturnsTrue_WhenTaskbarIsShown()
        {
            var tray = Rectangle.FromLTRB(0, 1040, 1920, 1080);

            Assert.True(TaskbarColor.IsFullyOnScreen(tray, Screen1080));
        }

        [Fact]
        public void IsFullyOnScreen_ReturnsFalse_WhenTaskbarIsAutoHidden()
        {
            // Measured: an auto-hidden bottom taskbar leaves 2px on screen.
            var tray = Rectangle.FromLTRB(0, 1078, 1920, 1118);

            Assert.False(TaskbarColor.IsFullyOnScreen(tray, Screen1080));
        }

        [Fact]
        public void IsFullyOnScreen_ReturnsFalse_WhenTaskbarIsSlidingIn()
        {
            var tray = Rectangle.FromLTRB(0, 1060, 1920, 1100);

            Assert.False(TaskbarColor.IsFullyOnScreen(tray, Screen1080));
        }

        [Fact]
        public void IsFullyOnScreen_ReturnsFalse_WhenTopTaskbarIsAutoHidden()
        {
            var tray = Rectangle.FromLTRB(0, -38, 1920, 2);

            Assert.False(TaskbarColor.IsFullyOnScreen(tray, Screen1080));
        }

        [Fact]
        public void IsFullyOnScreen_ReturnsTrue_OnSecondMonitor()
        {
            var screen = new Rectangle(1920, 0, 1920, 1080);
            var tray = Rectangle.FromLTRB(1920, 1040, 3840, 1080);

            Assert.True(TaskbarColor.IsFullyOnScreen(tray, screen));
        }
    }
}
