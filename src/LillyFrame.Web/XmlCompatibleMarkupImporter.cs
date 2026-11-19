using System.Collections.Immutable;
using System.Xml;
using LillyFrame.Model.Diagnostics;
using LillyFrame.Model.Nodes;
using LillyFrame.Web.Diagnostics;

namespace LillyFrame.Web;

/// <summary>
/// Parses one strictly well-formed, XML-compatible markup fragment into the small LillyFrame node subset accepted by
/// <see cref="StaticHtmlEmitter"/>. This is not an HTML5 parser and does not implement browser error recovery, CSS,
/// scripts, forms, custom elements, or DOM behaviour. The exact source is retained in every result.
/// </summary>
public static class XmlCompatibleMarkupImporter
{
    /// <summary>Maximum UTF-16 code units in a source fragment.</summary>
    public const int MaximumSourceCharacters = 1_000_000;

    /// <summary>Maximum emitted node depth, counting generated text nodes; the root has depth one.</summary>
    public const int MaximumNodeDepth = StaticHtmlEmitter.MaximumNodeDepth;

    /// <summary>Maximum imported element and text-node occurrences.</summary>
    public const int MaximumNodeCount = 10_000;

    /// <summary>
    /// Imports one XML-compatible fragment containing exactly one supported root element. Source text is never changed,
    /// including when parsing fails or a construct is unsupported.
    /// </summary>
    /// <param name="source">The original source string, retained verbatim in the result.</param>
    /// <param name="sourcePath">Optional path used in diagnostics.</param>
    /// <returns>A node only when every construct is supported and the static HTML emitter accepts it.</returns>
    /// <exception cref="ArgumentNullException"><paramref name="source"/> is null.</exception>
    public static MarkupImportResult Import(string source, string? sourcePath = null)
    {
        ArgumentNullException.ThrowIfNull(source);
        if (source.Length > MaximumSourceCharacters)
        {
            return CreateSourceLimitResult(source, sourcePath);
        }

        return new ImportContext(source, sourcePath).Parse();
    }

    private static MarkupImportResult CreateSourceLimitResult(string source, string? sourcePath)
    {
        SourceLocation location = LocationAtBoundedOffset(source, MaximumSourceCharacters, sourcePath);
        LfDiagnostic diagnostic = MarkupImportDiagnostics.Create(MarkupImportDiagnostics.ResourceLimit, location,
            $"Source length exceeds the maximum of {MaximumSourceCharacters} UTF-16 code units.",
            "The length limit is checked before constructing the importer, line map, XML reader, or any nodes.");
        return new MarkupImportResult(source, null, ImmutableArray.Create(diagnostic));
    }

    private static SourceLocation LocationAtBoundedOffset(string source, int offset, string? sourcePath)
    {
        int line = 1;
        int column = 1;
        for (int index = 0; index < offset; index++)
        {
            if (source[index] == '\r')
            {
                if (index + 1 < offset && source[index + 1] == '\n')
                {
                    index++;
                }
                else if (index + 1 == offset && source[index + 1] == '\n')
                {
                    // The cutoff points between CR and LF; match SourceOffsetMap's position before the pair.
                    break;
                }

                line++;
                column = 1;
            }
            else if (source[index] == '\n')
            {
                line++;
                column = 1;
            }
            else
            {
                column++;
            }
        }

        return new SourceLocation(sourcePath, new TextSpan(offset, 0), line, column, line, column);
    }

    private sealed class ImportContext
    {
        private readonly string _source;
        private readonly string? _sourcePath;
        private readonly SourceOffsetMap _offsetMap;
        private readonly List<LfDiagnostic> _diagnostics = new List<LfDiagnostic>();
        private readonly Stack<ElementBuilder> _elements = new Stack<ElementBuilder>();
        private readonly Dictionary<Node, SourceLocation> _nodeLocations =
            new Dictionary<Node, SourceLocation>(ReferenceEqualityComparer.Instance);
        private Node? _root;
        private int _nodeCount;

        public ImportContext(string source, string? sourcePath)
        {
            _source = source;
            _sourcePath = sourcePath;
            _offsetMap = new SourceOffsetMap(source);
        }

