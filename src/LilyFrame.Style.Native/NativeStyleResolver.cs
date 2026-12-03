using System.Collections.Immutable;
using System.Globalization;
using System.Text;
using LilyFrame.Layout;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Model.Nodes;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Moss.Semantics;
using LilyFrame.Style.Page;
using LilyFrame.Style.Values;
using MossLength = LilyFrame.Style.Values.Length;

namespace LilyFrame.Style.Native;

/// <summary>The font a <c>ch</c> length is measured in.</summary>
public readonly record struct NativeFontQuery(ImmutableArray<string> FontFamily, double FontSize, int FontWeight);

/// <summary>Returns the advance width, in points, of the digit 0 in a font (the CSS <c>ch</c> unit).</summary>
public delegate double NativeZeroAdvance(NativeFontQuery font);

/// <summary>Returns the interaction states of a node, identified by its model node and path (<c>$[0][2]</c>).
/// </summary>
public delegate NativeStates NativeStateProvider(Node node, string path);

/// <summary>Options of the native style resolver.</summary>
public sealed record NativeStyleOptions
{
    /// <summary>The default options.</summary>
    public static NativeStyleOptions Default { get; } = new NativeStyleOptions();

    /// <summary>The page defaults; must be the ones the web page was emitted with.</summary>
    public PageDefaults Defaults { get; init; } = PageDefaults.Standard;

    /// <summary>The interaction states of each node; null means none anywhere.</summary>
    public NativeStateProvider? States { get; init; }

    /// <summary>Host font metrics for <c>ch</c>; null makes every <c>ch</c> length an LF1205 error.</summary>
    public NativeZeroAdvance? ZeroAdvance { get; init; }
}

/// <summary>The result of resolving one named style. <see cref="Style"/> is present exactly when there is no error.
/// </summary>
public sealed class NativeStyleResult
{
    internal NativeStyleResult(NativeStyle? style, ImmutableArray<LfDiagnostic> diagnostics)
    {
        Style = style;
        Diagnostics = diagnostics;
    }

    /// <summary>The native style, or null when <see cref="Diagnostics"/> has an error.</summary>
    public NativeStyle? Style { get; }

    /// <summary>The diagnostics; errors mean no style was produced.</summary>
    public ImmutableArray<LfDiagnostic> Diagnostics { get; }

    /// <summary>Whether a style was produced.</summary>
    public bool IsSuccess => Style is not null;
}

/// <summary>A resolved page: one <see cref="NativeNode"/> per model node, or diagnostics and no tree.</summary>
public sealed class NativeStyleTree
{
    internal NativeStyleTree(NativeNode? root, ImmutableArray<LfDiagnostic> diagnostics, NativeViewport viewport)
    {
        Root = root;
        Diagnostics = diagnostics;
        Viewport = viewport;
    }

    /// <summary>The resolved root, or null when <see cref="Diagnostics"/> has an error (never a partial tree).
    /// </summary>
    public NativeNode? Root { get; }

    /// <summary>Diagnostics, including the MOSS compilation's when it failed.</summary>
    public ImmutableArray<LfDiagnostic> Diagnostics { get; }

    /// <summary>The viewport the tree was resolved for.</summary>
    public NativeViewport Viewport { get; }

    /// <summary>Whether the tree was resolved.</summary>
    public bool IsSuccess => Root is not null;
}

/// <summary>
/// Resolves typed MOSS styles to their native meaning: the <see cref="LayoutStyle"/> that
/// <see cref="LayoutEngine"/> (and the Rust core) lays out, and the paint a host draws. Declarations apply in the
/// order the browser applies the atomic CSS of <see cref="AtomicCssEmitter"/>: base, then the breakpoint containing
/// the viewport width, then the active states (<c>:hover</c>, <c>:focus</c>, <c>:active</c>, <c>:disabled</c>,
/// in that order), then the same states inside the breakpoint; within a block, registry order. The properties CSS
/// inherits (<see cref="Properties.PropertyRegistry.InheritedNames"/>, and <c>white-space</c>) come from the parent's
/// computed values, and from <see cref="PageStyle"/> above the root.
/// </summary>
public static class NativeStyleResolver
{
    /// <summary>Maximum number of node levels accepted; the root node has depth one.</summary>
    public const int MaximumNodeDepth = 128;

