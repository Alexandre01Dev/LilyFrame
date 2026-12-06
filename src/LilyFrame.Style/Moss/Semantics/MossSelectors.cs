using System.Collections.Immutable;
using System.Security.Cryptography;
using System.Text;
using LilyFrame.Style.Values;

namespace LilyFrame.Style.Moss.Semantics;

/// <summary>
/// The conditions of a style beyond the four states, as data: structural conditions (<c>:first-child { … }</c>),
/// attribute conditions (<c>[hidden] { … }</c>), pseudo-elements (<c>::after { … }</c>), and the marker classes an
/// ancestor term of a <c>when</c> selects on (<c>when in pane(focused) { … }</c>).
/// </summary>
public static class MossSelectors
{
    /// <summary>
    /// The structural conditions, by their MOSS name, with the CSS pseudo-class each one is. They are about where
    /// the element is among its siblings or what it holds, not about the pointer or the keyboard; each weighs one
    /// pseudo-class. <c>not-first</c> is "every one but the first", what <c>x + x</c> says of a row of like elements.
    /// </summary>
    /// <example>
    /// <c>style s { :not-first { border-left: 1px solid #cccccc } }</c> emits
    /// <c>.lf-…:not(:first-child){border-left:1px solid #cccccc;}</c>; see examples/moss/structural.moss.
    /// </example>
    public static ImmutableSortedDictionary<string, string> Structural { get; } =
        new Dictionary<string, string>
        {
            ["first-child"] = ":first-child",
            ["last-child"] = ":last-child",
            ["only-child"] = ":only-child",
            ["not-first"] = ":not(:first-child)",
            ["not-last"] = ":not(:last-child)",
            ["empty"] = ":empty",
            ["checked"] = ":checked",
            ["focus-within"] = ":focus-within",
            ["placeholder-shown"] = ":placeholder-shown",
        }.ToImmutableSortedDictionary(StringComparer.Ordinal);

    /// <summary>The pseudo-elements, by their MOSS name, with their CSS selector.</summary>
    /// <example>
    /// <c>style s { :hover { ::after { opacity: 1 } } }</c> emits <c>.lf-…:hover::after{opacity:1;}</c>;
    /// <c>::scrollbar-thumb { :hover { … } }</c> emits <c>.lf-…::-webkit-scrollbar-thumb:hover{…}</c>;
    /// see examples/moss/pseudo-elements.moss.
    /// </example>
    public static ImmutableSortedDictionary<string, string> Elements { get; } =
        new Dictionary<string, string>
        {
            ["before"] = "::before",
            ["after"] = "::after",
            ["placeholder"] = "::placeholder",
            ["selection"] = "::selection",
            ["marker"] = "::marker",
            ["details-marker"] = "::-webkit-details-marker",
            ["scrollbar"] = "::-webkit-scrollbar",
            ["scrollbar-thumb"] = "::-webkit-scrollbar-thumb",
            ["scrollbar-track"] = "::-webkit-scrollbar-track",
            ["scrollbar-corner"] = "::-webkit-scrollbar-corner",
            ["scrollbar-button"] = "::-webkit-scrollbar-button",
        }.ToImmutableSortedDictionary(StringComparer.Ordinal);

    /// <summary>
    /// Whether a pseudo-element can itself be in a state (<c>::scrollbar-thumb { :hover { … } }</c>): only the
    /// scrollbar's parts, which the pointer reaches. Elsewhere the state is the element's and goes outside
    /// (<c>:hover { ::after { … } }</c>).
    /// </summary>
    public static bool ElementTakesStates(string elementCss) =>
        elementCss.StartsWith("::-webkit-scrollbar", StringComparison.Ordinal);

    /// <summary>The CSS of an attribute condition: <c>[name]</c> or <c>[name="value"]</c>.</summary>
    /// <example>
    /// <c>Attribute("hidden", null)</c> is <c>[hidden]</c>; <c>Attribute("aria-expanded", "true")</c> is
    /// <c>[aria-expanded="true"]</c>; see examples/moss/attributes.moss.
    /// </example>
    public static string Attribute(string name, string? value) =>
        value is null ? "[" + name + "]" : "[" + name + "=" + CssString.Serialize(value) + "]";

    /// <summary>
    /// The marker class of a style, of one of its yes/no variants, or of one option of a choice. An element carries
    /// it exactly while it has that style, has that variant on, or has that option; nothing is declared under it.
    /// An ancestor term selects on it. The name shows what it marks and ends with a hash of the sheet's file name
    /// and of the names, so that two sheets that both have a style of the same name do not see each other's.
    /// </summary>
    /// <example>
    /// <c>Marker("ui.moss", "pane", "focused")</c> is <c>lfm-pane-focused-</c> followed by six hexadecimal digits.
    /// <c>when in pane(focused) { opacity: 1 }</c> in a style emits
    /// <c>.lfm-pane-….lfm-pane-focused-… .lf-…{opacity:1;}</c>; see examples/moss/when-in.moss.
    /// </example>
    public static string Marker(string? filePath, string style, string? variant = null, string? option = null)
    {
        string file = filePath is null ? "" : filePath[(filePath.LastIndexOfAny(['/', '\\']) + 1)..];
        string identity = file + "\0" + style + "\0" + variant + "\0" + option;
        string hash = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(identity)).AsSpan(0, 3))
            .ToLowerInvariant();
        StringBuilder name = new StringBuilder("lfm-");
        foreach (char character in style + (variant is null ? "" : "-" + variant) + (option is null ? "" : "-" + option))
        {
            name.Append(char.IsAsciiLetterOrDigit(character) || character is '-' or '_' ? character : '_');
        }

        return name.Append('-').Append(hash).ToString();
    }
}
