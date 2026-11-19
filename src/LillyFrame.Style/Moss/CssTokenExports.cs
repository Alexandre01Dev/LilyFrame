using System.Collections.Immutable;

namespace LillyFrame.Style.Moss;

/// <summary>
/// CSS export views of untyped MOSS tokens. A property context applies to the whole exported value only; it never
/// changes token expansion in typed styles. A single CSS custom property cannot have two property-specific meanings.
/// </summary>
public sealed record CssTokenExports
{
    /// <summary>Whether tokens without an explicit view are exported as literal CSS token sequences.</summary>
    public bool IncludeUnspecified { get; init; } = true;

    /// <summary>Case-sensitive token name to registry property name (canonical or MOSS alias).</summary>
    public ImmutableSortedDictionary<string, string> PropertyByToken { get; init; } =
        ImmutableSortedDictionary.Create<string, string>(StringComparer.Ordinal);

    /// <summary>Historical literal exports, except context-sensitive keyframe names now fail closed.</summary>
    public static CssTokenExports Default { get; } = new CssTokenExports();

    /// <summary>
    /// No custom properties, unless explicitly added with WithProperty. Typed styles still expand tokens.
    /// </summary>
    public static CssTokenExports None { get; } = new CssTokenExports { IncludeUnspecified = false };

    /// <summary>Returns a new policy binding one token's CSS export to one complete registry property value.</summary>
    public CssTokenExports WithProperty(string tokenName, string propertyName) => this with
    {
        PropertyByToken = PropertyByToken.SetItem(tokenName, propertyName),
    };
}