    /// <summary>Maximum number of node occurrences accepted in one tree.</summary>
    public const int MaximumNodeCount = 100_000;

    /// <summary>
    /// The page box, parent of the root node on both targets: the web page's <c>body</c>, a block container without
    /// margin. The root fills its width unless sized, auto side margins centre it, and its height fits its content.
    /// </summary>
    public static LayoutStyle PageBox { get; } = new LayoutStyle { Display = Display.Block };

    /// <summary>
    /// Resolves one named style as the style of a root Box at <paramref name="viewport"/> with
    /// <paramref name="states"/>: its parent is the page box and it inherits the page defaults.
    /// </summary>
    /// <exception cref="ArgumentNullException">An argument is null.</exception>
    /// <exception cref="ArgumentException">The options' page defaults are invalid (host configuration).</exception>
    public static NativeStyleResult ResolveStyle(ResolvedStyleSheet sheet, string styleName, NativeViewport viewport,
        NativeStates states = NativeStates.None, NativeStyleOptions? options = null)
    {
        ArgumentNullException.ThrowIfNull(sheet);
        ArgumentNullException.ThrowIfNull(styleName);
        options ??= NativeStyleOptions.Default;
        options.Defaults.Validate();
        ResolvedStyle? style = sheet.FindStyle(styleName);
        if (style is null)
        {
            return new NativeStyleResult(null, ImmutableArray.Create(NativeStyleDiagnostics.OnNode(
                NativeStyleDiagnostics.UnknownStyle, "$", $"style `{styleName}` is not declared", null)));
        }

        List<LfDiagnostic> diagnostics = new List<LfDiagnostic>();
        Validator.ValidateStyle(sheet, style, NodeRole.Box, "$", options, diagnostics);
        if (diagnostics.Any(diagnostic => diagnostic.IsError))
        {
            return new NativeStyleResult(null, diagnostics.ToImmutableArray());
        }

        NativeStyle native = Compute(sheet, style, NodeRole.Box, NodeKind.Box, PageStyle(options.Defaults),
            viewport, states, options);
        return new NativeStyleResult(native, diagnostics.ToImmutableArray());
    }

    /// <summary>
    /// Resolves every node of <paramref name="root"/> at <paramref name="viewport"/>. Each node references at most
    /// one MOSS style by name (<see cref="Node.Styles"/>). Fails closed: any error gives diagnostics and no tree.
    /// </summary>
    /// <exception cref="ArgumentNullException">An argument is null.</exception>
    /// <exception cref="ArgumentException">The options' page defaults are invalid (host configuration).</exception>
    public static NativeStyleTree ResolveTree(MossCompilation styles, Node root, NativeViewport viewport,
        NativeStyleOptions? options = null)
    {
        ArgumentNullException.ThrowIfNull(styles);
        ArgumentNullException.ThrowIfNull(root);
        options ??= NativeStyleOptions.Default;
        options.Defaults.Validate();
        if (!styles.IsSuccess)
        {
            return new NativeStyleTree(null, styles.Diagnostics, viewport);
        }

        List<LfDiagnostic> diagnostics = new List<LfDiagnostic>();
        if (!Preflight(root, diagnostics))
        {
            return new NativeStyleTree(null, diagnostics.ToImmutableArray(), viewport);
        }

        if (!styles.Styles.PageRules.IsDefaultOrEmpty)
        {
            ResolvedPageRule rule = styles.Styles.PageRules[0];
            diagnostics.Add(NativeStyleDiagnostics.At(NativeStyleDiagnostics.UnsupportedCondition,
                styles.Styles.Source.Locate(rule.Span),
                $"$: the sheet's `page` rules ({string.Join(", ", rule.Selectors)} …) select elements by their tag",
                "natively a node has one style and the page's defaults are PageDefaults"));
        }

        Validator validator = new Validator(styles.Styles, options, diagnostics);
        validator.Visit(root, null, "$");
        if (diagnostics.Any(diagnostic => diagnostic.IsError))
        {
            return new NativeStyleTree(null, diagnostics.ToImmutableArray(), viewport);
        }

        NativeNode resolved = ComputeNode(styles.Styles, root, null, "$", PageStyle(options.Defaults),
            viewport, options);
        return new NativeStyleTree(resolved, diagnostics.ToImmutableArray(), viewport);
    }

