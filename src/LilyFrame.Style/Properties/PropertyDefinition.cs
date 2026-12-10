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

    /// <summary>An integer, or one keyword from <see cref="PropertyDefinition.Keywords"/> (<c>z-index</c>).</summary>
    Integer,

    /// <summary>A length, or one keyword from <see cref="PropertyDefinition.Keywords"/>
    /// (<c>vertical-align</c>).</summary>
    LengthOrKeyword,

    /// <summary>1 to 4 colours, CSS side order (<c>border-color</c>).</summary>
    EdgeColors,

    /// <summary>1 to 4 keywords from <see cref="PropertyDefinition.Keywords"/>, CSS side order
    /// (<c>border-style</c>).</summary>
    EdgeKeywords,

    /// <summary>A point: one or two lengths or side keywords, and an optional depth
    /// (<c>transform-origin</c>).</summary>
    Position,

    /// <summary>The <c>flex</c> shorthand: <c>none</c>, <c>auto</c>, or grow [shrink] [basis].</summary>
    Flex,

    /// <summary>The <c>font</c> shorthand in its slash-free MOSS form (see the registry entry).</summary>
    Font,

    /// <summary>One keyword from <see cref="PropertyDefinition.Keywords"/> alone, or a set with at most one
    /// keyword of each of <see cref="PropertyDefinition.KeywordGroups"/> (<c>font-variant-numeric</c>).</summary>
    KeywordSet,

    /// <summary>A string, or one keyword from <see cref="PropertyDefinition.Keywords"/> (<c>content</c>).</summary>
    StringOrKeyword,

    /// <summary>A whole number from 1, or one keyword from <see cref="PropertyDefinition.Keywords"/>
    /// (<c>line-clamp</c>).</summary>
    PositiveInteger,

    /// <summary>A percentage that is not negative, or one keyword from <see cref="PropertyDefinition.Keywords"/>
    /// (<c>text-size-adjust</c>).</summary>
    PercentageOrKeyword,

    /// <summary><c>auto</c>, or <c>rect(top right bottom left)</c> with four lengths (<c>clip</c>).</summary>
    ClipRect,

    /// <summary>An SVG paint: a colour, or one keyword from <see cref="PropertyDefinition.Keywords"/>
    /// (<c>fill</c>, <c>stroke</c>: <c>none</c>).</summary>
    Paint,

    /// <summary>An SVG dash pattern: one keyword from <see cref="PropertyDefinition.Keywords"/>, or one or more
    /// non-negative lengths or plain numbers (user units), space-separated (<c>stroke-dasharray</c>).</summary>
    DashArray,

    /// <summary>OpenType feature settings: <c>normal</c>, or comma-separated quoted four-letter tags, each with an
    /// optional <c>on</c>, <c>off</c> or whole number (<c>font-feature-settings: "cv11", "ss03"</c>).</summary>
    FeatureSettings,
}

/// <summary>
/// What a property accepts of the values the browser resolves at run time: <c>var()</c>, <c>env()</c>, a
/// <c>calc()</c> that cannot be evaluated at build time, and the CSS-wide keywords <c>inherit</c>, <c>initial</c>
/// and <c>unset</c>. Such a value is not checked against the property's grammar: it is emitted as CSS text
/// (<see cref="RawCssValue"/>).
/// </summary>
public enum RunTimeValueSupport
{
    /// <summary>Any run-time value: the property has one CSS declaration whose value is written as in MOSS, or its
    /// grammar composes the CSS text itself (<c>border</c>, <c>transition</c>, <c>font</c>).</summary>
    Any,

    /// <summary>Only the CSS-wide keywords: a part of the value is rewritten at build time (the keyframes name of
    /// <c>animation</c>), so a value the build cannot read cannot be emitted.</summary>
    CssWideKeywordsOnly,

    /// <summary>None: the MOSS value is not a CSS value (<c>ellipsis: true</c> stands for three declarations,
    /// <c>line-clamp: 2</c> for four).</summary>
    None,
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
/// <paramref name="Inherited"/> says that both targets inherit the property: the native resolver starts from the
/// parent's computed value. It is never set on a web-only (Tier 2) property, where the browser alone applies CSS
/// inheritance; <see cref="InheritedInCss"/> says what CSS does for every property.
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

    private readonly bool? _inheritedInCss;

    /// <summary>
    /// Whether the CSS properties this property emits inherit in browsers. Equal to <see cref="Inherited"/> unless
    /// set: a web-only property that CSS inherits (<c>white-space</c>, <c>font</c>) sets it alone, because
    /// <see cref="Inherited"/> also promises a native meaning.
    /// </summary>
    public bool InheritedInCss
    {
        get => _inheritedInCss ?? Inherited;
        init => _inheritedInCss = value;
    }

    /// <summary>What the property accepts of run-time values (<c>var()</c>, <c>env()</c>, <c>calc()</c>,
    /// <c>inherit</c>…).</summary>
    public RunTimeValueSupport RunTimeValues { get; init; } = RunTimeValueSupport.Any;

    /// <summary>
    /// Registry names of the properties this one is a part of (<c>marginTop</c> refines <c>margin</c>). Written
    /// in the same block as one of them, the part wins whatever the source order: it comes later in the registry,
    /// so its CSS is emitted after the whole's. The registry checks that order when it loads.
    /// </summary>
    public ImmutableArray<string> Refines { get; init; } = ImmutableArray<string>.Empty;

    /// <summary>For <see cref="StyleValueKind.KeywordSet"/>: groups of mutually exclusive keywords.</summary>
    public ImmutableArray<ImmutableArray<string>> KeywordGroups { get; init; } =
        ImmutableArray<ImmutableArray<string>>.Empty;
}
