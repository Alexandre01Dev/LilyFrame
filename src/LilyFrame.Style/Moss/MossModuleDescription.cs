using System.Collections.Immutable;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Style.Moss.Semantics;
using LilyFrame.Style.Moss.Syntax;
using LilyFrame.Style.Page;

namespace LilyFrame.Style.Moss;

/// <summary>One diagnostic of a described module: where it is in the source text, as offsets and as a position.
/// </summary>
/// <param name="Code">The stable code (<c>LF1126</c>).</param>
/// <param name="Message">What is wrong.</param>
/// <param name="Start">Offset of the first UTF-16 code unit concerned.</param>
/// <param name="Length">Number of UTF-16 code units concerned (0 for a position).</param>
/// <param name="Severity">Error, warning or information.</param>
/// <param name="Line">1-based line of <paramref name="Start"/>.</param>
/// <param name="Column">1-based column of <paramref name="Start"/>, in UTF-16 code units.</param>
/// <param name="Help">How to fix it, when the compiler knows.</param>
public sealed record MossModuleDiagnostic(string Code, string Message, int Start, int Length, LfSeverity Severity,
    int Line, int Column, string? Help)
{
    public bool IsError => Severity == LfSeverity.Error;
}

/// <summary>Whether a variant is a yes/no or one choice among several options.</summary>
public enum MossVariantKind
{
    /// <summary><c>variant selected { … }</c>: off unless the element turns it on.</summary>
    Toggle,

    /// <summary><c>variant size: small | medium | large { … }</c>: exactly one option is active.</summary>
    Choice,
}

/// <summary>One option of a choice and the class tokens it adds (none when the option has no block).</summary>
public sealed record MossVariantOptionDescription(string Name, ImmutableArray<string> Classes);

/// <summary>
/// One variant of a style. A <see cref="MossVariantKind.Toggle"/> has no options and adds <see cref="Classes"/> when
/// on. A <see cref="MossVariantKind.Choice"/> has <see cref="Options"/> in declaration order, of which
/// <see cref="DefaultOption"/> is active unless the element says otherwise; its own <see cref="Classes"/> is empty.
/// </summary>
public sealed record MossVariantDescription(string Name, MossVariantKind Kind,
    ImmutableArray<MossVariantOptionDescription> Options, string? DefaultOption, ImmutableArray<string> Classes);

/// <summary>One term of a combination: a toggle that is on (<see cref="Option"/> null) or a choice's option.</summary>
public sealed record MossVariantTerm(string Variant, string? Option)
{
    /// <summary><c>not variant</c>: the term holds when the toggle is off, or when the option is not the active
    /// one.</summary>
    /// <example><c>when not live and not tone.warn { … }</c> has the terms <c>("live", null, Negated)</c> and
    /// <c>("tone", "warn", Negated)</c>; see examples/moss/when-not.moss.</example>
    public bool Negated { get; init; }
}

/// <summary>One <c>when</c> of a style: its terms, all of which must hold, and the class tokens it then adds.</summary>
public sealed record MossCombinationDescription(ImmutableArray<MossVariantTerm> Terms, ImmutableArray<string> Classes)
{
    /// <summary>
    /// The ancestor terms of the <c>when</c>, as written (<c>pane(focused)</c>, <c>row:hover</c>); information
    /// only. They are decided by the browser through the CSS: the classes are attached whenever
    /// <see cref="Terms"/> hold, which is always when there are none.
    /// </summary>
    /// <example><c>when sel and in pane(focused) and in row:hover { … }</c> has <c>Terms</c> = <c>sel</c> and
    /// <c>Within</c> = <c>["pane(focused)", "row:hover"]</c>; see examples/moss/when-in.moss.</example>
    public ImmutableArray<string> Within { get; init; } = ImmutableArray<string>.Empty;
}