    /// <summary>The declarations active at a viewport width and state set, in ascending CSS precedence.</summary>
    public static ImmutableArray<ResolvedDeclaration> ActiveDeclarations(ResolvedStyleSheet sheet,
        ResolvedStyle style, double viewportWidth, NativeStates states, string platform = "") =>
        ActiveDeclarations(sheet, style, viewportWidth, states, platform, null);

    /// <summary>
    /// The declarations active at a viewport width, a state set and an assignment of the style's variants, in
    /// ascending precedence, as the layered CSS orders them: the base, then each active variant in declaration
    /// order, then each matching <c>when</c> in declaration order; inside each, the order of the conditions. A
    /// variant left out of <paramref name="variantValues"/> has its default value.
    /// </summary>
    /// <example>
    /// For <c>style s { width: 1px; :hover { width: 2px } variant on { width: 3px } }</c>, with the pointer over the
    /// node and <c>on</c> = <c>"true"</c>, the widths come in the order 1px, 2px, 3px: the variant's last, so it
    /// wins over the base's <c>:hover</c>. Blocks only a browser decides (<c>::after</c>, <c>:first-child</c>,
    /// <c>when in …</c>) are left out.
    /// </example>
    /// <exception cref="ArgumentException">A variant or a value does not exist in the style.</exception>
    public static ImmutableArray<ResolvedDeclaration> ActiveDeclarations(ResolvedStyleSheet sheet,
        ResolvedStyle style, double viewportWidth, NativeStates states, string platform,
        IReadOnlyDictionary<string, string>? variantValues)
    {
        ArgumentNullException.ThrowIfNull(sheet);
        ArgumentNullException.ThrowIfNull(style);
        ArgumentNullException.ThrowIfNull(platform);
        // Base and breakpoint blocks are single-class rules (specificity 0,1,0) emitted before the state rules
        // (0,2,0); among state rules, those outside any breakpoint come first, each group in state order.
        Breakpoint? breakpoint = sheet.Breakpoints.FirstOrDefault(candidate => candidate.Contains(viewportWidth));
        List<StyleCondition> conditions = new List<StyleCondition> { StyleCondition.Base };
        if (breakpoint is not null)
        {
            conditions.Add(new StyleCondition(breakpoint.Name, null));
        }

        // Platform blocks ([platform] .class, 0,2,0) come before the state rules they tie with; their own states
        // (0,3,0) after everything, as the web's cascade orders them (AtomicCssEmitter).
        // Themes are among them: `light` unless the host names `dark` (there is no system colour scheme here).
        string[] platforms = [.. MossPlatforms.ActiveNames(platform)];
        conditions.AddRange(platforms.Select(name => new StyleCondition(null, null, name)));
        IEnumerable<StyleState> active = StyleStates.InOrder.Where(state => states.HasFlag(Flag(state))).ToArray();
        conditions.AddRange(active.Select(state => new StyleCondition(null, state)));
        if (breakpoint is not null)
        {
            conditions.AddRange(active.Select(state => new StyleCondition(breakpoint.Name, state)));
        }

        conditions.AddRange(platforms.SelectMany(name => active.Select(state => new StyleCondition(null, state, name))));

        IEnumerable<ResolvedDeclaration> Active(ImmutableArray<ResolvedBlock> blocks) => conditions
            .Select(condition => blocks.FirstOrDefault(block => block.Condition == condition))
            .OfType<ResolvedBlock>()
            .SelectMany(block => block.Declarations.OrderBy(declaration => declaration.Property.Order));

        if (!style.HasVariants)
        {
            if (variantValues is { Count: > 0 })
            {
                throw new ArgumentException($"Style `{style.Name}` has no variants.", nameof(variantValues));
            }

            return Active(style.Blocks).ToImmutableArray();
        }

        // Each layer wins over the ones before it whatever its conditions: a variant's base over the base's :hover.
        ImmutableDictionary<string, string> values = style.CompleteVariantValues(variantValues, out string? error)
            ?? throw new ArgumentException(error, nameof(variantValues));
        ImmutableArray<ResolvedDeclaration>.Builder declarations =
            ImmutableArray.CreateBuilder<ResolvedDeclaration>();
        declarations.AddRange(Active(style.Blocks));
        foreach (ResolvedVariant variant in style.Variants)
        {
            declarations.AddRange(Active(variant.BlocksFor(values[variant.Name])));
        }

        foreach (ResolvedCombination combination in style.Combinations.Where(item => item.Matches(values)))
        {
            declarations.AddRange(Active(combination.Blocks));
        }

        return declarations.ToImmutable();
    }

