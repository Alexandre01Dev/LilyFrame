namespace LillyFrame.Tests;

public sealed class SmokeTests
{
    [Fact]
    public void AssembliesLoad()
    {
        Assert.Equal("LillyFrame.Model", typeof(LillyFrame.Model.AssemblyMarker).Assembly.GetName().Name);
        Assert.Equal("LillyFrame.Style", typeof(LillyFrame.Style.AssemblyMarker).Assembly.GetName().Name);
    }
}