        public MarkupImportResult Parse()
        {
            XmlReaderSettings settings = new XmlReaderSettings
            {
                CheckCharacters = true,
                CloseInput = true,
                ConformanceLevel = ConformanceLevel.Fragment,
                DtdProcessing = DtdProcessing.Prohibit,
                IgnoreComments = false,
                IgnoreProcessingInstructions = false,
                IgnoreWhitespace = false,
                MaxCharactersFromEntities = MaximumSourceCharacters,
                MaxCharactersInDocument = MaximumSourceCharacters,
                XmlResolver = null,
            };

            try
            {
                using StringReader input = new StringReader(_source);
                using XmlReader reader = XmlReader.Create(input, settings);
                while (reader.Read())
                {
                    if (!ReadNode(reader))
                    {
                        return Result(null);
                    }
                }
            }
            catch (XmlException exception)
            {
                SourceLocation location = LocationAt(exception.LineNumber, exception.LinePosition);
                Add(MarkupImportDiagnostics.InvalidXml, location,
                    $"XML-compatible fragment parsing failed: {exception.Message}",
                    "XmlReader reports a parser point location; the range is zero-length and is not an invented " +
                    "token span. DTD processing and external resolution are disabled.");
                return Result(null);
            }

            if (_elements.Count != 0)
            {
                Add(MarkupImportDiagnostics.InvalidXml, _elements.Peek().Location,
                    "The XML-compatible fragment ended before all elements were closed.",
                    "Close each non-void element explicitly; the importer performs no HTML error recovery.");
                return Result(null);
            }

            if (_root is null)
            {
                Add(MarkupImportDiagnostics.SemanticMismatch, _offsetMap.LocationAtOffset(0, _sourcePath),
                    "The fragment must contain exactly one supported root element.",
                    "A node tree cannot represent an empty fragment, multiple roots, or source text outside its root.");
                return Result(null);
            }

            HtmlEmissionResult emission = StaticHtmlEmitter.Emit(_root);
            if (!emission.IsSuccess)
            {
                foreach (LfDiagnostic diagnostic in emission.Diagnostics)
                {
                    SourceLocation location = LocationForEmitterDiagnostic(diagnostic.Message);
                    Add(MarkupImportDiagnostics.SemanticMismatch, location,
                        $"The imported markup is not accepted by the static HTML emitter ({diagnostic.Code}): " +
                        diagnostic.Message,
                        diagnostic.Why ?? "The importer requires a successful static-emitter validation before it " +
                        "returns a node.");
                }

                return Result(null);
            }

            return Result(_root);
        }

        private bool ReadNode(XmlReader reader)
        {
            switch (reader.NodeType)
            {
                case XmlNodeType.Element:
                    return ReadElement(reader);
                case XmlNodeType.EndElement:
                    return CloseElement(reader);
                case XmlNodeType.Text:
                case XmlNodeType.Whitespace:
                case XmlNodeType.SignificantWhitespace:
                    return ReadText(reader.Value, reader);
                case XmlNodeType.Comment:
                    return Unsupported(reader, "XML comments have no representation in the node model and are not " +
                        "discarded.");
                case XmlNodeType.ProcessingInstruction:
                case XmlNodeType.XmlDeclaration:
                    return Unsupported(reader, "Processing instructions and XML declarations are not markup nodes " +
                        "in the supported fragment grammar.");
                case XmlNodeType.CDATA:
                    return Unsupported(reader, "CDATA sections are rejected because HTML data-state parsing does " +
                        "not give them XML CDATA semantics.");
                case XmlNodeType.DocumentType:
                    return Unsupported(reader, "DOCTYPE declarations are prohibited; DTDs and external entities " +
                        "are never loaded.");
                case XmlNodeType.EntityReference:
                case XmlNodeType.EndEntity:
                    return Unsupported(reader, "Only XML predefined entities and valid numeric character references " +
                        "are supported.");
                default:
                    return true;
            }
        }

