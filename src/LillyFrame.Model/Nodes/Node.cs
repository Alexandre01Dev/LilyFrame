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
        Kind = kind;
    }

    public NodeKind Kind { get; init; }

    /// <summary>Stable identity among siblings; required for children produced from data (docs/spec.md §10.2).</summary>
    public string? Key { get; init; }

    public ImmutableSortedDictionary<string, PropValue> Props { get; init; } =
        ImmutableSortedDictionary.Create<string, PropValue>(StringComparer.Ordinal);

    /// <summary>Named styles applied to the node, in order (later wins). Names refer to .fstyl styles.</summary>
    public ImmutableArray<string> Styles { get; init; } = ImmutableArray<string>.Empty;

    public ImmutableArray<Node> Children { get; init; } = ImmutableArray<Node>.Empty;

    /// <summary>Event name (for example <c>click</c>) → handler id.</summary>
    public ImmutableSortedDictionary<string, string> Handlers { get; init; } =
        ImmutableSortedDictionary.Create<string, string>(StringComparer.Ordinal);

    public NodeKindInfo Info => NodeKinds.Get(Kind);

    public PropValue? GetProp(string name) => Props.TryGetValue(name, out PropValue? value) ? value : null;

    public Node WithProp(string name, PropValue value) => this with { Props = Props.SetItem(name, value) };

    public Node WithChildren(params Node[] children) =>
        this with { Children = ImmutableArray.Create(children) };

    public Node WithStyles(params string[] styles) => this with { Styles = ImmutableArray.Create(styles) };

    public Node WithHandler(string eventName, string handlerId) =>
        this with { Handlers = Handlers.SetItem(eventName, handlerId) };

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

        hash.Add(Children.Length);
        return hash.ToHashCode();
    }

    /// <summary>The concatenated text of all Text descendants, used for accessible-name computation.</summary>
    public string TextContent()
    {
        if (Props.TryGetValue("text", out PropValue? text) && text is StringProp s)
        {
            return s.Value;
        }

        return string.Concat(Children.Select(child => child.TextContent()));
    }
}
