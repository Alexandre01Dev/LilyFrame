using System.Collections.Immutable;

namespace LillyFrame.Model.Nodes;

/// <summary>
/// An immutable node of a LillyFrame document: a kind, an optional key, typed props, references to named styles
/// (resolved by LillyFrame.Style), children, and event handler ids (event name → handler id in the program).
/// Equality is structural, so two renders of the same state compare equal.
/// </summary>
public sealed record Node
{
    public Node(NodeKind kind)
    {
        if (!Enum.IsDefined(kind))
        {
            throw new ArgumentOutOfRangeException(nameof(kind), kind, "Unknown LillyFrame node kind.");
        }

        Kind = kind;
    }

    public NodeKind Kind { get; private init; }

    /// <summary>Stable identity among siblings; required for children produced from data (docs/spec.md §10.2).
    /// </summary>
    public string? Key { get; private init; }

    public ImmutableSortedDictionary<string, PropValue> Props { get; private init; } =
        ImmutableSortedDictionary.Create<string, PropValue>(StringComparer.Ordinal);

    /// <summary>Named styles applied to the node, in order (later wins). Names refer to .moss styles.</summary>
    public ImmutableArray<string> Styles { get; private init; } = ImmutableArray<string>.Empty;

    public ImmutableArray<Node> Children { get; private init; } = ImmutableArray<Node>.Empty;

    /// <summary>Event name (for example <c>click</c>) → handler id.</summary>
    public ImmutableSortedDictionary<string, string> Handlers { get; private init; } =
        ImmutableSortedDictionary.Create<string, string>(StringComparer.Ordinal);

    public NodeKindInfo Info => NodeKinds.Get(Kind);

    public PropValue? GetProp(string name) => Props.TryGetValue(name, out PropValue? value) ? value : null;

    /// <summary>Returns a copy with a stable sibling key.</summary>
    public Node WithKey(string? key)
    {
        if (key is not null && string.IsNullOrWhiteSpace(key))
        {
            throw new ArgumentException("A key cannot be empty or whitespace.", nameof(key));
        }

        return this with { Key = key };
    }

    /// <summary>Returns a copy with one kind-checked prop.</summary>
    public Node WithProp(string name, PropValue value)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(name);
        ArgumentNullException.ThrowIfNull(value);
        PropSpec spec = Info.FindProp(name)
            ?? throw new ArgumentException($"{Kind} does not accept a `{name}` prop.", nameof(name));
        bool typeMatches = spec.Type switch
        {
            PropType.Number => value.Type is PropType.Number or PropType.Integer,
            _ => value.Type == spec.Type,
        };
        if (!typeMatches)
        {
            throw new ArgumentException($"Prop `{name}` expects {spec.Type}, not {value.Type}.", nameof(value));
        }

        if (value is StringProp text && !spec.AllowedValues.IsDefaultOrEmpty
            && !spec.AllowedValues.Contains(text.Value, StringComparer.Ordinal))
        {
            throw new ArgumentException($"Prop `{name}` must be one of: {string.Join(", ", spec.AllowedValues)}.",
                nameof(value));
        }

        if (value is NumberProp number && (spec.Min is { } min && number.Value < min
            || spec.Max is { } max && number.Value > max))
        {
            throw new ArgumentOutOfRangeException(nameof(value), number.Value,
                $"Prop `{name}` must be within its declared numeric range.");
        }

        return this with { Props = Props.SetItem(name, value) };
    }

    /// <summary>Returns a copy with children validated against this kind's child policy.</summary>
    public Node WithChildren(params Node[] children)
    {
        ArgumentNullException.ThrowIfNull(children);
        if (children.Any(child => child is null))
        {
            throw new ArgumentException("Children cannot contain null nodes.", nameof(children));
        }

        bool validChildren = Info.Children switch
        {
            ChildPolicy.Any => true,
            ChildPolicy.None => children.Length == 0,
            ChildPolicy.Inline => children.All(child => child.Kind is NodeKind.Text or NodeKind.Link),
            ChildPolicy.ListItemsOnly => children.All(child => child.Kind == NodeKind.ListItem),
            _ => false,
        };
        if (!validChildren)
        {
            throw new ArgumentException($"{Kind} does not accept the supplied child nodes.", nameof(children));
        }

        return this with { Children = ImmutableArray.Create(children) };
    }

    /// <summary>Returns a copy with named MOSS styles in application order.</summary>
    public Node WithStyles(params string[] styles)
    {
        ArgumentNullException.ThrowIfNull(styles);
        if (styles.Any(string.IsNullOrWhiteSpace))
        {
            throw new ArgumentException("Style names cannot be null or whitespace.", nameof(styles));
        }

        return this with { Styles = ImmutableArray.Create(styles) };
    }

    /// <summary>Returns a copy with a handler for an event declared by this node kind.</summary>
    public Node WithHandler(string eventName, string handlerId)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(eventName);
        ArgumentException.ThrowIfNullOrWhiteSpace(handlerId);
        if (!Info.Events.Contains(eventName, StringComparer.Ordinal))
        {
            throw new ArgumentException($"{Kind} does not expose a `{eventName}` event.", nameof(eventName));
        }

        return this with { Handlers = Handlers.SetItem(eventName, handlerId) };
    }

    public bool Equals(Node? other)
    {
        if (ReferenceEquals(this, other))
        {
            return true;
        }

        return other is not null
            && Kind == other.Kind
            && Key == other.Key
            && Props.SequenceEqual(other.Props)
            && Styles.SequenceEqual(other.Styles)
            && Handlers.SequenceEqual(other.Handlers)
            && Children.SequenceEqual(other.Children);
    }

    public override int GetHashCode()
    {
        HashCode hash = new HashCode();
        hash.Add(Kind);
        hash.Add(Key);
        foreach (KeyValuePair<string, PropValue> prop in Props)
        {
            hash.Add(prop.Key);
            hash.Add(prop.Value);
        }

        foreach (string style in Styles)
        {
            hash.Add(style);
        }

        foreach (KeyValuePair<string, string> handler in Handlers)
        {
            hash.Add(handler.Key);
            hash.Add(handler.Value);
        }

        foreach (Node child in Children)
        {
            hash.Add(child);
        }
        return hash.ToHashCode();
    }

    /// <summary>The concatenated text of all Text descendants, used for accessible-name computation.</summary>
    public string TextContent()
    {
        string ownText = Props.TryGetValue("text", out PropValue? text) && text is StringProp s ? s.Value : "";
        return ownText + string.Concat(Children.Select(child => child.TextContent()));
    }
}
