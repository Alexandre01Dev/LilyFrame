using System.Collections.Immutable;
using System.Security.Cryptography;
using System.Text;
using LilyFrame.Style.Moss.Semantics;
using LilyFrame.Style.Properties;

namespace LilyFrame.Style.Moss;

/// <summary>CSS plus the atomic classes to attach for each named .moss style.</summary>
public sealed record CssEmission(string Css, ImmutableSortedDictionary<string, ImmutableArray<string>> ClassesByStyle)
{
    /// <summary>Gets the CSS class tokens for a style name; unknown names return an empty array.</summary>
    public ImmutableArray<string> ClassesFor(string styleName) =>
        ClassesByStyle.TryGetValue(styleName, out ImmutableArray<string> classes)
            ? classes
            : ImmutableArray<string>.Empty;
}

/// <summary>Emits stable, content-addressed CSS atoms from a resolved style sheet.</summary>
public static class AtomicCssEmitter
{
    /// <summary>Emits deterministic CSS. Identical declarations under the same condition share a class.</summary>
    public static CssEmission Emit(ResolvedStyleSheet sheet)
    {
        ArgumentNullException.ThrowIfNull(sheet);
        Dictionary<string, AtomicRule> rules = new(StringComparer.Ordinal);
        Dictionary<string, List<string>> styleClasses = new(StringComparer.Ordinal);
        CssEmitContext context = new CssEmitContext(name => "lf-kf-" + name);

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

        foreach (ResolvedKeyframes keyframes in sheet.Keyframes.OrderBy(item => item.Name, StringComparer.Ordinal))
        {
            cssText.Append("@keyframes ").Append(context.KeyframesName(keyframes.Name)).Append('{');
            foreach (ResolvedKeyframe frame in keyframes.Frames.OrderBy(item => item.Offsets.IsEmpty
                         ? double.PositiveInfinity : item.Offsets[0]))
            {
                cssText.Append(frame.SelectorCss).Append('{');
                foreach (ResolvedDeclaration declaration in frame.Declarations.OrderBy(item => item.Property.Order))
                {
                    foreach (CssDeclaration output in declaration.Property.EmitCss(declaration.Value, context))
                    {
                        cssText.Append(output.Property).Append(':').Append(output.Value).Append(';');
                    }
                }

                cssText.Append('}');
            }

            cssText.Append('}');
        }

        ImmutableSortedDictionary<string, ImmutableArray<string>> immutableClasses = styleClasses
            .ToImmutableSortedDictionary(
                pair => pair.Key,
                pair => pair.Value.ToImmutableArray(),
                StringComparer.Ordinal);
        return new CssEmission(cssText.ToString(), immutableClasses);
    }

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
