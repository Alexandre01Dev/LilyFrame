using System.Collections.Immutable;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Style.Moss.Syntax;
using LilyFrame.Style.Properties;
using LilyFrame.Style.Values;

namespace LilyFrame.Style.Moss.Semantics;

/// <summary>Resolves tokens, inheritance, conditions and property grammars without browser cascade rules.
/// </summary>
public static class MossResolver
{
    /// <summary>Resolves a parsed file. User mistakes are added to <paramref name="diagnostics"/>.</summary>
    public static ResolvedStyleSheet Resolve(MossFile file, DiagnosticBag diagnostics)
    {
        ArgumentNullException.ThrowIfNull(file);
        ArgumentNullException.ThrowIfNull(diagnostics);

        Dictionary<string, ValueExpander.TokenEntry> tokenEntries = CollectTokens(file, diagnostics);
        TokenCssNames.Validate(tokenEntries.Select(pair => (pair.Key, pair.Value.Declaration.NameSpan)), diagnostics);
        Dictionary<string, KeyframesNode> keyframeNodes = CollectKeyframes(file, diagnostics);
        HashSet<string> keyframeNames = keyframeNodes.Keys.ToHashSet(StringComparer.Ordinal);
        ValueExpander expander = new ValueExpander(diagnostics, tokenEntries, keyframeNames);
        ImmutableArray<ResolvedToken>.Builder tokens = ImmutableArray.CreateBuilder<ResolvedToken>();
        foreach ((string name, ValueExpander.TokenEntry entry) in tokenEntries.OrderBy(pair => pair.Key,
                     StringComparer.Ordinal))
        {
            if (expander.ResolveToken(name) is { } value)
            {
                tokens.Add(new ResolvedToken(name, value, entry.Declaration.Span));
            }
        }

        ImmutableArray<Breakpoint> breakpoints = ResolveBreakpoints(file, expander, diagnostics);
        Dictionary<string, StyleNode> styleNodes = CollectStyles(file, diagnostics);
        ImmutableArray<ResolvedKeyframes> keyframes = ResolveKeyframes(keyframeNodes, expander, diagnostics);

        Dictionary<string, ResolvedStyle?> resolvedCache = new Dictionary<string, ResolvedStyle?>(
            StringComparer.Ordinal);
        HashSet<string> resolving = new HashSet<string>(StringComparer.Ordinal);
        foreach (string name in styleNodes.Keys.Order(StringComparer.Ordinal))
        {
            ResolveStyle(name);
        }

        ImmutableArray<ResolvedStyle> styles = resolvedCache.Values.Where(style => style is not null)
            .Select(style => style!).OrderBy(style => style.Name, StringComparer.Ordinal).ToImmutableArray();
        return new ResolvedStyleSheet(file.Source, tokens.ToImmutable(), breakpoints, styles, keyframes);

        ResolvedStyle? ResolveStyle(string name)
        {
            if (resolvedCache.TryGetValue(name, out ResolvedStyle? cached))
            {
                return cached;
            }

            StyleNode node = styleNodes[name];
            if (!resolving.Add(name))
            {
                diagnostics.Report(MossDiagnostics.ExtendsCycle, node.NameSpan,
                    $"style `{name}` participates in an extends cycle", "remove one `extends` clause from the cycle");
                resolvedCache[name] = null;
                return null;
            }

            Dictionary<StyleCondition, Dictionary<string, ResolvedDeclaration>> blocks = new();
            if (node.Extends is { } parentName)
            {
                if (!styleNodes.ContainsKey(parentName))
                {
                    TextSpan span = node.ExtendsSpan ?? node.NameSpan;
                    string? suggestion = Suggestions.Best(parentName, styleNodes.Keys);
                    diagnostics.Report(MossDiagnostics.UnknownExtends, span,
                        $"style `{parentName}` does not exist", suggestion is null
                            ? "declare the parent style or remove `extends`"
                            : $"did you mean `{suggestion}`?",
                        suggestion is null ? Array.Empty<LfFix>() : new[]
                        {
                            diagnostics.Replace(span, suggestion, $"extend `{suggestion}`", false),
                        });
                }
                else if (ResolveStyle(parentName) is { } parent)
                {
                    foreach (ResolvedBlock parentBlock in parent.Blocks)
                    {
                        blocks[parentBlock.Condition] = parentBlock.Declarations.ToDictionary(
                            declaration => declaration.Property.Name, StringComparer.Ordinal);
                    }
                }
            }

            AddBlock(node.Body, StyleCondition.Base, node.Name, blocks, expander, keyframeNames, diagnostics);
            foreach (MemberNode member in node.Body.Members)
            {
                if (member is StateBlockNode state)
                {
                    AddBlock(state.Body, new StyleCondition(null, StyleStates.Parse(state.State)), node.Name,
                        blocks, expander, keyframeNames, diagnostics);
                }
                else if (member is BreakpointBlockNode platform && MossPlatforms.IsPlatform(platform.Breakpoint))
                {
                    // A platform's block: its declarations, and its states, apply on that platform only.
                    AddBlock(platform.Body, new StyleCondition(null, null, platform.Breakpoint), node.Name,
                        blocks, expander, keyframeNames, diagnostics);
                    foreach (MemberNode nested in platform.Body.Members)
                    {
                        if (nested is StateBlockNode nestedState)
                        {
                            AddBlock(nestedState.Body,
                                new StyleCondition(null, StyleStates.Parse(nestedState.State), platform.Breakpoint),
                                node.Name, blocks, expander, keyframeNames, diagnostics);
                        }
                    }
                }
                else if (member is BreakpointBlockNode breakpoint)
                {
                    if (!breakpoints.Any(candidate => candidate.Name == breakpoint.Breakpoint))
                    {
                        string? suggestion = Suggestions.Best(breakpoint.Breakpoint,
                            breakpoints.Select(candidate => candidate.Name));
                        diagnostics.Report(MossDiagnostics.UnknownBreakpoint, breakpoint.NameSpan,
                            $"unknown breakpoint `@{breakpoint.Breakpoint}`", suggestion is null
                                ? "declare it in `breakpoints { }`"
                                : $"did you mean `@{suggestion}`?",
                            suggestion is null ? Array.Empty<LfFix>() : new[]
                            {
                                diagnostics.Replace(breakpoint.NameSpan, "@" + suggestion,
                                    $"use `@{suggestion}`", false),
                            });
                        continue;
                    }

                    AddBlock(breakpoint.Body, new StyleCondition(breakpoint.Breakpoint, null), node.Name,
                        blocks, expander, keyframeNames, diagnostics);
                    foreach (MemberNode nested in breakpoint.Body.Members)
                    {
                        if (nested is StateBlockNode nestedState)
                        {
                            AddBlock(nestedState.Body,
                                new StyleCondition(breakpoint.Breakpoint, StyleStates.Parse(nestedState.State)),
                                node.Name, blocks, expander, keyframeNames, diagnostics);
                        }
                    }
                }
            }

            resolving.Remove(name);
            ResolvedStyle result = new ResolvedStyle(node.Name, node.Extends, node.Span,
                OrderBlocks(blocks, breakpoints));
            resolvedCache[name] = result;
            return result;
        }
    }

