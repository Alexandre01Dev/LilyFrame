using System.Reflection;

namespace LillyFrame.ArchitectureTests;

/// <summary>
/// Discovers every LillyFrame.* assembly copied into the test output directory, so that each new project referenced
/// by this test project is covered by the rules without editing the tests.
/// </summary>
internal static class AssemblyCatalog
{
    private static readonly Lazy<IReadOnlyList<Assembly>> _assemblies = new Lazy<IReadOnlyList<Assembly>>(Load);

    public static IReadOnlyList<Assembly> LillyFrameAssemblies => _assemblies.Value;

    public static bool IsLillyFrame(string name) =>
        name.Equals("LillyFrame", StringComparison.Ordinal) || name.StartsWith("LillyFrame.", StringComparison.Ordinal);

    public static bool IsTestAssembly(string name) => name.EndsWith("Tests", StringComparison.Ordinal);

    /// <summary>Finds the repository root (the folder holding LillyFrame.sln) above the test output directory.
    /// </summary>
    public static DirectoryInfo FindRepositoryRoot()
    {
        DirectoryInfo? directory = new DirectoryInfo(AppContext.BaseDirectory);
        while (directory is not null && !File.Exists(Path.Combine(directory.FullName, "LillyFrame.sln")))
        {
            directory = directory.Parent;
        }

        return directory ?? throw new InvalidOperationException(
            "LillyFrame.sln was not found above " + AppContext.BaseDirectory);
    }

    private static IReadOnlyList<Assembly> Load()
    {
        List<Assembly> result = new List<Assembly>();
        foreach (string path in Directory.EnumerateFiles(AppContext.BaseDirectory, "LillyFrame*.dll").Order())
        {
            string name = Path.GetFileNameWithoutExtension(path);
            if (!IsLillyFrame(name) || IsTestAssembly(name))
            {
                continue;
            }

            result.Add(Assembly.LoadFrom(path));
        }

        return result;
    }
}
