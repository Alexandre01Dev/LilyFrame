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

    /// <summary>
    /// Structural and attribute conditions on the element, as the CSS appended to its class
    /// (<c>:first-child</c>, <c>[hidden]</c>, <c>[readonly]:not(:first-child)</c>); null for none.
    /// </summary>
    public string? Qualifier { get; init; }

    /// <summary>
    /// The pseudo-element the declarations are for, as CSS (<c>::after</c>), with its own state when it has one
    /// (<c>::-webkit-scrollbar-thumb:hover</c>); null for the element itself.
    /// </summary>
    public string? Element { get; init; }

    /// <summary>
    /// The selector of the ancestors a <c>when in …</c> requires, as CSS (<c>.lfm-pane-1a2b3c.lfm-pane-focused-4d5e6f</c>,
    /// several ancestors joined by a space); null for none.
    /// </summary>
    public string? Context { get; init; }

    public bool IsBase => Breakpoint is null && State is null && Platform is null && Qualifier is null
        && Element is null && Context is null;

    /// <summary>Whether the condition is one the four states, a breakpoint and a platform cannot say: no native
    /// meaning.</summary>
    public bool IsWebOnly => Qualifier is not null || Element is not null || Context is not null;

    public int CompareTo(StyleCondition? other) =>
        other is null ? 1 : string.CompareOrdinal(Key, other.Key);

    /// <summary>Stable textual key: "", ":hover", "@compact", "@compact:hover".</summary>
    public string Key => (Platform is null ? "" : "@" + Platform) + (Breakpoint is null ? "" : "@" + Breakpoint)
        + (Qualifier ?? "") + (State is { } s ? ":" + s.MossName() : "") + (Element ?? "")
        + (Context is null ? "" : " in " + Context);

    public override string ToString() => IsBase ? "base" : Key;
}