    private static Dictionary<string, ValueExpander.TokenEntry> CollectTokens(MossFile file,
        DiagnosticBag diagnostics)
    {
        Dictionary<string, ValueExpander.TokenEntry> entries = new(StringComparer.Ordinal);
        foreach (TokensNode tokens in file.Items.OfType<TokensNode>())
        {
            foreach (DeclarationNode declaration in tokens.Body.Declarations)
            {
                if (!entries.TryAdd(declaration.Name, new ValueExpander.TokenEntry(declaration)))
                {
                    diagnostics.Report(MossDiagnostics.DuplicateToken, declaration.NameSpan,
                        $"token `{declaration.Name}` is declared more than once",
                        "keep one declaration for each token name");
                }
            }
        }

        return entries;
    }

    private static ImmutableArray<Breakpoint> ResolveBreakpoints(MossFile file, ValueExpander expander,
        DiagnosticBag diagnostics)
    {
        BreakpointsNode[] declarations = file.Items.OfType<BreakpointsNode>().ToArray();
        if (declarations.Length == 0)
        {
            return Breakpoint.Defaults;
        }

        List<Breakpoint> breakpoints = new List<Breakpoint>();
        HashSet<string> names = new(StringComparer.Ordinal);
        double previous = -1;
        foreach (DeclarationNode declaration in declarations.SelectMany(item => item.Body.Declarations))
        {
            if (!names.Add(declaration.Name))
            {
                diagnostics.Report(MossDiagnostics.InvalidBreakpoints, declaration.NameSpan,
                    $"breakpoint `{declaration.Name}` is declared more than once", "use unique breakpoint names");
                continue;
            }

            if (MossPlatforms.IsPlatform(declaration.Name))
            {
                diagnostics.Report(MossDiagnostics.InvalidBreakpoints, declaration.NameSpan,
                    $"`{declaration.Name}` names a platform, not a breakpoint",
                    "give the breakpoint another name; `@" + declaration.Name + " { }` in a style is that platform's block");
                continue;
            }

            AtomList? atoms = declaration.Value is null ? null : expander.Expand(declaration.Value);
            if (atoms is null || !atoms.IsSingle || atoms.Items[0][0] is not NumberAtom number
                || number.Unit is not ("px" or "") || number.Value < 0 || number.Unit.Length == 0 && number.Value != 0
                || number.Value <= previous)
            {
                diagnostics.Report(MossDiagnostics.InvalidBreakpoints, declaration.Span,
                    $"breakpoint `{declaration.Name}` must have a strictly increasing non-negative px width",
                    "write widths in ascending order, for example `compact: 0px`, `medium: 768px`");
                continue;
            }

            previous = number.Value;
            breakpoints.Add(new Breakpoint(declaration.Name, number.Value, null, declaration.Span));
        }

        if (breakpoints.Count == 0)
        {
            return Breakpoint.Defaults;
        }

        return Breakpoint.Close(breakpoints.ToImmutableArray());
    }

