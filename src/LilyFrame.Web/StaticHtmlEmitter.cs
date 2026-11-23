using System.Collections.Immutable;
using System.Text;
using System.Text.Encodings.Web;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Model.Nodes;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Moss.Semantics;
using LilyFrame.Web.Diagnostics;

namespace LilyFrame.Web;

/// <summary>
/// Emits a deliberately constrained static HTML fragment from LilyFrame's typed node model. This is not a general
/// HTML renderer: unsupported kinds, features, and values produce errors and no HTML is returned.
/// </summary>
public static partial class StaticHtmlEmitter
{
    /// <summary>Maximum number of node levels accepted; the root node has depth one.</summary>
    public const int MaximumNodeDepth = 128;

    /// <summary>Maximum number of node occurrences accepted in one tree.</summary>
    public const int MaximumNodeCount = 100_000;

    private static readonly ImmutableHashSet<string> COMMON_PROPS = ImmutableHashSet.Create(StringComparer.Ordinal,
        "id", "hidden");

    private static readonly ImmutableDictionary<NodeKind, NodeEmissionDefinition> SUPPORTED_KINDS =
        new Dictionary<NodeKind, NodeEmissionDefinition>
        {
            [NodeKind.Box] = Define("div", TagStrategy.Fixed, isVoid: false),
            [NodeKind.Text] = Define("span", TagStrategy.Fixed, isVoid: false, "text"),
            [NodeKind.Heading] = Define("h", TagStrategy.Heading, isVoid: false, "level", "text"),
            [NodeKind.Paragraph] = Define("p", TagStrategy.Fixed, isVoid: false, "text"),
            [NodeKind.Link] = Define("a", TagStrategy.Fixed, isVoid: false, "href", "text", "external", "label"),
            [NodeKind.Image] = Define("img", TagStrategy.Fixed, isVoid: true, "src", "alt", "decorative"),
            [NodeKind.List] = Define("ul", TagStrategy.List, isVoid: false, "ordered"),
            [NodeKind.ListItem] = Define("li", TagStrategy.Fixed, isVoid: false),
            [NodeKind.Divider] = Define("hr", TagStrategy.Fixed, isVoid: true),
            // A plain iframe: the browser is the web view. Its life-cycle props are the native host's only.
            [NodeKind.WebView] = Define("iframe", TagStrategy.Fixed, isVoid: false, "src", "html", "title", "keepAlive",
                "suspendAfter", "unloadAfter"),
        }.ToImmutableDictionary();

    /// <summary>
    /// Emits one complete HTML fragment for <paramref name="root"/>. Text and attribute values are HTML-encoded;
    /// URL-bearing props are separately validated against a strict scheme and path policy.
    /// </summary>
    /// <param name="root">The root of the immutable LilyFrame node tree.</param>
    /// <returns>HTML on success, or one or more diagnostics and no HTML on failure.</returns>
    /// <exception cref="ArgumentNullException"><paramref name="root"/> is null.</exception>
    public static HtmlEmissionResult Emit(Node root)
    {
        ArgumentNullException.ThrowIfNull(root);
        EmissionContext context = new EmissionContext();
        if (!context.ValidateTreeBounds(root))
        {
            return new HtmlEmissionResult(null, context.Diagnostics.ToImmutableArray());
        }

        context.EmitNode(root, parent: null, path: NodePath.Root, insideLink: false,
            ariaHiddenAncestor: false);
        ImmutableArray<LfDiagnostic> diagnostics = context.Diagnostics.ToImmutableArray();
        return diagnostics.IsEmpty
            ? new HtmlEmissionResult(context.Output.ToString(), diagnostics)
            : new HtmlEmissionResult(null, diagnostics);
    }

    private static NodeEmissionDefinition Define(string tag, TagStrategy strategy, bool isVoid,
        params string[] kindProps)
    {
        return new NodeEmissionDefinition(tag, strategy, isVoid,
            COMMON_PROPS.Union(kindProps).ToImmutableHashSet(StringComparer.Ordinal));
    }