    private static NativeStates Flag(StyleState state) => state switch
    {
        StyleState.Hover => NativeStates.Hover,
        StyleState.Focus => NativeStates.Focus,
        // Natively there is one focus: the real `:focus` is approximated by it.
        StyleState.Focused => NativeStates.Focus,
        StyleState.Active => NativeStates.Active,
        _ => NativeStates.Disabled,
    };

    /// <summary>
    /// The computed style above the root (the web page's <c>html</c> and <c>body</c>): the page box layout, the page
    /// defaults for font and colour, and the browser's initial values of the other inherited properties
    /// (<c>letter-spacing: normal</c>, <c>text-align: start</c>, <c>white-space: normal</c>, <c>cursor: auto</c>).
    /// </summary>
    public static NativeStyle PageStyle(PageDefaults defaults)
    {
        ArgumentNullException.ThrowIfNull(defaults);
        NativeTextStyle text = new NativeTextStyle(defaults.FontFamily, defaults.FontSize, defaults.FontWeight,
            NativeLineHeight.Factor(defaults.LineHeight), 0, NativeTextAlign.Left, defaults.Color, NoWrap: false,
            Ellipsis: false, Underline: false);
        NativeBoxPaint box = new NativeBoxPaint(null, new NativeBorder(NativeLineStyle.None, defaults.Color),
            NativeCorners.Zero, ImmutableArray<NativeShadow>.Empty, 1, null);
        return new NativeStyle(PageBox, box, text, NativeCursor.Auto, ImmutableArray<NativeTransition>.Empty);
    }

    private static NativeNode ComputeNode(ResolvedStyleSheet sheet, Node node, NodeKind? parentKind, string path,
        NativeStyle parent, NativeViewport viewport, NativeStyleOptions options)
    {
        NodeRole role = NodeRoles.Of(node.Kind, parentKind);
        string? styleName = node.Styles.IsEmpty ? null : node.Styles[0];
        ResolvedStyle? style = styleName is null ? null : sheet.FindStyle(styleName);
        NativeStates states = options.States?.Invoke(node, path) ?? NativeStates.None;
        NativeStyle native = Compute(sheet, style, role, node.Kind, parent, viewport, states, options);
        ImmutableArray<NativeNode>.Builder children = ImmutableArray.CreateBuilder<NativeNode>(node.Children.Length);
        for (int index = 0; index < node.Children.Length; index++)
        {
            children.Add(ComputeNode(sheet, node.Children[index], node.Kind, ChildPath(path, index), native,
                viewport, options));
        }

        return new NativeNode(node, path, role, styleName, native, children.MoveToImmutable());
    }

