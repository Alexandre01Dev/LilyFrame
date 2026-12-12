using System.Collections.Immutable;
using System.Security.Cryptography;
using System.Text;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Style.Moss.Semantics;
using LilyFrame.Style.Properties;
using LilyFrame.Style.Values;

namespace LilyFrame.Style.Moss;

/// <summary>CSS plus the atomic classes to attach for each named .moss style.</summary>
public sealed record CssEmission(string Css, ImmutableSortedDictionary<string, ImmutableArray<string>> ClassesByStyle)
{
    /// <summary>Emission checks only; callers must also check the source compilation's diagnostics.</summary>
    public ImmutableArray<LfDiagnostic> Diagnostics { get; init; } = ImmutableArray<LfDiagnostic>.Empty;

    /// <summary>Whether emission checks passed. Failures contain no CSS or style mappings.</summary>
    public bool IsSuccess => Diagnostics.IsDefaultOrEmpty || Diagnostics.All(diagnostic => !diagnostic.IsError);

    /// <summary>
    /// Gets legacy CSS tokens for one style; unknown names return an empty array. Concatenating results does not
    /// implement ordered style composition: HTML class order cannot control the CSS cascade. Use MossStyleComposer
    /// for checked base-only composition. This API retains its historical single-style behavior.
    /// </summary>
    public ImmutableArray<string> ClassesFor(string styleName) =>
        ClassesByStyle.TryGetValue(styleName, out ImmutableArray<string> classes)
            ? classes
            : ImmutableArray<string>.Empty;

    /// <summary>
    /// Whether the CSS is in cascade layers (<see cref="MossLayers"/>): true exactly when a style of the sheet has a
    /// variant or a <c>when</c>. A layered sheet's rules lose to any CSS outside a layer, whatever its specificity:
    /// the page's own base rules must then be in <see cref="MossLayers.PAGE"/>.
    /// </summary>
    public bool IsLayered { get; init; }

    /// <summary>
    /// For each style, sorted by name: the classes of its base, of each variant and option, and of each combination.
    /// <see cref="ClassesByStyle"/> holds each style's classes when every variant has its default value.
    /// </summary>
    public ImmutableArray<CssStyleClasses> Styles { get; init; } = ImmutableArray<CssStyleClasses>.Empty;

    /// <summary>The class description of one style, or null.</summary>
    public CssStyleClasses? FindStyle(string styleName) =>
        Styles.IsDefault ? null : Styles.FirstOrDefault(style => style.Name == styleName);

    /// <summary>
    /// The class tokens of a style for an assignment of its variants: the base's, then each active variant's in
    /// declaration order, then each matching combination's. A variant left out has its default value; a yes/no
    /// variant takes <c>"true"</c> or <c>"false"</c>, a choice the name of an option.
    /// </summary>
    /// <example>
    /// For examples/moss/variants.moss, <c>ClassesFor("item", new Dictionary&lt;string, string&gt; { ["selected"] =
    /// "true", ["size"] = "small" })</c> is the two classes of the base, the two of <c>selected</c>, the one of
    /// <c>size.small</c> and the one of <c>when selected and size.small</c>, in that order.
    /// </example>
    /// <exception cref="ArgumentException">The style, a variant or a value does not exist.</exception>
    public ImmutableArray<string> ClassesFor(string styleName, IReadOnlyDictionary<string, string>? variantValues)
    {
        ArgumentNullException.ThrowIfNull(styleName);
        CssStyleClasses style = FindStyle(styleName)
            ?? throw new ArgumentException($"There is no style `{styleName}` in this emission.", nameof(styleName));
        return style.ClassesFor(variantValues);
    }
}

/// <summary>The cascade layers of a layered MOSS sheet (<see cref="CssEmission.IsLayered"/>), lowest first.</summary>
public static class MossLayers
{
    /// <summary>
    /// The layer for the page's own base rules (<c>PageBaseStylesheet</c>, a reset). MOSS declares it first and
    /// puts nothing in it: a host wraps its base rules in <c>@layer lf-page { … }</c>, since CSS outside every layer
    /// would win over all layered MOSS rules.
    /// </summary>
    public const string PAGE = "lf-page";

    /// <summary>The sheet's own <c>page</c> rules (elements by their tag): above the page's base rules, below
    /// every class.</summary>
    public const string ELEMENTS = "lf-elements";