    private enum TagStrategy
    {
        Fixed,
        Heading,
        List,
    }

    private sealed record NodeEmissionDefinition(
        string Tag,
        TagStrategy TagStrategy,
        bool IsVoid,
        ImmutableHashSet<string> SupportedProps);

    /// <summary>Linked node path; materialize the full string only when a diagnostic is produced.</summary>
    private sealed class NodePath
    {
        private NodePath(NodePath? parent, int index, int depth)
        {
            Parent = parent;
            Index = index;
            Depth = depth;
        }

        public static NodePath Root { get; } = new NodePath(null, -1, 0);

        private NodePath? Parent { get; }

        private int Index { get; }

        private int Depth { get; }

        public NodePath Child(int index) => new NodePath(this, index, Depth + 1);

        public string Format()
        {
            int[] indices = new int[Depth];
            NodePath? current = this;
            for (int position = Depth - 1; position >= 0; position--)
            {
                if (current is null)
                {
                    return "$";
                }

                indices[position] = current.Index;
                current = current.Parent;
            }

            StringBuilder result = new StringBuilder("$");
            foreach (int index in indices)
            {
                string invariantIndex = index.ToString(System.Globalization.CultureInfo.InvariantCulture);
                result.Append('[').Append(invariantIndex).Append(']');
            }

            return result.ToString();
        }
    }

    private sealed class EmissionContext
    {
        private static readonly Uri ROOT_RELATIVE_BASE = new Uri("https://lilyframe.invalid/");

        private readonly HashSet<string> _ids = new HashSet<string>(StringComparer.Ordinal);

        /// <summary>Creates a fragment context (styles rejected) or a page context (one style per node, emitted as
        /// its atomic classes).</summary>
        public EmissionContext(ResolvedStyleSheet? sheet = null, CssEmission? css = null)
        {
            Sheet = sheet;
            Css = css;
        }

        private ResolvedStyleSheet? Sheet { get; }

        private CssEmission? Css { get; }

        private sealed record TreeFrame(
            Node Node,
            NodePath Path,
            int Depth,
            bool IsExit,
            bool AriaHiddenAncestor);

        public StringBuilder Output { get; } = new StringBuilder();

        public List<LfDiagnostic> Diagnostics { get; } = new List<LfDiagnostic>();

        public bool ValidateTreeBounds(Node root)
        {
            Stack<TreeFrame> pending = new Stack<TreeFrame>();
            HashSet<Node> activeNodes = new HashSet<Node>(ReferenceEqualityComparer.Instance);
            int pendingNodeCount = 1;
            int visitedNodeCount = 0;
            pending.Push(new TreeFrame(root, NodePath.Root, 1, IsExit: false,
                AriaHiddenAncestor: false));

            while (pending.TryPop(out TreeFrame? frame))
            {
                if (frame.IsExit)
                {
                    activeNodes.Remove(frame.Node);
                    continue;
                }

                pendingNodeCount--;
                if (frame.Depth > MaximumNodeDepth)
                {
                    Add(StaticHtmlDiagnostics.ResourceLimit, frame.Path,
                        $"Tree depth exceeds the maximum of {MaximumNodeDepth} levels.",
                        "Reduce nesting; static emission limits depth before recursive validation or output.");
                    return false;
                }

                if (!activeNodes.Add(frame.Node))
                {
                    Add(StaticHtmlDiagnostics.InvalidTree, frame.Path,
                        "The node tree contains a cycle.",
                        "A LilyFrame document must be an acyclic tree.");
                    return false;
                }

                bool ariaHidden = frame.AriaHiddenAncestor
                    || (frame.Node.Props is not null && IsAriaHidden(frame.Node));
                if (ariaHidden && Enum.IsDefined(frame.Node.Kind)
                    && SUPPORTED_KINDS.ContainsKey(frame.Node.Kind)
                    && NodeKinds.Get(frame.Node.Kind).Focusable)
                {
                    Add(StaticHtmlDiagnostics.FocusableInAriaHidden, frame.Path,
                        $"Focusable `{frame.Node.Kind}` remains keyboard-focusable inside aria-hidden content.",
                        "The model's `hidden` prop maps to `aria-hidden`, which does not remove a focusable node " +
                        "from tab order.");
                    return false;
                }

                visitedNodeCount++;
                pending.Push(frame with { IsExit = true });
                if (frame.Node.Children.IsDefault)
                {
                    Add(StaticHtmlDiagnostics.InvalidTree, frame.Path,
                        "The node has a default, uninitialized child list.",
                        "Construct children through Node.WithChildren.");
                    return false;
                }

                ImmutableArray<Node> children = frame.Node.Children;
                if ((long)visitedNodeCount + pendingNodeCount + children.Length > MaximumNodeCount)
                {
                    Add(StaticHtmlDiagnostics.ResourceLimit, frame.Path,
                        $"Tree node count would exceed the maximum of {MaximumNodeCount} occurrences.",
                        "Reduce the number of nodes; static emission bounds traversal and output work.");
                    return false;
                }

                for (int index = children.Length - 1; index >= 0; index--)
                {
                    Node? child = children[index];
                    NodePath childPath = frame.Path.Child(index);
                    if (child is null)
                    {
                        Add(StaticHtmlDiagnostics.InvalidTree, childPath, "A child node is null.",
                            "Remove the null child and supply an actual LilyFrame node.");
                        return false;
                    }

                    pending.Push(new TreeFrame(child, childPath, frame.Depth + 1, IsExit: false,
                        AriaHiddenAncestor: ariaHidden));
                    pendingNodeCount++;
                }
            }

            return true;
        }

