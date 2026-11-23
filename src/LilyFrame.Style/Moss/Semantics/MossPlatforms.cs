namespace LilyFrame.Style.Moss.Semantics;

/// <summary>
/// The platforms a style can single out with a block of its own (<c>@macos { … }</c>), as breakpoints single out
/// widths: the systems (<c>windows</c>, <c>macos</c>, <c>linux</c>), Windows' generations (<c>windows10</c>,
/// <c>windows11</c>) and the targets (<c>web</c>, <c>native</c>). One stylesheet then serves every platform; an element
/// shown on some only takes <c>display: none</c> elsewhere. Natively the host names its platform
/// (<c>NativeViewport.Platform</c>); on the web the page's root carries it in <c>data-lily-platform</c> and
/// <c>data-lily-target</c>, set by <see cref="WebScript"/>, and the blocks become attribute selectors. These names are
/// reserved: no breakpoint may take one.
/// </summary>
public static class MossPlatforms
{
    /// <summary>The platform names, in their cascade order (systems, then generations, then targets).</summary>
    public static IReadOnlyList<string> Names { get; } = ["windows", "macos", "linux", "windows10", "windows11", "web", "native"];

    /// <summary>Whether <paramref name="name"/> is a platform's.</summary>
    public static bool IsPlatform(string name) => Names.Contains(name);

    /// <summary>Whether a target (web, native) rather than a system.</summary>
    public static bool IsTarget(string name) => name is "web" or "native";

    /// <summary>Whether <paramref name="name"/> applies on a platform described by its names (<c>"windows windows11 native"</c>).</summary>
    public static bool Matches(string name, string platform) =>
        platform.Split(' ', StringSplitOptions.RemoveEmptyEntries).Contains(name, StringComparer.Ordinal);

    /// <summary>The selector a platform block's rules are scoped under on the web.</summary>
    public static string WebSelector(string name) =>
        IsTarget(name) ? $"[data-lily-target={name}] " : $"[data-lily-platform~={name}] ";

    /// <summary>
    /// The script that names the platform on the web: it sets <c>data-lily-target="web"</c> and
    /// <c>data-lily-platform</c> on the root from the browser's platform (Windows 11 told from Windows 10 by its
    /// platform version, 13 and later, where the browser says it).
    /// </summary>
    public const string WebScript =
        "<script>(function(){var d=document.documentElement,u=navigator.userAgentData,p=((u&&u.platform)||navigator.platform||\"\").toLowerCase(),"
        + "s=p.indexOf(\"mac\")>=0?\"macos\":p.indexOf(\"win\")>=0?\"windows\":p.indexOf(\"linux\")>=0?\"linux\":p;"
        + "d.setAttribute(\"data-lily-target\",\"web\");d.setAttribute(\"data-lily-platform\",s);"
        + "if(s===\"windows\"&&u&&u.getHighEntropyValues)u.getHighEntropyValues([\"platformVersion\"]).then(function(v){"
        + "d.setAttribute(\"data-lily-platform\",\"windows windows\"+(parseInt(v.platformVersion)>=13?\"11\":\"10\"))});})();</script>";
}
