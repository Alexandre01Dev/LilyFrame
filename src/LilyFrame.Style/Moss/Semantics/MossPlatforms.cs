namespace LilyFrame.Style.Moss.Semantics;

/// <summary>
/// The platforms a style can single out with a block of its own (<c>@macos { … }</c>), as breakpoints single out
/// widths: the systems (<c>windows</c>, <c>macos</c>, <c>linux</c>, <c>android</c>, <c>ios</c>), Windows' generations
/// (<c>windows10</c>, <c>windows11</c>), the form factors (<c>mobile</c>, <c>tablet</c>, <c>desktop</c>) and the
/// targets (<c>web</c>, <c>native</c>). One stylesheet then serves every platform; an element shown on some only
/// takes <c>display: none</c> elsewhere. Natively the host names its platform (<c>NativeViewport.Platform</c>). In
/// CSS the blocks become selectors on the two attributes every host sets on the page's root element:
/// <c>data-platform</c> (<c>windows</c>, <c>macos</c>, <c>linux</c>, <c>android</c>, <c>ios</c>, or <c>web</c> in a
/// browser) and <c>data-form-factor</c> (<c>mobile</c>, <c>tablet</c>, <c>desktop</c>). No script is needed. The two
/// themes (<c>light</c>, <c>dark</c>) are blocks of the same kind, selected by the root's <c>data-theme</c> or, without
/// it, by the system's colour scheme. These names are reserved: no breakpoint may take one.
/// </summary>
public static class MossPlatforms
{
    /// <summary>The root element's attribute that names the system, or <c>web</c> in a browser.</summary>
    public const string PLATFORM_ATTRIBUTE = "data-platform";

    /// <summary>The root element's attribute that names the form factor.</summary>
    public const string FORM_FACTOR_ATTRIBUTE = "data-form-factor";

    /// <summary>
    /// The root element's attribute a Windows generation's rule selects on (<c>windows10</c>, <c>windows11</c>). No
    /// host sets it today: those blocks apply natively only (LF1134).
    /// </summary>
    public const string VERSION_ATTRIBUTE = "data-platform-version";

    /// <summary>
    /// The platform names, in their cascade order: systems, then generations, then form factors, then targets, then
    /// the themes, reduced motion and print. Of two blocks that apply together and set the same property, the later
    /// name's wins.
    /// </summary>
    public static IReadOnlyList<string> Names { get; } =
    [
        "windows", "macos", "linux", "android", "ios", "windows10", "windows11", "mobile", "tablet", "desktop",
        "web", "native", "light", "dark", "reduced-motion", "print",
    ];

    /// <summary>
    /// The block for people who asked their system for less motion (<c>@reduced-motion { transition: none }</c>).
    /// It is a block of the platforms' kind, after the themes: it wins over every block but <see cref="PRINT"/>. In
    /// CSS it is the media query <c>prefers-reduced-motion: reduce</c>; natively it applies when the host names it.
    /// </summary>
    public const string REDUCED_MOTION = "reduced-motion";

    /// <summary>
    /// The block for printing (<c>@print { display: none }</c>). It is a block of the platforms' kind and the last of
    /// them: it wins over every other. In CSS it is the media query <c>print</c>; natively it never applies, whatever
    /// the host names: a native view is a screen (<see cref="ActiveNames"/>).
    /// </summary>
    public const string PRINT = "print";

    /// <summary>
    /// The forms a block's rules take in CSS: for each, the media query it is under (or null) and the selector it
    /// is scoped under, ending with the descendant combinator. A platform has one; a theme two (the root that chose
    /// it, and under the system's preference the root that chose none); reduced motion and print one each, under
    /// their media query.
    /// </summary>
    /// <example>
    /// <c>WebForms("macos")</c> is <c>(null, "[data-platform=macos] ")</c>; <c>WebForms("dark")</c> is
    /// <c>(null, ":where(:root)[data-theme=dark] ")</c> and
    /// <c>("(prefers-color-scheme:dark)", ":where(:root):not([data-theme]) ")</c>; <c>WebForms("reduced-motion")</c>
    /// is <c>("(prefers-reduced-motion:reduce)", ":root ")</c>; <c>WebForms("print")</c> is
    /// <c>("print", ":root ")</c>. See examples/moss/platforms.moss, themes.moss, reduced-motion.moss and print.moss.
    /// </example>
    public static IReadOnlyList<(string? Media, string Selector)> WebForms(string name)
    {
        if (name == REDUCED_MOTION)
        {
            return [("(prefers-reduced-motion:reduce)", ":root ")];
        }

        if (name == PRINT)
        {
            return [("print", ":root ")];
        }

        return IsTheme(name)
            ? [(null, WebSelector(name)), (ThemeMedia(name), ThemeFallbackSelector)]
            : [(null, WebSelector(name))];
    }

