using System.Collections.Immutable;
using System.Globalization;
using LilyFrame.Layout;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Model.Nodes;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Native;
using LilyFrame.Style.Page;
using LilyFrame.UI.Interop;
using LayoutLength = LilyFrame.Layout.Length;

namespace LilyFrame.Style.Core;

/// <summary>A font face the host shared with the document (<see cref="RustUiDocument.AddFont"/>).</summary>
/// <param name="Family">The family name MOSS styles name (<c>Inter</c>, <c>Courier New</c>, or a generic such as
/// <c>sans-serif</c> the host maps); compared ignoring ASCII case.</param>
/// <param name="Weight">The face's weight, 100 to 900.</param>
/// <param name="Font">The document's number for the face.</param>
public sealed record CoreFontFace(string Family, int Weight, uint Font);

/// <summary>Options of <see cref="NativeCoreBridge.BuildInsertBatch"/>.</summary>
public sealed record CoreBridgeOptions
{
    /// <summary>No fonts and no scrollbars.</summary>
    public static CoreBridgeOptions Default { get; } = new CoreBridgeOptions();

    /// <summary>The faces text leaves can be set in.</summary>
    public ImmutableArray<CoreFontFace> Fonts { get; init; } = ImmutableArray<CoreFontFace>.Empty;

    /// <summary>
    /// The platform's scrollbar width, reserved by <c>overflow: scroll</c> and <c>auto</c> boxes (document ABI 9).
    /// 0, the default, is overlay scrollbars (and what <see cref="LayoutEngine"/>, which has no scrollbars, lays out).
    /// </summary>
    public double ScrollbarWidth { get; init; }
}

/// <summary>Who takes care of a value the core does not carry.</summary>
public enum CoreGapHandling
{
    /// <summary>The host draws it at the node's box from the native style (outline, shadows, underline).</summary>
    HostDraws,

    /// <summary>The host applies it from the native style (cursor, transitions).</summary>
    HostHandles,

    /// <summary>Nobody yet: the page differs from the web for this value.</summary>
    NotCarried,
}

/// <summary>One value of one node that the core does not carry.</summary>
/// <param name="Path">The node path (<c>$[0][2]</c>).</param>
/// <param name="Field">The CSS name of the value (<c>box-shadow</c>, <c>opacity</c>…).</param>
/// <param name="Handling">Who takes care of it.</param>
/// <param name="Detail">What the value is.</param>
public sealed record CoreGap(string Path, string Field, CoreGapHandling Handling, string Detail);

/// <summary>An insert operation of a batch and the node it creates.</summary>
/// <param name="Operation">Its index in <see cref="CoreBatch.Operations"/>.</param>
/// <param name="Node">The resolved node, or null for the page box (operation 0).</param>
/// <param name="Path">The node path, or <see cref="NativeLayoutTree.PageBoxId"/> for the page box.</param>
/// <param name="ContentKey">For an image, the key the document passes to the host's <see cref="IUiMeasurer"/> and
/// paints as <see cref="UiPaintKind.Content"/>; 0 otherwise.</param>
public sealed record CoreNodeEntry(int Operation, NativeNode? Node, string Path, ulong ContentKey);

/// <summary>
/// The bridge from a resolved MOSS page (<see cref="NativeStyleTree"/>) to the Rust core's retained document: one
/// insert batch whose root is the page box, sized to the viewport, holding the root node. Every
/// <see cref="LayoutStyle"/> field maps one to one; the core's paint carries the background and border colours, corner
/// radii and text colour; text blocks become the core's text leaves (their text, font size, line height, letter
/// spacing and the face chosen by family and weight); images become measured leaves the host sizes and draws; Links
/// take focus in tab order and every node gets its role. Values the core does not carry are reported, never dropped.
/// </summary>
public static class NativeCoreBridge
{
    /// <summary>
    /// The core style of a native style: every layout field, and the paint the core draws (background colour,
    /// border colour, radii, text colour). Content and semantics are left as <see cref="UiStyle.Initial"/> has them.
    /// A gradient background has no core colour (0, transparent); a border whose style is none has colour 0.
    /// </summary>
    public static UiStyle ToUiStyle(NativeStyle style, double scrollbarWidth = 0)
    {
        ArgumentNullException.ThrowIfNull(style);
        if (!double.IsFinite(scrollbarWidth) || scrollbarWidth < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(scrollbarWidth), scrollbarWidth,
                "The scrollbar width is finite and nonnegative.");
        }

