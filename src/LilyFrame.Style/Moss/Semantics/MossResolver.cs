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

            List<ResolvedVariant> variants = new List<ResolvedVariant>();
            List<ResolvedCombination> combinations = new List<ResolvedCombination>();
            if (node.Extends is { } inheritedFrom && styleNodes.ContainsKey(inheritedFrom)
                && resolvedCache.GetValueOrDefault(inheritedFrom) is { } resolvedParent)
            {
                // The child inherits its parent's variants and combinations, before its own.
                variants.AddRange(resolvedParent.Variants);
                combinations.AddRange(resolvedParent.Combinations);
            }

            BodyContext bodyContext = new BodyContext(node.Name, breakpoints, expander, keyframeNames, diagnostics);
            CollectBody(node.Body, blocks, bodyContext);
            ResolveVariants(node, variants, bodyContext);
            ResolveCombinations(node, variants, combinations, bodyContext);

            resolving.Remove(name);
            ResolvedStyle result = new ResolvedStyle(node.Name, node.Extends, node.Span,
                OrderBlocks(blocks, breakpoints))
            {
                Variants = variants.ToImmutableArray(),
                Combinations = combinations.ToImmutableArray(),
            };
            resolvedCache[name] = result;
            return result;
        }
    }

    /// <summary>What resolving the body of a style, a variant, an option or a <c>when</c> needs.</summary>
    private sealed record BodyContext(string StyleName, ImmutableArray<Breakpoint> Breakpoints,
        ValueExpander Expander, HashSet<string> KeyframeNames, DiagnosticBag Diagnostics);

    /// <summary>
    /// Adds a body's declarations to <paramref name="blocks"/>, by condition: its own, its states', its platforms' and
    /// its breakpoints' (each with their states). The same for a style and for what a variant, an option or a
    /// <c>when</c> adds.
    /// </summary>
    private static void CollectBody(BlockNode body,
        Dictionary<StyleCondition, Dictionary<string, ResolvedDeclaration>> blocks, BodyContext context)
    {
        ImmutableArray<Breakpoint> breakpoints = context.Breakpoints;
        ValueExpander expander = context.Expander;
        HashSet<string> keyframeNames = context.KeyframeNames;
        DiagnosticBag diagnostics = context.Diagnostics;
        AddBlock(body, StyleCondition.Base, context.StyleName, blocks, expander, keyframeNames, diagnostics);
        foreach (MemberNode member in body.Members)
        {
            if (member is StateBlockNode state)
            {
                AddBlock(state.Body, new StyleCondition(null, StyleStates.Parse(state.State)), context.StyleName,
                    blocks, expander, keyframeNames, diagnostics);
            }
            else if (member is BreakpointBlockNode platform && MossPlatforms.IsPlatform(platform.Breakpoint))
            {
                // A platform's block: its declarations, and its states, apply on that platform only.
                if (MossPlatforms.WebAttributeIsUnset(platform.Breakpoint))
                {
                    diagnostics.Report(MossDiagnostics.PlatformWithoutWebAttribute, platform.NameSpan,
                        $"`@{platform.Breakpoint}` applies natively only: no host sets its attribute on the web",
                        "use `@windows` for a rule that every Windows host applies; the rule emitted for "
                        + $"`@{platform.Breakpoint}` waits for `{MossPlatforms.VERSION_ATTRIBUTE}` on the root "
                        + "element");
                }

                AddBlock(platform.Body, new StyleCondition(null, null, platform.Breakpoint), context.StyleName,
                    blocks, expander, keyframeNames, diagnostics);
                foreach (MemberNode nested in platform.Body.Members)
                {
                    if (nested is StateBlockNode nestedState)
                    {
                        AddBlock(nestedState.Body,
                            new StyleCondition(null, StyleStates.Parse(nestedState.State), platform.Breakpoint),
                            context.StyleName, blocks, expander, keyframeNames, diagnostics);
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

                AddBlock(breakpoint.Body, new StyleCondition(breakpoint.Breakpoint, null), context.StyleName,
                    blocks, expander, keyframeNames, diagnostics);
                foreach (MemberNode nested in breakpoint.Body.Members)
                {
                    if (nested is StateBlockNode nestedState)
                    {
                        AddBlock(nestedState.Body,
                            new StyleCondition(breakpoint.Breakpoint, StyleStates.Parse(nestedState.State)),
                            context.StyleName, blocks, expander, keyframeNames, diagnostics);
                    }
                }
            }
        }
    }

    private static ImmutableArray<ResolvedBlock> ResolveBody(BlockNode body, BodyContext context)
    {
        Dictionary<StyleCondition, Dictionary<string, ResolvedDeclaration>> blocks = new();
        CollectBody(body, blocks, context);
        // A part adds only what it declares: a condition without a declaration is not one of its blocks.
        return OrderBlocks(blocks, context.Breakpoints).Where(block => !block.Declarations.IsEmpty)
            .ToImmutableArray();
    }

    private static bool IsValidVariantName(string name, TextSpan span, string what, bool isVariant,
        DiagnosticBag diagnostics)
    {
        string? reason = name.Contains('.', StringComparison.Ordinal)
            ? "contains a dot, which separates a variant from its option in `when`"
            : MossParser.VARIANT_KEYWORDS.Contains(name)
                ? "is a word of the variant syntax"
                : isVariant && (PropertyRegistry.Find(name) ?? PropertyRegistry.FindByMossName(name)) is not null
                    ? "is the name of a style property"
                    : null;
        if (reason is null)
        {
            return true;
        }

        diagnostics.Report(MossDiagnostics.InvalidVariantName, span, $"{what} name `{name}` {reason}",
            "choose a plain name that is not a property and not `variant`, `when`, `and` or `default`");
        return false;
    }

    private static void ResolveVariants(StyleNode node, List<ResolvedVariant> variants, BodyContext context)
    {
        DiagnosticBag diagnostics = context.Diagnostics;
        foreach (VariantNode variant in node.Body.Members.OfType<VariantNode>())
        {
            bool valid = IsValidVariantName(variant.Name, variant.NameSpan, "variant", true, diagnostics);
            if (valid && variants.FirstOrDefault(candidate => candidate.Name == variant.Name) is { } existing)
            {
                diagnostics.Report(MossDiagnostics.DuplicateVariant, variant.NameSpan,
                    existing.DeclaredIn == node.Name
                        ? $"variant `{variant.Name}` is declared more than once in style `{node.Name}`"
                        : $"variant `{variant.Name}` is already declared by `{existing.DeclaredIn}`, which "
                            + $"`{node.Name}` extends",
                    "keep one declaration; to change what an inherited variant does, give this style a variant "
                    + "of another name or a `when` on the inherited one");
                valid = false;
            }

            if (!variant.IsChoice)
            {
                ImmutableArray<ResolvedBlock> blocks = ResolveBody(variant.Body, context);
                if (valid)
                {
                    variants.Add(new ResolvedVariant(variant.Name, false, blocks,
                        ImmutableArray<ResolvedVariantOption>.Empty, null, variant.Span, node.Name));
                }

                continue;
            }

            List<VariantOptionSyntax> options = new List<VariantOptionSyntax>();
            string? defaultOption = null;
            foreach (VariantOptionSyntax option in variant.Options)
            {
                if (!IsValidVariantName(option.Name, option.Span, "option", false, diagnostics))
                {
                    valid = false;
                    continue;
                }

                if (options.Any(seen => seen.Name == option.Name))
                {
                    diagnostics.Report(MossDiagnostics.DuplicateVariantOption, option.Span,
                        $"option `{option.Name}` is listed more than once in variant `{variant.Name}`",
                        "list each option once");
                    continue;
                }

                options.Add(option);
                if (!option.IsDefault)
                {
                    continue;
                }

                if (defaultOption is not null)
                {
                    diagnostics.Report(MossDiagnostics.InvalidVariantDefault, option.Span,
                        $"variant `{variant.Name}` marks both `{defaultOption}` and `{option.Name}` as default",
                        "keep `default` before one option only");
                    continue;
                }

                defaultOption = option.Name;
            }

            Dictionary<string, ImmutableArray<ResolvedBlock>> optionBlocks = new(StringComparer.Ordinal);
            foreach (VariantOptionBlockNode block in variant.Body.Members.OfType<VariantOptionBlockNode>())
            {
                ImmutableArray<ResolvedBlock> blocks = ResolveBody(block.Body, context);
                if (!options.Any(option => option.Name == block.Option))
                {
                    string? suggestion = Suggestions.Best(block.Option, options.Select(option => option.Name));
                    diagnostics.Report(MossDiagnostics.UnknownVariantOption, block.NameSpan,
                        $"variant `{variant.Name}` has no option `{block.Option}`", suggestion is null
                            ? $"list `{block.Option}` in the header: `variant {variant.Name}: … | {block.Option}`"
                            : $"did you mean `{suggestion}`?",
                        suggestion is null ? Array.Empty<LfFix>() : new[]
                        {
                            diagnostics.Replace(block.NameSpan, suggestion, $"use `{suggestion}`", false),
                        });
                    continue;
                }

                if (!optionBlocks.TryAdd(block.Option, blocks))
                {
                    diagnostics.Report(MossDiagnostics.DuplicateVariantOption, block.NameSpan,
                        $"option `{block.Option}` of variant `{variant.Name}` has more than one block",
                        "merge the blocks into one");
                }
            }

            if (valid && options.Count > 0)
            {
                variants.Add(new ResolvedVariant(variant.Name, true, ImmutableArray<ResolvedBlock>.Empty,
                    options.Select(option => new ResolvedVariantOption(option.Name,
                        optionBlocks.GetValueOrDefault(option.Name, ImmutableArray<ResolvedBlock>.Empty),
                        option.Span)).ToImmutableArray(),
                    defaultOption ?? options[0].Name, variant.Span, node.Name));
            }
        }
    }

    private static void ResolveCombinations(StyleNode node, List<ResolvedVariant> variants,
        List<ResolvedCombination> combinations, BodyContext context)
    {
        DiagnosticBag diagnostics = context.Diagnostics;
        foreach (WhenNode whenNode in node.Body.Members.OfType<WhenNode>())
        {
            ImmutableArray<ResolvedBlock> blocks = ResolveBody(whenNode.Body, context);
            List<ResolvedVariantTerm> terms = new List<ResolvedVariantTerm>();
            bool valid = true;
            foreach (WhenTermSyntax term in whenNode.Terms)
            {
                ResolvedVariant? variant = variants.FirstOrDefault(candidate => candidate.Name == term.Variant);
                if (variant is null)
                {
                    string? suggestion = Suggestions.Best(term.Variant, variants.Select(candidate => candidate.Name));
                    diagnostics.Report(MossDiagnostics.UnknownVariant, term.Span,
                        $"style `{node.Name}` has no variant `{term.Variant}`", suggestion is null
                            ? $"declare `variant {term.Variant} {{ … }}` in this style or in the one it extends"
                            : $"did you mean `{suggestion}`?");
                    valid = false;
                    continue;
                }

                if (terms.Any(seen => seen.Variant == term.Variant))
                {
                    diagnostics.Report(MossDiagnostics.InvalidWhenTerm, term.Span, variant.IsChoice
                            ? $"`when` names choice `{term.Variant}` twice; two of its options are never active "
                                + "together"
                            : $"`when` names variant `{term.Variant}` twice",
                        "name each variant once; write one `when` block per option");
                    valid = false;
                    continue;
                }

                if (!variant.IsChoice && term.Option is not null)
                {
                    diagnostics.Report(MossDiagnostics.InvalidWhenTerm, term.Span,
                        $"`{term.Variant}` is a yes/no variant and has no option `{term.Option}`",
                        $"write `{term.Variant}` alone");
                    valid = false;
                    continue;
                }

                if (variant.IsChoice && term.Option is null)
                {
                    diagnostics.Report(MossDiagnostics.InvalidWhenTerm, term.Span,
                        $"`{term.Variant}` is a choice: say which option",
                        "write one of " + string.Join(", ",
                            variant.Options.Select(option => $"`{term.Variant}.{option.Name}`")));
                    valid = false;
                    continue;
                }

                if (term.Option is { } optionName && !variant.Accepts(optionName))
                {
                    string? suggestion = Suggestions.Best(optionName, variant.Options.Select(o => o.Name));
                    diagnostics.Report(MossDiagnostics.UnknownVariantOption, term.Span,
                        $"variant `{term.Variant}` has no option `{term.Option}`", suggestion is null
                            ? "use one of " + string.Join(", ", variant.Options.Select(o => $"`{o.Name}`"))
                            : $"did you mean `{term.Variant}.{suggestion}`?");
                    valid = false;
                    continue;
                }

                terms.Add(new ResolvedVariantTerm(term.Variant, term.Option));
            }

            if (!valid)
            {
                continue;
            }

            string key = CombinationKey(terms);
            if (combinations.Any(existing => CombinationKey(existing.Terms) == key))
            {
                diagnostics.Report(MossDiagnostics.DuplicateCombination, whenNode.Terms[0].Span,
                    $"style `{node.Name}` already has a `when` for " + string.Join(" and ", terms),
                    "merge the two blocks into one");
                continue;
            }

            combinations.Add(new ResolvedCombination(terms.ToImmutableArray(), blocks, whenNode.Span, node.Name));
        }
    }

    private static string CombinationKey(IEnumerable<ResolvedVariantTerm> terms) =>
        string.Join("\0", terms.Select(term => term.ToString()).Order(StringComparer.Ordinal));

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
                    $"`{declaration.Name}` names a {(MossPlatforms.IsTheme(declaration.Name) ? "theme" : "platform")}, "
                    + "not a breakpoint",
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
