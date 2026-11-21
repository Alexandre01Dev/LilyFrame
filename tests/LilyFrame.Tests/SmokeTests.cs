namespace LilyFrame.Tests;

public sealed class SmokeTests
{
    [Fact]
    public void AssembliesLoad()
    {
        Assert.Equal("LilyFrame.Model", typeof(LilyFrame.Model.AssemblyMarker).Assembly.GetName().Name);
        Assert.Equal("LilyFrame.Style", typeof(LilyFrame.Style.AssemblyMarker).Assembly.GetName().Name);
    }
}