    /// <summary>What a style says outside its variants.</summary>
    public const string BASE = "lf-base";

    /// <summary>What variants add; one sub-layer per position of a variant in its style (<c>lf-variants.v0</c>…).
    /// </summary>
    public const string VARIANTS = "lf-variants";

    /// <summary>What <c>when</c> blocks add; one sub-layer per position (<c>lf-combos.c0</c>…).</summary>
    public const string COMBINATIONS = "lf-combos";

    /// <summary>The sub-layer of the variant declared at <paramref name="index"/> in its style.</summary>
    public static string Variant(int index) =>
        VARIANTS + ".v" + index.ToString(System.Globalization.CultureInfo.InvariantCulture);

    /// <summary>The sub-layer of the <c>when</c> declared at <paramref name="index"/> in its style.</summary>
    public static string Combination(int index) =>
        COMBINATIONS + ".c" + index.ToString(System.Globalization.CultureInfo.InvariantCulture);

    /// <summary>
    /// The statement a layered sheet starts with. It names every layer in order, so that the order holds whichever
    /// sheet or rule a page loads first.
    /// </summary>
    /// <example>
    /// <c>Statement(2, 1)</c> is
    /// <c>@layer lf-page,lf-elements,lf-base,lf-variants.v0,lf-variants.v1,lf-combos.c0;</c>;
    /// <c>Statement(0, 0)</c> is <c>@layer lf-page,lf-elements,lf-base,lf-variants,lf-combos;</c>.
    /// See examples/moss/variants.css.
    /// </example>
    public static string Statement(int variantLayers, int combinationLayers)
    {
        List<string> names = new List<string> { PAGE, ELEMENTS, BASE };
        names.AddRange(variantLayers == 0 ? new[] { VARIANTS } : Enumerable.Range(0, variantLayers).Select(Variant));
        names.AddRange(combinationLayers == 0
            ? new[] { COMBINATIONS }
            : Enumerable.Range(0, combinationLayers).Select(Combination));
        return "@layer " + string.Join(",", names) + ";";
    }
}

/// <summary>The classes one option of a choice adds.</summary>
public sealed record CssVariantOptionClasses(string Name, ImmutableArray<string> Classes);

/// <summary>
/// The classes of one variant: <see cref="Classes"/> when a yes/no variant is on; <see cref="Options"/> for a choice,
/// of which <see cref="DefaultOption"/> is active unless the element says otherwise.
/// </summary>
public sealed record CssVariantClasses(string Name, bool IsChoice, string? DefaultOption,
    ImmutableArray<string> Classes, ImmutableArray<CssVariantOptionClasses> Options)
{
    /// <summary>The value the variant has when an element does not give one.</summary>
    public string DefaultValue => IsChoice ? DefaultOption ?? "" : ResolvedVariant.OFF;

    /// <summary>Every value the variant takes, in order.</summary>
    public IEnumerable<string> Values => IsChoice
        ? Options.Select(option => option.Name)
        : new[] { ResolvedVariant.OFF, ResolvedVariant.ON };

    /// <summary>The classes the variant adds for a value (none when off).</summary>
    public ImmutableArray<string> ClassesFor(string value) => IsChoice
        ? Options.FirstOrDefault(option => option.Name == value)?.Classes ?? ImmutableArray<string>.Empty
        : value == ResolvedVariant.ON ? Classes : ImmutableArray<string>.Empty;
}

/// <summary>The classes one <c>when</c> adds when every term holds.</summary>
public sealed record CssCombinationClasses(ImmutableArray<ResolvedVariantTerm> Terms, ImmutableArray<string> Classes)
{
    /// <summary>
    /// The ancestor terms, as written (<c>pane(focused):hover</c>). They are in the CSS selectors: the classes are
    /// attached whenever <see cref="Terms"/> hold, and the browser decides the rest.
    /// </summary>
    public ImmutableArray<string> Within { get; init; } = ImmutableArray<string>.Empty;
}