        private bool ReadElement(XmlReader reader)
        {
            SourceLocation location = LocationFor(reader);
            if (reader.Depth + 1 > MaximumNodeDepth)
            {
                Add(MarkupImportDiagnostics.ResourceLimit, location,
                    $"Element nesting exceeds the maximum node depth of {MaximumNodeDepth}.",
                    "Depth is checked before adding the element to the importer stack or constructing descendants.");
                return false;
            }

            if (_root is not null && _elements.Count == 0)
            {
                Add(MarkupImportDiagnostics.SemanticMismatch, location,
                    "A fragment with more than one top-level element cannot be represented by one Node.",
                    "Import exactly one root element; sibling roots are not silently wrapped or dropped.");
                return false;
            }

            if (reader.NamespaceURI.Length != 0 || reader.Prefix.Length != 0)
            {
                Add(MarkupImportDiagnostics.UnsupportedConstruct, location,
                    $"Namespaced element `{reader.Name}` is unsupported.",
                    "The current Node and static HTML emitter have no namespace-aware element mapping.");
                return false;
            }

            if (!TryMapTag(reader.Name, out Node node, out bool isVoid))
            {
                Add(MarkupImportDiagnostics.UnsupportedConstruct, location,
                    $"Element `{reader.Name}` is outside the supported lowercase HTML tag subset.",
                    "Supported names are div, span, h1–h6, p, a, img, ul, ol, li, and hr. Names are case-sensitive.");
                return false;
            }

            ElementBuilder builder = new ElementBuilder(reader.Name, node, location);
            if (!ReadAttributes(reader, builder))
            {
                return false;
            }

            if (reader.IsEmptyElement)
            {
                if (!isVoid)
                {
                    Add(MarkupImportDiagnostics.UnsupportedConstruct, location,
                        $"Empty-element syntax is not accepted for non-void HTML element `{reader.Name}`.",
                        "In HTML, a trailing slash does not close div, span, headings, p, a, ul, ol, or li. " +
                        "Write an explicit end tag; no XHTML interpretation is inferred.");
                    return false;
                }

                return CountNode(location) && Attach(Finish(builder));
            }

            if (isVoid)
            {
                Add(MarkupImportDiagnostics.UnsupportedConstruct, location,
                    $"Void HTML element `{reader.Name}` must use XML empty-element syntax in this subset.",
                    "Use `<img .../>` or `<hr/>`; accepting an end tag would rely on HTML parser error recovery.");
                return false;
            }

            if (!CountNode(location))
            {
                return false;
            }

            _elements.Push(builder);
            return true;
        }

        private bool ReadAttributes(XmlReader reader, ElementBuilder builder)
        {
            bool hasTarget = false;
            bool hasRel = false;
            string? target = null;
            string? rel = null;

            if (reader.HasAttributes)
            {
                while (reader.MoveToNextAttribute())
                {
                    if (reader.NamespaceURI.Length != 0 || reader.Prefix.Length != 0
                        || reader.LocalName == "xmlns")
                    {
                        Add(MarkupImportDiagnostics.UnsupportedConstruct, builder.Location,
                            $"Namespaced attribute `{reader.Name}` is unsupported.",
                            "Namespace declarations and namespaced attributes are preserved by the source string but " +
                            "cannot be represented on a LillyFrame Node.");
                        reader.MoveToElement();
                        return false;
                    }

                    if (HasLiteralAttributeLineBreak(reader))
                    {
                        Add(MarkupImportDiagnostics.UnsupportedConstruct, builder.Location,
                            $"Attribute `{reader.Name}` contains a literal tab or line break.",
                            "XML normalizes literal attribute whitespace differently from HTML. Encode a character " +
                            "reference only when that character is intentionally part of the value.");
                        reader.MoveToElement();
                        return false;
                    }

                    string value = reader.Value;
                    if (ContainsHtmlNumericReferenceC1Value(value))
                    {
                        Add(MarkupImportDiagnostics.UnsupportedConstruct, builder.Location,
                            $"Attribute `{reader.Name}` contains a C1 control value that is ambiguous across XML " +
                            "and HTML character-reference rules.",
                            "Use ordinary Unicode text; this conservative subset rejects U+0080 through U+009F " +
                            "attribute values.");
                        reader.MoveToElement();
                        return false;
                    }

                    if (!ApplyAttribute(builder, reader.Name, value, ref hasTarget, ref target, ref hasRel, ref rel))
                    {
                        reader.MoveToElement();
                        return false;
                    }
                }

                reader.MoveToElement();
            }

            if (hasTarget != hasRel || (hasTarget && (target != "_blank" || rel != "noopener noreferrer")))
            {
                Add(MarkupImportDiagnostics.UnsupportedConstruct, builder.Location,
                    "Anchor target/rel attributes do not match the static emitter's external-link mapping.",
                    "Use both `target=\"_blank\"` and `rel=\"noopener noreferrer\"`, or omit both.");
                return false;
            }

            if (hasTarget)
            {
                builder.Node = builder.Node.WithProp("external", PropValue.From(true));
            }

            if (builder.Tag == "img" && builder.Node.GetProp("alt") is StringProp { Value.Length: 0 })
            {
                builder.Node = builder.Node.WithProp("decorative", PropValue.From(true));
            }

            return true;
        }