    private static NativeStyle Compute(ResolvedStyleSheet sheet, ResolvedStyle? style, NodeRole role, NodeKind kind,
        NativeStyle parentStyle, NativeViewport viewport, NativeStates states, NativeStyleOptions options)
    {
        ImmutableArray<ResolvedDeclaration> declarations = style is null
            ? ImmutableArray<ResolvedDeclaration>.Empty
            : ActiveDeclarations(sheet, style, viewport.Width, states, viewport.Platform);
        NativeTextStyle parent = parentStyle.Text;
        NativeStyleBuilder builder = new NativeStyleBuilder(role, kind, parent, parentStyle.Cursor);
        double rootFontSize = options.Defaults.FontSize;

        // Phase 1, the font: family and weight first (ch in font-size measures the parent's font, as CSS does).
        // Find never returns null below: validation reported every property without a mapping (LF1201).
        foreach (ResolvedDeclaration declaration in declarations)
        {
            if (declaration.Property.Name is "fontFamily" or "fontWeight")
            {
                NativePropertyMap.Find(declaration.Property.Name)!.Apply(builder, declaration.Value,
                    new NativeLengths(parent.FontSize, rootFontSize, viewport, null));
            }
        }

        ResolvedDeclaration? fontSize = declarations.LastOrDefault(item => item.Property.Name == "fontSize");
        if (fontSize is not null)
        {
            MossLength length = ((LengthValue)fontSize.Value).Length;
            builder.FontSize = length.Unit switch
            {
                Values.LengthUnit.Percent => parent.FontSize * length.Value / 100,
                Values.LengthUnit.Em => parent.FontSize * length.Value,
                _ => new NativeLengths(parent.FontSize, rootFontSize, viewport,
                    ZeroAdvance(options, parent.FontFamily, parent.FontSize, parent.FontWeight)).Points(length),
            };
        }

        // Phase 2, the colour: currentColor in `color` is the parent's colour; elsewhere it is this one.
        ResolvedDeclaration? color = declarations.LastOrDefault(item => item.Property.Name == "color");
        if (color is not null)
        {
            builder.Color = color.Value switch
            {
                ColorValue value => value.Color,
                KeywordValue { Keyword: "currentColor" } => parent.Color,
                KeywordValue keyword => NativePropertyMap.NamedColor(keyword.Keyword)
                    ?? throw NativePropertyMap.Unexpected("color", color.Value),
                _ => throw NativePropertyMap.Unexpected("color", color.Value),
            };
        }

        // Phase 3, everything else in precedence order; em and ch now refer to this node's font.
        NativeLengths lengths = new NativeLengths(builder.FontSize, rootFontSize, viewport,
            ZeroAdvance(options, builder.FontFamily, builder.FontSize, builder.FontWeight));
        foreach (ResolvedDeclaration declaration in declarations)
        {
            if (declaration.Property.Name is "fontFamily" or "fontWeight" or "fontSize" or "color")
            {
                continue;
            }

            NativePropertyMap.Find(declaration.Property.Name)!.Apply(builder, declaration.Value, lengths);
        }

        return builder.Build(parentStyle.Layout);
    }

    private static Func<double>? ZeroAdvance(NativeStyleOptions options, ImmutableArray<string> family,
        double size, int weight)
    {
        if (options.ZeroAdvance is not { } metrics)
        {
            return null;
        }

        return () =>
        {
            double advance = metrics(new NativeFontQuery(family, size, weight));
            if (!double.IsFinite(advance) || advance < 0)
            {
                throw new InvalidOperationException("NativeZeroAdvance must return a finite nonnegative width.");
            }

            return advance;
        };
    }

    internal static string ChildPath(string path, int index) =>
        path + "[" + index.ToString(CultureInfo.InvariantCulture) + "]";

    private static bool Preflight(Node root, List<LfDiagnostic> diagnostics)
    {
        Stack<(Node? Node, string Path, int Depth)> pending = new Stack<(Node?, string, int)>();
        pending.Push((root, "$", 1));
        int count = 0;
        while (pending.TryPop(out (Node? Node, string Path, int Depth) frame))
        {
            string problem = frame.Node is null ? "a child node is null"
                : frame.Depth > MaximumNodeDepth ? $"the tree is deeper than {MaximumNodeDepth} levels"
                : ++count > MaximumNodeCount ? $"the tree has more than {MaximumNodeCount} nodes"
                : frame.Node.Children.IsDefault || frame.Node.Styles.IsDefault
                    ? "the node has an uninitialized child or style list"
                    : "";
            if (problem.Length != 0)
            {
                diagnostics.Add(NativeStyleDiagnostics.OnNode(NativeStyleDiagnostics.InvalidTree, frame.Path,
                    problem, "build the tree with Node.WithChildren and keep it within the documented limits"));
                return false;
            }

            Node node = frame.Node!;
            for (int index = node.Children.Length - 1; index >= 0; index--)
            {
                pending.Push((node.Children[index], ChildPath(frame.Path, index), frame.Depth + 1));
            }
        }

        return true;
    }

