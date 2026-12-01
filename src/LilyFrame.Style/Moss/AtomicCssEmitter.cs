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
}

/// <summary>Emits stable, content-addressed CSS atoms from a resolved style sheet.</summary>
public static class AtomicCssEmitter
{
    /// <summary>
    /// Emits deterministic CSS. Identical declarations under the same condition share a class. Ambiguous token
    /// exports, token CSS-name collisions and invalid mappings return diagnostics and empty output. This does not
    /// replace compilation checks or provide ordered composition of legacy style classes.
    /// </summary>
    public static CssEmission Emit(ResolvedStyleSheet sheet) => Emit(sheet, CssTokenExports.Default);

    /// <summary>Emits CSS with explicit whole-property views or omission of untyped token custom properties.</summary>
    public static CssEmission Emit(ResolvedStyleSheet sheet, CssTokenExports tokenExports)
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

        foreach (ResolvedStyle style in sheet.Styles.OrderBy(item => item.Name, StringComparer.Ordinal))
        {
            List<string> classes = new List<string>();
            HashSet<string> uniqueClasses = new HashSet<string>(StringComparer.Ordinal);
            foreach (ResolvedBlock block in style.Blocks)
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
                        diagnostics, $"style {style.Name} / {block.Condition}", keyframeNames);
                    foreach (CssDeclaration css in emitted)
                    {
                        string identity = block.Condition.Key + "\0" + css.Property + "\0" + css.Value;
                        string className = "lf-" + Hash(identity);
                        if (!rules.TryGetValue(identity, out AtomicRule? existing))
                        {
                            rules.Add(identity, new AtomicRule(block.Condition, declaration.Property.Order, css,
                                className));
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

            styleClasses[style.Name] = classes;
        }

        if (diagnostics.HasErrors)
        {
            return Failure(diagnostics);
        }

        StringBuilder cssText = new StringBuilder(tokensCss);

        IEnumerable<IGrouping<StyleCondition, AtomicRule>> conditions = rules.Values
            .GroupBy(rule => rule.Condition)
            .OrderBy(group => ConditionOrder(group.Key, sheet));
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
                // A platform's rule, under the root's platform attribute (MossPlatforms.WebScript sets it).
                if (group.Key.Platform is { } platform)
                {
                    cssText.Append(MossPlatforms.WebSelector(platform));
                }

                cssText.Append('.').Append(rule.ClassName);
                if (group.Key.State is { } state)
                {
                    cssText.Append(state.CssPseudoClass());
                }

                cssText.Append('{').Append(rule.Declaration.Property).Append(':')
                    .Append(rule.Declaration.Value).Append(";}");
            }

            if (media)
            {
                cssText.Append('}');
            }
        }

        cssText.Append(keyframesCss);

        ImmutableSortedDictionary<string, ImmutableArray<string>> immutableClasses = styleClasses
            .ToImmutableSortedDictionary(
                pair => pair.Key,
                pair => pair.Value.ToImmutableArray(),
                StringComparer.Ordinal);
        return new CssEmission(cssText.ToString(), immutableClasses);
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
        if (condition.IsBase)
        {
            return 0;
        }

        int stateIndex = condition.State is null ? 0 : (int)condition.State + 1;
        if (condition.Platform is { } platform)
        {
            // [platform] .class is (0,2,0): before the state rules it ties with, so that a state wins over a platform's
            // base; a platform's state rule (0,3,0) wins over both wherever it is.
            int platformIndex = MossPlatforms.Names.ToList().IndexOf(platform);
            return condition.State is null ? 5 : 1000 + (platformIndex * 10) + stateIndex;
        }

        int breakpointIndex = condition.Breakpoint is null ? -1 : sheet.BreakpointIndex(condition.Breakpoint);
        return condition.Breakpoint is null ? 10 + stateIndex : 100 + (breakpointIndex * 10) + stateIndex;
    }

    private static string Hash(string value)
    {
        byte[] bytes = SHA256.HashData(Encoding.UTF8.GetBytes(value));
        return Convert.ToHexString(bytes.AsSpan(0, 6)).ToLowerInvariant();
    }

    private sealed record AtomicRule(StyleCondition Condition, int PropertyOrder, CssDeclaration Declaration,
        string ClassName);
}