        public void EmitNode(Node node, NodeKind? parent, NodePath path, bool insideLink,
            bool ariaHiddenAncestor)
        {
            if (!Enum.IsDefined(node.Kind) || !SUPPORTED_KINDS.TryGetValue(node.Kind,
                    out NodeEmissionDefinition? definition))
            {
                Add(StaticHtmlDiagnostics.UnsupportedKind, path,
                    $"Node kind `{node.Kind}` is not supported by the static HTML emitter.",
                    "This first slice emits only the documented semantic HTML subset.");
                return;
            }

            ValidateParent(node.Kind, parent, path, insideLink);
            if (node.Props is null)
            {
                Add(StaticHtmlDiagnostics.InvalidTree, path, "The node has no property map.",
                    "Construct the node through the LilyFrame model API.");
                return;
            }

            ValidateNode(node, definition, path, ariaHiddenAncestor);

            string? tag = ResolveTag(node, definition);
            if (tag is not null)
            {
                Output.Append('<').Append(tag);
                AppendCommonAttributes(node);
                AppendKindAttributes(node);
                Output.Append('>');
            }

            ImmutableArray<Node> children = node.Children.IsDefault ? ImmutableArray<Node>.Empty : node.Children;
            if (tag is not null && !definition.IsVoid)
            {
                if (node.GetProp("text") is StringProp { Value: { } text })
                {
                    Output.Append(HtmlEncoder.Default.Encode(text));
                }
            }

            bool childInsideLink = insideLink || node.Kind == NodeKind.Link;
            bool childAriaHiddenAncestor = ariaHiddenAncestor || IsAriaHidden(node);
            for (int index = 0; index < children.Length; index++)
            {
                Node? child = children[index];
                NodePath childPath = path.Child(index);
                if (child is null)
                {
                    Add(StaticHtmlDiagnostics.InvalidTree, childPath, "A child node is null.",
                        "Remove the null child and supply an actual LilyFrame node.");
                    continue;
                }

                ValidateModelChildPolicy(node.Kind, child.Kind, childPath);
                EmitNode(child, node.Kind, childPath, childInsideLink, childAriaHiddenAncestor);
            }

            if (tag is not null && !definition.IsVoid)
            {
                Output.Append("</").Append(tag).Append('>');
            }
        }