        private bool ApplyAttribute(ElementBuilder builder, string name, string value,
            ref bool hasTarget, ref string? target, ref bool hasRel, ref string? rel)
        {
            if (name == "id")
            {
                builder.Node = builder.Node.WithProp("id", PropValue.From(value));
                return true;
            }

            if (name == "aria-hidden" && value == "true")
            {
                builder.Node = builder.Node.WithProp("hidden", PropValue.From(true));
                return true;
            }

            if (builder.Tag == "a")
            {
                if (name == "href")
                {
                    builder.Node = builder.Node.WithProp("href", PropValue.From(value));
                    return true;
                }

                if (name == "aria-label")
                {
                    builder.Node = builder.Node.WithProp("label", PropValue.From(value));
                    return true;
                }

                if (name == "target")
                {
                    hasTarget = true;
                    target = value;
                    return true;
                }

                if (name == "rel")
                {
                    hasRel = true;
                    rel = value;
                    return true;
                }
            }

            if (builder.Tag == "img")
            {
                if (name == "src")
                {
                    builder.Node = builder.Node.WithProp("src", PropValue.From(value));
                    return true;
                }

                if (name == "alt")
                {
                    builder.Node = builder.Node.WithProp("alt", PropValue.From(value));
                    return true;
                }
            }

            Add(MarkupImportDiagnostics.UnsupportedConstruct, builder.Location,
                $"Attribute `{name}` on `{builder.Tag}` has no tested static-emitter mapping.",
                "Classes, style, event attributes, form/DOM attributes, unknown attributes, and attributes outside " +
                "the per-tag whitelist fail closed; source text remains available in the result.");
            return false;
        }

        private bool ReadText(string value, XmlReader reader)
        {
            if (value.Length == 0)
            {
                return true;
            }

            SourceLocation location = LocationFor(reader);
            if (ContainsHtmlNumericReferenceC1Value(value))
            {
                Add(MarkupImportDiagnostics.UnsupportedConstruct, location,
                    "Text contains a C1 control value that is ambiguous across XML and HTML character-reference rules.",
                    "This conservative subset rejects U+0080 through U+009F in decoded text and attributes.");
                return false;
            }

            if (_elements.Count == 0)
            {
                Add(MarkupImportDiagnostics.SemanticMismatch, location,
                    "Text outside the single root element cannot be represented by a Node.",
                    "No source whitespace or text outside the root is discarded; place content inside the root " +
                    "element.");
                return false;
            }

            if (_elements.Count + 1 > MaximumNodeDepth)
            {
                Add(MarkupImportDiagnostics.ResourceLimit, location,
                    $"Text-node nesting exceeds the maximum node depth of {MaximumNodeDepth}.",
                    "Text becomes a LillyFrame Text child and counts toward the emitted node depth.");
                return false;
            }

            if (!CountNode(location))
            {
                return false;
            }

            Node text = new Node(NodeKind.Text).WithProp("text", PropValue.From(value));
            _nodeLocations.Add(text, location);
            _elements.Peek().Children.Add(text);
            return true;
        }

        private bool CloseElement(XmlReader reader)
        {
            if (_elements.Count == 0)
            {
                Add(MarkupImportDiagnostics.SemanticMismatch, LocationFor(reader),
                    "An end element has no matching imported start element.",
                    "The fragment must be well-formed XML; HTML-style optional end tags are not inferred.");
                return false;
            }

            ElementBuilder builder = _elements.Pop();
            return Attach(Finish(builder));
        }

        private Node Finish(ElementBuilder builder)
        {
            try
            {
                Node node = builder.Node.WithChildren(builder.Children.ToArray());
                _nodeLocations.Add(node, builder.Location);
                return node;
            }
            catch (ArgumentException exception)
            {
                Add(MarkupImportDiagnostics.SemanticMismatch, builder.Location,
                    $"Children of `{builder.Tag}` cannot be represented by the LillyFrame node model: " +
                    exception.Message,
                    "Text and element child order is retained; invalid child kinds are rejected rather than " +
                    "reordered or dropped.");
                return builder.Node;
            }
        }

