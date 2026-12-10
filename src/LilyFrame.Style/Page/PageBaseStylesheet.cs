using System.Globalization;
using System.Text;
using LilyFrame.Style.Values;

namespace LilyFrame.Style.Page;

/// <summary>
/// The CSS a styled LilyFrame page starts with, before the atomic MOSS classes. It replaces the browser's own
/// defaults (user-agent stylesheet) with the defaults the native resolver uses, so that a node without a style means
/// the same thing on both targets:
/// <list type="bullet">
/// <item>the inherited properties (<see cref="Properties.PropertyRegistry.InheritedNames"/>, and
/// <c>white-space</c>) start on <c>html</c>: the five font and colour values from <see cref="PageDefaults"/>, and
/// the browser's initial values for <c>letter-spacing</c>, <c>text-align</c>, <c>white-space</c> and <c>cursor</c>;
/// below the root they inherit as CSS defines, and the native resolver inherits them the same way;</item>
/// <item><c>body</c> is the page box, a block container without margin, as natively;</item>
/// <item>every emitted element loses its user-agent margin, padding, border, heading size and weight, list markers
/// and link colour, and starts from its <see cref="NodeRole"/>'s display; links keep their pointer cursor and
/// underline, which the native defaults of a Link also have;</item>
/// <item>every element is <c>position: relative</c>, because every native node is a containing block.</item>
/// </list>
/// Every selector is wrapped in <c>:where()</c>, so the rules have zero specificity and any MOSS class wins.
/// <para>
/// Scoped (<see cref="RootSelector"/>, a sheet's <c>page scoped</c>), the base applies only to an element marked
/// <c>data-lf-root</c> and what it holds: the root takes what <c>html</c> takes, <c>html</c> and <c>body</c> are left to
/// the page. A site that embeds a LilyFrame component (the documentation site with Ribbit's code blocks) keeps its own
/// bare <c>div</c> and <c>p</c> as it styled them.
/// </para>
/// </summary>
public static class PageBaseStylesheet
{
    /// <summary>The attribute that marks the root of a LilyFrame component embedded in another page.</summary>
    public const string RootAttribute = "data-lf-root";

    /// <summary>The scope of a scoped page base: an element marked <see cref="RootAttribute"/>.</summary>
    public const string RootSelector = "[" + RootAttribute + "]";

    /// <summary>Returns the base CSS for <paramref name="defaults"/>, deterministic and on one line.</summary>
    /// <exception cref="ArgumentException">The defaults are invalid (<see cref="PageDefaults.Validate"/>).</exception>
    public static string Css(PageDefaults defaults) => Css(defaults, scope: null);

    /// <summary>
    /// The base CSS, for the whole page when <paramref name="scope"/> is null, else only for the elements
    /// <paramref name="scope"/> selects (<see cref="RootSelector"/>) and their descendants.
    /// </summary>
    public static string Css(PageDefaults defaults, string? scope)
    {
        ArgumentNullException.ThrowIfNull(defaults);
        defaults.Validate();
        string[] elements = NodeRoles.All.SelectMany(info => info.WebElements).Distinct().ToArray();
        string TagsOf(Func<NodeRoleInfo, bool> predicate) => string.Join(",",
            NodeRoles.All.Where(predicate).SelectMany(info => info.WebElements).Distinct());

        // A rule's elements: as they are, or the scope's own element when it is one of them and its descendants.
        string Where(string tags) => scope is null
            ? ":where(" + tags + ")"
            : ":where(" + scope + ":is(" + tags + ")," + scope + " :is(" + tags + "))";

        StringBuilder css = new StringBuilder();
        css.Append(":where(").Append(scope ?? "html").Append("){font-family:").Append(new FontFamilyValue(defaults.FontFamily).ToCss())
            .Append(";font-size:").Append(CssNumber.Format(defaults.FontSize)).Append("px")
            .Append(";line-height:").Append(CssNumber.Format(defaults.LineHeight))
            .Append(";font-weight:").Append(defaults.FontWeight.ToString(CultureInfo.InvariantCulture))
            .Append(";color:").Append(defaults.Color.ToCss())
            .Append(";letter-spacing:normal;text-align:start;white-space:normal;cursor:auto")
            .Append(";-webkit-text-size-adjust:100%;text-size-adjust:100%}");
        if (scope is null)
            css.Append(":where(body){margin:0;display:block}");
        // font-size, font-weight and color inherit anyway; `inherit` undoes the user-agent heading and link values.
        css.Append(Where(string.Join(",", elements))).Append("{box-sizing:content-box;")
            .Append("position:relative;margin:0;padding:0;border:0 none;font-size:inherit;font-weight:inherit;")
            .Append("color:inherit;overflow:visible;list-style:none}");
        foreach (NodeRole role in new[] { NodeRole.Box, NodeRole.TextBlock, NodeRole.Image })
        {
            css.Append(Where(TagsOf(info => info.Role == role))).Append("{display:")
                .Append(NodeRoles.CssDisplay(role)).Append('}');
        }

        css.Append(Where(TagsOf(info => info.Role == NodeRole.TextBlock))).Append(">:where(")
            .Append(TagsOf(info => info.InlineInText)).Append("){display:")
            .Append(NodeRoles.CssDisplay(NodeRole.InlineRun)).Append('}');
        css.Append(Where("a")).Append("{cursor:pointer;text-decoration:underline}");
        return css.ToString();
    }
}
