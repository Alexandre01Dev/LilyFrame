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
        Dictionary<string, ThemeScope> themes = CollectThemes(file, tokenEntries, keyframeNames, diagnostics);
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
        // Ancestor terms name other styles: they are checked, and turned into selectors on marker classes, once
        // every style is known.
        AncestorScope ancestors = new AncestorScope(file.Source.FilePath,
            styles.ToDictionary(style => style.Name, StringComparer.Ordinal), diagnostics);
        styles = styles.Select(style => ResolveAncestors(style, ancestors)).ToImmutableArray();
        ImmutableArray<ResolvedPageRule> pageRules = ResolvePageRules(file,
            new BodyContext("page", breakpoints, expander, keyframeNames, diagnostics) { Themes = themes }, ancestors);
        styles = styles.Select(style => WithMarkers(style, ancestors)).ToImmutableArray();
        return new ResolvedStyleSheet(file.Source, tokens.ToImmutable(), breakpoints, styles, keyframes)
        {
            PageRules = pageRules,
        };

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

            BodyContext bodyContext = new BodyContext(node.Name, breakpoints, expander, keyframeNames, diagnostics)
            {
                Themes = themes,
            };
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

    /// <summary>The tokens under one theme: an expander that sees the theme's values, and where it reports.</summary>
    private sealed record ThemeScope(ValueExpander Expander, DiagnosticBag Diagnostics);

    /// <summary>What resolving the body of a style, a variant, an option or a <c>when</c> needs.</summary>
    private sealed record BodyContext(string StyleName, ImmutableArray<Breakpoint> Breakpoints,
        ValueExpander Expander, HashSet<string> KeyframeNames, DiagnosticBag Diagnostics)
    {
        public IReadOnlyDictionary<string, ThemeScope> Themes { get; init; } =
            new Dictionary<string, ThemeScope>(StringComparer.Ordinal);
    }

    /// <summary>
    /// The themes' tokens (<c>tokens @dark { … }</c>): for each theme, an expander in which the tokens the theme
    /// restates have its values, and every token that refers to them follows.
    /// </summary>
    private static Dictionary<string, ThemeScope> CollectThemes(MossFile file,
        Dictionary<string, ValueExpander.TokenEntry> tokenEntries, HashSet<string> keyframeNames,
        DiagnosticBag diagnostics)
    {
        Dictionary<string, Dictionary<string, DeclarationNode>> overrides = new(StringComparer.Ordinal);
        foreach (TokensNode tokens in file.Items.OfType<TokensNode>().Where(item => item.Theme is not null))
        {
            string theme = tokens.Theme ?? "";
            if (!MossPlatforms.IsTheme(theme))
            {
                diagnostics.Report(MossDiagnostics.InvalidThemedToken, tokens.ThemeSpan ?? tokens.Span,
                    $"tokens cannot be restated under `@{theme}`", "the themes are `@dark` and `@light`");
                continue;
            }

            if (!overrides.TryGetValue(theme, out Dictionary<string, DeclarationNode>? declarations))
            {
                declarations = new Dictionary<string, DeclarationNode>(StringComparer.Ordinal);
                overrides.Add(theme, declarations);
            }

            foreach (DeclarationNode declaration in tokens.Body.Declarations)
            {
                if (!tokenEntries.ContainsKey(declaration.Name))
                {
                    string? suggestion = Suggestions.Best(declaration.Name, tokenEntries.Keys);
                    diagnostics.Report(MossDiagnostics.InvalidThemedToken, declaration.NameSpan,
                        $"token `{declaration.Name}` is restated under `@{theme}` but is not declared",
                        suggestion is null
                            ? "declare it in a plain `tokens { }` block first: that is its value outside the theme"
                            : $"did you mean `{suggestion}`?");
                }
                else if (!declarations.TryAdd(declaration.Name, declaration))
                {
                    diagnostics.Report(MossDiagnostics.DuplicateToken, declaration.NameSpan,
                        $"token `{declaration.Name}` is restated more than once under `@{theme}`",
                        "keep one value for each token and theme");
                }
            }
        }

        Dictionary<string, ThemeScope> themes = new(StringComparer.Ordinal);
        foreach ((string theme, Dictionary<string, DeclarationNode> declarations) in overrides)
        {
            // Fresh entries: an entry caches its expansion, which differs under the theme.
            Dictionary<string, ValueExpander.TokenEntry> entries = tokenEntries.ToDictionary(pair => pair.Key,
                pair => new ValueExpander.TokenEntry(declarations.GetValueOrDefault(pair.Key, pair.Value.Declaration)),
                StringComparer.Ordinal);
            DiagnosticBag scratch = new DiagnosticBag(file.Source);
            ThemeScope scope = new ThemeScope(new ValueExpander(scratch, entries, keyframeNames), scratch);
            foreach (string name in declarations.Keys.Order(StringComparer.Ordinal))
            {
                scope.Expander.ResolveToken(name);
            }

            Forward(scratch, 0, diagnostics);
            themes.Add(theme, scope);
        }

        return themes;
    }

    /// <summary>Copies the diagnostics a theme's expander reported since <paramref name="from"/>.</summary>
    private static void Forward(DiagnosticBag scratch, int from, DiagnosticBag diagnostics)
    {
        for (int index = from; index < scratch.Items.Count; index++)
        {
            diagnostics.Add(scratch.Items[index]);
        }
    }

    /// <summary>
    /// Adds a body's declarations to <paramref name="blocks"/>, by condition: its own, and those of the blocks
    /// nested in it (states, structural and attribute conditions, pseudo-elements, breakpoints, platforms and
    /// themes). The same for a style, for what a variant, an option or a <c>when</c> adds, and for a page rule.
    /// </summary>
    private static void CollectBody(BlockNode body,
        Dictionary<StyleCondition, Dictionary<string, ResolvedDeclaration>> blocks, BodyContext context) =>
        Walk(body, StyleCondition.Base, blocks, context);

    private static void Walk(BlockNode body, StyleCondition condition,
        Dictionary<StyleCondition, Dictionary<string, ResolvedDeclaration>> blocks, BodyContext context)
    {
        DiagnosticBag diagnostics = context.Diagnostics;
        AddBlock(body, condition, blocks, context);
        foreach (MemberNode member in body.Members)
        {
            switch (member)
            {
                case StateBlockNode structural when MossSelectors.Structural.TryGetValue(structural.State,
                    out string? structuralCss):
                    Walk(structural.Body, condition with { Qualifier = (condition.Qualifier ?? "") + structuralCss },
                        blocks, context);
                    break;
                case StateBlockNode state when condition.Element is { } element:
                    // A state inside a pseudo-element is the pseudo-element's own: the scrollbar's parts only.
                    if (!MossSelectors.ElementTakesStates(element) || element.IndexOf(':', 2) >= 0)
                    {
                        diagnostics.Report(MossDiagnostics.InvalidNesting, state.StateSpan,
                            $"`{element}` cannot be in a state of its own",
                            $"put the pseudo-element inside the state: `:{state.State} {{ ::… {{ … }} }}`; only "
                            + "the scrollbar's parts take states themselves");
                        break;
                    }

                    Walk(state.Body, condition with
                    {
                        Element = element + StyleStates.Parse(state.State).CssPseudoClass(),
                    }, blocks, context);
                    break;
                case StateBlockNode state:
                    Walk(state.Body, condition with { State = StyleStates.Parse(state.State) }, blocks, context);
                    break;
                case AttributeBlockNode attribute:
                    Walk(attribute.Body, condition with
                    {
                        Qualifier = (condition.Qualifier ?? "") + MossSelectors.Attribute(attribute.Name,
                            attribute.Value),
                    }, blocks, context);
                    break;
                case ElementBlockNode pseudo:
                    if (!MossSelectors.Elements.TryGetValue(pseudo.Element, out string? pseudoCss))
                    {
                        string? nearest = Suggestions.Best(pseudo.Element, MossSelectors.Elements.Keys);
                        diagnostics.Report(MossDiagnostics.UnknownPseudoElement, pseudo.NameSpan,
                            $"unknown pseudo-element `::{pseudo.Element}`", nearest is null
                                ? "use one of " + string.Join(", ", MossSelectors.Elements.Keys.Select(k => "::" + k))
                                : $"did you mean `::{nearest}`?");
                        // Still check the declarations.
                        Walk(pseudo.Body, StyleCondition.Base, new(), context);
                        break;
                    }

                    if (condition.Element is not null)
                    {
                        diagnostics.Report(MossDiagnostics.InvalidNesting, pseudo.NameSpan,
                            "a pseudo-element has no pseudo-element of its own",
                            "write the two pseudo-element blocks side by side");
                        break;
                    }

                    Walk(pseudo.Body, condition with { Element = pseudoCss }, blocks, context);
                    break;
                case BreakpointBlockNode platform when MossPlatforms.IsPlatform(platform.Breakpoint):
                    // A platform's or a theme's block: what it holds applies on that platform only.
                    if (MossPlatforms.WebAttributeIsUnset(platform.Breakpoint))
                    {
                        diagnostics.Report(MossDiagnostics.PlatformWithoutWebAttribute, platform.NameSpan,
                            $"`@{platform.Breakpoint}` applies natively only: no host sets its attribute on the web",
                            "use `@windows` for a rule that every Windows host applies; the rule emitted for "
                            + $"`@{platform.Breakpoint}` waits for `{MossPlatforms.VERSION_ATTRIBUTE}` on the root "
                            + "element");
                    }

                    Walk(platform.Body, condition with { Platform = platform.Breakpoint }, blocks, context);
                    break;
                case BreakpointBlockNode breakpoint:
                    if (!context.Breakpoints.Any(candidate => candidate.Name == breakpoint.Breakpoint))
                    {
                        string? suggestion = Suggestions.Best(breakpoint.Breakpoint,
                            context.Breakpoints.Select(candidate => candidate.Name)
                                .Concat(MossPlatforms.Names));
                        diagnostics.Report(MossDiagnostics.UnknownBreakpoint, breakpoint.NameSpan,
                            $"unknown breakpoint `@{breakpoint.Breakpoint}`", suggestion is null
                                ? "declare it in `breakpoints { }`"
                                : $"did you mean `@{suggestion}`?",
                            suggestion is null ? Array.Empty<LfFix>() : new[]
                            {
                                diagnostics.Replace(breakpoint.NameSpan, "@" + suggestion,
                                    $"use `@{suggestion}`", false),
                            });
                        break;
                    }

                    Walk(breakpoint.Body, condition with { Breakpoint = breakpoint.Breakpoint }, blocks, context);
                    break;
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

    /// <summary>
    /// Checks one variant term (<c>[not] name[.option]</c>) against the variants of <paramref name="styleName"/>.
    /// A variant may be named once, or several times when every term on it is negated (two options of a choice are
    /// never active together, but both can be inactive). Null after a diagnostic.
    /// </summary>
    private static ResolvedVariantTerm? CheckTerm(WhenTermSyntax term, IReadOnlyList<ResolvedVariant> variants,
        string styleName, List<ResolvedVariantTerm> seen, DiagnosticBag? diagnostics)
    {
        ResolvedVariant? variant = variants.FirstOrDefault(candidate => candidate.Name == term.Variant);
        if (variant is null)
        {
            string? suggestion = Suggestions.Best(term.Variant, variants.Select(candidate => candidate.Name));
            diagnostics?.Report(MossDiagnostics.UnknownVariant, term.Span,
                $"style `{styleName}` has no variant `{term.Variant}`", suggestion is null
                    ? $"declare `variant {term.Variant} {{ … }}` in that style or in the one it extends"
                    : $"did you mean `{suggestion}`?");
            return null;
        }

        if (seen.Any(other => other.Variant == term.Variant && !(other.Negated && term.Negated)))
        {
            diagnostics?.Report(MossDiagnostics.InvalidWhenTerm, term.Span, variant.IsChoice
                    ? $"`when` names choice `{term.Variant}` twice; two of its options are never active "
                        + "together"
                    : $"`when` names variant `{term.Variant}` twice",
                "name each variant once; write one `when` block per option");
            return null;
        }

        if (!variant.IsChoice && term.Option is not null)
        {
            diagnostics?.Report(MossDiagnostics.InvalidWhenTerm, term.Span,
                $"`{term.Variant}` is a yes/no variant and has no option `{term.Option}`",
                $"write `{term.Variant}` alone");
            return null;
        }

        if (variant.IsChoice && term.Option is null)
        {
            diagnostics?.Report(MossDiagnostics.InvalidWhenTerm, term.Span,
                $"`{term.Variant}` is a choice: say which option",
                "write one of " + string.Join(", ",
                    variant.Options.Select(option => $"`{term.Variant}.{option.Name}`")));
            return null;
        }

        if (term.Option is { } optionName && !variant.Accepts(optionName))
        {
            string? suggestion = Suggestions.Best(optionName, variant.Options.Select(o => o.Name));
            diagnostics?.Report(MossDiagnostics.UnknownVariantOption, term.Span,
                $"variant `{term.Variant}` has no option `{term.Option}`", suggestion is null
                    ? "use one of " + string.Join(", ", variant.Options.Select(o => $"`{o.Name}`"))
                    : $"did you mean `{term.Variant}.{suggestion}`?");
            return null;
        }

        ResolvedVariantTerm resolved = new ResolvedVariantTerm(term.Variant, term.Option) { Negated = term.Negated };
        seen.Add(resolved);
        return resolved;
    }

    /// <summary>
    /// The ancestor terms of a <c>when</c> as written: their own shape is checked here (state, attribute); the
    /// style and the variants they name are checked once every style is resolved (<see cref="AncestorScope"/>).
    /// </summary>
    private static ImmutableArray<ResolvedAncestor>? ReadAncestors(ImmutableArray<WhenAncestorSyntax> ancestors,
        DiagnosticBag diagnostics)
    {
        ImmutableArray<ResolvedAncestor>.Builder result = ImmutableArray.CreateBuilder<ResolvedAncestor>();
        bool valid = true;
        foreach (WhenAncestorSyntax ancestor in ancestors)
        {
            string? state = null;
            if (ancestor.State is { } name)
            {
                if (MossSelectors.Structural.TryGetValue(name, out string? structural))
                {
                    state = structural;
                }
                else if (MossParser.STATE_BLOCK_NAMES.Contains(name))
                {
                    state = StyleStates.Parse(name).CssPseudoClass();
                }
                else
                {
                    string? suggestion = Suggestions.Best(name, MossParser.STATE_BLOCK_NAMES);
                    diagnostics.Report(MossDiagnostics.UnknownState, ancestor.Span, $"unknown state `:{name}`",
                        suggestion is null ? "use :hover, :focus, :focused, :active or :disabled"
                            : $"did you mean `:{suggestion}`?");
                    valid = false;
                }
            }

            result.Add(new ResolvedAncestor(ancestor.Style,
                ancestor.Terms.Select(term => new ResolvedVariantTerm(term.Variant, term.Option)
                {
                    Negated = term.Negated,
                }).ToImmutableArray(), state,
                ancestor.AttributeName is null
                    ? null
                    : MossSelectors.Attribute(ancestor.AttributeName, ancestor.AttributeValue),
                ancestor.Span));
        }

        return valid ? result.ToImmutable() : null;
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
                valid &= CheckTerm(term, variants, node.Name, terms, diagnostics) is not null;
            }

            ImmutableArray<ResolvedAncestor>? ancestors = ReadAncestors(whenNode.Ancestors, diagnostics);
            if (!valid || ancestors is not { } read)
            {
                continue;
            }

            string key = CombinationKey(terms, read);
            if (combinations.Any(existing => CombinationKey(existing.Terms, existing.Ancestors) == key))
            {
                diagnostics.Report(MossDiagnostics.DuplicateCombination,
                    whenNode.Terms.IsEmpty ? whenNode.Ancestors[0].Span : whenNode.Terms[0].Span,
                    $"style `{node.Name}` already has a `when` for "
                    + string.Join(" and ", terms.Select(term => term.ToString())
                        .Concat(read.Select(ancestor => "in " + ancestor))),
                    "merge the two blocks into one");
                continue;
            }

            combinations.Add(new ResolvedCombination(terms.ToImmutableArray(), blocks, whenNode.Span, node.Name)
            {
                Ancestors = read,
            });
        }
    }

    private static string CombinationKey(IEnumerable<ResolvedVariantTerm> terms,
        ImmutableArray<ResolvedAncestor> ancestors) =>
        string.Join("\0", terms.Select(term => term.ToString()).Order(StringComparer.Ordinal)) + "\0\0"
        + string.Join("\0", (ancestors.IsDefault ? [] : ancestors).Select(ancestor => ancestor.ToString()));

    // ------------------------------------------------------------ ancestors, markers, page rules

    /// <summary>
    /// Every resolved style, and the markers the ancestor terms turned out to need: a style's, a yes/no variant's
    /// (by the style that declares it), an option's.
    /// </summary>
    private sealed record AncestorScope(string? FilePath, Dictionary<string, ResolvedStyle> Styles,
        DiagnosticBag Diagnostics)
    {
        public HashSet<(string Style, string? Variant, string? Option)> Needed { get; } = new();

        public string Marker(string style, string? variant = null, string? option = null)
        {
            Needed.Add((style, variant, option));
            return MossSelectors.Marker(FilePath, style, variant, option);
        }
    }

    /// <summary>
    /// The CSS selector of ancestor terms, outermost first: for each, the style's marker, each term's marker
    /// (inside <c>:not()</c> when negated), then its state and its attribute. Null after a diagnostic, which is
    /// reported only when <paramref name="report"/> is set (a combination a style inherits was reported with its
    /// parent).
    /// </summary>
    private static string? AncestorSelector(ImmutableArray<ResolvedAncestor> ancestors, AncestorScope scope,
        bool report)
    {
        DiagnosticBag? diagnostics = report ? scope.Diagnostics : null;
        List<string> selectors = new List<string>();
        bool valid = true;
        foreach (ResolvedAncestor ancestor in ancestors)
        {
            if (!scope.Styles.TryGetValue(ancestor.Style, out ResolvedStyle? target))
            {
                string? suggestion = Suggestions.Best(ancestor.Style, scope.Styles.Keys);
                diagnostics?.Report(MossDiagnostics.UnknownAncestorStyle, ancestor.Span,
                    $"`in {ancestor.Style}` names a style that does not exist", suggestion is null
                        ? "an ancestor term names a style of the same file"
                        : $"did you mean `in {suggestion}`?");
                valid = false;
                continue;
            }

            System.Text.StringBuilder selector = new System.Text.StringBuilder(".").Append(scope.Marker(target.Name));
            List<ResolvedVariantTerm> seen = new List<ResolvedVariantTerm>();
            foreach (ResolvedVariantTerm term in ancestor.Terms)
            {
                WhenTermSyntax syntax = new WhenTermSyntax(term.Variant, term.Option, ancestor.Span)
                {
                    Negated = term.Negated,
                };
                if (CheckTerm(syntax, target.Variants, target.Name, seen, diagnostics) is null)
                {
                    valid = false;
                    continue;
                }

                // The marker is the declaring style's: a style that extends it carries the same one.
                ResolvedVariant variant = target.Variants.First(candidate => candidate.Name == term.Variant);
                string marker = "." + scope.Marker(variant.DeclaredIn, variant.Name, term.Option);
                selector.Append(term.Negated ? ":not(" + marker + ")" : marker);
            }

            selectors.Add(selector.Append(ancestor.State).Append(ancestor.Attribute).ToString());
        }

        return valid ? string.Join(" ", selectors) : null;
    }

    /// <summary>Checks a style's ancestor terms and puts their selector on the blocks of each combination.</summary>
    private static ResolvedStyle ResolveAncestors(ResolvedStyle style, AncestorScope scope)
    {
        if (style.Combinations.All(combination => combination.Ancestors.IsDefaultOrEmpty))
        {
            return style;
        }

        ImmutableArray<ResolvedCombination>.Builder combinations =
            ImmutableArray.CreateBuilder<ResolvedCombination>();
        foreach (ResolvedCombination combination in style.Combinations)
        {
            if (combination.Ancestors.IsDefaultOrEmpty)
            {
                combinations.Add(combination);
                continue;
            }

            string? context = AncestorSelector(combination.Ancestors, scope, combination.DeclaredIn == style.Name);
            if (context is null)
            {
                continue;
            }

            combinations.Add(combination with
            {
                Context = context,
                Blocks = combination.Blocks.Select(block => block with
                {
                    Condition = block.Condition with { Context = context },
                }).ToImmutableArray(),
            });
        }

        return style with { Combinations = combinations.ToImmutable() };
    }

    /// <summary>Gives a style, its variants and its options the markers the ancestor terms need.</summary>
    private static ResolvedStyle WithMarkers(ResolvedStyle style, AncestorScope scope)
    {
        if (scope.Needed.Count == 0)
        {
            return style;
        }

        // An element of a style is also one of the styles it extends.
        List<string> markers = new List<string>();
        HashSet<string> visited = new HashSet<string>(StringComparer.Ordinal);
        for (ResolvedStyle? current = style; current is not null && visited.Add(current.Name);
             current = current.Extends is { } parent ? scope.Styles.GetValueOrDefault(parent) : null)
        {
            if (scope.Needed.Contains((current.Name, null, null)))
            {
                markers.Add(MossSelectors.Marker(scope.FilePath, current.Name));
            }
        }

        return style with
        {
            Markers = markers.ToImmutableArray(),
            Variants = style.Variants.Select(variant => variant with
            {
                Marker = scope.Needed.Contains((variant.DeclaredIn, variant.Name, null))
                    ? MossSelectors.Marker(scope.FilePath, variant.DeclaredIn, variant.Name)
                    : null,
                Options = variant.Options.Select(option => option with
                {
                    Marker = scope.Needed.Contains((variant.DeclaredIn, variant.Name, option.Name))
                        ? MossSelectors.Marker(scope.FilePath, variant.DeclaredIn, variant.Name, option.Name)
                        : null,
                }).ToImmutableArray(),
            }).ToImmutableArray(),
        };
    }

    /// <summary>
    /// The <c>page</c> sections: rules for elements by their tag (<c>html, body { … }</c>), for every element
    /// (<c>* { … }</c>) and for the page's own pseudo-elements (<c>::scrollbar-thumb { … }</c>). A
    /// <c>when in style(…) { … }</c> inside a rule is the same rule under that ancestor.
    /// </summary>
    private static ImmutableArray<ResolvedPageRule> ResolvePageRules(MossFile file, BodyContext context,
        AncestorScope scope)
    {
        DiagnosticBag diagnostics = context.Diagnostics;
        ImmutableArray<ResolvedPageRule>.Builder rules = ImmutableArray.CreateBuilder<ResolvedPageRule>();
        foreach (PageRuleNode rule in file.Items.OfType<PageNode>()
                     .SelectMany(page => page.Body.Members.OfType<PageRuleNode>()))
        {
            ImmutableArray<string>.Builder selectors = ImmutableArray.CreateBuilder<string>();
            bool valid = true;
            foreach (string selector in rule.Selectors)
            {
                if (selector.StartsWith("::", StringComparison.Ordinal))
                {
                    if (MossSelectors.Elements.TryGetValue(selector[2..], out string? css))
                    {
                        selectors.Add(css);
                        continue;
                    }

                    string? suggestion = Suggestions.Best(selector[2..], MossSelectors.Elements.Keys);
                    diagnostics.Report(MossDiagnostics.UnknownPseudoElement, rule.SelectorSpan,
                        $"unknown pseudo-element `{selector}`", suggestion is null
                            ? "use one of " + string.Join(", ", MossSelectors.Elements.Keys.Select(k => "::" + k))
                            : $"did you mean `::{suggestion}`?");
                    valid = false;
                }
                else if (selector == "*" || selector.All(c => char.IsAsciiLetterLower(c) || char.IsAsciiDigit(c)
                             || c == '-'))
                {
                    selectors.Add(selector);
                }
                else
                {
                    diagnostics.Report(MossDiagnostics.InvalidPageRule, rule.SelectorSpan,
                        $"`{selector}` is not an element name",
                        "a page rule names elements by their tag, in lower case (`button`, `td`), `*` for every "
                        + "element, or a pseudo-element of the page (`::scrollbar`)");
                    valid = false;
                }
            }

            void Add(BlockNode body, ImmutableArray<ResolvedAncestor> ancestors, string? ancestorSelector)
            {
                ImmutableArray<ResolvedBlock> blocks = ResolveBody(body, context);
                bool pseudo = selectors.Any(selector => selector.StartsWith("::", StringComparison.Ordinal));
                if (pseudo && blocks.FirstOrDefault(block => block.Condition.Qualifier is not null
                        || block.Condition.Element is not null) is { } nested)
                {
                    diagnostics.Report(MossDiagnostics.InvalidPageRule, nested.Declarations[0].Span,
                        "a pseudo-element of the page takes declarations and states only",
                        "write the structural condition, the attribute or the other pseudo-element in a rule of "
                        + "its own");
                    return;
                }

                if (valid && !blocks.IsEmpty)
                {
                    rules.Add(new ResolvedPageRule(selectors.ToImmutable(), blocks.Select(block => block with
                    {
                        Condition = block.Condition with { Context = ancestorSelector },
                    }).ToImmutableArray(), rule.Span)
                    {
                        Context = ancestorSelector,
                        Ancestors = ancestors,
                    });
                }
            }

            Add(rule.Body, ImmutableArray<ResolvedAncestor>.Empty, null);
            foreach (WhenNode whenNode in rule.Body.Members.OfType<WhenNode>())
            {
                if (!whenNode.Terms.IsEmpty || whenNode.Ancestors.IsEmpty)
                {
                    diagnostics.Report(MossDiagnostics.InvalidPageRule, whenNode.Span,
                        "a page rule has no variants: its `when` takes ancestor terms only",
                        "write `when in style(variant) { … }`");
                    ResolveBody(whenNode.Body, context);
                    continue;
                }

                if (ReadAncestors(whenNode.Ancestors, diagnostics) is { } read
                    && AncestorSelector(read, scope, report: true) is { } selectorText)
                {
                    Add(whenNode.Body, read, selectorText);
                }
            }
        }

        return rules.ToImmutable();
    }


    private static Dictionary<string, ValueExpander.TokenEntry> CollectTokens(MossFile file,
        DiagnosticBag diagnostics)
    {
        Dictionary<string, ValueExpander.TokenEntry> entries = new(StringComparer.Ordinal);
        foreach (TokensNode tokens in file.Items.OfType<TokensNode>().Where(item => item.Theme is null))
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

    private static void AddBlock(BlockNode block, StyleCondition condition,
        Dictionary<StyleCondition, Dictionary<string, ResolvedDeclaration>> blocks, BodyContext context)
    {
        string styleName = context.StyleName;
        HashSet<string> keyframeNames = context.KeyframeNames;
        DiagnosticBag diagnostics = context.Diagnostics;
        // Inside a theme's own block the tokens have that theme's values.
        ThemeScope? own = condition.Platform is { } named ? context.Themes.GetValueOrDefault(named) : null;
        ValueExpander expander = own?.Expander ?? context.Expander;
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

            int reported = own?.Diagnostics.Items.Count ?? 0;
            AtomList? atoms = expander.Expand(declaration.Value);
            if (own is not null)
            {
                Forward(own.Diagnostics, reported, diagnostics);
            }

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

            // A whole the style writes replaces the parts a style it extends wrote for the same condition
            // (`margin: 0` over a parent's `margin-top`): in one block a part always wins over its whole, so the
            // parent's part would otherwise survive the child's whole.
            foreach (string part in declarations.Values
                         .Where(other => other.DeclaredIn != styleName
                             && other.Property.Refines.Contains(property.Name))
                         .Select(other => other.Property.Name).ToArray())
            {
                declarations.Remove(part);
            }

            declarations[property.Name] = new ResolvedDeclaration(property, value, declaration.Span, styleName);
            if (own is null)
            {
                AddThemed(declaration, property, value, condition, blocks, context);
            }
        }

        if (own is null && condition.Platform is null && condition.Breakpoint is null)
        {
            KeepPartsUnderThemes(condition, declarations, blocks, context);
        }
    }

    /// <summary>
    /// A whole the compiler restated under a theme (<c>border: 1px solid line</c>, <c>line</c> themed) would reset,
    /// in that theme, the parts written beside it (<c>border-bottom-width: 2px</c>): a rule under a theme weighs more
    /// than a plain one. The parts of the same condition are restated under the theme with it, so that a part wins
    /// over its whole in every theme, as it does without one. A theme block the author writes is left as written.
    /// </summary>
    private static void KeepPartsUnderThemes(StyleCondition condition,
        Dictionary<string, ResolvedDeclaration> declarations,
        Dictionary<StyleCondition, Dictionary<string, ResolvedDeclaration>> blocks, BodyContext context)
    {
        foreach (string theme in context.Themes.Keys)
        {
            if (!blocks.TryGetValue(condition with { Platform = theme },
                    out Dictionary<string, ResolvedDeclaration>? themed))
            {
                continue;
            }

            foreach (ResolvedDeclaration whole in themed.Values.Where(item => item.Themed).ToArray())
            {
                foreach (ResolvedDeclaration part in declarations.Values
                             .Where(item => item.Property.Refines.Contains(whole.Property.Name)).ToArray())
                {
                    if (!themed.ContainsKey(part.Property.Name))
                    {
                        themed[part.Property.Name] = part with { Themed = true };
                    }
                }
            }
        }
    }

    /// <summary>
    /// A declaration whose value reads a themed token says a value for each theme: where the theme's value differs,
    /// the same declaration is added under the theme (<c>@dark</c>), as if written in a theme block. A theme block
    /// the style writes itself for the same property keeps the last word.
    /// </summary>
    private static void AddThemed(DeclarationNode declaration, PropertyDefinition property, StyleValue value,
        StyleCondition condition, Dictionary<StyleCondition, Dictionary<string, ResolvedDeclaration>> blocks,
        BodyContext context)
    {
        if (declaration.Value is null)
        {
            return;
        }

        foreach ((string theme, ThemeScope scope) in context.Themes.OrderBy(pair => pair.Key, StringComparer.Ordinal))
        {
            StyleCondition themed = condition with { Platform = theme };
            blocks.TryGetValue(themed, out Dictionary<string, ResolvedDeclaration>? existing);
            ResolvedDeclaration? previous = existing?.GetValueOrDefault(property.Name);
            if (previous is { Themed: true } && condition.Platform is null)
            {
                // What an extended style's themed token said; this declaration replaces it, themed or not.
                existing?.Remove(property.Name);
                previous = null;
            }

            int reported = scope.Diagnostics.Items.Count;
            AtomList? atoms = scope.Expander.Expand(declaration.Value);
            StyleValue? themedValue = atoms is null ? null : StyleValueParser.Parse(property, atoms, scope.Diagnostics);
            // The value is valid outside the theme: what is wrong here is wrong with the theme's tokens.
            Forward(scope.Diagnostics, reported, context.Diagnostics);
            if (themedValue is null || themedValue.ToCss() == value.ToCss())
            {
                continue;
            }

            if (condition.Platform is not null || condition.Breakpoint is not null)
            {
                context.Diagnostics.Report(MossDiagnostics.InvalidThemedToken, declaration.Span,
                    $"`{property.MossName}` reads a token that `@{theme}` restates, inside {condition}",
                    $"a themed token is followed in a style, a state, a variant or a `when`; inside a breakpoint "
                    + $"or a platform block, write the `@{theme}` value in a theme block of its own");
                continue;
            }

            if (previous is { Themed: false } && previous.DeclaredIn == context.StyleName)
            {
                continue;
            }

            if (existing is null)
            {
                existing = new Dictionary<string, ResolvedDeclaration>(StringComparer.Ordinal);
                blocks.Add(themed, existing);
            }

            existing[property.Name] = new ResolvedDeclaration(property, themedValue, declaration.Span,
                context.StyleName)
            {
                Themed = true,
            };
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

    /// <summary>
    /// The blocks in their stable order: by scope (none, each breakpoint, each platform and theme), then the plain
    /// block, structural and attribute conditions, states, pseudo-elements.
    /// </summary>
    private static ImmutableArray<ResolvedBlock> OrderBlocks(
        Dictionary<StyleCondition, Dictionary<string, ResolvedDeclaration>> blocks,
        ImmutableArray<Breakpoint> breakpoints)
    {
        int Scope(StyleCondition condition)
        {
            if (condition.Platform is { } platform)
            {
                return 100000 + MossPlatforms.IndexOf(platform);
            }

            if (condition.Breakpoint is { } breakpoint)
            {
                int index = breakpoints.Select((candidate, position) => (candidate, position))
                    .Where(pair => pair.candidate.Name == breakpoint).Select(pair => pair.position + 1)
                    .FirstOrDefault();
                return index;
            }

            return 0;
        }

        return blocks.Keys
            .OrderBy(Scope)
            .ThenBy(condition => condition.Qualifier ?? "", StringComparer.Ordinal)
            .ThenBy(condition => condition.Element ?? "", StringComparer.Ordinal)
            .ThenBy(condition => condition.State is { } state ? state.Index() + 1 : 0)
            .ThenBy(condition => condition.Key, StringComparer.Ordinal)
            .Select(condition => new ResolvedBlock(condition,
                blocks[condition].Values.OrderBy(declaration => declaration.Property.Order).ToImmutableArray()))
            .ToImmutableArray();
    }
}
