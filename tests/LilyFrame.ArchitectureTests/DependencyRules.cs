using System.Reflection;

namespace LilyFrame.ArchitectureTests;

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
        "LilyFrame.Server", "LilyFrame.Data", "LilyFrame.Cli", "LilyFrame.Studio.Daemon", "LilyFrame.Registry",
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
        name.StartsWith("LilyFrame.Plugins.", StringComparison.Ordinal) &&
        !name.Equals("LilyFrame.Plugins.Abstractions", StringComparison.Ordinal);

    public static IReadOnlyList<DependencyRule> All { get; } = new[]
    {
        new DependencyRule(
            "no-frogengine",
            "LilyFrame never references a FrogEngine project (Core, FrogUI, FrogStudio, ...); " +
            "Froglet comes as packages.",
            AssemblyCatalog.IsLilyFrame,
            IsFrogEngine,
            Transitive: true),
        new DependencyRule(
            "client-not-server",
            "Client-side LilyFrame assemblies never reference .Server or .Data assemblies.",
            name => AssemblyCatalog.IsLilyFrame(name) && !IsServerSide(name),
            IsServerSide,
            Transitive: true),
        new DependencyRule(
            "plugins-abstractions-only",
            "Plugins reference only LilyFrame.Plugins.Abstractions among LilyFrame assemblies.",
            IsPlugin,
            name => AssemblyCatalog.IsLilyFrame(name) &&
                    !name.Equals("LilyFrame.Plugins.Abstractions", StringComparison.Ordinal),
            Transitive: false),
        new DependencyRule(
            "layout-standalone",
            "LilyFrame.Layout is the native layout and the test oracle: it references no other LilyFrame assembly.",
            name => name.Equals("LilyFrame.Layout", StringComparison.Ordinal),
            AssemblyCatalog.IsLilyFrame,
            Transitive: false),
        new DependencyRule(
            "style-without-layout",
            "LilyFrame.Model and LilyFrame.Style (the MOSS compiler and CSS emission) never reference the layout " +
            "engine or the native style mapping; LilyFrame.Style.Native joins them.",
            name => name.Equals("LilyFrame.Style", StringComparison.Ordinal) ||
                    name.Equals("LilyFrame.Model", StringComparison.Ordinal),
            name => name.Equals("LilyFrame.Layout", StringComparison.Ordinal) ||
                    name.Equals("LilyFrame.Style.Native", StringComparison.Ordinal) ||
                    name.Equals("LilyFrame.Style.Core", StringComparison.Ordinal) ||
                    name.Equals("LilyFrame.UI.Interop", StringComparison.Ordinal),
            Transitive: true),
        new DependencyRule(
            "web-without-native",
            "The browser does the web layout (D3): LilyFrame.Web never references LilyFrame.Layout, the native " +
            "style mapping, the core bridge or the Rust interop.",
            name => name.Equals("LilyFrame.Web", StringComparison.Ordinal),
            name => name.Equals("LilyFrame.Layout", StringComparison.Ordinal) ||
                    name.Equals("LilyFrame.Style.Native", StringComparison.Ordinal) ||
                    name.Equals("LilyFrame.Style.Core", StringComparison.Ordinal) ||
                    name.Equals("LilyFrame.UI.Interop", StringComparison.Ordinal),
            Transitive: true),
        new DependencyRule(
            "native-style-without-core",
            "LilyFrame.Style.Native resolves MOSS for any native engine: it never references the Rust interop; " +
            "LilyFrame.Style.Core is the one bridge between them.",
            name => name.Equals("LilyFrame.Style.Native", StringComparison.Ordinal),
            name => name.Equals("LilyFrame.UI.Interop", StringComparison.Ordinal) ||
                    name.Equals("LilyFrame.Style.Core", StringComparison.Ordinal),
            Transitive: true),
        new DependencyRule(
            "interop-without-moss",
            "The Rust interop binds the core's ABI only: LilyFrame.UI.Interop references no LilyFrame assembly, " +
            "so the MOSS side can change without touching the binding.",
            name => name.Equals("LilyFrame.UI.Interop", StringComparison.Ordinal),
            AssemblyCatalog.IsLilyFrame,
            Transitive: false),
    };

    /// <summary>Direct or transitive references of an assembly, following only loadable LilyFrame assemblies.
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

                if (transitive && AssemblyCatalog.IsLilyFrame(name))
                {
                    Assembly? loaded = AssemblyCatalog.LilyFrameAssemblies.FirstOrDefault(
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
