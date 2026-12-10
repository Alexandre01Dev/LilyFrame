using System.Collections.Immutable;
using LilyFrame.Model.Diagnostics;

namespace LilyFrame.Style.Moss;

/// <summary>Catalogue entry of a .moss diagnostic: the stable part (code, title, why), as data.</summary>
public sealed record MossDiagnosticDescriptor(string Code, LfSeverity Severity, string Title, string Why);

/// <summary>
/// The LF1xxx diagnostics of the .moss language. LF10xx: lexical and syntax; LF11xx: semantics.
/// The catalogue is data so that <c>lily explain</c> (L17/A17) can print it.
/// </summary>
public static class MossDiagnostics
{
    public static readonly MossDiagnosticDescriptor UnexpectedCharacter = Error("LF1001",
        "unexpected character",
        "Only names, numbers with units, #colours, strings, and the punctuation { } ( ) : ; , . * / + - are valid.");

    public static readonly MossDiagnosticDescriptor UnterminatedString = Error("LF1002",
        "unterminated string",
        "A string starts and ends with a double quote on the same line.");

    public static readonly MossDiagnosticDescriptor UnterminatedComment = Error("LF1003",
        "unterminated block comment",
        "A /* comment must be closed by */ before the end of the file.");

    public static readonly MossDiagnosticDescriptor InvalidHexColor = Error("LF1004",
        "invalid hex colour",
        "A hex colour has 3, 4, 6 or 8 hexadecimal digits: #rgb, #rgba, #rrggbb, #rrggbbaa.");

    public static readonly MossDiagnosticDescriptor UnknownUnit = Error("LF1005",
        "unknown unit",
        "Units are px % em rem vw vh ch fr (lengths), ms s (durations), deg rad turn (angles).");

    public static readonly MossDiagnosticDescriptor InvalidNumber = Error("LF1006",
        "number out of range",
        "Numeric literals must be finite representable values.");

    public static readonly MossDiagnosticDescriptor ExpectedToken = Error("LF1010",
        "syntax error",
        "The parser expected something else here; it skipped to the next declaration to keep checking the file.");

    public static readonly MossDiagnosticDescriptor UnexpectedTopLevel = Error("LF1011",
        "unexpected top-level item",
        "A .moss file contains only `tokens { }`, `breakpoints { }`, `style name { }` and `@keyframes name { }`.");

    public static readonly MossDiagnosticDescriptor MissingValue = Error("LF1012",
        "missing value",
        "Every declaration is `name: value`; the value cannot be empty.");

    public static readonly MossDiagnosticDescriptor InvalidNesting = Error("LF1013",
        "invalid nesting",
        "A style may contain declarations, state blocks (:hover), breakpoint and platform blocks (@compact, " +
        "@macos), variants and `when` blocks; a variant, an option and a `when` may contain declarations, state " +
        "blocks and breakpoint or platform blocks; a breakpoint block may contain state blocks; nothing else nests.");

    public static readonly MossDiagnosticDescriptor UnknownState = Error("LF1014",
        "unknown state",
        "The four interaction states are :hover, :focus, :active and :disabled.");

    public static readonly MossDiagnosticDescriptor UnknownProperty = Error("LF1101",
        "unknown property",
        "Only properties of the LilyFrame property registry exist; anything else would render differently on the " +
        "web and on native.");

    public static readonly MossDiagnosticDescriptor InvalidValue = Error("LF1102",
        "wrong value type",
        "Each property accepts one value grammar, checked at build time so that no backend has to guess.");

    public static readonly MossDiagnosticDescriptor UnknownToken = Error("LF1103",
        "unknown token",
        "Dotted names refer to entries of the `tokens { }` block.");

    public static readonly MossDiagnosticDescriptor UnitMismatch = Error("LF1104",
        "unit mismatch",
        "Arithmetic is allowed only on values of the same unit (+, -) or with a plain number (*, /).");

    public static readonly MossDiagnosticDescriptor UnitlessLength = Error("LF1105",
        "length without a unit",
        "LilyFrame is strict: only 0 may be written without a unit where a length is expected.");

    public static readonly MossDiagnosticDescriptor DuplicateStyle = Error("LF1106",
        "duplicate style",
        "A style is a named value; two styles with the same name would make every reference ambiguous.");

    public static readonly MossDiagnosticDescriptor UnknownExtends = Error("LF1107",
        "unknown style in extends",
        "`extends` names another style of the same file.");

    public static readonly MossDiagnosticDescriptor ExtendsCycle = Error("LF1108",
        "extends cycle",
        "`extends` flattens a parent into a child at build time; a cycle has no result.");

    public static readonly MossDiagnosticDescriptor DuplicateToken = Error("LF1109",
        "duplicate token",
        "A token name identifies one value.");

    public static readonly MossDiagnosticDescriptor TokenCycle = Error("LF1110",
        "token cycle",
        "A token may refer to other tokens, but not, directly or indirectly, to itself.");