/// <summary>The classes of one style, by part.</summary>
public sealed record CssStyleClasses(string Name, ImmutableArray<string> Base,
    ImmutableArray<CssVariantClasses> Variants, ImmutableArray<CssCombinationClasses> Combinations)
{
    /// <summary>
    /// The class tokens for an assignment of variants: base, then each active variant in declaration order, then each
    /// matching combination in declaration order; a token appears once.
    /// </summary>
    /// <exception cref="ArgumentException">A variant or a value does not exist.</exception>
    public ImmutableArray<string> ClassesFor(IReadOnlyDictionary<string, string>? variantValues)
    {
        ImmutableDictionary<string, string> values = VariantAssignment.Complete(Name,
            Variants.Select(variant => (variant.Name, variant.DefaultValue, variant.Values)), variantValues,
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

        Add(Base);
        foreach (CssVariantClasses variant in Variants)
        {
            Add(variant.ClassesFor(values[variant.Name]));
        }

        foreach (CssCombinationClasses combination in Combinations)
        {
            if (combination.Terms.All(term => term.Matches(values)))
            {
                Add(combination.Classes);
            }
        }

        return classes.ToImmutable();
    }
}

/// <summary>Emits stable, content-addressed CSS atoms from a resolved style sheet.</summary>
/// <summary>How <see cref="AtomicCssEmitter"/> names the classes of a sheet's declarations.</summary>
public enum MossClassNames
{
    /// <summary>
    /// By the declaration (its layer, condition, property and value): identical declarations share one class. The
    /// default, and what a shipped page uses.
    /// </summary>
    Atomic,

    /// <summary>
    /// By where the declaration is written (its sheet, style, part, layer, condition and property), never by its value:
    /// a value edited keeps every class name, so the page compiled again differs from the last only in its style sheet
    /// and a running page takes the change without reloading its logic (development, hot reload). Classes are not
    /// shared between styles; the cascade is the atomic one.
    /// </summary>
    Stable,
}

public static class AtomicCssEmitter
{
    /// <summary>
    /// Emits deterministic CSS. Identical declarations under the same condition share a class. Ambiguous token
    /// exports, token CSS-name collisions and invalid mappings return diagnostics and empty output. This does not
    /// replace compilation checks or provide ordered composition of legacy style classes.
    /// </summary>
    public static CssEmission Emit(ResolvedStyleSheet sheet) => Emit(sheet, CssTokenExports.Default);

    /// <summary>Emits CSS with explicit whole-property views or omission of untyped token custom properties.</summary>
    public static CssEmission Emit(ResolvedStyleSheet sheet, CssTokenExports tokenExports) =>
        Emit(sheet, tokenExports, MossClassNames.Atomic);

    /// <summary>The same, its classes named as <paramref name="classNames"/> says.</summary>
    public static CssEmission Emit(ResolvedStyleSheet sheet, CssTokenExports tokenExports, MossClassNames classNames)
    {
        ArgumentNullException.ThrowIfNull(sheet);
        ArgumentNullException.ThrowIfNull(tokenExports);
        sheet = CssEmissionModel.Normalize(sheet);
        Dictionary<string, AtomicRule> rules = new(StringComparer.Ordinal);
        Dictionary<string, List<string>> styleClasses = new(StringComparer.Ordinal);
        CssEmitContext context = CssEmitContext.Default;
        DiagnosticBag diagnostics = new DiagnosticBag(sheet.Source);
        TokenCssNames.Validate(sheet.Tokens.Select(token => (token.Name, token.Span)), diagnostics);
        HashSet<string> keyframeNames = sheet.Keyframes.Select(item => item.Name).ToHashSet(StringComparer.Ordinal);
        string keyframesCss = EmitKeyframes(sheet, context, keyframeNames, diagnostics);
        string tokensCss = CssTokenExporter.Emit(sheet, tokenExports, context, keyframeNames, diagnostics);
        if (diagnostics.HasErrors)
        {
            return Failure(diagnostics);
        }

        bool layered = sheet.IsLayered;
        string pageCss = EmitPageRules(sheet, context, keyframeNames, diagnostics);
        ImmutableArray<CssStyleClasses>.Builder described = ImmutableArray.CreateBuilder<CssStyleClasses>();
        int variantLayers = 0;
        int combinationLayers = 0;
        foreach (ResolvedStyle style in sheet.Styles.OrderBy(item => item.Name, StringComparer.Ordinal))
        {
            ImmutableArray<string> EmitPart(ImmutableArray<ResolvedBlock> blocks, string? layer, string label) =>
                EmitBlocks(sheet, style, blocks, layer, label, rules, context, diagnostics, keyframeNames, classNames);

            // In a layered sheet the base is in a layer too, under class names of its own: an atom outside every
            // layer (another sheet's, without variants) would win over a variant's whatever the order.
            // The markers first: classes without a rule, which the ancestor terms of other styles select on.
            ImmutableArray<string> Marked(string? marker, ImmutableArray<string> classes) =>
                marker is null ? classes : classes.Insert(0, marker);
            ImmutableArray<string> baseClasses = style.Markers.AddRange(
                EmitPart(style.Blocks, layered ? MossLayers.BASE : null, ""));
            ImmutableArray<CssVariantClasses>.Builder variants = ImmutableArray.CreateBuilder<CssVariantClasses>();
            for (int index = 0; index < style.Variants.Length; index++)
            {
                ResolvedVariant variant = style.Variants[index];
                string layer = MossLayers.Variant(index);
                variants.Add(new CssVariantClasses(variant.Name, variant.IsChoice, variant.DefaultOption,
                    variant.IsChoice
                        ? ImmutableArray<string>.Empty
                        : Marked(variant.Marker, EmitPart(variant.Blocks, layer, $" / variant {variant.Name}")),
                    variant.Options.Select(option => new CssVariantOptionClasses(option.Name, Marked(option.Marker,
                        EmitPart(option.Blocks, layer, $" / variant {variant.Name}.{option.Name}"))))
                        .ToImmutableArray()));
            }

            ImmutableArray<CssCombinationClasses>.Builder combinations =
                ImmutableArray.CreateBuilder<CssCombinationClasses>();
            for (int index = 0; index < style.Combinations.Length; index++)
            {
                ResolvedCombination combination = style.Combinations[index];
                combinations.Add(new CssCombinationClasses(combination.Terms, EmitPart(combination.Blocks,
                    MossLayers.Combination(index), " / when " + string.Join(" and ", combination.Terms)))
                {
                    Within = combination.Ancestors.Select(ancestor => ancestor.ToString()).ToImmutableArray(),
                });
            }

            variantLayers = Math.Max(variantLayers, style.Variants.Length);
            combinationLayers = Math.Max(combinationLayers, style.Combinations.Length);
            CssStyleClasses styleDescription = new CssStyleClasses(style.Name, baseClasses, variants.ToImmutable(),
                combinations.ToImmutable());
            described.Add(styleDescription);
            // The legacy map: the style with every variant at its default value.
            styleClasses[style.Name] = styleDescription.ClassesFor(null).ToList();
        }

        if (diagnostics.HasErrors)
        {
            return Failure(diagnostics);
        }

        StringBuilder cssText = new StringBuilder();
        if (layered)
        {
            cssText.Append(MossLayers.Statement(variantLayers, combinationLayers));
        }

        cssText.Append(tokensCss);
        if (pageCss.Length > 0)
        {
            cssText.Append("@layer ").Append(MossLayers.ELEMENTS).Append('{').Append(pageCss).Append('}');
        }

        if (!layered)
        {
            AppendRules(cssText, rules.Values, sheet);
        }
        else
        {
            IEnumerable<string> layers = new[] { MossLayers.BASE }
                .Concat(Enumerable.Range(0, variantLayers).Select(MossLayers.Variant))
                .Concat(Enumerable.Range(0, combinationLayers).Select(MossLayers.Combination));
            foreach (string layer in layers)
            {
                AtomicRule[] inLayer = rules.Values.Where(rule => rule.Layer == layer).ToArray();
                if (inLayer.Length == 0)
                {
                    continue;
                }

                cssText.Append("@layer ").Append(layer).Append('{');
                AppendRules(cssText, inLayer, sheet);
                cssText.Append('}');
            }
        }

        cssText.Append(keyframesCss);

        ImmutableSortedDictionary<string, ImmutableArray<string>> immutableClasses = styleClasses
            .ToImmutableSortedDictionary(
                pair => pair.Key,
                pair => pair.Value.ToImmutableArray(),
                StringComparer.Ordinal);
        return new CssEmission(cssText.ToString(), immutableClasses)
        {
            IsLayered = layered,
            Styles = described.ToImmutable(),
        };
    }

    /// <summary>
    /// Registers the atoms of one part of a style (its base, a variant, an option, a combination) and returns their
    /// classes in order. An atom is addressed by its layer, condition, property and value: outside a layered sheet the
    /// layer is absent and the address is the historical one.
    /// </summary>
    private static ImmutableArray<string> EmitBlocks(ResolvedStyleSheet sheet, ResolvedStyle style,
        ImmutableArray<ResolvedBlock> blocks, string? layer, string label, Dictionary<string, AtomicRule> rules,
        CssEmitContext context, DiagnosticBag diagnostics, HashSet<string> keyframeNames, MossClassNames classNames)
    {
        ImmutableArray<string>.Builder classes = ImmutableArray.CreateBuilder<string>();
        HashSet<string> uniqueClasses = new HashSet<string>(StringComparer.Ordinal);
        foreach (ResolvedBlock block in blocks)
        {
            if (block.Condition.Breakpoint is { } breakpoint && sheet.BreakpointIndex(breakpoint) < 0)
            {
                diagnostics.Report(MossDiagnostics.UnknownBreakpoint, style.Span,
                    $"style `{style.Name}` refers to unknown breakpoint `@{breakpoint}`",
                    "declare this breakpoint in the resolved sheet or remove the conditional block");
                continue;
            }

            foreach (ResolvedDeclaration declaration in block.Declarations.OrderBy(item => item.Property.Order))
            {
                // Validate identity before invoking a mapping. Each legacy declaration keeps its independent
                // atom semantics; this is deliberately not a cross-property composition check for old clients.
                ImmutableArray<CssDeclaration> emitted = CssWriteSetValidator.Emit(new[] { declaration }, context,
                    diagnostics, $"style {style.Name}{label} / {block.Condition}", keyframeNames);
                Dictionary<string, int> emittedBefore = new(StringComparer.Ordinal);
                foreach (CssDeclaration css in emitted)
                {
                    string identity = (layer is null ? "" : layer + "\0") + block.Condition.Key + "\0"
                        + css.Property + "\0" + css.Value;
                    if (classNames == MossClassNames.Stable)
                    {
                        // Where the declaration is written, not its value: one registry property per block (LF
                        // DuplicateProperty), and the rank of a CSS property it writes more than once.
                        int rank = emittedBefore.GetValueOrDefault(css.Property);
                        emittedBefore[css.Property] = rank + 1;
                        identity = "stable\0" + (sheet.Source.FilePath ?? "") + "\0" + style.Name + label + "\0"
                            + (layer ?? "") + "\0" + block.Condition.Key + "\0" + declaration.Property.Name + "\0"
                            + css.Property + "\0" + rank;
                    }

                    string className = "lf-" + Hash(identity);
                    if (!rules.TryGetValue(identity, out AtomicRule? existing))
                    {
                        rules.Add(identity, new AtomicRule(block.Condition, declaration.Property.Order, css,
                            className, layer));
                    }
                    else if (existing.PropertyOrder < declaration.Property.Order)
                    {
                        // One CSS declaration can come from two registry properties (`overflow: hidden` and
                        // `ellipsis: true`). Within a condition the later registry property wins on every
                        // element, whichever style registered the shared atom first.
                        rules[identity] = existing with { PropertyOrder = declaration.Property.Order };
                    }

                    if (uniqueClasses.Add(className))
                    {
                        classes.Add(className);
                    }
                }
            }
        }

        return classes.ToImmutable();
    }

    /// <summary>Writes atoms in cascade order: by condition, then registry order, property, value and class.</summary>
    private static void AppendRules(StringBuilder cssText, IEnumerable<AtomicRule> rules, ResolvedStyleSheet sheet)
    {
        IEnumerable<IGrouping<StyleCondition, AtomicRule>> conditions = rules
            .GroupBy(rule => rule.Condition)
            .OrderBy(group => ConditionOrder(group.Key, sheet))
            .ThenBy(group => group.Key.Key, StringComparer.Ordinal);
        foreach (IGrouping<StyleCondition, AtomicRule> group in conditions)
        {
            bool media = group.Key.Breakpoint is not null;
            if (media)
            {
                Breakpoint breakpoint = sheet.Breakpoints.First(item => item.Name == group.Key.Breakpoint);
                cssText.Append("@media ").Append(breakpoint.MediaQuery).Append('{');
            }

            foreach (AtomicRule rule in group.OrderBy(item => item.PropertyOrder)
                         .ThenBy(item => item.Declaration.Property, StringComparer.Ordinal)
                         .ThenBy(item => item.Declaration.Value, StringComparer.Ordinal)
                         .ThenBy(item => item.ClassName, StringComparer.Ordinal))
            {
                // A platform's rule is under the attribute the host sets on the root element; a theme's is written
                // twice, the second time for a root that chose no theme, under the system's preference.
                foreach ((string? formMedia, string scope) in Forms(group.Key))
                {
                    if (formMedia is not null)
                    {
                        cssText.Append("@media ").Append(formMedia).Append('{');
                    }

                    cssText.Append(Selector(scope, group.Key, "." + rule.ClassName)).Append('{')
                        .Append(rule.Declaration.Property).Append(':').Append(rule.Declaration.Value).Append(";}");
                    if (formMedia is not null)
                    {
                        cssText.Append('}');
                    }
                }
            }

            if (media)
            {
                cssText.Append('}');
            }
        }
    }

    private static readonly IReadOnlyList<(string? Media, string Selector)> PLAIN_FORM = [(null, "")];

    private static IReadOnlyList<(string? Media, string Selector)> Forms(StyleCondition condition) =>
        condition.Platform is { } platform ? MossPlatforms.WebForms(platform) : PLAIN_FORM;

    /// <summary>
    /// The selector of a rule: the platform's or theme's scope, the ancestors a <c>when in</c> requires, the subject
    /// (an atom's class, or a page rule's element), its structural and attribute conditions, its state, and the
    /// pseudo-element.
    /// </summary>
    private static string Selector(string scope, StyleCondition condition, string subject) =>
        scope + (condition.Context is null ? "" : condition.Context + " ") + subject + (condition.Qualifier ?? "")
        + (condition.State is { } state ? state.CssPseudoClass() : "") + (condition.Element ?? "");

    /// <summary>
    /// Writes the <c>page</c> rules, in source order: one CSS rule per condition of each, with the element
    /// selectors as written. They are not atoms: they have no class, and their order is the author's.
    /// </summary>
    private static string EmitPageRules(ResolvedStyleSheet sheet, CssEmitContext context,
        HashSet<string> keyframeNames, DiagnosticBag diagnostics)
    {
        StringBuilder text = new StringBuilder();
        foreach (ResolvedPageRule rule in sheet.PageRules)
        {
            foreach (ResolvedBlock block in rule.Blocks)
            {
                StringBuilder body = new StringBuilder();
                foreach (ResolvedDeclaration declaration in block.Declarations.OrderBy(item => item.Property.Order))
                {
                    foreach (CssDeclaration css in CssWriteSetValidator.Emit(new[] { declaration }, context,
                                 diagnostics, $"page {string.Join(", ", rule.Selectors)} / {block.Condition}",
                                 keyframeNames))
                    {
                        body.Append(css.Property).Append(':').Append(css.Value).Append(';');
                    }
                }

                Breakpoint? breakpoint = block.Condition.Breakpoint is { } name
                    ? sheet.Breakpoints.FirstOrDefault(item => item.Name == name)
                    : null;
                if (breakpoint is not null)
                {
                    text.Append("@media ").Append(breakpoint.MediaQuery).Append('{');
                }

                foreach ((string? formMedia, string scope) in Forms(block.Condition))
                {
                    if (formMedia is not null)
                    {
                        text.Append("@media ").Append(formMedia).Append('{');
                    }

                    // The root element is not inside itself: on `html` the scope is part of the same compound.
                    text.Append(string.Join(",", rule.Selectors.Select(subject =>
                            subject == "html" && scope.Length > 0 && block.Condition.Context is null
                                ? Selector("", block.Condition, "html" + scope.TrimEnd())
                                : Selector(scope, block.Condition, subject))))
                        .Append('{').Append(body).Append('}');
                    if (formMedia is not null)
                    {
                        text.Append('}');
                    }
                }

                if (breakpoint is not null)
                {
                    text.Append('}');
                }
            }
        }

        return text.ToString();
    }

    private static string EmitKeyframes(ResolvedStyleSheet sheet, CssEmitContext context,
        IReadOnlySet<string> keyframeNames, DiagnosticBag diagnostics)
    {
        StringBuilder text = new StringBuilder();
        foreach (ResolvedKeyframes keyframes in sheet.Keyframes.OrderBy(item => item.Name, StringComparer.Ordinal))
        {
            if (!CssIdentifier.IsRepresentable(keyframes.Name) || keyframes.Frames.IsEmpty)
            {
                diagnostics.Report(MossDiagnostics.InvalidKeyframes, keyframes.Span,
                    "keyframes require a nonempty representable name and at least one frame",
                    "provide a name of valid Unicode scalars without NUL and frames with offsets from 0% to 100%");
                continue;
            }

            Dictionary<string, CssWriteSetValidator> offsets = new(StringComparer.Ordinal);
            text.Append("@keyframes ").Append(context.KeyframesName(keyframes.Name)).Append('{');
            // Retain the historical stable first-offset order. Do not split, coalesce or reorder blocks for audit:
            // repeated properties at an offset keep precisely the cascade of the emitted blocks.
            foreach (ResolvedKeyframe frame in keyframes.Frames.OrderBy(item => item.Offsets.IsEmpty
                         ? double.PositiveInfinity : item.Offsets[0]))
            {
                if (frame.Offsets.IsEmpty || frame.Offsets.Any(offset => !double.IsFinite(offset) || offset < 0
                        || offset > 100))
                {
                    diagnostics.Report(MossDiagnostics.InvalidKeyframes, frame.Span,
                        $"@keyframes {keyframes.Name}: frame has missing or invalid offsets",
                        "provide at least one finite percentage from 0% to 100%");
                    continue;
                }

                List<CssWriteSetValidator> writeSets = new List<CssWriteSetValidator>();
                // Key by the EMITTED number: formatting rounds to four decimals, so distinct doubles can select
                // the same browser offset. Every selector of a multi-selector frame contributes its write set.
                foreach (string offset in frame.Offsets.Select(CssNumber.Format).Distinct(StringComparer.Ordinal))
                {
                    if (!offsets.TryGetValue(offset, out CssWriteSetValidator? writeSet))
                    {
                        writeSet = new CssWriteSetValidator($"@keyframes {keyframes.Name} / {offset}%",
                            allowSameProperty: true);
                        offsets.Add(offset, writeSet);
                    }

                    writeSets.Add(writeSet);
                }

                text.Append(frame.SelectorCss).Append('{');
                ImmutableArray<CssDeclaration> declarations = CssWriteSetValidator.Emit(frame.Declarations,
                    context, diagnostics, $"@keyframes {keyframes.Name} / {frame.SelectorCss}",
                    keyframeNames, writeSets);
                foreach (CssDeclaration declaration in declarations)
                {
                    text.Append(declaration.Property).Append(':').Append(declaration.Value).Append(';');
                }

                text.Append('}');
            }

            text.Append('}');
        }

        return text.ToString();
    }

    private static CssEmission Failure(DiagnosticBag diagnostics) =>
        new CssEmission("", ImmutableSortedDictionary.Create<string, ImmutableArray<string>>(StringComparer.Ordinal))
        {
            Diagnostics = diagnostics.Items.ToImmutableArray(),
        };

    private static int ConditionOrder(StyleCondition condition, ResolvedStyleSheet sheet)
    {
        // Lowest first: the plain rule (0); each platform's and theme's plain rule in their order (500…, below
        // 1000); the states (1001…), then structural and attribute conditions with their states (1050…); each
        // breakpoint with the same inside (10000…); each platform's states and conditions (100000…).
        // A pseudo-element's rule sorts as its element's: the two style different boxes.
        bool plain = condition.State is null && condition.Qualifier is null;
        if (plain && condition.Breakpoint is null && condition.Platform is null)
        {
            return 0;
        }

        int inner = (condition.Qualifier is null ? 0 : 50) + (condition.State is { } state ? state.Index() + 1 : 0);
        if (condition.Platform is { } platform)
        {
            // [platform] .class is (0,2,0): before the state rules it ties with, so that a state wins over a platform's
            // base; a platform's state rule (0,3,0) wins over both wherever it is.
            // Two platforms' bases can apply together (`@android` and `@mobile`): the later name's comes later.
            int platformIndex = MossPlatforms.IndexOf(platform);
            return plain ? 500 + platformIndex : 100000 + (platformIndex * 100) + inner;
        }

        int breakpointIndex = condition.Breakpoint is null ? -1 : sheet.BreakpointIndex(condition.Breakpoint);
        return condition.Breakpoint is null ? 1000 + inner : 10000 + (breakpointIndex * 100) + inner;
    }

    private static string Hash(string value)
    {
        byte[] bytes = SHA256.HashData(Encoding.UTF8.GetBytes(value));
        return Convert.ToHexString(bytes.AsSpan(0, 6)).ToLowerInvariant();
    }

    private sealed record AtomicRule(StyleCondition Condition, int PropertyOrder, CssDeclaration Declaration,
        string ClassName, string? Layer);
}