        private void ValidateNode(Node node, NodeEmissionDefinition definition, NodePath path,
            bool ariaHiddenAncestor)
        {
            if (node.Key is not null)
            {
                Add(StaticHtmlDiagnostics.UnsupportedFeature, path,
                    "Stable node keys are not emitted in static HTML.",
                    "Keys are for reconciliation; remove the key for this static fragment or use an emitter " +
                    "that supports reconciliation.");
            }

            if (Sheet is null && (node.Styles.IsDefault || !node.Styles.IsEmpty))
            {
                Add(StaticHtmlDiagnostics.UnsupportedFeature, path,
                    "Named MOSS styles are not supported by fragment emission.",
                    "Remove the styles, or emit a page with StaticHtmlEmitter.EmitPage and its MOSS stylesheet.");
            }
            else if (Sheet is not null)
            {
                ValidateStyleReference(node, path);
            }

            if (node.Handlers is null || !node.Handlers.IsEmpty)
            {
                Add(StaticHtmlDiagnostics.UnsupportedFeature, path,
                    "Event handlers are not supported by static HTML emission.",
                    "Remove the handlers; this emitter never creates inline scripts or event attributes.");
            }

            foreach (KeyValuePair<string, PropValue> property in node.Props)
            {
                PropSpec? spec = node.Info.FindProp(property.Key);
                if (!definition.SupportedProps.Contains(property.Key))
                {
                    string why = spec is null
                        ? "The property is not declared for this node kind."
                        : "The model declares this property, but this HTML slice has no tested mapping for it.";
                    Add(StaticHtmlDiagnostics.UnsupportedFeature, path,
                        $"Property `{property.Key}` on `{node.Kind}` is not supported.", why);
                    continue;
                }

                if (spec is null || !IsValidValue(spec, property.Value))
                {
                    Add(StaticHtmlDiagnostics.InvalidProperty, path,
                        $"Property `{property.Key}` on `{node.Kind}` has an invalid value.",
                        spec is null
                            ? "The node property is not declared by the model."
                            : $"Expected a {spec.Type} value satisfying the declared constraints.");
                    continue;
                }

                ValidatePropertyValue(property.Key, property.Value, path);
            }

            foreach (PropSpec required in node.Info.Props.Where(property => property.Required))
            {
                if (!node.Props.ContainsKey(required.Name))
                {
                    Add(StaticHtmlDiagnostics.InvalidProperty, path,
                        $"Required property `{required.Name}` is missing from `{node.Kind}`.",
                        "The HTML element cannot be emitted with its required semantic property omitted.");
                }
            }

            if (node.Children.IsDefault)
            {
                Add(StaticHtmlDiagnostics.InvalidTree, path, "The node has a default, uninitialized child list.",
                    "Construct children through Node.WithChildren.");
            }

            bool ariaHidden = ariaHiddenAncestor || IsAriaHidden(node);
            if (!ariaHidden && node.Kind == NodeKind.Link && !HasAccessibleText(node)
                && node.GetProp("label") is not StringProp { Value: { Length: > 0 } })
            {
                Add(StaticHtmlDiagnostics.Accessibility, path, "A link needs nonempty text or an accessible label.",
                    "Add visible text with the `text` property or Text child, or provide a nonempty `label`.");
            }
            else if (!ariaHidden && node.Kind == NodeKind.Heading && !HasAccessibleText(node))
            {
                Add(StaticHtmlDiagnostics.Accessibility, path, "A heading needs nonempty text content.",
                    "Add visible text with the `text` property or a Text child.");
            }

            if (node.Kind == NodeKind.Image)
            {
                ValidateImageAlternative(node, path);
            }
        }