    public static readonly MossDiagnosticDescriptor UnknownFunction = Error("LF1111",
        "unknown function",
        "Values contain no logic. The only functions are the colour functions rgb/rgba/hsl/hsla and the CSS value " +
        "forms linear-gradient, radial-gradient, conic-gradient, color-mix, cubic-bezier, steps, and the transform " +
        "and filter functions.");

    public static readonly MossDiagnosticDescriptor UnknownBreakpoint = Error("LF1112",
        "unknown breakpoint",
        "Breakpoint blocks refer to the breakpoints declared in `breakpoints { }` (default: compact, medium, wide).");

    public static readonly MossDiagnosticDescriptor InvalidBreakpoints = Error("LF1113",
        "invalid breakpoints",
        "Breakpoints are px widths in strictly increasing order; each names the range up to the next one.");

    public static readonly MossDiagnosticDescriptor DuplicateProperty = Error("LF1114",
        "duplicate property",
        "A block sets each property once; the second value would silently win.");

    public static readonly MossDiagnosticDescriptor UnknownKeyframes = Error("LF1115",
        "unknown keyframes",
        "`animation` names an `@keyframes` block of the same file.");

    public static readonly MossDiagnosticDescriptor InvalidKeyframes = Error("LF1116",
        "invalid keyframes",
        "Keyframes have a unique name and selectors `from`, `to` or percentages between 0% and 100%.");

    public static readonly MossDiagnosticDescriptor InvalidArithmetic = Error("LF1117",
        "invalid arithmetic",
        "Arithmetic applies to single numbers only, and never divides by zero.");

    public static readonly MossDiagnosticDescriptor Tier2Property = new MossDiagnosticDescriptor("LF1118",
        LfSeverity.Info, "web-only property",
        "Tier 2 properties render on the web; the native renderer does not support them in 0.1.");

    public static readonly MossDiagnosticDescriptor NotAnimatable = Error("LF1119",
        "property not allowed in keyframes",
        "`transition` and `animation` describe animations; they cannot be animated themselves.");

    public static readonly MossDiagnosticDescriptor UnknownAppliedStyle = Error("LF1120",
        "unknown applied style",
        "Every name in an ordered composition must identify a style in the supplied compilation.");

    public static readonly MossDiagnosticDescriptor ConditionalComposition = Error("LF1121",
        "conditional composition is not supported",
        "Compose currently accepts base declarations only. Conditional precedence and nested-value replacement " +
        "must be specified before conditional styles can be composed faithfully.");

    public static readonly MossDiagnosticDescriptor OverlappingComposition = Error("LF1122",
        "overlapping CSS effects in composition or keyframes",
        "Different MOSS properties can write the same CSS longhand, including through shorthands or compound " +
        "mappings. Registry order is not a style application order.");

    public static readonly MossDiagnosticDescriptor UnreviewedCompositionMapping = Error("LF1123",
        "unreviewed CSS emission mapping",
        "Only approved registry mappings can be emitted in styles, compositions or keyframes; unknown mappings " +
        "might execute unapproved delegates or hide shorthand/longhand conflicts.");

    public static readonly MossDiagnosticDescriptor TokenCssNameCollision = Error("LF1124",
        "token names collide after CSS normalization",
        "Typed token names are distinct, but CSS delivery replaces dots with hyphens. Two tokens must not emit " +
        "the same custom property, because stylesheet order would silently discard one value.");

    public static readonly MossDiagnosticDescriptor CssTokenExport = Error("LF1125",
        "ambiguous or unsupported CSS token export",
        "MOSS tokens are untyped. A CSS custom property has one exported token sequence, so context-dependent " +
        "names and compound property mappings cannot be rewritten or flattened without an explicit valid view.");

    public static readonly MossDiagnosticDescriptor DuplicateVariant = Error("LF1126",
        "duplicate variant",
        "A variant name identifies one input of a style. A child style inherits its parent's variants through " +
        "`extends` and may add its own, but cannot declare one of the same name again.");

    public static readonly MossDiagnosticDescriptor InvalidVariantName = Error("LF1127",
        "invalid variant or option name",
        "Variant and option names are plain names: not a style property, not one of the words `variant`, `when`, " +
        "`and`, `default`, and without a dot, which separates a variant from its option in `when`.");

    public static readonly MossDiagnosticDescriptor DuplicateVariantOption = Error("LF1128",
        "duplicate variant option",
        "A choice lists each option once and gives each at most one block.");

    public static readonly MossDiagnosticDescriptor UnknownVariantOption = Error("LF1129",
        "unknown variant option",
        "An option block, or a `variant.option` term of a `when`, names an option listed in the variant's header.");

    public static readonly MossDiagnosticDescriptor UnknownVariant = Error("LF1130",
        "unknown variant",
        "A `when` names variants of the same style, declared in it or inherited through `extends`.");

    public static readonly MossDiagnosticDescriptor InvalidWhenTerm = Error("LF1131",
        "invalid `when` term",
        "A yes/no variant is named alone (`selected`), a choice with one option (`size.small`), and each variant " +
        "appears once: two options of one choice are never active together.");

