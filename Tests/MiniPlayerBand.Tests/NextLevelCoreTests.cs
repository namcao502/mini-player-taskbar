using MiniPlayerBand;
using Xunit;

namespace MiniPlayerBand.Tests
{
    public class NextLevelCoreTests
    {
        [Fact]
        public void NextLevelCore_ReturnsExactZero_WhenFloatDriftLeavesAResidue()
        {
            var result = SystemVolume.NextLevelCore(0.0200001f, -0.02f);

            Assert.Equal(0f, result);
        }

        [Fact]
        public void NextLevelCore_SnapsToWholePercent()
        {
            var result = SystemVolume.NextLevelCore(0.4999f, 0.02f);

            Assert.Equal(0.52f, result);
        }

        [Theory]
        [InlineData(0.01f, -0.02f, 0f)]
        [InlineData(0.99f, 0.02f, 1f)]
        public void NextLevelCore_ClampsToRange(float cur, float delta, float expected)
        {
            var result = SystemVolume.NextLevelCore(cur, delta);

            Assert.Equal(expected, result);
        }
    }
}