/// <summary>
/// One style: the class tokens of its base, its variants in declaration order (an extended style's first) and its
/// combinations in declaration order.
/// </summary>
public sealed record MossStyleDescription(string Name, ImmutableArray<string> BaseClasses,
    ImmutableArray<MossVariantDescription> Variants, ImmutableArray<MossCombinationDescription> Combinations)
{
    public MossVariantDescription? FindVariant(string name) =>
        Variants.FirstOrDefault(variant => variant.Name == name);

    /// <summary>
    /// The class tokens for an assignment of variants: the base's, then each active variant's in declaration order,
    /// then each matching combination's in declaration order. A variant left out has its default value (a toggle is
    /// off, a choice has its default option); a toggle takes <c>"true"</c> or <c>"false"</c>, a choice the name of
    /// an option. A token appears once.
    /// </summary>
    /// <exception cref="ArgumentException">A variant or a value does not exist.</exception>
    public ImmutableArray<string> ClassesFor(IReadOnlyDictionary<string, string>? variantValues)
    {
        ImmutableDictionary<string, string> values = VariantAssignment.Complete(Name,
            Variants.Select(variant => (variant.Name, DefaultValue(variant), ValuesOf(variant))), variantValues,
            out string? error) ?? throw new ArgumentException(error, nameof(variantValues));
        ImmutableArray<string>.Builder classes = ImmutableArray.CreateBuilder<string>();
        HashSet<string> seen = new HashSet<string>(StringComparer.Ordinal);
        void Add(ImmutableArray<string> tokens)
        {
            foreach (string token in tokens)
            {
                if (seen.Add(token))
                {
                    classes.Add(token);
                }
            }
        }

        Add(BaseClasses);
        foreach (MossVariantDescription variant in Variants)
        {
            string value = values[variant.Name];
            if (variant.Kind == MossVariantKind.Toggle)
            {
                if (value == ResolvedVariant.ON)
                {
                    Add(variant.Classes);
                }
            }
            else if (variant.Options.FirstOrDefault(candidate => candidate.Name == value) is { } option)
            {
                Add(option.Classes);
            }
        }

        foreach (MossCombinationDescription combination in Combinations)
        {
            if (combination.Terms.All(term => values.TryGetValue(term.Variant, out string? value)
                    && (value == (term.Option ?? ResolvedVariant.ON)) != term.Negated))
            {
                Add(combination.Classes);
            }
        }

        return classes.ToImmutable();
    }

    private static string DefaultValue(MossVariantDescription variant) =>
        variant.Kind == MossVariantKind.Choice ? variant.DefaultOption ?? "" : ResolvedVariant.OFF;

    private static IEnumerable<string> ValuesOf(MossVariantDescription variant) =>
        variant.Kind == MossVariantKind.Choice
            ? variant.Options.Select(option => option.Name)
            : new[] { ResolvedVariant.OFF, ResolvedVariant.ON };
}

/// <summary>One token: its name, its resolved value as CSS text, and the custom property the CSS exports it as.
/// </summary>
public sealed record MossTokenDescription(string Name, string CssText, string CustomPropertyName);

