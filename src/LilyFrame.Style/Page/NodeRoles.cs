using System.Collections.Immutable;
using LilyFrame.Model.Nodes;

namespace LilyFrame.Style.Page;

/// <summary>How a node takes part in layout. The role, not the HTML tag, fixes the defaults both targets start
/// from.</summary>
public enum NodeRole
{
    /// <summary>A flex container (CSS <c>display: flex</c>, native <c>Display.Flex</c>): Box, List, ListItem,
    /// Divider.</summary>
    Box,

    /// <summary>A block of text (CSS <c>display: block</c>; natively a measured leaf whose text is its own
    /// <c>text</c> followed by its inline runs): Text, Heading, Paragraph, Link outside text.</summary>
    TextBlock,

    /// <summary>Text or Link inside a text-bearing node (CSS <c>display: inline</c>). It has no box of its own:
    /// natively it is a styled run of its parent's text.</summary>
    InlineRun,

    /// <summary>An image (CSS <c>display: block</c>; natively a measured leaf sized by the host's image).</summary>
    Image,
}

/// <summary>
/// One node kind of the shared page mapping: its role, whether it becomes an <see cref="NodeRole.InlineRun"/> inside
/// a text-bearing parent, and the HTML elements it can become.
/// </summary>
public sealed record NodeRoleInfo(
    NodeKind Kind,
    NodeRole Role,
    bool InlineInText,
    ImmutableArray<string> WebElements);

/// <summary>
/// The node kinds that have one meaning on the web page and natively, as data. The web base stylesheet
/// (<see cref="PageBaseStylesheet"/>) and the native resolver both read this table.
/// </summary>
public static class NodeRoles
{
    private static readonly ImmutableArray<NodeRoleInfo> ALL = ImmutableArray.Create(
        Info(NodeKind.Box, NodeRole.Box, false, "div"),
        Info(NodeKind.Text, NodeRole.TextBlock, true, "span"),
        Info(NodeKind.Heading, NodeRole.TextBlock, false, "h1", "h2", "h3", "h4", "h5", "h6"),
        Info(NodeKind.Paragraph, NodeRole.TextBlock, false, "p"),
        Info(NodeKind.Link, NodeRole.TextBlock, true, "a"),
        Info(NodeKind.Image, NodeRole.Image, false, "img"),
        Info(NodeKind.List, NodeRole.Box, false, "ul", "ol"),
        Info(NodeKind.ListItem, NodeRole.Box, false, "li"),
        Info(NodeKind.Divider, NodeRole.Box, false, "hr"),
        Info(NodeKind.WebView, NodeRole.Box, false, "iframe"));

    private static readonly ImmutableDictionary<NodeKind, NodeRoleInfo> BY_KIND =
        ALL.ToImmutableDictionary(info => info.Kind);

    /// <summary>Every kind of the shared mapping, in a stable order.</summary>
    public static ImmutableArray<NodeRoleInfo> All => ALL;

    /// <summary>Whether a kind has a shared web/native mapping.</summary>
    public static bool IsSupported(NodeKind kind) => BY_KIND.ContainsKey(kind);

    /// <summary>Whether a kind holds text and inline runs (Text, Heading, Paragraph, Link).</summary>
    public static bool IsTextBearing(NodeKind kind) =>
        BY_KIND.TryGetValue(kind, out NodeRoleInfo? info) && info.Role == NodeRole.TextBlock;

    /// <summary>
    /// The role of a node of <paramref name="kind"/> under a parent of <paramref name="parent"/> (null for the
    /// root): Text and Link inside a text-bearing node are inline runs; everything else has its kind's role.
    /// </summary>
    /// <exception cref="ArgumentException">The kind has no shared mapping (<see cref="IsSupported"/>).</exception>
    public static NodeRole Of(NodeKind kind, NodeKind? parent)
    {
        if (!BY_KIND.TryGetValue(kind, out NodeRoleInfo? info))
        {
            throw new ArgumentException($"{kind} has no shared web/native mapping.", nameof(kind));
        }

        return info.InlineInText && parent is { } parentKind && IsTextBearing(parentKind)
            ? NodeRole.InlineRun
            : info.Role;
    }

    /// <summary>The CSS <c>display</c> a role starts from on the web.</summary>
    public static string CssDisplay(NodeRole role) => role switch
    {
        NodeRole.Box => "flex",
        NodeRole.InlineRun => "inline",
        _ => "block",
    };

    private static NodeRoleInfo Info(NodeKind kind, NodeRole role, bool inlineInText, params string[] elements) =>
        new NodeRoleInfo(kind, role, inlineInText, ImmutableArray.Create(elements));
}
