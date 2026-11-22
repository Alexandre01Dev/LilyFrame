using System.Collections.Immutable;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Style.Moss;

namespace LilyFrame.Style.Native;

/// <summary>
/// The diagnostics of the native style resolver, as data. LF12xx: a MOSS declaration has no native meaning equal to
/// its web meaning (it would be silently dropped or would differ), reported at the declaration in the .moss source.
/// LF40xx: the node tree cannot be resolved natively (no source span; the message names the node path).
/// </summary>
public static class NativeStyleDiagnostics
{
    /// <summary>A Tier 2 (web-only) property is used by a style a node references.</summary>
    public static readonly MossDiagnosticDescriptor WebOnlyProperty = Error("LF1201",
        "web-only property on a native page",
        "Tier 2 properties render on the web only; the native renderer would have to drop them, and a dropped " +
        "declaration is a silent divergence.");

    /// <summary>A property other than text paint is set on an inline run (Text or Link inside text).</summary>
    public static readonly MossDiagnosticDescriptor InlineRunProperty = Error("LF1202",
        "property not supported on an inline run",
        "Text and Link inside a text node are runs of the parent's text: natively they have no box, so only the " +
        "text properties (font, line height, colour, letter spacing), cursor and transitions apply to them.");

    /// <summary>A text node is made a flex container.</summary>
    public static readonly MossDiagnosticDescriptor TextFlexContainer = Error("LF1203",
        "display: flex on a text node",
        "On the web a flex text node wraps its text in an anonymous flex item; natively a text node is one " +
        "measured block of text. The two would align and size the text differently.");

    /// <summary>A value has no native equivalent (baseline alignment, a percentage radius, an absolute gradient
    /// stop).</summary>
    public static readonly MossDiagnosticDescriptor UnsupportedValue = Error("LF1204",
        "value without a native equivalent",
        "The native renderer has no equal meaning for this value yet (no text baselines, single-radius corners, " +
        "gradient stops resolved before layout).");

    /// <summary>A <c>ch</c> length is used without host font metrics.</summary>
    public static readonly MossDiagnosticDescriptor FontMetricsRequired = Error("LF1205",
        "ch needs font metrics",
        "1ch is the advance of the digit 0 in the node's font; natively only the host's font system knows it. " +
        "Pass NativeStyleOptions.ZeroAdvance, or use em/rem.");

    /// <summary>A block container has a child with vertical margins.</summary>
    public static readonly MossDiagnosticDescriptor BlockMarginCollapse = Error("LF1206",
        "margins would collapse in a block container",
        "Browsers collapse adjacent vertical margins of block children; LilyFrame's native block layout stacks " +
        "them without collapsing, so the two would place the children differently.");

    /// <summary>A node kind has no shared web/native mapping yet.</summary>
    public static readonly MossDiagnosticDescriptor UnsupportedKind = Error("LF4001",
        "node kind without a native style mapping",
        "Only the kinds of the shared page mapping (docs/moss-native.md) have defaults that are equal on the web " +
        "and natively.");

    /// <summary>A node references a style the sheet does not declare.</summary>
    public static readonly MossDiagnosticDescriptor UnknownStyle = Error("LF4002",
        "unknown style",
        "A node's style name refers to a `style` of the .moss sheet.");

    /// <summary>A node references more than one style.</summary>
    public static readonly MossDiagnosticDescriptor MultipleStyles = Error("LF4003",
        "more than one style on a node",
        "Atomic CSS classes from several styles do not apply in the node's style order, so two styles would mean " +
        "different things on the web and natively. Compose them in .moss with `style a extends b`.");

    /// <summary>The node tree is malformed or too large.</summary>
    public static readonly MossDiagnosticDescriptor InvalidTree = Error("LF4004",
        "invalid node tree",
        "A page is an acyclic tree of at most 128 levels and 100,000 nodes, the limits of the HTML emitter and of " +
        "the layout engine.");

    /// <summary>The complete catalogue.</summary>
    public static ImmutableArray<MossDiagnosticDescriptor> All { get; } = ImmutableArray.Create(
        WebOnlyProperty, InlineRunProperty, TextFlexContainer, UnsupportedValue, FontMetricsRequired,
        BlockMarginCollapse, UnsupportedKind, UnknownStyle, MultipleStyles, InvalidTree);

    internal static LfDiagnostic At(MossDiagnosticDescriptor descriptor, SourceLocation location, string message,
        string? help) =>
        new LfDiagnostic(descriptor.Code, descriptor.Severity, message, location, descriptor.Why, help);

    internal static LfDiagnostic OnNode(MossDiagnosticDescriptor descriptor, string path, string message,
        string? help) =>
        At(descriptor, new SourceLocation(null, new TextSpan(0, 0), 1, 1, 1, 1), $"{path}: {message}", help);

    private static MossDiagnosticDescriptor Error(string code, string title, string why) =>
        new MossDiagnosticDescriptor(code, LfSeverity.Error, title, why);
}