        private void ValidatePropertyValue(string name, PropValue value, NodePath path)
        {
            if (name == "id" && value is StringProp id)
            {
                if (!IsSafeId(id.Value) || !_ids.Add(id.Value))
                {
                    Add(StaticHtmlDiagnostics.InvalidId, path,
                        !IsSafeId(id.Value)
                            ? "The id is outside the static emitter's safe identifier subset."
                            : $"The id `{id.Value}` is duplicated in this fragment.",
                        "HTML ids must be unique, and this first slice accepts only a conservative ASCII " +
                        "identifier subset.");
                }
            }
            else if (name == "label" && value is StringProp label && string.IsNullOrWhiteSpace(label.Value))
            {
                Add(StaticHtmlDiagnostics.Accessibility, path, "An accessible label cannot be empty or whitespace.",
                    "Use visible text, omit the label, or provide a meaningful nonempty label.");
            }
            else if (name is "href" or "src" && value is StringProp uri && !IsSafeUri(uri.Value))
            {
                Add(StaticHtmlDiagnostics.UnsafeUri, path,
                    $"Property `{name}` does not satisfy the static emitter's URL policy.",
                    "Only HTTPS absolute URLs and single-slash root-relative paths are accepted; script, data, " +
                    "protocol-relative, and malformed URLs are rejected.");
            }
        }

        private void ValidateImageAlternative(Node node, NodePath path)
        {
            bool decorative = node.GetProp("decorative") is BoolProp { Value: true };
            StringProp? alt = node.GetProp("alt") as StringProp;
            if (decorative)
            {
                if (alt is not null && !string.IsNullOrEmpty(alt.Value))
                {
                    Add(StaticHtmlDiagnostics.Accessibility, path,
                        "A decorative image cannot also have nonempty alternative text.",
                        "Remove `alt` or provide meaningful alt text and set `decorative` to false.");
                }
            }
            else if (alt is null || string.IsNullOrWhiteSpace(alt.Value))
            {
                Add(StaticHtmlDiagnostics.Accessibility, path,
                    "A non-decorative image needs nonempty alternative text.",
                    "Provide a meaningful `alt` value, or set `decorative` to true for an image with no information.");
            }
        }

        private void ValidateParent(NodeKind kind, NodeKind? parent, NodePath path, bool insideLink)
        {
            if (kind == NodeKind.ListItem && parent != NodeKind.List)
            {
                Add(StaticHtmlDiagnostics.InvalidTree, path,
                    "A ListItem must be a direct child of a List.",
                    "Place the ListItem directly under a List node.");
            }

            if (kind == NodeKind.Link && insideLink)
            {
                Add(StaticHtmlDiagnostics.InvalidTree, path,
                    "Links cannot be nested inside another link.",
                    "Keep each anchor outside every other anchor, including through intermediate Text nodes.");
            }

            if (parent is { } parentKind && !IsValidHtmlChild(parentKind, kind))
            {
                Add(StaticHtmlDiagnostics.InvalidTree, path,
                    $"`{kind}` is not valid content inside `{parentKind}` for this HTML subset.",
                    "Rearrange the tree to satisfy both the LilyFrame child policy and the HTML content model.");
            }
        }

        private void ValidateModelChildPolicy(NodeKind parent, NodeKind child, NodePath path)
        {
            ChildPolicy policy = NodeKinds.Get(parent).Children;
            bool allowed = policy switch
            {
                ChildPolicy.Any => true,
                ChildPolicy.None => false,
                ChildPolicy.Inline => child is NodeKind.Text or NodeKind.Link,
                ChildPolicy.ListItemsOnly => child == NodeKind.ListItem,
                _ => false,
            };
            if (!allowed)
            {
                Add(StaticHtmlDiagnostics.InvalidTree, path,
                    $"`{parent}` does not allow a `{child}` child under its LilyFrame child policy.",
                    "Use a child kind permitted by NodeKinds for this parent.");
            }
        }

        private static bool IsValidHtmlChild(NodeKind parent, NodeKind child)
        {
            if (parent == NodeKind.List)
            {
                return child == NodeKind.ListItem;
            }

            if (child == NodeKind.ListItem)
            {
                return false;
            }

            if (parent is NodeKind.Text or NodeKind.Heading or NodeKind.Paragraph or NodeKind.Link)
            {
                return child is NodeKind.Text or NodeKind.Link;
            }

            if (parent is NodeKind.Image or NodeKind.Divider)
            {
                return false;
            }

            return true;
        }

