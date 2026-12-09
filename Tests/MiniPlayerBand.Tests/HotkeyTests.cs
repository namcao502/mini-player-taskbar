using System.Windows.Forms;
using MiniPlayerBand;
using Xunit;

namespace MiniPlayerBand.Tests
{
    public class HotkeyTests
    {
        const uint ModControl = 0x0002;
        const uint ModNoRepeat = 0x4000;

        [Theory]
        [InlineData(PlayerControl.HotkeyCommand.Previous, Keys.Left)]
        [InlineData(PlayerControl.HotkeyCommand.Next, Keys.Right)]
        [InlineData(PlayerControl.HotkeyCommand.VolumeUp, Keys.Up)]
        [InlineData(PlayerControl.HotkeyCommand.VolumeDown, Keys.Down)]
        public void HotkeyKey_ReturnsArrow_ForEachCommand(PlayerControl.HotkeyCommand command, Keys expected)
        {
            Assert.Equal(expected, PlayerControl.HotkeyKey(command));
        }

        [Theory]
        [InlineData(PlayerControl.HotkeyCommand.Previous)]
        [InlineData(PlayerControl.HotkeyCommand.Next)]
        public void HotkeyModifiers_ReturnsControlWithoutRepeat_ForTrackSkip(PlayerControl.HotkeyCommand command)
        {
            Assert.Equal(ModControl | ModNoRepeat, PlayerControl.HotkeyModifiers(command));
        }

        [Theory]
        [InlineData(PlayerControl.HotkeyCommand.VolumeUp)]
        [InlineData(PlayerControl.HotkeyCommand.VolumeDown)]
        public void HotkeyModifiers_ReturnsControlWithRepeat_ForVolume(PlayerControl.HotkeyCommand command)
        {
            Assert.Equal(ModControl, PlayerControl.HotkeyModifiers(command));
        }

        [Theory]
        [InlineData(PlayerControl.HotkeyCommand.VolumeUp, 1)]
        [InlineData(PlayerControl.HotkeyCommand.VolumeDown, -1)]
        [InlineData(PlayerControl.HotkeyCommand.Previous, 0)]
        [InlineData(PlayerControl.HotkeyCommand.Next, 0)]
        public void HotkeyVolumeNotches_ReturnsDirection_ForEachCommand(PlayerControl.HotkeyCommand command, int expected)
        {
            Assert.Equal(expected, PlayerControl.HotkeyVolumeNotches(command));
        }
    }
}
