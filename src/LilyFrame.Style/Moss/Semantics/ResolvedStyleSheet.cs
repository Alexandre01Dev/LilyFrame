using System.Collections.Immutable;
using System.Globalization;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Style.Properties;
using LilyFrame.Style.Values;

namespace LilyFrame.Style.Moss.Semantics;

/// <summary>
/// A named viewport range. Breakpoints are declared by their lower bound (min-width, px); each one covers the widths
/// up to the next breakpoint's lower bound (exclusive), so ranges are disjoint and exactly one applies at any width.
/// </summary>
public sealed record Breakpoint(string Name, double MinWidth, double? MaxWidth, TextSpan? Span)
{
    /// <summary>The default set, identical to the manifest example of docs/spec.md §4.7.</summary>
    public static ImmutableArray<Breakpoint> Defaults { get; } = Close(ImmutableArray.Create(
        new Breakpoint("compact", 0, null, null),
        new Breakpoint("medium", 768, null, null),
        new Breakpoint("wide", 1200, null, null)));

    /// <summary>Sets each breakpoint's <see cref="MaxWidth"/> to the next one's <see cref="MinWidth"/>.</summary>
    public static ImmutableArray<Breakpoint> Close(ImmutableArray<Breakpoint> ordered) =>
        ordered.Select((bp, i) => bp with { MaxWidth = i + 1 < ordered.Length ? ordered[i + 1].MinWidth : null })
            .ToImmutableArray();

    public bool Contains(double width) => width >= MinWidth && (MaxWidth is not { } max || width < max);

    /// <summary>
    /// The CSS media query of the range. The upper bound uses the conventional 0.02px gap
    /// (<c>max-width: 767.98px</c>) so that fractional viewport widths never match two ranges.
    /// </summary>
    public string MediaQuery
    {
        get
        {
            List<string> parts = new List<string>();
            if (MinWidth > 0)
            {
                parts.Add($"(min-width: {CssNumber.Format(MinWidth)}px)");
            }

            if (MaxWidth is { } max)
            {
                parts.Add($"(max-width: {CssNumber.Format(max - 0.02)}px)");
            }

            return parts.Count == 0 ? "all" : string.Join(" and ", parts);
        }
    }
}

/// <summary>
/// The condition a block of declarations applies under: base, a state, a breakpoint, or both; or a platform
/// (<see cref="MossPlatforms"/>), with a state or not.
/// </summary>
public sealed record StyleCondition(string? Breakpoint, StyleState? State, string? Platform = null) : IComparable<StyleCondition>
{
    public static StyleCondition Base { get; } = new StyleCondition(null, null);

    public bool IsBase => Breakpoint is null && State is null && Platform is null;

    public int CompareTo(StyleCondition? other) =>
        other is null ? 1 : string.CompareOrdinal(Key, other.Key);

    /// <summary>Stable textual key: "", ":hover", "@compact", "@compact:hover".</summary>
    public string Key => (Platform is null ? "" : "@" + Platform) + (Breakpoint is null ? "" : "@" + Breakpoint)
        + (State is { } s ? ":" + s.MossName() : "");

    public override string ToString() => IsBase ? "base" : Key;
}

/// <summary>One resolved declaration, with the source span of the declaration and the style that wrote it.</summary>
public sealed record ResolvedDeclaration(
    PropertyDefinition Property,
    StyleValue Value,
    TextSpan Span,
    string DeclaredIn)
{
    public override string ToString() => $"{Property.MossName}: {Value.ToCss()}";
}

/// <summary>The declarations of one condition, sorted by registry order.</summary>
public sealed record ResolvedBlock(StyleCondition Condition, ImmutableArray<ResolvedDeclaration> Declarations)
{
    public ResolvedDeclaration? Find(string propertyName) =>
        Declarations.FirstOrDefault(d => d.Property.Name == propertyName || d.Property.MossName == propertyName);
}