        private string? ResolveTag(Node node, NodeEmissionDefinition definition)
        {
            if (definition.TagStrategy == TagStrategy.Heading)
            {
                return node.GetProp("level") is NumberProp { Value: >= 1 and <= 6 } level
                    && Math.Truncate(level.Value) == level.Value
                    ? "h" + ((int)level.Value).ToString(System.Globalization.CultureInfo.InvariantCulture)
                    : null;
            }

            if (definition.TagStrategy == TagStrategy.List)
            {
                return node.GetProp("ordered") is BoolProp { Value: true } ? "ol" : "ul";
            }

            return definition.Tag;
        }

        private void ValidateStyleReference(Node node, NodePath path)
        {
            if (node.Styles.IsDefault)
            {
                Add(StaticHtmlDiagnostics.InvalidTree, path, "The node has a default, uninitialized style list.",
                    "Construct styles through Node.WithStyles.");
            }
            else if (node.Styles.Length > 1)
            {
                Add(StaticHtmlPageDiagnostics.MultipleStyles, path,
                    $"The node references {node.Styles.Length} MOSS styles ({string.Join(", ", node.Styles)}).",
                    "Atomic classes of several styles apply in stylesheet order, not in the node's style order, so " +
                    "the page would not mean what the style list says. Compose the styles in .moss with `extends`.");
            }
            else if (node.Styles.Length == 1 && Sheet is { } sheet && sheet.FindStyle(node.Styles[0]) is null)
            {
                Add(StaticHtmlPageDiagnostics.UnknownStyle, path,
                    $"Style `{node.Styles[0]}` is not declared in the MOSS stylesheet.",
                    "A node's style name must refer to a `style` of the compiled .moss sheet.");
            }
        }

        private void AppendCommonAttributes(Node node)
        {
            if (Css is not null && !node.Styles.IsDefault && node.Styles.Length == 1)
            {
                ImmutableArray<string> classes = Css.ClassesFor(node.Styles[0]);
                if (!classes.IsEmpty)
                {
                    AppendAttribute("class", string.Join(" ", classes));
                }
            }

            if (node.GetProp("id") is StringProp id && IsSafeId(id.Value))
            {
                AppendAttribute("id", id.Value);
            }

            if (node.Kind == NodeKind.Link && node.GetProp("label") is StringProp label
                && !string.IsNullOrWhiteSpace(label.Value))
            {
                AppendAttribute("aria-label", label.Value);
            }

            if (node.GetProp("hidden") is BoolProp { Value: true })
            {
                AppendAttribute("aria-hidden", "true");
            }
        }

        private void AppendKindAttributes(Node node)
        {
            if (node.Kind == NodeKind.Link)
            {
                if (node.GetProp("href") is StringProp href && IsSafeUri(href.Value))
                {
                    AppendAttribute("href", href.Value);
                }

                if (node.GetProp("external") is BoolProp { Value: true })
                {
                    AppendAttribute("target", "_blank");
                    AppendAttribute("rel", "noopener noreferrer");
                }
            }
            else if (node.Kind == NodeKind.Image)
            {
                if (node.GetProp("src") is StringProp src && IsSafeUri(src.Value))
                {
                    AppendAttribute("src", src.Value);
                }

                string alt = node.GetProp("decorative") is BoolProp { Value: true }
                    ? string.Empty
                    : node.GetProp("alt") is StringProp imageAlt ? imageAlt.Value : string.Empty;
                AppendAttribute("alt", alt);
            }
            else if (node.Kind == NodeKind.WebView)
            {
                // Its page given as text wins over its address, as srcdoc does over src.
                if (node.GetProp("html") is StringProp html)
                {
                    AppendAttribute("srcdoc", html.Value);
                }
                else if (node.GetProp("src") is StringProp src && IsSafeUri(src.Value))
                {
                    AppendAttribute("src", src.Value);
                }

                if (node.GetProp("title") is StringProp title && !string.IsNullOrWhiteSpace(title.Value))
                {
                    AppendAttribute("title", title.Value);
                }

                // Loaded when it nears the screen, as the native view starts only when shown.
                AppendAttribute("loading", "lazy");
            }
        }