        LayoutStyle layout = style.Layout;
        UiStyle ui = UiStyle.Initial;
        // Each Ui* enumeration lists LilyFrame.Layout's members in declaration order (the document ABI's contract),
        // so the values convert by number; the tests check the names.
        ui.Display = (UiDisplay)layout.Display;
        ui.Direction = (UiFlexDirection)layout.Direction;
        ui.Wrap = (UiFlexWrap)layout.Wrap;
        ui.JustifyContent = (UiJustifyContent)layout.JustifyContent;
        ui.AlignItems = (UiAlign)layout.AlignItems;
        ui.AlignSelf = (UiAlign)layout.AlignSelf;
        ui.AlignContent = (UiAlignContent)layout.AlignContent;
        ui.Position = (UiPosition)layout.Position;
        ui.Overflow = (UiOverflow)layout.Overflow;
        ui.ScrollbarWidth = scrollbarWidth;
        ui.BoxSizing = (UiBoxSizing)layout.BoxSizing;
        ui.Order = layout.Order;
        ui.Grow = layout.Grow;
        ui.Shrink = layout.Shrink;
        ui.AspectRatio = layout.AspectRatio ?? 0;
        ui.Basis = Length(layout.Basis);
        ui.Width = Length(layout.Width);
        ui.Height = Length(layout.Height);
        ui.MinWidth = Length(layout.MinWidth);
        ui.MinHeight = Length(layout.MinHeight);
        ui.MaxWidth = Length(layout.MaxWidth);
        ui.MaxHeight = Length(layout.MaxHeight);
        ui.RowGap = Length(layout.RowGap);
        ui.ColumnGap = Length(layout.ColumnGap);
        ui.Padding = Edges(layout.Padding);
        ui.Margin = Edges(layout.Margin);
        ui.Inset = Edges(layout.Inset);
        ui.Border = new UiEdges(layout.Border.Left, layout.Border.Top, layout.Border.Right, layout.Border.Bottom);
        ui.Rgba = style.Box.Background is { Color: { } color } ? NativeColors.ToRgba(color) : 0;
        ui.BorderRgba = style.Box.Border.Style == NativeLineStyle.None
            ? 0
            : NativeColors.ToRgba(style.Box.Border.Color);
        ui.Radii = new UiCorners(style.Box.Radius.TopLeft, style.Box.Radius.TopRight, style.Box.Radius.BottomRight,
            style.Box.Radius.BottomLeft);
        ui.TextRgba = NativeColors.ToRgba(style.Text.Color);
        return ui;
    }

    /// <summary>The core style of the page box: <see cref="NativeStyleResolver.PageBox"/> at the viewport's width (the
    /// document lays its root out with no available size).</summary>
    public static UiStyle PageBoxStyle(NativeViewport viewport)
    {
        UiStyle ui = ToUiStyle(NativeStyleResolver.PageStyle(PageDefaults.Standard));
        ui.Width = UiLength.Points(viewport.Width);
        ui.TextRgba = 0;
        return ui;
    }

    /// <summary>
    /// Builds the insert batch of a resolved page for an empty document: operation 0 inserts the page box, then every
    /// node but inline runs in preorder, each under its parent. Fails closed: an error gives diagnostics and no
    /// operations. Information and warnings come with a successful batch and its <see cref="CoreBatch.Gaps"/>.
    /// </summary>
    /// <exception cref="ArgumentException">The tree was not resolved.</exception>
    public static CoreBatch BuildInsertBatch(NativeStyleTree tree, CoreBridgeOptions? options = null)
    {
        ArgumentNullException.ThrowIfNull(tree);
        if (tree.Root is null)
        {
            throw new ArgumentException("The tree has errors and no resolved root.", nameof(tree));
        }

        options ??= CoreBridgeOptions.Default;
        Builder builder = new Builder(options);
        builder.Add(-1, null, NativeLayoutTree.PageBoxId, PageBoxStyle(tree.Viewport), 0);
        builder.Visit(tree.Root, 0, 2);
        return builder.Finish();
    }

    private static UiLength Length(LayoutLength length) => length.Unit switch
    {
        Layout.LengthUnit.Auto => UiLength.Auto,
        Layout.LengthUnit.Points => UiLength.Points(length.Value),
        _ => UiLength.Percent(length.Value),
    };

    private static UiEdgeLengths Edges(EdgeLengths edges) =>
        new UiEdgeLengths(Length(edges.Left), Length(edges.Top), Length(edges.Right), Length(edges.Bottom));

    private sealed class Builder(CoreBridgeOptions options)
    {
        private const int CORE_DEPTH_LIMIT = 128;

        private readonly List<UiOperation> _operations = new List<UiOperation>();
        private readonly List<CoreNodeEntry> _entries = new List<CoreNodeEntry>();
        private readonly List<CoreGap> _gaps = new List<CoreGap>();
        private readonly List<LfDiagnostic> _errors = new List<LfDiagnostic>();
        private readonly UiBatchText _text = new UiBatchText();
        private ulong _nextContent = 1;

        public void Add(int parent, NativeNode? node, string path, in UiStyle style, ulong content)
        {
            _operations.Add(UiOperation.Insert(parent < 0 ? UiNodeRef.None : UiNodeRef.Inserted(parent), style));
            _entries.Add(new CoreNodeEntry(_operations.Count - 1, node, path, content));
        }

        public void Visit(NativeNode node, int parent, int depth)
        {
            if (depth > CORE_DEPTH_LIMIT)
            {
                Error(CoreBridgeDiagnostics.CoreLimit, node.Path,
                    $"the node is at level {depth}, past the core's {CORE_DEPTH_LIMIT} (the page box is level 1)",
                    "flatten the tree by one level");
                return;
            }

            UiStyle style = ToUiStyle(node.Style, ScrollbarWidth(node.Style));
            BoxGaps(node);
            Semantics(node, ref style);
            ulong content = 0;
            if (node.Role == NodeRole.TextBlock)
            {
                Text(node, ref style);
            }
            else if (node.Role == NodeRole.Image)
            {
                style.ContentKind = UiContentKind.Measured;
                style.Content = content = _nextContent++;
            }
            else if (node.Node.Kind == NodeKind.WebView)
            {
                // A replaced box, as an iframe is: 300 x 150 when its style gives it no size (Chromium's). The host's
                // web view module draws the page in it.
                if (style.Width.Unit == UiLengthUnit.Auto)
                {
                    style.Width = UiLength.Points(300);
                }

                if (style.Height.Unit == UiLengthUnit.Auto)
                {
                    style.Height = UiLength.Points(150);
                }
            }

            Add(parent, node, node.Path, style, content);
            int self = _operations.Count - 1;
            foreach (NativeNode child in node.Children)
            {
                if (child.Role != NodeRole.InlineRun)
                {
                    Visit(child, self, depth + 1);
                }
            }
        }

        public CoreBatch Finish()
        {
            ImmutableArray<LfDiagnostic> notes = _gaps
                .GroupBy(gap => (gap.Handling, gap.Field))
                .OrderBy(group => group.Key.Handling).ThenBy(group => group.Key.Field, StringComparer.Ordinal)
                .Select(group => CoreBridgeDiagnostics.OnNode(Descriptor(group.Key.Handling), group.First().Path,
                    $"`{group.Key.Field}` on {Count(group.Count())} ({group.First().Detail}" +
                    (group.Count() > 1 ? ", …" : "") + ")", Help(group.Key.Handling)))
                .ToImmutableArray();
            if (_errors.Count != 0)
            {
                return new CoreBatch(ImmutableArray<UiOperation>.Empty, new UiBatchText(),
                    ImmutableArray<CoreNodeEntry>.Empty, _gaps.ToImmutableArray(),
                    _errors.Concat(notes).ToImmutableArray());
            }

            return new CoreBatch(_operations.ToImmutableArray(), _text, _entries.ToImmutableArray(),
                _gaps.ToImmutableArray(), notes);
        }

        private double ScrollbarWidth(NativeStyle style) =>
            style.Layout.Overflow is Overflow.Scroll or Overflow.Auto ? options.ScrollbarWidth : 0;

        private void Text(NativeNode node, ref UiStyle style)
        {
            NativeTextStyle text = node.Style.Text;
            List<NativeNode> runs = new List<NativeNode>();
            CollectRuns(node, runs);
            foreach (NativeNode run in runs)
            {
                if (run.Node.Kind == NodeKind.Link)
                {
                    Error(CoreBridgeDiagnostics.InlineLink, run.Path, "a Link inside text has no node in the core",
                        "make the Link a block of its own (a child of a Box), not a run of a paragraph");
                }
                else if (!SameMetrics(text, run.Style.Text))
                {
                    Error(CoreBridgeDiagnostics.TextLayoutGap, run.Path,
                        "this run's font, size, weight, line height or letter spacing differs from its text leaf's",
                        "give the run the same text metrics as its block, or make it a block of its own");
                }
                else if (run.Style.Text.Color != text.Color)
                {
                    Gap(run.Path, "color", CoreGapHandling.NotCarried,
                        $"{run.Style.Text.Color.ToCss()} on a run; the leaf is painted {text.Color.ToCss()}");
                }
            }

            // Document ABI 11: white-space (normal or nowrap, spaces collapse in both), text-align, a line height of
            // any multiple (0 is lines of no height) or `normal` (the core reads the font's metrics), any letter spacing.
            double lineHeight = text.LineHeight.IsNormal || text.FontSize <= 0
                ? 0
                : text.LineHeightPoints / text.FontSize;
            style.WhiteSpace = text.NoWrap ? UiWhiteSpace.NoWrap : UiWhiteSpace.Normal;
            style.TextAlign = text.Align switch
            {
                NativeTextAlign.Right => UiTextAlign.End,
                NativeTextAlign.Center => UiTextAlign.Center,
                NativeTextAlign.Justify => UiTextAlign.Justify,
                _ => UiTextAlign.Start,
            };

            if (text.Ellipsis)
            {
                Gap(node.Path, "text-overflow", CoreGapHandling.NotCarried, "ellipsis");
            }

            if (text.Underline)
            {
                Gap(node.Path, "text-decoration", CoreGapHandling.HostDraws,
                    "underline under the leaf's text lines");
            }

            string content = node.Node.TextContent();
            if (content.Length == 0)
            {
                // No word: 0 x 0, as an empty box is; it needs no font.
                return;
            }

            if (Face(text) is not { } font)
            {
                Error(CoreBridgeDiagnostics.MissingFont, node.Path,
                    $"no registered face for {string.Join(", ", text.FontFamily)} at weight {text.FontWeight}",
                    options.Fonts.IsEmpty
                        ? "register the page's fonts with RustUiDocument.AddFont and pass them as "
                          + "CoreBridgeOptions.Fonts"
                        : "registered: " + string.Join(", ", options.Fonts.Select(face =>
                            $"{face.Family} {face.Weight.ToString(CultureInfo.InvariantCulture)}")));
                return;
            }

            style.SetText(font, _text.Append(content), new UiTextStyle(text.FontSize, lineHeight, text.LetterSpacing));
            // SetText reads 0 as `normal`; a multiple of 0 is lines of no height.
            style.LineHeightUnit = text.LineHeight.IsNormal ? UiLineHeightUnit.Normal : UiLineHeightUnit.Number;
        }

        private uint? Face(NativeTextStyle text)
        {
            foreach (string family in text.FontFamily)
            {
                foreach (CoreFontFace face in options.Fonts)
                {
                    if (string.Equals(face.Family.Trim(), family.Trim(), StringComparison.OrdinalIgnoreCase)
                        && face.Weight == text.FontWeight)
                    {
                        return face.Font;
                    }
                }
            }

            return null;
        }

        private static bool SameMetrics(NativeTextStyle block, NativeTextStyle run) =>
            block.FontFamily.SequenceEqual(run.FontFamily, StringComparer.Ordinal)
            && block.FontSize == run.FontSize && block.FontWeight == run.FontWeight
            && block.LineHeight.IsNormal == run.LineHeight.IsNormal
            && (block.LineHeight.IsNormal || block.LineHeightPoints == run.LineHeightPoints)
            && block.LetterSpacing == run.LetterSpacing
            && block.NoWrap == run.NoWrap;

        private static void CollectRuns(NativeNode node, List<NativeNode> runs)
        {
            foreach (NativeNode child in node.Children.Where(child => child.Role == NodeRole.InlineRun))
            {
                runs.Add(child);
                CollectRuns(child, runs);
            }
        }

        private void Semantics(NativeNode node, ref UiStyle style)
        {
            Node model = node.Node;
            style.Role = model.Kind switch
            {
                NodeKind.Link => UiRole.Link,
                NodeKind.Heading => UiRole.Heading,
                NodeKind.Text or NodeKind.Paragraph => UiRole.Text,
                NodeKind.Image when model.GetProp("decorative") is not BoolProp { Value: true } => UiRole.Image,
                NodeKind.List => UiRole.List,
                NodeKind.ListItem => UiRole.ListItem,
                NodeKind.WebView => UiRole.Group,
                _ => UiRole.None,
            };
            if (model.Kind is NodeKind.Link or NodeKind.WebView)
            {
                // An a[href] is in the sequential focus order, in tree order (tabindex 0).
                style.SetFocusable(0);
            }

            string? label = model.Kind switch
            {
                NodeKind.Link => (model.GetProp("label") as StringProp)?.Value,
                NodeKind.Image when model.GetProp("decorative") is not BoolProp { Value: true } =>
                    (model.GetProp("alt") as StringProp)?.Value,
                NodeKind.WebView => (model.GetProp("title") as StringProp ?? model.GetProp("label") as StringProp)?.Value,
                _ => null,
            };
            if (!string.IsNullOrWhiteSpace(label))
            {
                style.SetLabel(_text.Append(label));
            }

            if (model.GetProp("hidden") is BoolProp { Value: true })
            {
                style.Access |= UiAccess.Hidden;
            }

            if (model.Kind == NodeKind.Heading)
            {
                Gap(node.Path, "aria-level", CoreGapHandling.NotCarried,
                    "heading level " + Convert.ToString(model.GetProp("level"), CultureInfo.InvariantCulture));
            }
            else if (model.Kind == NodeKind.Divider)
            {
                Gap(node.Path, "role", CoreGapHandling.NotCarried, "separator");
            }
        }

        private void BoxGaps(NativeNode node)
        {
            NativeStyle style = node.Style;
            if (style.Box.Background is { Gradient: { } gradient })
            {
                Gap(node.Path, "background", CoreGapHandling.NotCarried,
                    $"a linear gradient at {Number(gradient.AngleDegrees)}deg; the core fills nothing");
            }

            if (style.Box.Border.Style is NativeLineStyle.Dashed or NativeLineStyle.Dotted or NativeLineStyle.Double)
            {
                Gap(node.Path, "border-style", CoreGapHandling.NotCarried,
                    $"{style.Box.Border.Style.ToString().ToLowerInvariant()}; the core strokes it solid");
            }

            if (!style.Box.Shadows.IsEmpty)
            {
                Gap(node.Path, "box-shadow", CoreGapHandling.HostDraws,
                    $"{style.Box.Shadows.Length.ToString(CultureInfo.InvariantCulture)} layer(s)");
            }

            if (style.Box.Outline is { } outline)
            {
                Gap(node.Path, "outline", CoreGapHandling.HostDraws,
                    $"{Number(outline.Width)}px {outline.Style.ToString().ToLowerInvariant()}, offset " +
                    $"{Number(outline.Offset)}px");
            }

            if (style.Box.Opacity < 1)
            {
                Gap(node.Path, "opacity", CoreGapHandling.NotCarried, Number(style.Box.Opacity));
            }

            if (style.Layout.Overflow is Overflow.Scroll or Overflow.Auto)
            {
                Gap(node.Path, "overflow", CoreGapHandling.NotCarried,
                    $"{style.Layout.Overflow.ToString().ToLowerInvariant()}; the core clips but does not scroll yet");
            }

            if (style.Cursor != NativeCursor.Auto)
            {
                Gap(node.Path, "cursor", CoreGapHandling.HostHandles, style.Cursor.ToString());
            }

            if (!style.Transitions.IsEmpty)
            {
                Gap(node.Path, "transition", CoreGapHandling.HostHandles,
                    string.Join(", ", style.Transitions.Select(item => item.CssProperty)));
            }
        }

        private void Gap(string path, string field, CoreGapHandling handling, string detail) =>
            _gaps.Add(new CoreGap(path, field, handling, detail));

        private void Error(MossDiagnosticDescriptor descriptor, string path, string message, string help) =>
            _errors.Add(CoreBridgeDiagnostics.OnNode(descriptor, path, message, help));

        private static MossDiagnosticDescriptor Descriptor(CoreGapHandling handling) => handling switch
        {
            CoreGapHandling.HostDraws => CoreBridgeDiagnostics.HostDraws,
            CoreGapHandling.HostHandles => CoreBridgeDiagnostics.HostHandles,
            _ => CoreBridgeDiagnostics.NotCarried,
        };

        private static string Help(CoreGapHandling handling) => handling switch
        {
            CoreGapHandling.HostDraws => "draw it from CoreBatch.Gaps and the node's NativeStyle at its core box",
            CoreGapHandling.HostHandles => "apply it from CoreBatch.Gaps and the node's NativeStyle",
            _ => "keep the page web-only for this value, or accept that the native page differs",
        };

        private static string Count(int count) => count == 1
            ? "1 node"
            : count.ToString(CultureInfo.InvariantCulture) + " nodes";

        private static string Number(double value) => Values.CssNumber.Format(value);
    }
}
