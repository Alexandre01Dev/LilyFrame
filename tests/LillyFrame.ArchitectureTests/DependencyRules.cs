using System.Reflection;

namespace LillyFrame.ArchitectureTests;

/// <summary>One dependency rule: assemblies matching <see cref="Applies"/> must not reference
/// <see cref="Forbidden"/>.</summary>
internal sealed record DependencyRule(
    string Id,
    string Description,
    Func<string, bool> Applies,
    Func<string, bool> Forbidden,
    bool Transitive);

/// <summary>The dependency rules of AGENTS.md, as data.</summary>
internal static class DependencyRules
{
    private static readonly string[] FROG_ENGINE_ASSEMBLIES =
    {
        "Core", "FrogUI", "FrogEditor", "FrogStudio", "FrogEngine", "FrogNative", "FrogCollab",
    };

    private static readonly string[] SERVER_SIDE_PREFIXES =
    {
        "LillyFrame.Server", "LillyFrame.Data", "LillyFrame.Cli", "LillyFrame.Studio.Daemon", "LillyFrame.Registry",
    };

    public static bool IsFrogEngine(string name) =>
        FROG_ENGINE_ASSEMBLIES.Any(prefix =>
            name.Equals(prefix, StringComparison.Ordinal) ||
            name.StartsWith(prefix + ".", StringComparison.Ordinal) ||
            (prefix != "Core" && name.StartsWith(prefix, StringComparison.Ordinal)));

    public static bool IsServerSide(string name) =>
        SERVER_SIDE_PREFIXES.Any(prefix =>
            name.Equals(prefix, StringComparison.Ordinal) || name.StartsWith(prefix + ".", StringComparison.Ordinal));

    public static bool IsPlugin(string name) =>
        name.StartsWith("LillyFrame.Plugins.", StringComparison.Ordinal) &&
        !name.Equals("LillyFrame.Plugins.Abstractions", StringComparison.Ordinal);

    public static IReadOnlyList<DependencyRule> All { get; } = new[]
    {
        new DependencyRule(
            "no-frogengine",
            "LillyFrame never references a FrogEngine project (Core, FrogUI, FrogStudio, ...); " +
            "Froglet comes as packages.",
            AssemblyCatalog.IsLillyFrame,
            IsFrogEngine,
            Transitive: true),
        new DependencyRule(
            "client-not-server",
            "Client-side LillyFrame assemblies never reference .Server or .Data assemblies.",
            name => AssemblyCatalog.IsLillyFrame(name) && !IsServerSide(name),
            IsServerSide,
            Transitive: true),
        new DependencyRule(
            "plugins-abstractions-only",
            "Plugins reference only LillyFrame.Plugins.Abstractions among LillyFrame assemblies.",
            IsPlugin,
            name => AssemblyCatalog.IsLillyFrame(name) &&
                    !name.Equals("LillyFrame.Plugins.Abstractions", StringComparison.Ordinal),
            Transitive: false),
    };

    /// <summary>Direct or transitive references of an assembly, following only loadable LillyFrame assemblies.
    /// </summary>
    public static IReadOnlyCollection<string> References(Assembly assembly, bool transitive)
    {
        HashSet<string> seen = new HashSet<string>(StringComparer.Ordinal);
        Queue<Assembly> queue = new Queue<Assembly>();
        queue.Enqueue(assembly);
        while (queue.Count > 0)
        {
            Assembly current = queue.Dequeue();
            foreach (AssemblyName reference in current.GetReferencedAssemblies())
            {
                string? name = reference.Name;
                if (name is null || !seen.Add(name))
                {
                    continue;
                }

                if (transitive && AssemblyCatalog.IsLillyFrame(name))
                {
                    Assembly? loaded = AssemblyCatalog.LillyFrameAssemblies.FirstOrDefault(
                        a => a.GetName().Name == name);
                    if (loaded is not null)
                    {
                        queue.Enqueue(loaded);
                    }
                }
            }
        }

        return seen;
    }
}