/// <summary>
/// What a <c>.moss</c> file is to a program that turns it into typed functions: its diagnostics, its CSS, and for
/// each style the class tokens of each of its parts. On any error <see cref="IsSuccess"/> is false, and the CSS,
/// the styles and the tokens are empty: nothing partial is described.
/// </summary>
public sealed record MossModuleDescription(bool IsSuccess, ImmutableArray<MossModuleDiagnostic> Diagnostics,
    string Css, bool IsLayered, ImmutableArray<MossStyleDescription> Styles,
    ImmutableArray<MossTokenDescription> Tokens)
{
    /// <summary>
    /// The CSS a page that uses this sheet loads before it, so that an element without a style, and the properties
    /// a style does not set, mean in a browser what they mean in MOSS: <c>PageBaseStylesheet.Css(new
    /// PageDefaults())</c>. It can never win over a MOSS class: its selectors weigh nothing (<c>:where()</c>), and
    /// with a layered sheet it is inside <c>@layer lf-page</c>, the lowest layer. Empty when the module failed.
    /// </summary>
    public string PageCss { get; init; } = "";

    /// <summary>
    /// <see cref="PageCss"/> and <see cref="Css"/> as one valid file. With a layered sheet the statement that orders
    /// the layers stays the first rule of the file, before the page's layer.
    /// </summary>
    public string FullCss { get; init; } = "";

    /// <summary>
    /// Whether the sheet says <c>page scoped</c>: <see cref="PageCss"/> and <see cref="FullCss"/> then reset only inside
    /// <see cref="PageBaseStylesheet.RootSelector"/>.
    /// </summary>
    public bool IsPageResetScoped { get; init; }

    /// <summary><see cref="FullCss"/> with the page base for the whole page, whatever the sheet says.</summary>
    public string GlobalFullCss { get; init; } = "";

    /// <summary>
    /// <see cref="FullCss"/> with the page base scoped to <see cref="PageBaseStylesheet.RootSelector"/>, whatever the
    /// sheet says: what a build asked for a scoped reset (frog's <c>--page-reset=scoped</c>) serves.
    /// </summary>
    public string ScopedFullCss { get; init; } = "";

    /// <summary>The value a toggle variant takes when on, in <see cref="ClassesFor"/>.</summary>
    public const string ON = ResolvedVariant.ON;

    /// <summary>The value a toggle variant takes when off, in <see cref="ClassesFor"/>.</summary>
    public const string OFF = ResolvedVariant.OFF;

    public MossStyleDescription? FindStyle(string name) => Styles.FirstOrDefault(style => style.Name == name);

    public MossTokenDescription? FindToken(string name) => Tokens.FirstOrDefault(token => token.Name == name);

    /// <summary>
    /// The class tokens of <paramref name="styleName"/> for an assignment of its variants
    /// (<see cref="MossStyleDescription.ClassesFor"/>): base, then active variants, then matching combinations.
    /// </summary>
    /// <exception cref="ArgumentException">The style, a variant or a value does not exist.</exception>
    public ImmutableArray<string> ClassesFor(string styleName, IReadOnlyDictionary<string, string>? variantValues)
    {
        ArgumentNullException.ThrowIfNull(styleName);
        MossStyleDescription style = FindStyle(styleName)
            ?? throw new ArgumentException($"There is no style `{styleName}` in this module.", nameof(styleName));
        return style.ClassesFor(variantValues);
    }

    /// <summary>The value of the <c>class</c> attribute: <see cref="ClassesFor"/> joined by spaces.</summary>
    /// <exception cref="ArgumentException">The style, a variant or a value does not exist.</exception>
    public string ClassAttributeFor(string styleName, IReadOnlyDictionary<string, string>? variantValues) =>
        string.Join(' ', ClassesFor(styleName, variantValues));
}

/// <summary>Describes a <c>.moss</c> file for a module provider (the Froglet provider of typed style functions).
/// </summary>
public static class MossModuleDescriber
{
    /// <summary>
    /// Compiles typed MOSS source and describes it. User mistakes are diagnostics in the result, never exceptions.
    /// </summary>
    /// <example>
    /// <code>
    /// MossModuleDescription module = MossModuleDescriber.Describe(
    ///     "style pill { padding: 2px 9px; variant live { color: #3d63dd } when not live { opacity: 0.6 } }",
    ///     "pill.moss");
    /// // module.IsSuccess is true; module.Css starts with "@layer lf-page,lf-elements,lf-base,lf-variants.v0,lf-combos.c0;"
    /// // module.Styles[0].Variants[0] is the toggle "live"; Combinations[0].Terms[0] is "live" with Negated true.
    /// string off = module.ClassAttributeFor("pill", null);   // the base's class and the `when not live` class
    /// string on = module.ClassAttributeFor("pill", new Dictionary&lt;string, string&gt; { ["live"] = "true" });
    /// </code>
    /// The sheets under examples/moss are compiled this way by MossExamplesTests.
    /// </example>
    /// <param name="text">The source text of the <c>.moss</c> file.</param>
    /// <param name="filePath">Its path, kept for messages only.</param>
    public static MossModuleDescription Describe(string text, string? filePath = null) =>
        Describe(text, filePath, CssTokenExports.Default);

    /// <summary>The same with an explicit policy for the tokens' CSS custom properties.</summary>
    public static MossModuleDescription Describe(string text, string? filePath, CssTokenExports tokenExports) =>
        Describe(text, filePath, tokenExports, MossClassNames.Atomic);