        private bool Attach(Node node)
        {
            if (_diagnostics.Count != 0)
            {
                return false;
            }

            if (_elements.Count > 0)
            {
                _elements.Peek().Children.Add(node);
                return true;
            }

            if (_root is not null)
            {
                Add(MarkupImportDiagnostics.SemanticMismatch, _nodeLocations[node],
                    "The fragment contains more than one root element.",
                    "A LillyFrame import result has exactly one root; roots are not silently wrapped or omitted.");
                return false;
            }

            _root = node;
            return true;
        }

        private bool CountNode(SourceLocation location)
        {
            _nodeCount++;
            if (_nodeCount <= MaximumNodeCount)
            {
                return true;
            }

            Add(MarkupImportDiagnostics.ResourceLimit, location,
                $"Imported element and text-node count exceeds the maximum of {MaximumNodeCount}.",
                "An element candidate may already have been mapped when its occurrence is counted, but it is never " +
                "attached to a returned tree; every over-limit result has no Node.");
            return false;
        }

        private bool Unsupported(XmlReader reader, string why)
        {
            Add(MarkupImportDiagnostics.UnsupportedConstruct, LocationFor(reader),
                $"XML construct `{reader.Name}` is not supported.", why);
            return false;
        }

        private bool HasLiteralAttributeLineBreak(XmlReader reader)
        {
            if (reader is not IXmlLineInfo lineInfo || !lineInfo.HasLineInfo())
            {
                return true;
            }

            int offset = _offsetMap.GetOffset(lineInfo.LineNumber, lineInfo.LinePosition);
            int cursor = Math.Clamp(offset, 0, _source.Length);
            while (cursor < _source.Length && _source[cursor] is not '=' and not '>')
            {
                cursor++;
            }

            if (cursor >= _source.Length || _source[cursor] != '=')
            {
                return true;
            }

            cursor++;
            while (cursor < _source.Length && char.IsWhiteSpace(_source[cursor]))
            {
                cursor++;
            }

            if (cursor >= _source.Length || _source[cursor] is not ('\'' or '"'))
            {
                return true;
            }

            char quote = _source[cursor++];
            while (cursor < _source.Length && _source[cursor] != quote)
            {
                if (_source[cursor] is '\r' or '\n' or '\t')
                {
                    return true;
                }

                cursor++;
            }

            return cursor >= _source.Length;
        }

        private SourceLocation LocationForEmitterDiagnostic(string message)
        {
            int delimiter = message.IndexOf(": ", StringComparison.Ordinal);
            string path = delimiter >= 0 ? message[..delimiter] : "$";
            Node? node = _root;
            int cursor = 1;
            while (node is not null && cursor < path.Length)
            {
                if (path[cursor] != '[')
                {
                    return _nodeLocations.TryGetValue(node, out SourceLocation? fallback)
                        ? fallback
                        : _offsetMap.LocationAtOffset(0, _sourcePath);
                }

                int end = path.IndexOf(']', cursor + 1);
                if (end < 0 || !int.TryParse(path.AsSpan(cursor + 1, end - cursor - 1),
                        System.Globalization.NumberStyles.None, System.Globalization.CultureInfo.InvariantCulture,
                        out int childIndex)
                    || childIndex < 0 || childIndex >= node.Children.Length)
                {
                    break;
                }

                node = node.Children[childIndex];
                cursor = end + 1;
            }

            return node is not null && _nodeLocations.TryGetValue(node, out SourceLocation? location)
                ? location
                : _offsetMap.LocationAtOffset(0, _sourcePath);
        }

        private SourceLocation LocationFor(XmlReader reader)
        {
            if (reader is IXmlLineInfo lineInfo && lineInfo.HasLineInfo())
            {
                return LocationAt(lineInfo.LineNumber, lineInfo.LinePosition);
            }

            return _offsetMap.LocationAtOffset(0, _sourcePath);
        }

        private SourceLocation LocationAt(int line, int column) =>
            _offsetMap.LocationAtLineColumn(line, column, _sourcePath);

        private void Add(string code, SourceLocation location, string message, string why) =>
            _diagnostics.Add(MarkupImportDiagnostics.Create(code, location, message, why));

        private MarkupImportResult Result(Node? node) => new MarkupImportResult(
            _source, _diagnostics.Count == 0 ? node : null, _diagnostics.ToImmutableArray());

