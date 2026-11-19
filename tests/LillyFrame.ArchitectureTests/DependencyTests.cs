using System.Reflection;

namespace LillyFrame.ArchitectureTests;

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
    public void LillyFrameAssembliesAreDiscovered()
    {
        string[] names = AssemblyCatalog.LillyFrameAssemblies.Select(a => a.GetName().Name!).ToArray();
        Assert.Contains("LillyFrame.Model", names);
        Assert.Contains("LillyFrame.Style", names);
        Assert.Contains("LillyFrame.Layout", names);
        Assert.Contains("LillyFrame.Web", names);
    }

    [Theory]
    [MemberData(nameof(RuleIds))]
    public void RuleHolds(string ruleId)
    {
        DependencyRule rule = DependencyRules.All.Single(r => r.Id == ruleId);
        List<string> violations = new List<string>();
        foreach (Assembly assembly in AssemblyCatalog.LillyFrameAssemblies)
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
        HashSet<string> loaded = AssemblyCatalog.LillyFrameAssemblies
            .Select(a => a.GetName().Name!)
            .ToHashSet(StringComparer.Ordinal);
        string[] missing = Directory.EnumerateFiles(src, "*.csproj", SearchOption.AllDirectories)
            .Select(Path.GetFileNameWithoutExtension)
            .OfType<string>()
            .Where(name => !loaded.Contains(name))
            .Order(StringComparer.Ordinal)
            .ToArray();

        Assert.True(missing.Length == 0,
            "Add a ProjectReference to tests/LillyFrame.ArchitectureTests for: " + string.Join(", ", missing));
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
    [InlineData("LillyFrame.Server", true)]
    [InlineData("LillyFrame.Data.Sqlite", true)]
    [InlineData("LillyFrame.Model", false)]
    [InlineData("LillyFrame.Serverless", false)]
    public void ServerSideDetection(string name, bool expected)
    {
        Assert.Equal(expected, DependencyRules.IsServerSide(name));
    }
}