    /// <summary>
    /// The same, its classes named as <paramref name="classNames"/> says: <see cref="MossClassNames.Stable"/> for a
    /// development build whose page takes an edited value without reloading its logic.
    /// </summary>
    public static MossModuleDescription Describe(string text, string? filePath, CssTokenExports tokenExports,
        MossClassNames classNames)
    {
        ArgumentNullException.ThrowIfNull(text);
        ArgumentNullException.ThrowIfNull(tokenExports);
        MossCompilation compilation = MossCompiler.Compile(text, filePath);
        List<LfDiagnostic> diagnostics = compilation.Diagnostics.ToList();
        CssEmission? emission = null;
        if (compilation.IsSuccess)
        {
            emission = AtomicCssEmitter.Emit(compilation.Styles, tokenExports, classNames);
            diagnostics.AddRange(emission.Diagnostics);
        }

        ImmutableArray<MossModuleDiagnostic> described = diagnostics
            .Select(diagnostic => new MossModuleDiagnostic(diagnostic.Code, diagnostic.Message,
                diagnostic.Location.Span.Start, diagnostic.Location.Span.Length, diagnostic.Severity,
                diagnostic.Location.Line, diagnostic.Location.Column, diagnostic.Help))
            .ToImmutableArray();
        if (emission is null || !emission.IsSuccess)
        {
            return new MossModuleDescription(false, described, "", false,
                ImmutableArray<MossStyleDescription>.Empty, ImmutableArray<MossTokenDescription>.Empty);
        }

        // Declaration order: the order the styles are written in, not the emitter's alphabetical one.
        ImmutableArray<MossStyleDescription>.Builder styles = ImmutableArray.CreateBuilder<MossStyleDescription>();
        foreach (string name in compilation.Syntax.Items.OfType<StyleNode>().Select(node => node.Name)
                     .Distinct(StringComparer.Ordinal))
        {
            if (emission.FindStyle(name) is not { } style)
            {
                continue;
            }

            styles.Add(new MossStyleDescription(style.Name, style.Base,
                style.Variants.Select(variant => new MossVariantDescription(variant.Name,
                    variant.IsChoice ? MossVariantKind.Choice : MossVariantKind.Toggle,
                    variant.Options.Select(option => new MossVariantOptionDescription(option.Name, option.Classes))
                        .ToImmutableArray(),
                    variant.IsChoice ? variant.DefaultOption : null, variant.Classes)).ToImmutableArray(),
                style.Combinations.Select(combination => new MossCombinationDescription(
                    combination.Terms.Select(term => new MossVariantTerm(term.Variant, term.Option)
                    {
                        Negated = term.Negated,
                    }).ToImmutableArray(),
                    combination.Classes)
                {
                    Within = combination.Within,
                }).ToImmutableArray()));
        }

        ImmutableArray<MossTokenDescription> tokens = compilation.Styles.Tokens
            .Select(token => new MossTokenDescription(token.Name, token.Text, token.CustomPropertyName))
            .ToImmutableArray();
        string Layered(string baseCss) => emission.IsLayered ? "@layer " + MossLayers.PAGE + "{" + baseCss + "}" : baseCss;
        string globalPage = Layered(PageBaseStylesheet.Css(new PageDefaults()));
        string scopedPage = Layered(PageBaseStylesheet.Css(new PageDefaults(), PageBaseStylesheet.RootSelector));
        // A layered sheet starts with its statement; it stays first in the whole file.
        int statementEnd = emission.IsLayered ? emission.Css.IndexOf(';', StringComparison.Ordinal) + 1 : 0;
        string Full(string pageCss) => emission.Css[..statementEnd] + pageCss + "\n" + emission.Css[statementEnd..];
        bool scoped = compilation.Syntax.Items.OfType<PageResetNode>().LastOrDefault()?.Mode == "scoped";
        return new MossModuleDescription(true, described, emission.Css, emission.IsLayered, styles.ToImmutable(),
            tokens)
        {
            PageCss = scoped ? scopedPage : globalPage,
            FullCss = Full(scoped ? scopedPage : globalPage),
            IsPageResetScoped = scoped,
            GlobalFullCss = Full(globalPage),
            ScopedFullCss = Full(scopedPage),
        };
    }
}
