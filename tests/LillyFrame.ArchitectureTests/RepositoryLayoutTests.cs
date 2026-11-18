using System.Xml.Linq;

namespace LillyFrame.ArchitectureTests;

public sealed class RepositoryLayoutTests
{
    [Fact]
    public void L0RepositoryFilesAndCentralBuildPolicyArePresent()
    {
        DirectoryInfo root = AssemblyCatalog.FindRepositoryRoot();
        string[] requiredFiles =
        {
            "LillyFrame.sln", "Directory.Build.props", "Directory.Packages.props", "nuget.config", ".gitignore",
            "AGENTS.md", "README.md", "LICENSE", "docs/spec.md", "docs/studio-spec.md", "docs/moss.md",
        };
        Assert.All(requiredFiles, file => Assert.True(File.Exists(Path.Combine(root.FullName, file)), file));

        XDocument props = XDocument.Load(Path.Combine(root.FullName, "Directory.Build.props"));
        XElement propertyGroup = Assert.Single(props.Descendants("PropertyGroup"));
        Assert.Equal("net10.0", (string?)propertyGroup.Element("TargetFramework"));
        Assert.Equal("enable", (string?)propertyGroup.Element("Nullable"));
        Assert.Equal("true", (string?)propertyGroup.Element("TreatWarningsAsErrors"));

        XDocument packages = XDocument.Load(Path.Combine(root.FullName, "Directory.Packages.props"));
        Assert.Equal("true", (string?)packages.Descendants("ManagePackageVersionsCentrally").Single());
        Assert.NotEmpty(packages.Descendants("PackageVersion"));

        XDocument nuget = XDocument.Load(Path.Combine(root.FullName, "nuget.config"));
        Assert.Contains(nuget.Descendants("add"), source => (string?)source.Attribute("key") == "nuget.org");
    }

    [Fact]
    public void ProjectPackageVersionsAreCentralAndNoProjectReferencesFrogEngine()
    {
        DirectoryInfo root = AssemblyCatalog.FindRepositoryRoot();
        string sourceRoot = Path.Combine(root.FullName, "src");
        foreach (string projectPath in Directory.EnumerateFiles(sourceRoot, "*.csproj", SearchOption.AllDirectories))
        {
            XDocument project = XDocument.Load(projectPath);
            Assert.DoesNotContain(project.Descendants("PackageReference"),
                reference => reference.Attribute("Version") is not null);
            foreach (XElement reference in project.Descendants("ProjectReference"))
            {
                string include = (string?)reference.Attribute("Include") ?? "";
                Assert.DoesNotContain("FrogEngine", include, StringComparison.OrdinalIgnoreCase);
                Assert.DoesNotContain("FrogUI", include, StringComparison.OrdinalIgnoreCase);
                Assert.DoesNotContain("Froglet", include, StringComparison.OrdinalIgnoreCase);
            }
        }
    }

    [Fact]
    public void MOSSIsDocumentedAsTheStyleExtension()
    {
        DirectoryInfo root = AssemblyCatalog.FindRepositoryRoot();
        string readme = File.ReadAllText(Path.Combine(root.FullName, "README.md"));
        string mossDocs = File.ReadAllText(Path.Combine(root.FullName, "docs", "moss.md"));

        Assert.Contains("MOSS", readme, StringComparison.Ordinal);
        Assert.Contains(".moss", readme, StringComparison.Ordinal);
        Assert.Contains("Modular Object Style Sheet", mossDocs, StringComparison.Ordinal);
        Assert.Contains(".moss", mossDocs, StringComparison.Ordinal);
    }
}