    public static readonly MossDiagnosticDescriptor InvalidVariantDefault = Error("LF1132",
        "more than one default option",
        "A choice has exactly one default: its first option, or the single option marked `default`.");

    public static readonly MossDiagnosticDescriptor DuplicateCombination = Error("LF1133",
        "duplicate combination",
        "Each combination of variants has one `when` block in a style; two blocks for the same combination would " +
        "split one value in two places.");

    public static readonly MossDiagnosticDescriptor PlatformWithoutWebAttribute = new MossDiagnosticDescriptor(
        "LF1134", LfSeverity.Info, "platform block without a web attribute",
        "Hosts set `data-platform` and `data-form-factor` on the root element; none tells Windows 10 from " +
        "Windows 11. The block applies natively; its CSS rule waits for `data-platform-version` on the root.");

    public static readonly MossDiagnosticDescriptor UnknownAncestorStyle = Error("LF1140",
        "unknown style in an ancestor term",
        "`when in name(…)` holds while an ancestor element has the style `name` of the same file.");

    public static readonly MossDiagnosticDescriptor InvalidPageRule = Error("LF1141",
        "invalid page rule",
        "A `page` section holds rules for elements by their tag (`button`, `td`), for every element (`*`) and " +
        "for the page's pseudo-elements (`::scrollbar`). They have no variants; a `when` in them takes ancestor " +
        "terms only.");

    public static readonly MossDiagnosticDescriptor InvalidThemedToken = Error("LF1142",
        "invalid themed token",
        "`tokens @dark { }` and `tokens @light { }` restate tokens that a plain `tokens { }` block declares. A " +
        "declaration that reads one says a value for each theme; inside a breakpoint or a platform block that " +
        "cannot be emitted, and the theme's value is written in a theme block instead.");

    public static readonly MossDiagnosticDescriptor UnknownPseudoElement = Error("LF1143",
        "unknown pseudo-element",
        "The pseudo-elements are ::before, ::after, ::placeholder, ::selection, ::marker and the scrollbar's " +
        "parts (::scrollbar, ::scrollbar-thumb, ::scrollbar-track, ::scrollbar-corner, ::scrollbar-button).");

    public static ImmutableArray<MossDiagnosticDescriptor> All { get; } = ImmutableArray.Create(
        UnexpectedCharacter, UnterminatedString, UnterminatedComment, InvalidHexColor, UnknownUnit, InvalidNumber,
        ExpectedToken,
        UnexpectedTopLevel, MissingValue, InvalidNesting, UnknownState, UnknownProperty, InvalidValue, UnknownToken,
        UnitMismatch, UnitlessLength, DuplicateStyle, UnknownExtends, ExtendsCycle, DuplicateToken, TokenCycle,
        UnknownFunction, UnknownBreakpoint, InvalidBreakpoints, DuplicateProperty, UnknownKeyframes,
        InvalidKeyframes, InvalidArithmetic, Tier2Property, NotAnimatable, UnknownAppliedStyle,
        ConditionalComposition, OverlappingComposition, UnreviewedCompositionMapping, TokenCssNameCollision,
        CssTokenExport, DuplicateVariant, InvalidVariantName, DuplicateVariantOption, UnknownVariantOption,
        UnknownVariant, InvalidWhenTerm, InvalidVariantDefault, DuplicateCombination, PlatformWithoutWebAttribute,
        UnknownAncestorStyle, InvalidPageRule, InvalidThemedToken, UnknownPseudoElement);

    private static MossDiagnosticDescriptor Error(string code, string title, string why) =>
        new MossDiagnosticDescriptor(code, LfSeverity.Error, title, why);
}

/// <summary>Collects diagnostics against one source text.</summary>
public sealed class DiagnosticBag
{
    private readonly List<LfDiagnostic> _diagnostics = new List<LfDiagnostic>();

    public DiagnosticBag(SourceText source)
    {
        Source = source ?? throw new ArgumentNullException(nameof(source));
    }

    public SourceText Source { get; }

    public IReadOnlyList<LfDiagnostic> Items => _diagnostics;

    public bool HasErrors => _diagnostics.Any(d => d.IsError);

    public LfDiagnostic Report(MossDiagnosticDescriptor descriptor, TextSpan span, string message,
        string? help = null, params LfFix[] fixes)
    {
        LfDiagnostic diagnostic = new LfDiagnostic(descriptor.Code, descriptor.Severity, message,
            Source.Locate(span), descriptor.Why, help)
        {
            Fixes = ImmutableArray.Create(fixes),
        };
        _diagnostics.Add(diagnostic);
        return diagnostic;
    }

    public void Add(LfDiagnostic diagnostic) => _diagnostics.Add(diagnostic);

    /// <summary>A fix replacing one span.</summary>
    public LfFix Replace(TextSpan span, string newText, string title, bool mechanical) =>
        new LfFix(title, ImmutableArray.Create(new LfTextEdit(Source.Locate(span), newText)), mechanical);
}