    /// <summary>Static checks, independent of the viewport and of states: a style used by a node must have a native
    /// meaning equal to its web meaning under every condition.</summary>
    private sealed class Validator(ResolvedStyleSheet sheet, NativeStyleOptions options,
        List<LfDiagnostic> diagnostics)
    {
        private readonly HashSet<(string Style, NodeRole Role)> _checked = new();

        public void Visit(Node node, NodeKind? parentKind, string path)
        {
            if (!NodeRoles.IsSupported(node.Kind))
            {
                diagnostics.Add(NativeStyleDiagnostics.OnNode(NativeStyleDiagnostics.UnsupportedKind, path,
                    $"`{node.Kind}` has no shared web/native mapping yet",
                    "use Box, Text, Heading, Paragraph, Link, Image, List, ListItem or Divider"));
                return;
            }

            NodeRole role = NodeRoles.Of(node.Kind, parentKind);
            ResolvedStyle? style = StyleOf(node, path);
            if (style is not null && _checked.Add((style.Name, role)))
            {
                ValidateStyle(sheet, style, role, path, options, diagnostics);
            }

            // Vertical margins inside block containers need no check: LilyFrame.Layout and the Rust core collapse
            // them as CSS 2.1 §8.3.1 does (docs/rust-ui-layout-conformance.md).
            for (int index = 0; index < node.Children.Length; index++)
            {
                Visit(node.Children[index], node.Kind, ChildPath(path, index));
            }
        }

        private ResolvedStyle? StyleOf(Node node, string path)
        {
            if (node.Styles.Length > 1)
            {
                diagnostics.Add(NativeStyleDiagnostics.OnNode(NativeStyleDiagnostics.MultipleStyles, path,
                    $"the node references {node.Styles.Length} styles ({string.Join(", ", node.Styles)})",
                    $"declare `style combined extends {node.Styles[0]} {{ … }}` and reference that one style"));
                return null;
            }

            if (node.Styles.IsEmpty)
            {
                return null;
            }

            ResolvedStyle? style = sheet.FindStyle(node.Styles[0]);
            if (style is null)
            {
                string? suggestion = Suggestions.Best(node.Styles[0], sheet.Styles.Select(item => item.Name));
                diagnostics.Add(NativeStyleDiagnostics.OnNode(NativeStyleDiagnostics.UnknownStyle, path,
                    $"style `{node.Styles[0]}` is not declared in the .moss sheet",
                    suggestion is null
                        ? "declare the style or remove the reference"
                        : $"did you mean `{suggestion}`?"));
            }

            return style;
        }

        /// <summary>Checks every declaration of every condition of a style for a role.</summary>
        public static void ValidateStyle(ResolvedStyleSheet sheet, ResolvedStyle style, NodeRole role, string path,
            NativeStyleOptions options, List<LfDiagnostic> diagnostics)
        {
            // The base's blocks, and every block a variant, an option or a `when` can add: any of them can apply.
            IEnumerable<ResolvedBlock> blocks = style.Blocks
                .Concat(style.Variants.SelectMany(variant => variant.Blocks
                    .Concat(variant.Options.SelectMany(option => option.Blocks))))
                .Concat(style.Combinations.SelectMany(combination => combination.Blocks));
            foreach (ResolvedBlock block in blocks)
            {
                if (block.Condition.IsWebOnly && !block.Declarations.IsEmpty)
                {
                    // Reported once for the block; its declarations never apply natively.
                    diagnostics.Add(NativeStyleDiagnostics.At(NativeStyleDiagnostics.UnsupportedCondition,
                        sheet.Source.Locate(block.Declarations[0].Span),
                        $"{path}: style `{style.Name}` under {block.Condition.Key}: only a browser evaluates this "
                        + "condition",
                        "keep it for the web, or express it with a variant the host turns on"));
                    continue;
                }

                foreach (ResolvedDeclaration declaration in block.Declarations)
                {
                    (MossDiagnosticDescriptor Descriptor, string Message, string Help)? problem =
                        Check(declaration, role, options);
                    if (problem is { } found)
                    {
                        string where = block.Condition.IsBase ? "" : " under " + block.Condition.Key;
                        diagnostics.Add(NativeStyleDiagnostics.At(found.Descriptor,
                            sheet.Source.Locate(declaration.Span),
                            $"{path}: style `{style.Name}`{where}: {found.Message}", found.Help));
                    }
                }
            }
        }

        private static (MossDiagnosticDescriptor, string, string)? Check(ResolvedDeclaration declaration,
            NodeRole role, NativeStyleOptions options)
        {
            string name = declaration.Property.MossName;
            NativePropertyMapping? mapping = NativePropertyMap.Find(declaration.Property.Name);
            if (mapping is null)
            {
                return (NativeStyleDiagnostics.WebOnlyProperty, $"`{name}` is web-only (Tier 2)",
                    "remove it from styles used on native pages, or keep this page web-only");
            }

            if (role == NodeRole.InlineRun && !mapping.OnInlineRun)
            {
                return (NativeStyleDiagnostics.InlineRunProperty,
                    $"`{name}` cannot apply to a Text or Link inside text",
                    "move the box properties to the text node itself, or make the run a separate Text block");
            }

            StyleValue value = declaration.Value;
            if (value is RawCssValue raw)
            {
                return (NativeStyleDiagnostics.UnsupportedValue,
                    $"`{name}: {raw.Css}` is resolved by the browser at run time",
                    "var(), env(), calc() and the CSS-wide keywords have no native value; give the styles of " +
                    "native pages a value known at build time");
            }

            if (value is KeywordValue reported
                && NativePropertyMap.IsReported(declaration.Property.Name, reported.Keyword))
            {
                return (NativeStyleDiagnostics.UnsupportedValue,
                    $"`{name}: {reported.Keyword}` has no native equivalent yet",
                    "use a value the native renderer has, or keep this style on web pages only");
            }

            if (role == NodeRole.TextBlock && declaration.Property.Name == "display"
                && value is KeywordValue { Keyword: "flex" })
            {
                return (NativeStyleDiagnostics.TextFlexContainer, "`display: flex` on a text node",
                    "wrap the text in a Box and lay out the Box, or remove `display: flex`");
            }

            if (value is KeywordValue { Keyword: "baseline" })
            {
                return (NativeStyleDiagnostics.UnsupportedValue, $"`{name}: baseline` has no native text baseline",
                    "use flex-start, center or flex-end");
            }

            if (value is CornersValue corners && new[]
                    { corners.TopLeft, corners.TopRight, corners.BottomRight, corners.BottomLeft }
                    .Any(length => length.Unit == Values.LengthUnit.Percent))
            {
                return (NativeStyleDiagnostics.UnsupportedValue,
                    "a percentage radius is elliptical on the web; native corners have one radius",
                    "use a length such as `999px` for pill shapes");
            }

            if (value is LinearGradientValue gradient && gradient.Stops.Any(stop => stop.Position is { } position
                    && position.Unit != Values.LengthUnit.Percent && position.Value != 0))
            {
                return (NativeStyleDiagnostics.UnsupportedValue,
                    "an absolute gradient stop position depends on the laid-out gradient line",
                    "write gradient stop positions as percentages");
            }

            if (options.ZeroAdvance is null && LengthsOf(value).Any(length => length.Unit == Values.LengthUnit.Ch))
            {
                return (NativeStyleDiagnostics.FontMetricsRequired, $"`{name}` uses ch",
                    "pass NativeStyleOptions.ZeroAdvance from the host font system, or use em or rem");
            }

            return null;
        }

        private static IEnumerable<MossLength> LengthsOf(StyleValue value) => value switch
        {
            LengthValue length => new[] { length.Length },
            EdgesValue edges => new[] { edges.Top, edges.Right, edges.Bottom, edges.Left },
            CornersValue corners => new[] { corners.TopLeft, corners.TopRight, corners.BottomRight,
                corners.BottomLeft },
            GapValue gap => new[] { gap.Row, gap.Column },
            StrokeValue stroke => stroke.Offset is { } offset ? new[] { stroke.Width, offset } : new[] { stroke.Width },
            ShadowListValue shadows => shadows.Layers.SelectMany(layer =>
                new[] { layer.X, layer.Y, layer.Blur, layer.Spread }),
            LinearGradientValue gradient => gradient.Stops
                .Select(stop => stop.Position).OfType<MossLength>(),
            _ => Array.Empty<MossLength>(),
        };
    }

    /// <summary>Formats a resolved tree as text, one node per line (tests and tooling).</summary>
    public static string Dump(NativeNode root)
    {
        ArgumentNullException.ThrowIfNull(root);
        StringBuilder builder = new StringBuilder();
        Append(root, 0);
        return builder.ToString();

        void Append(NativeNode node, int depth)
        {
            builder.Append(' ', depth * 2).Append(node.Path).Append(' ').Append(node.Node.Kind).Append(' ')
                .Append(node.Role).Append(' ').Append(node.StyleName ?? "-").Append('\n');
            foreach (NativeNode child in node.Children)
            {
                Append(child, depth + 1);
            }
        }
    }
}