    private static Dictionary<string, StyleNode> CollectStyles(MossFile file, DiagnosticBag diagnostics)
    {
        Dictionary<string, StyleNode> styles = new(StringComparer.Ordinal);
        foreach (StyleNode style in file.Items.OfType<StyleNode>())
        {
            if (!styles.TryAdd(style.Name, style))
            {
                diagnostics.Report(MossDiagnostics.DuplicateStyle, style.NameSpan,
                    $"style `{style.Name}` is declared more than once", "keep one declaration for each style name");
            }
        }

        return styles;
    }

    private static Dictionary<string, KeyframesNode> CollectKeyframes(MossFile file, DiagnosticBag diagnostics)
    {
        Dictionary<string, KeyframesNode> keyframes = new(StringComparer.Ordinal);
        foreach (KeyframesNode keyframe in file.Items.OfType<KeyframesNode>())
        {
            if (!keyframes.TryAdd(keyframe.Name, keyframe))
            {
                diagnostics.Report(MossDiagnostics.InvalidKeyframes, keyframe.NameSpan,
                    $"keyframes `{keyframe.Name}` is declared more than once", "use a unique keyframes name");
            }
        }

        return keyframes;
    }

    private static ImmutableArray<ResolvedKeyframes> ResolveKeyframes(Dictionary<string, KeyframesNode> nodes,
        ValueExpander expander, DiagnosticBag diagnostics)
    {
        ImmutableArray<ResolvedKeyframes>.Builder result = ImmutableArray.CreateBuilder<ResolvedKeyframes>();
        foreach (KeyframesNode node in nodes.Values.OrderBy(node => node.Name, StringComparer.Ordinal))
        {
            ImmutableArray<ResolvedKeyframe>.Builder frames = ImmutableArray.CreateBuilder<ResolvedKeyframe>();
            foreach (KeyframeNode frame in node.Frames)
            {
                ImmutableArray<double>.Builder offsets = ImmutableArray.CreateBuilder<double>();
                bool valid = true;
                foreach (ValueNode selector in frame.Selectors)
                {
                    if (selector is IdentifierNode identifier && identifier.Name is "from" or "to")
                    {
                        offsets.Add(identifier.Name == "from" ? 0 : 100);
                    }
                    else if (selector is NumberNode number && number.Unit == "%" && number.Value is >= 0 and <= 100)
                    {
                        offsets.Add(number.Value);
                    }
                    else
                    {
                        diagnostics.Report(MossDiagnostics.InvalidKeyframes, selector.Span,
                            "invalid keyframe selector", "use `from`, `to` or a percentage from 0% to 100%");
                        valid = false;
                    }
                }

                ImmutableArray<ResolvedDeclaration> properties = ResolveDeclarations(
                    frame.Body,
                    "@keyframes " + node.Name,
                    expander,
                    diagnostics,
                    inKeyframes: true);
                if (valid && offsets.Count > 0)
                {
                    frames.Add(new ResolvedKeyframe(
                        offsets.Distinct().Order().ToImmutableArray(), properties, frame.Span));
                }
            }

            if (frames.Count == 0)
            {
                diagnostics.Report(MossDiagnostics.InvalidKeyframes, node.Span,
                    $"keyframes `{node.Name}` has no valid frames", "add at least one valid frame selector");
            }

            result.Add(new ResolvedKeyframes(node.Name, frames.ToImmutable(), node.Span));
        }

        return result.ToImmutable();
    }

