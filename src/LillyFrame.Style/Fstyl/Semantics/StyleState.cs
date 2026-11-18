using System.Collections.Immutable;

namespace LillyFrame.Style.Fstyl.Semantics;

/// <summary>The four interaction states, in precedence order (later wins when several apply).</summary>
public enum StyleState
{
    Hover,
    Focus,
    Active,
    Disabled,
}

public static class StyleStates
{
    public static ImmutableArray<StyleState> InOrder { get; } =
        ImmutableArray.Create(StyleState.Hover, StyleState.Focus, StyleState.Active, StyleState.Disabled);

    public static StyleState Parse(string name) => name switch
    {
        "hover" => StyleState.Hover,
        "focus" => StyleState.Focus,
        "active" => StyleState.Active,
        "disabled" => StyleState.Disabled,
        _ => throw new ArgumentException($"Unknown state '{name}'.", nameof(name)),
    };

    public static string FstylName(this StyleState state) => state.ToString().ToLowerInvariant();

    /// <summary>
    /// CSS pseudo-class. <c>focus</c> maps to <c>:focus-visible</c> (docs/spec.md §4.6): keyboard focus rings only,
    /// which is what native pointers already do.
    /// </summary>
    public static string CssPseudoClass(this StyleState state) => state switch
    {
        StyleState.Hover => ":hover",
        StyleState.Focus => ":focus-visible",
        StyleState.Active => ":active",
        _ => ":disabled",
    };
}