        private void AppendAttribute(string name, string value)
        {
            // Names are emitter-owned constants; only values come from the node and are HTML-encoded.
            Output.Append(' ').Append(name).Append("=\"")
                .Append(HtmlEncoder.Default.Encode(value)).Append('"');
        }

        private static bool IsValidValue(PropSpec spec, PropValue? value)
        {
            if (value is null)
            {
                return false;
            }

            return spec.Type switch
            {
                PropType.String => value is StringProp { Value: not null } text
                    && (spec.AllowedValues.IsDefaultOrEmpty
                        || spec.AllowedValues.Contains(text.Value, StringComparer.Ordinal)),
                PropType.Bool => value is BoolProp,
                PropType.Number => value is NumberProp number && double.IsFinite(number.Value)
                    && (spec.Min is not { } numberMin || number.Value >= numberMin)
                    && (spec.Max is not { } numberMax || number.Value <= numberMax),
                PropType.Integer => value is NumberProp integer && double.IsFinite(integer.Value)
                    && Math.Truncate(integer.Value) == integer.Value
                    && (spec.Min is not { } integerMin || integer.Value >= integerMin)
                    && (spec.Max is not { } integerMax || integer.Value <= integerMax),
                _ => false,
            };
        }

        // Called only after the iterative bounds preflight has capped recursive tree depth.
        private static bool HasAccessibleText(Node node)
        {
            if (IsAriaHidden(node))
            {
                return false;
            }

            if (node.GetProp("text") is StringProp { Value: { } text } && !string.IsNullOrWhiteSpace(text))
            {
                return true;
            }

            return !node.Children.IsDefault
                && node.Children.Any(child => child is not null && HasAccessibleText(child));
        }

        private static bool IsAriaHidden(Node node) => node.GetProp("hidden") is BoolProp { Value: true };

        private static bool IsSafeId(string? value)
        {
            if (string.IsNullOrEmpty(value) || !IsAsciiLetter(value[0]))
            {
                return false;
            }

            return value.Skip(1).All(character => IsAsciiLetter(character) || character is >= '0' and <= '9'
                or '-' or '_');
        }

        private static bool IsAsciiLetter(char character) => character is >= 'A' and <= 'Z' or >= 'a' and <= 'z';

        internal static bool IsSafeUri(string? value)
        {
            if (string.IsNullOrWhiteSpace(value) || value.Any(character => char.IsControl(character)
                || char.IsWhiteSpace(character) || character is '\\' or '"' or '\'' or '<' or '>'))
            {
                return false;
            }

            if (!HasValidPercentEscapes(value))
            {
                return false;
            }

            if (value.StartsWith("/", StringComparison.Ordinal))
            {
                return !value.StartsWith("//", StringComparison.Ordinal)
                    && Uri.TryCreate(ROOT_RELATIVE_BASE, value, out Uri? relative)
                    && relative.Scheme == Uri.UriSchemeHttps
                    && string.Equals(relative.Host, ROOT_RELATIVE_BASE.Host, StringComparison.OrdinalIgnoreCase);
            }

            return value.StartsWith("https://", StringComparison.OrdinalIgnoreCase)
                && Uri.TryCreate(value, UriKind.Absolute, out Uri? absolute)
                && absolute.Scheme == Uri.UriSchemeHttps
                && !string.IsNullOrEmpty(absolute.Host)
                && string.IsNullOrEmpty(absolute.UserInfo)
                && absolute.IsWellFormedOriginalString();
        }

        private static bool HasValidPercentEscapes(string value)
        {
            for (int index = 0; index < value.Length; index++)
            {
                if (value[index] != '%')
                {
                    continue;
                }

                if (index + 2 >= value.Length || !Uri.IsHexDigit(value[index + 1]) || !Uri.IsHexDigit(value[index + 2]))
                {
                    return false;
                }

                index += 2;
            }

            return true;
        }

        private void Add(string code, NodePath path, string message, string why)
        {
            Diagnostics.Add(StaticHtmlDiagnostics.Create(code, path.Format(), message, why));
        }
    }
}
