using System.Collections.Immutable;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Style.Moss;

namespace LilyFrame.Style.Core;

/// <summary>
/// The diagnostics of the bridge from a resolved MOSS page to the Rust core's document (LF41xx, native rendering).
/// Errors are what the core would lay out differently from the browser, or would lose for accessibility: the bridge
/// then builds no batch. Information and warnings name what the core does not carry: the host draws or handles it from
/// <see cref="Native.NativeNode.Style"/> (information), or the page is not rendered as on the web (warning).
/// </summary>
public static class CoreBridgeDiagnostics
{
    /// <summary>A text leaf the core's text engine would set differently.</summary>
    public static readonly MossDiagnosticDescriptor TextLayoutGap = Error("LF4101",
        "text the core sets differently",
        "The core's text engine sets one font and style per leaf (font, size, weight, line height, letter spacing, "
        + "white-space: document ABI 11 carries nowrap, any letter spacing and a line height of 0). A run whose "
        + "metrics differ from its leaf's would get other line boxes than in the browser.");

    /// <summary>No registered font face matches a text leaf.</summary>
    public static readonly MossDiagnosticDescriptor MissingFont = Error("LF4102",
        "no font face for a text leaf",
        "A text leaf is set in the first of its families that has a face of exactly its weight among the fonts the "
        + "host registered (docs/spec.md 4.4: no synthetic bold, no nearest-weight fallback).");

    /// <summary>A Link inside text, which the core cannot focus.</summary>
    public static readonly MossDiagnosticDescriptor InlineLink = Error("LF4103",
        "link inside text",
        "A Link inside a text node is a run of the parent's text leaf: the core has no node for it, so it could "
        + "not take focus or expose its role (D16: accessibility rules are errors).");

    /// <summary>The page goes past one of the core's limits.</summary>
    public static readonly MossDiagnosticDescriptor CoreLimit = Error("LF4104",
        "page beyond the core's limits",
        "The core's document is at most 128 levels deep, the page box included.");

    /// <summary>A value the host draws itself (outline, shadows, a link's underline).</summary>
    public static readonly MossDiagnosticDescriptor HostDraws = new MossDiagnosticDescriptor("LF4110",
        LfSeverity.Info, "drawn by the host",
        "The core's display list has no command for it; the host draws it from the node's native style at the "
        + "node's box.");

    /// <summary>A value the host handles itself (cursor, transitions).</summary>
    public static readonly MossDiagnosticDescriptor HostHandles = new MossDiagnosticDescriptor("LF4111",
        LfSeverity.Info, "handled by the host",
        "The core has no cursor or animation state; the host applies it from the node's native style.");

    /// <summary>A value the core does not carry and no host contract covers yet.</summary>
    public static readonly MossDiagnosticDescriptor NotCarried = new MossDiagnosticDescriptor("LF4112",
        LfSeverity.Warning, "not carried by the core",
        "The core's style and display list have no equivalent yet; the page will not look or behave as on the web "
        + "for this value unless the host does more than the documented contract.");

    /// <summary>The complete catalogue.</summary>
    public static ImmutableArray<MossDiagnosticDescriptor> All { get; } = ImmutableArray.Create(
        TextLayoutGap, MissingFont, InlineLink, CoreLimit, HostDraws, HostHandles, NotCarried);

    internal static LfDiagnostic OnNode(MossDiagnosticDescriptor descriptor, string path, string message,
        string? help) =>
        new LfDiagnostic(descriptor.Code, descriptor.Severity, $"{path}: {message}",
            new SourceLocation(null, new TextSpan(0, 0), 1, 1, 1, 1), descriptor.Why, help);

    private static MossDiagnosticDescriptor Error(string code, string title, string why) =>
        new MossDiagnosticDescriptor(code, LfSeverity.Error, title, why);
}
