using System.Collections.Immutable;
using System.Security.Cryptography;
using System.Text;
using LillyFrame.Model.Diagnostics;
using LillyFrame.Style.Moss.Semantics;
using LillyFrame.Style.Properties;

namespace LillyFrame.Style.Moss;

/// <summary>CSS plus the atomic classes to attach for each named .moss style.</summary>
public sealed record CssEmission(string Css, ImmutableSortedDictionary<string, ImmutableArray<string>> ClassesByStyle)
{
    /// <summary>Emission checks only; callers must also check the source compilation's diagnostics.</summary>
    public ImmutableArray<LfDiagnostic> Diagnostics { get; init; } = ImmutableArray<LfDiagnostic>.Empty;

    /// <summary>Whether emission checks passed. Failures contain no CSS or style mappings.</summary>
    public bool IsSuccess => Diagnostics.All(diagnostic => !diagnostic.IsError);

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
    /// Emits deterministic CSS. Identical declarations under the same condition share a class. Token CSS-name
    /// collisions and unaudited/overlapping keyframe mappings return diagnostics and empty output. This does not
    /// replace compilation checks or provide ordered composition of legacy style classes.
    /// </summary>
    public static CssEmission Emit(ResolvedStyleSheet sheet)
    {
        ArgumentNullException.ThrowIfNull(sheet);
        Dictionary<string, AtomicRule> rules = new(StringComparer.Ordinal);
        Dictionary<string, List<string>> styleClasses = new(StringComparer.Ordinal);
        CssEmitContext context = new CssEmitContext(name => "lf-kf-" + name);
        DiagnosticBag diagnostics = new DiagnosticBag(sheet.Source);
        TokenCssNames.Validate(sheet.Tokens.Select(token => (token.Name, token.Span)), diagnostics);
        string keyframesCss = EmitKeyframes(sheet, context, diagnostics);
        if (diagnostics.HasErrors)
        {
            return new CssEmission("", ImmutableSortedDictionary.Create<string, ImmutableArray<string>>(
                StringComparer.Ordinal)) { Diagnostics = diagnostics.Items.ToImmutableArray() };
        }

        foreach (ResolvedStyle style in sheet.Styles.OrderBy(item => item.Name, StringComparer.Ordinal))
        {
            List<string> classes = new List<string>();
            HashSet<string> uniqueClasses = new HashSet<string>(StringComparer.Ordinal);
            foreach (ResolvedBlock block in style.Blocks)
            {
                foreach (ResolvedDeclaration declaration in block.Declarations.OrderBy(item => item.Property.Order))
                {
                    foreach (CssDeclaration css in declaration.Property.EmitCss(declaration.Value, context))
                    {
                        string identity = block.Condition.Key + "\0" + css.Property + "\0" + css.Value;
                        string className = "lf-" + Hash(identity);
                        if (!rules.ContainsKey(identity))
                        {
                            rules.Add(identity, new AtomicRule(block.Condition, declaration.Property.Order, css,
                                className));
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

        StringBuilder cssText = new StringBuilder();
        if (!sheet.Tokens.IsDefaultOrEmpty)
        {
            cssText.Append(":root{");
            foreach (ResolvedToken token in sheet.Tokens.OrderBy(item => item.Name, StringComparer.Ordinal))
            {
                cssText.Append(token.CustomPropertyName).Append(':').Append(token.Text).Append(';');
            }

            cssText.Append('}');
        }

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

    private static string EmitKeyframes(ResolvedStyleSheet sheet, CssEmitContext context, DiagnosticBag diagnostics)
    {
        StringBuilder text = new StringBuilder();
        foreach (ResolvedKeyframes keyframes in sheet.Keyframes.OrderBy(item => item.Name, StringComparer.Ordinal))
        {
            text.Append("@keyframes ").Append(context.KeyframesName(keyframes.Name)).Append('{');
            foreach (ResolvedKeyframe frame in keyframes.Frames.OrderBy(item => item.Offsets.IsEmpty
                         ? double.PositiveInfinity : item.Offsets[0]))
            {
                text.Append(frame.SelectorCss).Append('{');
                // Check each frame independently: different offsets may legitimately write different values.
                ImmutableArray<CssDeclaration> declarations = CssWriteSetValidator.Emit(frame.Declarations,
                    context, diagnostics, $"@keyframes {keyframes.Name} / {frame.SelectorCss}");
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

    private static int ConditionOrder(StyleCondition condition, ResolvedStyleSheet sheet)
    {
        if (condition.IsBase)
        {
            return 0;
        }

        int breakpointIndex = condition.Breakpoint is null ? -1 : sheet.BreakpointIndex(condition.Breakpoint);
        int stateIndex = condition.State is null ? 0 : (int)condition.State + 1;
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
