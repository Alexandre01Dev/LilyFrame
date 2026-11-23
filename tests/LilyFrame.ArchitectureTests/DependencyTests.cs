using System.Reflection;

namespace LilyFrame.ArchitectureTests;

public sealed class DependencyTests
{
    public static TheoryData<string> RuleIds()
    {
        TheoryData<string> data = new TheoryData<string>();
        foreach (DependencyRule rule in DependencyRules.All)
        {
            data.Add(rule.Id);
        }

        return data;
    }

    [Fact]
    public void LilyFrameAssembliesAreDiscovered()
    {
        string[] names = AssemblyCatalog.LilyFrameAssemblies.Select(a => a.GetName().Name!).ToArray();
        Assert.Contains("LilyFrame.Model", names);
        Assert.Contains("LilyFrame.Style", names);
        Assert.Contains("LilyFrame.Layout", names);
        Assert.Contains("LilyFrame.Web", names);
        Assert.Contains("LilyFrame.Style.Native", names);
        Assert.Contains("LilyFrame.Style.Core", names);
    }

    [Theory]
    [MemberData(nameof(RuleIds))]
    public void RuleHolds(string ruleId)
    {
        DependencyRule rule = DependencyRules.All.Single(r => r.Id == ruleId);
        List<string> violations = new List<string>();
        foreach (Assembly assembly in AssemblyCatalog.LilyFrameAssemblies)
        {
            string name = assembly.GetName().Name!;
            if (!rule.Applies(name))
            {
                continue;
            }

            foreach (string reference in DependencyRules.References(assembly, rule.Transitive))
            {
                if (rule.Forbidden(reference))
                {
                    violations.Add($"{name} -> {reference}");
                }
            }
        }

        Assert.True(violations.Count == 0, $"{rule.Description}\nViolations:\n  " + string.Join("\n  ", violations));
    }

    [Fact]
    public void EverySourceProjectIsCoveredByTheArchitectureTests()
    {
        DirectoryInfo root = AssemblyCatalog.FindRepositoryRoot();
        string src = Path.Combine(root.FullName, "src");
        HashSet<string> loaded = AssemblyCatalog.LilyFrameAssemblies
            .Select(a => a.GetName().Name!)
            .ToHashSet(StringComparer.Ordinal);
        string[] missing = Directory.EnumerateFiles(src, "*.csproj", SearchOption.AllDirectories)
            .Select(Path.GetFileNameWithoutExtension)
            .OfType<string>()
            .Where(name => !loaded.Contains(name))
            .Order(StringComparer.Ordinal)
            .ToArray();

        Assert.True(missing.Length == 0,
            "Add a ProjectReference to tests/LilyFrame.ArchitectureTests for: " + string.Join(", ", missing));
    }

    [Theory]
    [InlineData("Core", true)]
    [InlineData("FrogUI", true)]
    [InlineData("FrogStudio.Kernel", true)]
    [InlineData("FrogEngine.Native", true)]
    [InlineData("Froglet", false)]
    [InlineData("Froglet.Js", false)]
    [InlineData("CoreLib", false)]
    [InlineData("System.Runtime", false)]
    public void FrogEngineDetection(string name, bool expected)
    {
        Assert.Equal(expected, DependencyRules.IsFrogEngine(name));
    }

    [Theory]
    [InlineData("LilyFrame.Server", true)]
    [InlineData("LilyFrame.Data.Sqlite", true)]
    [InlineData("LilyFrame.Model", false)]
    [InlineData("LilyFrame.Serverless", false)]
    public void ServerSideDetection(string name, bool expected)
    {
        Assert.Equal(expected, DependencyRules.IsServerSide(name));
    }
}