    private static void AddBlock(BlockNode block, StyleCondition condition, string styleName,
        Dictionary<StyleCondition, Dictionary<string, ResolvedDeclaration>> blocks, ValueExpander expander,
        HashSet<string> keyframeNames, DiagnosticBag diagnostics)
    {
        if (!blocks.TryGetValue(condition, out Dictionary<string, ResolvedDeclaration>? declarations))
        {
            declarations = new Dictionary<string, ResolvedDeclaration>(StringComparer.Ordinal);
            blocks.Add(condition, declarations);
        }

        HashSet<string> declaredInThisBlock = new(StringComparer.Ordinal);
        foreach (DeclarationNode declaration in block.Declarations)
        {
            PropertyDefinition? property = PropertyRegistry.Find(declaration.Name)
                ?? PropertyRegistry.FindByMossName(declaration.Name);
            if (property is null)
            {
                IEnumerable<string> names = PropertyRegistry.All.SelectMany(candidate =>
                    new[] { candidate.Name, candidate.MossName }).Distinct(StringComparer.Ordinal);
                string? suggestion = Suggestions.Best(declaration.Name, names);
                diagnostics.Report(MossDiagnostics.UnknownProperty, declaration.NameSpan,
                    $"unknown style property `{declaration.Name}`", suggestion is null
                        ? "use a property from the LilyFrame style registry"
                        : $"did you mean `{suggestion}`?",
                    suggestion is null ? Array.Empty<LfFix>() : new[]
                    {
                        diagnostics.Replace(declaration.NameSpan, suggestion, $"use `{suggestion}`", false),
                    });
                continue;
            }

            if (!declaredInThisBlock.Add(property.Name))
            {
                diagnostics.Report(MossDiagnostics.DuplicateProperty, declaration.NameSpan,
                    $"`{property.MossName}` is set more than once in {condition}",
                    "remove the duplicate declaration; use a child style or a condition block to override it");
                continue;
            }

            if (declaration.Value is null)
            {
                continue;
            }

            AtomList? atoms = expander.Expand(declaration.Value);
            if (atoms is null)
            {
                continue;
            }

            StyleValue? value = StyleValueParser.Parse(property, atoms, diagnostics);
            if (value is null)
            {
                continue;
            }

            if (value is AnimationValue animation && !keyframeNames.Contains(animation.Keyframes))
            {
                string? suggestion = Suggestions.Best(animation.Keyframes, keyframeNames);
                diagnostics.Report(MossDiagnostics.UnknownKeyframes, atoms.Span,
                    $"keyframes `{animation.Keyframes}` does not exist", suggestion is null
                        ? "declare `@keyframes " + animation.Keyframes + " { … }`"
                        : $"did you mean `{suggestion}`?",
                    suggestion is null ? Array.Empty<LfFix>() : new[]
                    {
                        diagnostics.Replace(atoms.Span, suggestion, $"use `{suggestion}`", false),
                    });
                continue;
            }

            if (property.Tier == PropertyTier.Tier2)
            {
                diagnostics.Report(MossDiagnostics.Tier2Property, declaration.NameSpan,
                    $"`{property.MossName}` is web-only in LilyFrame 0.1",
                    "the native renderer does not guarantee this property's behaviour yet");
            }

            declarations[property.Name] = new ResolvedDeclaration(property, value, declaration.Span, styleName);
        }
    }