/// <summary>One resolved declaration, with the source span of the declaration and the style that wrote it.</summary>
public sealed record ResolvedDeclaration(
    PropertyDefinition Property,
    StyleValue Value,
    TextSpan Span,
    string DeclaredIn)
{
    /// <summary>
    /// True for the declaration a themed token adds by itself: the same declaration under <c>@dark</c> (or
    /// <c>@light</c>) with the theme's value of the token, without an explicit theme block.
    /// </summary>
    /// <example>
    /// With <c>tokens { ink: #111111 } tokens @dark { ink: #eeeeee }</c>, <c>style s { color: ink }</c> has
    /// <c>color: #111111</c> in its base block and a themed <c>color: #eeeeee</c> in its <c>@dark</c> block; see
    /// examples/moss/themed-tokens.moss.
    /// </example>
    public bool Themed { get; init; }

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
    /// <summary>
    /// The marker classes every element of the style carries (<see cref="MossSelectors.Marker"/>): the style's own
    /// when a <c>when in style…</c> names it, and those of the styles it extends. Empty otherwise.
    /// </summary>
    public ImmutableArray<string> Markers { get; init; } = ImmutableArray<string>.Empty;

    /// <summary>
    /// The style's typed variants, in declaration order: the parent's first (inherited through <c>extends</c>), then
    /// its own. Empty for a style without variants.
    /// </summary>
    public ImmutableArray<ResolvedVariant> Variants { get; init; } = ImmutableArray<ResolvedVariant>.Empty;

    /// <summary>The style's <c>when</c> combinations, in declaration order (the parent's first).</summary>
    public ImmutableArray<ResolvedCombination> Combinations { get; init; } =
        ImmutableArray<ResolvedCombination>.Empty;

    /// <summary>Whether the style has a variant or a combination, which makes its sheet a layered one.</summary>
    public bool HasVariants => !Variants.IsDefaultOrEmpty || !Combinations.IsDefaultOrEmpty;

    public ResolvedVariant? FindVariant(string name) =>
        Variants.IsDefault ? null : Variants.FirstOrDefault(variant => variant.Name == name);

    /// <summary>
    /// Checks an assignment of variants and completes it: every variant of the style gets a value, the given one or
    /// its default (a yes/no variant is <c>"false"</c>, a choice its default option). Returns null and an explanation
    /// when the assignment names an unknown variant or gives a value the variant does not have. A yes/no variant
    /// takes <c>"true"</c> or <c>"false"</c>.
    /// </summary>
    public ImmutableDictionary<string, string>? CompleteVariantValues(
        IReadOnlyDictionary<string, string>? values, out string? error)
    {
        ImmutableArray<ResolvedVariant> variants = Variants.IsDefault
            ? ImmutableArray<ResolvedVariant>.Empty
            : Variants;
        return VariantAssignment.Complete(Name,
            variants.Select(variant => (variant.Name, variant.DefaultValue, variant.Values)), values, out error);
    }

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

/// <summary>Completes and checks an assignment of variants against a style's variants.</summary>
internal static class VariantAssignment
{
    public static ImmutableDictionary<string, string>? Complete(string styleName,
        IEnumerable<(string Name, string Default, IEnumerable<string> Values)> variants,
        IReadOnlyDictionary<string, string>? values, out string? error)
    {
        ImmutableDictionary<string, string>.Builder complete =
            ImmutableDictionary.CreateBuilder<string, string>(StringComparer.Ordinal);
        Dictionary<string, string[]> accepted = new Dictionary<string, string[]>(StringComparer.Ordinal);
        foreach ((string name, string defaultValue, IEnumerable<string> variantValues) in variants)
        {
            complete[name] = defaultValue;
            accepted[name] = variantValues.ToArray();
        }

        foreach (KeyValuePair<string, string> pair in values ?? ImmutableDictionary<string, string>.Empty)
        {
            if (!accepted.TryGetValue(pair.Key, out string[]? allowed))
            {
                error = $"style `{styleName}` has no variant `{pair.Key}`";
                return null;
            }

            if (!allowed.Contains(pair.Value, StringComparer.Ordinal))
            {
                error = $"variant `{pair.Key}` of style `{styleName}` has no value `{pair.Value}` (expected "
                    + string.Join(", ", allowed.Select(value => "`" + value + "`")) + ")";
                return null;
            }

            complete[pair.Key] = pair.Value;
        }

        error = null;
        return complete.ToImmutable();
    }
}

/// <summary>One option of a choice variant and the blocks it adds (empty when the option has no block).</summary>
public sealed record ResolvedVariantOption(string Name, ImmutableArray<ResolvedBlock> Blocks, TextSpan Span)
{
    /// <summary>The marker class an element carries while the option is active, when an ancestor term names it.
    /// </summary>
    public string? Marker { get; init; }
}

/// <summary>
/// A typed variant of a style. A yes/no variant (<see cref="IsChoice"/> false) is off by default and adds
/// <see cref="Blocks"/> when on. A choice has <see cref="Options"/>, exactly one of which is active:
/// <see cref="DefaultOption"/> unless the element says otherwise. The blocks are ordered as a style's.
/// </summary>
public sealed record ResolvedVariant(string Name, bool IsChoice, ImmutableArray<ResolvedBlock> Blocks,
    ImmutableArray<ResolvedVariantOption> Options, string? DefaultOption, TextSpan Span, string DeclaredIn)
{
    /// <summary>The marker class an element carries while a yes/no variant is on, when an ancestor term names it.
    /// </summary>
    public string? Marker { get; init; }

    /// <summary>The value given to a yes/no variant that is on.</summary>
    public const string ON = "true";

    /// <summary>The value given to a yes/no variant that is off.</summary>
    public const string OFF = "false";

    /// <summary>The value the variant has when an element does not give one.</summary>
    public string DefaultValue => IsChoice ? DefaultOption ?? "" : OFF;

    /// <summary>Every value the variant takes, in order.</summary>
    public IEnumerable<string> Values => IsChoice ? Options.Select(option => option.Name) : new[] { OFF, ON };

    public bool Accepts(string value) => Values.Contains(value, StringComparer.Ordinal);

    /// <summary>The blocks the variant adds for <paramref name="value"/> (none when off or unknown).</summary>
    public ImmutableArray<ResolvedBlock> BlocksFor(string value)
    {
        if (!IsChoice)
        {
            return value == ON && !Blocks.IsDefault ? Blocks : ImmutableArray<ResolvedBlock>.Empty;
        }

        ResolvedVariantOption? option = Options.FirstOrDefault(candidate => candidate.Name == value);
        return option is null || option.Blocks.IsDefault ? ImmutableArray<ResolvedBlock>.Empty : option.Blocks;
    }
}

/// <summary>One term of a combination: a yes/no variant that is on (<see cref="Option"/> null) or a choice's option.
/// </summary>
public sealed record ResolvedVariantTerm(string Variant, string? Option)
{
    /// <summary><c>not variant</c>: the term holds when the variant is off, or the option is not the active one.
    /// </summary>
    public bool Negated { get; init; }

    /// <summary>Whether a complete assignment (<see cref="ResolvedStyle.CompleteVariantValues"/>) satisfies it.
    /// </summary>
    public bool Matches(IReadOnlyDictionary<string, string> values) =>
        values.TryGetValue(Variant, out string? value) && (value == (Option ?? ResolvedVariant.ON)) != Negated;

    public override string ToString() => (Negated ? "not " : "") + (Option is null ? Variant : Variant + "." + Option);
}

/// <summary>
/// An ancestor term of a <c>when</c> (<c>in pane(focused):hover</c>): an ancestor element has <see cref="Style"/>,
/// with <see cref="Terms"/> holding, in the state <see cref="State"/> (CSS pseudo-class) and with the attribute
/// <see cref="Attribute"/> (CSS), when given.
/// </summary>
public sealed record ResolvedAncestor(string Style, ImmutableArray<ResolvedVariantTerm> Terms, string? State,
    string? Attribute, TextSpan Span)
{
    public override string ToString() => Style + (Terms.IsDefaultOrEmpty ? "" : "(" + string.Join(" and ", Terms) + ")")
        + (State ?? "") + (Attribute ?? "");
}

/// <summary>
/// A <c>when</c> block: the blocks added when every term holds. The terms on the element's own variants
/// (<see cref="Terms"/>) are decided by who writes the <c>class</c> attribute; the ancestor terms
/// (<see cref="Ancestors"/>) are decided by the browser, through the selector <see cref="Context"/> that every
/// block of the combination carries in its condition.
/// </summary>
public sealed record ResolvedCombination(ImmutableArray<ResolvedVariantTerm> Terms,
    ImmutableArray<ResolvedBlock> Blocks, TextSpan Span, string DeclaredIn)
{
    public ImmutableArray<ResolvedAncestor> Ancestors { get; init; } = ImmutableArray<ResolvedAncestor>.Empty;

    /// <summary>The CSS selector of the ancestors, or null without ancestor terms.</summary>
    public string? Context { get; init; }

    public bool Matches(IReadOnlyDictionary<string, string> values) => Terms.All(term => term.Matches(values));
}

/// <summary>
/// One rule of a <c>page</c> section: element selectors as CSS (<c>*</c>, <c>button</c>,
/// <c>::-webkit-scrollbar-thumb</c>) and the declarations by condition. A rule written under
/// <c>when in style(…)</c> is a rule of its own, with the ancestors' selector in <see cref="Context"/>.
/// </summary>
/// <example>
/// <c>page { button { cursor: pointer; :hover { opacity: 0.8 } } }</c> is one rule with the selector
/// <c>button</c> and two blocks, emitted as <c>button{cursor:pointer;}button:hover{opacity:0.8;}</c> in the layer
/// <c>lf-elements</c>; see examples/moss/page.moss.
/// </example>
public sealed record ResolvedPageRule(ImmutableArray<string> Selectors, ImmutableArray<ResolvedBlock> Blocks,
    TextSpan Span)
{
    public string? Context { get; init; }

    public ImmutableArray<ResolvedAncestor> Ancestors { get; init; } = ImmutableArray<ResolvedAncestor>.Empty;
}

/// <summary>A token and its fully expanded value.</summary>
public sealed record ResolvedToken(string Name, AtomList Value, TextSpan Span)
{
    public string Text => Value.Text;

    /// <summary>CSS custom property name: <c>color.accent</c> → <c>--lf-color-accent</c>.</summary>
    public string CustomPropertyName => TokenCssNames.For(Name);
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
    /// <summary>The rules of the <c>page</c> sections, in source order.</summary>
    public ImmutableArray<ResolvedPageRule> PageRules { get; init; } = ImmutableArray<ResolvedPageRule>.Empty;

    /// <summary>Whether the sheet is emitted in cascade layers: every sheet with anything in it, with or without variants, in the same
    /// order (<see cref="MossLayers.Statement"/>). A sheet without variants outside every layer would win over every
    /// layered sheet of the page (an application's, the host's base rules in <c>lf-page</c>) whatever their
    /// specificity, which broke the Studio's layout. An empty sheet alone emits nothing.</summary>
    public bool IsLayered => !Tokens.IsDefaultOrEmpty || !Styles.IsDefaultOrEmpty || !Keyframes.IsDefaultOrEmpty
        || !PageRules.IsDefaultOrEmpty;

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