    /// <summary>The root element's attribute that names a chosen theme (<c>dark</c>, <c>light</c>).</summary>
    public const string THEME_ATTRIBUTE = "data-theme";

    /// <summary>
    /// Whether a theme (<c>light</c>, <c>dark</c>) rather than a platform. Theme blocks are written and resolved as
    /// platform blocks are; they come last in <see cref="Names"/>, so a theme's block wins over a platform's.
    /// </summary>
    public static bool IsTheme(string name) => name is "light" or "dark";

    /// <summary>
    /// The second selector of a theme block's rules, used inside <see cref="ThemeMedia"/>: the root on which no
    /// theme was chosen, where the system's preference decides. Same weight as <see cref="WebSelector"/>.
    /// </summary>
    public static string ThemeFallbackSelector => $":where(:root):not([{THEME_ATTRIBUTE}]) ";

    /// <summary>The media query under which a theme applies when the root has no <c>data-theme</c>.</summary>
    public static string ThemeMedia(string name) => $"(prefers-color-scheme:{name})";

    /// <summary>
    /// The names that apply natively for <paramref name="platform"/>: its own, and <c>light</c> when it names no
    /// theme (the native resolver has no system colour scheme of its own; the host says <c>dark</c> to get it).
    /// Never <c>print</c>: a native view is a screen.
    /// </summary>
    public static IReadOnlyList<string> ActiveNames(string platform)
    {
        List<string> active = Names.Where(name => name != PRINT && Matches(name, platform)).ToList();
        if (!active.Any(IsTheme))
        {
            active.Insert(active.Count, "light");
        }

        // Keep the cascade order of Names.
        return active.OrderBy(IndexOf).ToList();
    }

    /// <summary>Whether <paramref name="name"/> is a platform's.</summary>
    public static bool IsPlatform(string name) => Names.Contains(name);

    /// <summary>Whether a target (web, native) rather than a system.</summary>
    public static bool IsTarget(string name) => name is "web" or "native";

    /// <summary>Whether a form factor (mobile, tablet, desktop).</summary>
    public static bool IsFormFactor(string name) => name is "mobile" or "tablet" or "desktop";

    /// <summary>Whether a generation of Windows, which no host names on the web (LF1134).</summary>
    public static bool WebAttributeIsUnset(string name) => name is "windows10" or "windows11";

    /// <summary>The position of a platform in <see cref="Names"/>, or -1.</summary>
    public static int IndexOf(string name)
    {
        for (int index = 0; index < Names.Count; index++)
        {
            if (Names[index] == name)
            {
                return index;
            }
        }

        return -1;
    }

    /// <summary>
    /// Whether <paramref name="name"/> applies on a platform described by its names
    /// (<c>"windows windows11 desktop native"</c>, <c>"android mobile native"</c>, <c>"web desktop"</c>).
    /// </summary>
    public static bool Matches(string name, string platform) =>
        platform.Split(' ', StringSplitOptions.RemoveEmptyEntries).Contains(name, StringComparer.Ordinal);

    /// <summary>
    /// The selector a platform block's rules are scoped under in CSS, ending with the descendant combinator. Every
    /// one has the specificity of one attribute (0,1,0), so that a platform's rule ties with a state's and never
    /// depends on which platform it names: <c>native</c> is the root that is not the web, its <c>:root</c> wrapped
    /// in <c>:where()</c> to weigh nothing.
    /// </summary>
    public static string WebSelector(string name) => name switch
    {
        "native" => $":where(:root):not([{PLATFORM_ATTRIBUTE}=web]) ",
        "mobile" or "tablet" or "desktop" => $"[{FORM_FACTOR_ATTRIBUTE}={name}] ",
        "windows10" or "windows11" => $"[{VERSION_ATTRIBUTE}={name}] ",
        "light" or "dark" => $":where(:root)[{THEME_ATTRIBUTE}={name}] ",
        REDUCED_MOTION or PRINT => ":root ",
        _ => $"[{PLATFORM_ATTRIBUTE}={name}] ",
    };
}
