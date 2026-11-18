using System.Collections.Immutable;
using LillyFrame.Model.Diagnostics;

namespace LillyFrame.Style.Fstyl;

/// <summary>Catalogue entry of a .fstyl diagnostic: the stable part (code, title, why), as data.</summary>
public sealed record FstylDiagnosticDescriptor(string Code, LfSeverity Severity, string Title, string Why);

/// <summary>
/// The LF1xxx diagnostics of the .fstyl language. LF10xx: lexical and syntax; LF11xx: semantics.
/// The catalogue is data so that <c>lilly explain</c> (L17/A17) can print it.
/// </summary>
public static class FstylDiagnostics
{
    public static readonly FstylDiagnosticDescriptor UnexpectedCharacter = Error("LF1001",
        "unexpected character",
        "Only names, numbers with units, #colours, strings, and the punctuation { } ( ) : ; , . * / + - are valid.");

    public static readonly FstylDiagnosticDescriptor UnterminatedString = Error("LF1002",
        "unterminated string",
        "A string starts and ends with a double quote on the same line.");

    public static readonly FstylDiagnosticDescriptor UnterminatedComment = Error("LF1003",
        "unterminated block comment",
        "A /* comment must be closed by */ before the end of the file.");

    public static readonly FstylDiagnosticDescriptor InvalidHexColor = Error("LF1004",
        "invalid hex colour",
        "A hex colour has 3, 4, 6 or 8 hexadecimal digits: #rgb, #rgba, #rrggbb, #rrggbbaa.");

    public static readonly FstylDiagnosticDescriptor UnknownUnit = Error("LF1005",
        "unknown unit",
        "Units are px % em rem vw vh ch fr (lengths), ms s (durations), deg rad turn (angles).");

    public static readonly FstylDiagnosticDescriptor ExpectedToken = Error("LF1010",
        "syntax error",
        "The parser expected something else here; it skipped to the next declaration to keep checking the file.");

    public static readonly FstylDiagnosticDescriptor UnexpectedTopLevel = Error("LF1011",
        "unexpected top-level item",
        "A .fstyl file contains only `tokens { }`, `breakpoints { }`, `style name { }` and `@keyframes name { }`.");

    public static readonly FstylDiagnosticDescriptor MissingValue = Error("LF1012",
        "missing value",
        "Every declaration is `name: value`; the value cannot be empty.");

    public static readonly FstylDiagnosticDescriptor InvalidNesting = Error("LF1013",
        "invalid nesting",
        "A style may contain declarations, state blocks (:hover) and breakpoint blocks (@compact); a breakpoint " +
        "block may contain state blocks; nothing else nests.");

    public static readonly FstylDiagnosticDescriptor UnknownState = Error("LF1014",
        "unknown state",
        "The four interaction states are :hover, :focus, :active and :disabled.");

    public static readonly FstylDiagnosticDescriptor UnknownProperty = Error("LF1101",
        "unknown property",
        "Only properties of the LillyFrame property registry exist; anything else would render differently on the " +
        "web and on native.");

    public static readonly FstylDiagnosticDescriptor InvalidValue = Error("LF1102",
        "wrong value type",
        "Each property accepts one value grammar, checked at build time so that no backend has to guess.");

    public static readonly FstylDiagnosticDescriptor UnknownToken = Error("LF1103",
        "unknown token",
        "Dotted names refer to entries of the `tokens { }` block.");

    public static readonly FstylDiagnosticDescriptor UnitMismatch = Error("LF1104",
        "unit mismatch",
        "Arithmetic is allowed only on values of the same unit (+, -) or with a plain number (*, /).");

    public static readonly FstylDiagnosticDescriptor UnitlessLength = Error("LF1105",
        "length without a unit",
        "LillyFrame is strict: only 0 may be written without a unit where a length is expected.");

    public static readonly FstylDiagnosticDescriptor DuplicateStyle = Error("LF1106",
        "duplicate style",
        "A style is a named value; two styles with the same name would make every reference ambiguous.");

    public static readonly FstylDiagnosticDescriptor UnknownExtends = Error("LF1107",
        "unknown style in extends",
        "`extends` names another style of the same file.");

    public static readonly FstylDiagnosticDescriptor ExtendsCycle = Error("LF1108",
        "extends cycle",
        "`extends` flattens a parent into a child at build time; a cycle has no result.");

    public static readonly FstylDiagnosticDescriptor DuplicateToken = Error("LF1109",
        "duplicate token",
        "A token name identifies one value.");

    public static readonly FstylDiagnosticDescriptor TokenCycle = Error("LF1110",
        "token cycle",
        "A token may refer to other tokens, but not, directly or indirectly, to itself.");

    public static readonly FstylDiagnosticDescriptor UnknownFunction = Error("LF1111",
        "unknown function",
        "Values contain no logic. The only functions are the colour functions rgb/rgba/hsl/hsla and the CSS value " +
        "forms linear-gradient, cubic-bezier, steps, and the transform and filter functions.");

    public static readonly FstylDiagnosticDescriptor UnknownBreakpoint = Error("LF1112",
        "unknown breakpoint",
        "Breakpoint blocks refer to the breakpoints declared in `breakpoints { }` (default: compact, medium, wide).");

    public static readonly FstylDiagnosticDescriptor InvalidBreakpoints = Error("LF1113",
        "invalid breakpoints",
        "Breakpoints are px widths in strictly increasing order; each names the range up to the next one.");

    public static readonly FstylDiagnosticDescriptor DuplicateProperty = Error("LF1114",
        "duplicate property",
        "A block sets each property once; the second value would silently win.");

    public static readonly FstylDiagnosticDescriptor UnknownKeyframes = Error("LF1115",
        "unknown keyframes",
        "`animation` names an `@keyframes` block of the same file.");

    public static readonly FstylDiagnosticDescriptor InvalidKeyframes = Error("LF1116",
        "invalid keyframes",
        "Keyframes have a unique name and selectors `from`, `to` or percentages between 0% and 100%.");

    public static readonly FstylDiagnosticDescriptor InvalidArithmetic = Error("LF1117",
        "invalid arithmetic",
        "Arithmetic applies to single numbers only, and never divides by zero.");

    public static readonly FstylDiagnosticDescriptor Tier2Property = new FstylDiagnosticDescriptor("LF1118",
        LfSeverity.Info, "web-only property",
        "Tier 2 properties render on the web; the native renderer does not support them in 0.1.");

    public static readonly FstylDiagnosticDescriptor NotAnimatable = Error("LF1119",
        "property not allowed in keyframes",
        "`transition` and `animation` describe animations; they cannot be animated themselves.");

    public static ImmutableArray<FstylDiagnosticDescriptor> All { get; } = ImmutableArray.Create(
        UnexpectedCharacter, UnterminatedString, UnterminatedComment, InvalidHexColor, UnknownUnit, ExpectedToken,
        UnexpectedTopLevel, MissingValue, InvalidNesting, UnknownState, UnknownProperty, InvalidValue, UnknownToken,
        UnitMismatch, UnitlessLength, DuplicateStyle, UnknownExtends, ExtendsCycle, DuplicateToken, TokenCycle,
        UnknownFunction, UnknownBreakpoint, InvalidBreakpoints, DuplicateProperty, UnknownKeyframes,
        InvalidKeyframes, InvalidArithmetic, Tier2Property, NotAnimatable);

    private static FstylDiagnosticDescriptor Error(string code, string title, string why) =>
        new FstylDiagnosticDescriptor(code, LfSeverity.Error, title, why);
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

    public LfDiagnostic Report(FstylDiagnosticDescriptor descriptor, TextSpan span, string message,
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