/// <summary>
/// A resolved, flattened style: base declarations plus per-state and per-breakpoint deltas. <c>extends</c> has been
/// applied (child wins per property and per condition). Blocks are ordered: base, states, then each breakpoint in
/// declaration order with its own states.
/// </summary>
public sealed record ResolvedStyle(string Name, string? Extends, TextSpan Span, ImmutableArray<ResolvedBlock> Blocks)
{
    public ResolvedBlock Base => Get(StyleCondition.Base) ?? new ResolvedBlock(StyleCondition.Base,
        ImmutableArray<ResolvedDeclaration>.Empty);

    public ResolvedBlock? Get(StyleCondition condition) => Blocks.FirstOrDefault(b => b.Condition == condition);

    public ResolvedBlock? ForState(StyleState state) => Get(new StyleCondition(null, state));

    public ResolvedBlock? ForBreakpoint(string breakpoint, StyleState? state = null) =>
        Get(new StyleCondition(breakpoint, state));

    /// <summary>Convenience lookup: canonical CSS value text of a property under a condition, or null.</summary>
    public string? ValueText(string propertyName, StyleCondition? condition = null) =>
        Get(condition ?? StyleCondition.Base)?.Find(propertyName)?.Value.ToCss();
}

/// <summary>A token and its fully expanded value.</summary>
public sealed record ResolvedToken(string Name, AtomList Value, TextSpan Span)
{
    public string Text => Value.Text;

    /// <summary>CSS custom property name: <c>color.accent</c> → <c>--lf-color-accent</c>.</summary>
    public string CustomPropertyName => "--lf-" + Name.Replace('.', '-');
}

/// <summary>One frame of a keyframes animation; offsets are 0..100 (percent).</summary>
public sealed record ResolvedKeyframe(ImmutableArray<double> Offsets, ImmutableArray<ResolvedDeclaration> Declarations,
    TextSpan Span)
{
    public string SelectorCss => string.Join(", ",
        Offsets.Select(o => CssNumber.Format(o) + "%"));
}

public sealed record ResolvedKeyframes(string Name, ImmutableArray<ResolvedKeyframe> Frames, TextSpan Span);

/// <summary>The result of resolving a .moss file: tokens, breakpoints, flattened styles and keyframes.</summary>
public sealed record ResolvedStyleSheet(
    SourceText Source,
    ImmutableArray<ResolvedToken> Tokens,
    ImmutableArray<Breakpoint> Breakpoints,
    ImmutableArray<ResolvedStyle> Styles,
    ImmutableArray<ResolvedKeyframes> Keyframes)
{
    public ResolvedStyle? FindStyle(string name) => Styles.FirstOrDefault(s => s.Name == name);

    public ResolvedToken? FindToken(string name) => Tokens.FirstOrDefault(t => t.Name == name);

    public ResolvedKeyframes? FindKeyframes(string name) => Keyframes.FirstOrDefault(k => k.Name == name);

    public int BreakpointIndex(string name)
    {
        for (int i = 0; i < Breakpoints.Length; i++)
        {
            if (Breakpoints[i].Name == name)
            {
                return i;
            }
        }

        return -1;
    }

    /// <summary>Human-readable dump used by tests and tooling (one declaration per line, stable order).</summary>
    public string Dump()
    {
        System.Text.StringBuilder builder = new System.Text.StringBuilder();
        foreach (ResolvedStyle style in Styles)
        {
            builder.Append("style ").Append(style.Name).AppendLine();
            foreach (ResolvedBlock block in style.Blocks)
            {
                foreach (ResolvedDeclaration declaration in block.Declarations)
                {
                    builder.Append("  ").Append(block.Condition.ToString().PadRight(18)).Append(' ')
                        .AppendLine(declaration.ToString());
                }
            }
        }

        return builder.ToString().Replace("\r\n", "\n", StringComparison.Ordinal);
    }

    internal static string Invariant(double value) => value.ToString(CultureInfo.InvariantCulture);
}
