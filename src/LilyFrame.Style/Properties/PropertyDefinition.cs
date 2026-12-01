using System.Collections.Immutable;
using LilyFrame.Style.Values;

namespace LilyFrame.Style.Properties;

/// <summary>Support tier (docs/spec.md §5). Tier 1 is required for 0.1 on both backends; Tier 2 is web-first.</summary>
public enum PropertyTier
{
    Tier1 = 1,
    Tier2 = 2,
}

/// <summary>The value grammar of a property; each kind has one parser in <c>Moss.Semantics.ValueParsers</c>.</summary>
public enum StyleValueKind
{
    /// <summary>One keyword from <see cref="PropertyDefinition.Keywords"/>.</summary>
    Keyword,

    /// <summary>A length (no auto).</summary>
    Length,

    /// <summary>A length or <c>auto</c>.</summary>
    LengthOrAuto,

    /// <summary>A length, <c>auto</c> or <c>none</c> (max sizes).</summary>
    LengthOrNone,

    /// <summary>One or two lengths (row gap, column gap).</summary>
    Gap,

    /// <summary>1 to 4 lengths, CSS order (padding).</summary>
    Edges,

    /// <summary>1 to 4 lengths or <c>auto</c> (margin).</summary>
    EdgesOrAuto,

    /// <summary>1 to 4 radii, CSS corner order.</summary>
    Corners,

    /// <summary>A non-negative number.</summary>
    NonNegativeNumber,

    /// <summary>A number between 0 and 1.</summary>
    UnitInterval,

    /// <summary>A colour.</summary>
    Color,

    /// <summary>A colour or a linear-gradient().</summary>
    Background,

    /// <summary>width [style] colour, or none.</summary>
    Border,

    /// <summary>width [style] colour [offset length], or none.</summary>
    Outline,

    /// <summary>Comma-separated shadow layers, or none.</summary>
    ShadowList,

    /// <summary>Comma-separated transitions, or none.</summary>
    TransitionList,

    /// <summary>Comma-separated font families.</summary>
    FontFamily,

    /// <summary>100..900 or normal/bold.</summary>
    FontWeight,

    /// <summary>A unitless number or a length.</summary>
    LineHeight,

    /// <summary>true or false.</summary>
    Bool,

    /// <summary>Space-separated transform functions, or none.</summary>
    Transform,

    /// <summary>Space-separated filter functions, or none.</summary>
    Filter,

    /// <summary>keyframes name, duration, easing, delay, iterations, direction, fill mode.</summary>
    Animation,

    /// <summary>A grid track list used by <c>grid-template-columns</c>.</summary>
    GridTemplate,
}

/// <summary>One CSS declaration produced by emission.</summary>
public readonly record struct CssDeclaration(string Property, string Value)
{
    public override string ToString() => $"{Property}: {Value}";
}

/// <summary>Context handed to emission functions (for names that the emitter maps, such as keyframes).</summary>
public sealed class CssEmitContext
{
    public CssEmitContext(Func<string, string> keyframesName)
    {
        KeyframesName = keyframesName ?? throw new ArgumentNullException(nameof(keyframesName));
    }

    public static CssEmitContext Default { get; } = new CssEmitContext(CssIdentifier.KeyframesName);

    /// <summary>
    /// Maps a valid decoded keyframes name to the CSS-ready identifier used by declarations and references.
    /// </summary>
    public Func<string, string> KeyframesName { get; }
}

/// <summary>Turns a resolved value into CSS declarations.</summary>
public delegate ImmutableArray<CssDeclaration> CssEmitter(StyleValue value, CssEmitContext context);

/// <summary>
/// One style property, as data: its names, value grammar, inheritance, tier, CSS emission, native support and the
/// conformance cases that prove it (docs/spec.md §13; empty until the conformance suite exists).
/// </summary>
public sealed record PropertyDefinition(
    string Name,
    string MossName,
    StyleValueKind ValueKind,
    bool Inherited,
    PropertyTier Tier,
    CssEmitter EmitCss,
    bool NativeSupported,
    string Description)
{
    /// <summary>Accepted keywords for <see cref="StyleValueKind.Keyword"/> and optional extras for other kinds.
    /// </summary>
    public ImmutableArray<string> Keywords { get; init; } = ImmutableArray<string>.Empty;

    /// <summary>CSS property name used when this property is a transition target; null if not transitionable.</summary>
    public string? TransitionCssName { get; init; }

    /// <summary>Ids of conformance cases (docs/spec.md §13.1) proving web/native parity.</summary>
    public ImmutableArray<string> ConformanceCases { get; init; } = ImmutableArray<string>.Empty;

    /// <summary>Position in the registry; emission orders rules by it so that output is deterministic.</summary>
    public int Order { get; init; }

    /// <summary>
    /// Whether the property's own lengths may be negative (<c>margin</c>, <c>letter-spacing</c>). CSS drops a
    /// declaration with a negative padding, gap, size or radius, so MOSS rejects it at build time instead.
    /// </summary>
    public bool NegativeLengths { get; init; }

    /// <summary>
    /// Whether the property's own lengths may be percentages. False where browsers do not accept one
    /// (<c>letter-spacing</c>); stroke widths, outline offsets and shadow lengths never accept one.
    /// </summary>
    public bool PercentLengths { get; init; } = true;
}