        private static bool TryMapTag(string tag, out Node node, out bool isVoid)
        {
            isVoid = false;
            if (tag.Length == 2 && tag[0] == 'h' && tag[1] is >= '1' and <= '6')
            {
                node = new Node(NodeKind.Heading).WithProp("level", PropValue.From((double)(tag[1] - '0')));
                return true;
            }

            switch (tag)
            {
                case "div":
                    node = new Node(NodeKind.Box);
                    return true;
                case "span":
                    node = new Node(NodeKind.Text);
                    return true;
                case "p":
                    node = new Node(NodeKind.Paragraph);
                    return true;
                case "a":
                    node = new Node(NodeKind.Link);
                    return true;
                case "img":
                    node = new Node(NodeKind.Image);
                    isVoid = true;
                    return true;
                case "ul":
                    node = new Node(NodeKind.List);
                    return true;
                case "ol":
                    node = new Node(NodeKind.List).WithProp("ordered", PropValue.From(true));
                    return true;
                case "li":
                    node = new Node(NodeKind.ListItem);
                    return true;
                case "hr":
                    node = new Node(NodeKind.Divider);
                    isVoid = true;
                    return true;
                default:
                    node = new Node(NodeKind.Box);
                    return false;
            }
        }

        private static bool ContainsHtmlNumericReferenceC1Value(string value) =>
            value.Any(character => character is >= '\u0080' and <= '\u009f');

        private sealed class ElementBuilder
        {
            public ElementBuilder(string tag, Node node, SourceLocation location)
            {
                Tag = tag;
                Node = node;
                Location = location;
            }

            public string Tag { get; }

            public Node Node { get; set; }

            public SourceLocation Location { get; }

            public List<Node> Children { get; } = new List<Node>();
        }

        private sealed class SourceOffsetMap
        {
            private readonly int[] _lineStarts;
            private readonly int[] _lineEnds;
            private readonly int _sourceLength;

            public SourceOffsetMap(string source)
            {
                _sourceLength = source.Length;
                List<int> starts = new List<int> { 0 };
                List<int> ends = new List<int>();
                for (int index = 0; index < source.Length; index++)
                {
                    if (source[index] == '\r')
                    {
                        ends.Add(index);
                        if (index + 1 < source.Length && source[index + 1] == '\n')
                        {
                            index++;
                        }

                        starts.Add(index + 1);
                    }
                    else if (source[index] == '\n')
                    {
                        ends.Add(index);
                        starts.Add(index + 1);
                    }
                }

                ends.Add(source.Length);
                _lineStarts = starts.ToArray();
                _lineEnds = ends.ToArray();
            }

            public SourceLocation LocationAtLineColumn(int line, int column, string? sourcePath)
            {
                int lineIndex = Math.Clamp(line - 1, 0, _lineStarts.Length - 1);
                int offset = Math.Clamp(_lineStarts[lineIndex] + Math.Max(0, column - 1),
                    _lineStarts[lineIndex], _lineEnds[lineIndex]);
                int actualColumn = offset - _lineStarts[lineIndex] + 1;
                return new SourceLocation(sourcePath, new TextSpan(offset, 0), lineIndex + 1, actualColumn,
                    lineIndex + 1, actualColumn);
            }

            public SourceLocation LocationAtOffset(int offset, string? sourcePath)
            {
                offset = Math.Clamp(offset, 0, _sourceLength);
                int lineIndex = Array.BinarySearch(_lineStarts, offset);
                if (lineIndex < 0)
                {
                    lineIndex = ~lineIndex - 1;
                }

                lineIndex = Math.Clamp(lineIndex, 0, _lineStarts.Length - 1);
                int column = Math.Min(offset, _lineEnds[lineIndex]) - _lineStarts[lineIndex] + 1;
                return new SourceLocation(sourcePath, new TextSpan(offset, 0), lineIndex + 1, column,
                    lineIndex + 1, column);
            }

            public int GetOffset(int line, int column)
            {
                int lineIndex = Math.Clamp(line - 1, 0, _lineStarts.Length - 1);
                return Math.Clamp(_lineStarts[lineIndex] + Math.Max(0, column - 1),
                    _lineStarts[lineIndex], _lineEnds[lineIndex]);
            }
        }
    }
}

/// <summary>The exact retained source, optional imported node, and diagnostics from an import attempt.</summary>
public sealed record MarkupImportResult(string Source, Node? Node, ImmutableArray<LfDiagnostic> Diagnostics)
{
    /// <summary>True only when a complete node was produced without diagnostics.</summary>
    public bool IsSuccess => Node is not null && Diagnostics.IsEmpty;
}
