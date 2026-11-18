using System.Collections.Immutable;

namespace LillyFrame.Model.Nodes;

/// <summary>Which children a kind accepts.</summary>
public enum ChildPolicy
{
    /// <summary>Any node kind.</summary>
    Any,

    /// <summary>No children (leaf).</summary>
    None,

    /// <summary>Inline content only: Text and Link.</summary>
    Inline,

    /// <summary>Only <see cref="NodeKind.ListItem"/>.</summary>
    ListItemsOnly,
}

/// <summary>Declaration of a prop a kind accepts.</summary>
public sealed record PropSpec(string Name, PropType Type, bool Required, string Description)
{
    public ImmutableArray<string> AllowedValues { get; init; } = ImmutableArray<string>.Empty;

    public double? Min { get; init; }

    public double? Max { get; init; }
}

/// <summary>How an accessibility requirement can be satisfied.</summary>
public enum A11ySatisfaction
{
    /// <summary>One of the listed props is present and non-empty.</summary>
    AnyProp,

    /// <summary>One of the listed props is present and non-empty, or the node has non-empty text content.</summary>
    AnyPropOrTextContent,
}

/// <summary>
/// An accessibility requirement of a kind, exposed as data for the analyzers of phase L16 (codes LF7xxx are
/// assigned there). D16: a violated requirement is an error, waivable only by a local <c>@allow</c>.
/// </summary>
public sealed record A11yRequirement(
    string Id,
    string Description,
    A11ySatisfaction Satisfaction,
    ImmutableArray<string> Props,
    string Help);

/// <summary>Everything the framework knows about a kind, as data.</summary>
public sealed record NodeKindInfo(
    NodeKind Kind,
    string WebElement,
    string? AriaRole,
    string NativeRole,
    ChildPolicy Children,
    bool Focusable,
    ImmutableArray<PropSpec> Props,
    ImmutableArray<A11yRequirement> A11y,
    ImmutableArray<string> Events)
{
    /// <summary>
    /// True when <see cref="AriaRole"/> is the implicit role of <see cref="WebElement"/>, so the web backend does not
    /// need to emit a <c>role</c> attribute.
    /// </summary>
    public bool AriaRoleIsImplicit { get; init; } = true;

    public PropSpec? FindProp(string name) => Props.FirstOrDefault(p => p.Name == name);
}