    private static ImmutableArray<ResolvedDeclaration> ResolveDeclarations(BlockNode block, string context,
        ValueExpander expander, DiagnosticBag diagnostics, bool inKeyframes)
    {
        Dictionary<string, ResolvedDeclaration> declarations = new(StringComparer.Ordinal);
        foreach (DeclarationNode declaration in block.Declarations)
        {
            PropertyDefinition? property = PropertyRegistry.Find(declaration.Name)
                ?? PropertyRegistry.FindByMossName(declaration.Name);
            if (property is null)
            {
                string? suggestion = Suggestions.Best(declaration.Name,
                    PropertyRegistry.All.SelectMany(candidate => new[] { candidate.Name, candidate.MossName }));
                diagnostics.Report(MossDiagnostics.UnknownProperty, declaration.NameSpan,
                    $"unknown style property `{declaration.Name}`", suggestion is null
                        ? "use a property from the LilyFrame style registry"
                        : $"did you mean `{suggestion}`?",
                    suggestion is null ? Array.Empty<LfFix>() : new[]
                    {
                        diagnostics.Replace(declaration.NameSpan, suggestion, $"use `{suggestion}`", false),
                    });
                continue;
            }

            if (declarations.ContainsKey(property.Name))
            {
                diagnostics.Report(MossDiagnostics.DuplicateProperty, declaration.NameSpan,
                    $"`{property.MossName}` is set more than once in {context}",
                    "remove the duplicate declaration");
                continue;
            }

            if (declaration.Value is null)
            {
                continue;
            }

            AtomList? atoms = expander.Expand(declaration.Value);
            if (atoms is null)
            {
                continue;
            }

            StyleValue? value = StyleValueParser.Parse(property, atoms, diagnostics, inKeyframes);
            if (value is not null)
            {
                declarations.Add(property.Name, new ResolvedDeclaration(property, value, declaration.Span, context));
            }
        }

        return declarations.Values.OrderBy(declaration => declaration.Property.Order).ToImmutableArray();
    }

    private static ImmutableArray<ResolvedBlock> OrderBlocks(
        Dictionary<StyleCondition, Dictionary<string, ResolvedDeclaration>> blocks,
        ImmutableArray<Breakpoint> breakpoints)
    {
        IEnumerable<StyleCondition> conditions = new[] { StyleCondition.Base }
            .Concat(StyleStates.InOrder.Select(state => new StyleCondition(null, state)))
            .Concat(breakpoints.SelectMany(breakpoint => new[]
            {
                new StyleCondition(breakpoint.Name, null),
            }.Concat(StyleStates.InOrder.Select(state => new StyleCondition(breakpoint.Name, state)))))
            // Then each platform's block and its states.
            .Concat(MossPlatforms.Names.SelectMany(platform => new[] { new StyleCondition(null, null, platform) }
                .Concat(StyleStates.InOrder.Select(state => new StyleCondition(null, state, platform)))));
        return conditions.Where(blocks.ContainsKey).Select(condition => new ResolvedBlock(condition,
            blocks[condition].Values.OrderBy(declaration => declaration.Property.Order).ToImmutableArray()))
            .ToImmutableArray();
    }
}
