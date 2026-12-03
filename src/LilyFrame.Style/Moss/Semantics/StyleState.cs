using System.Collections.Immutable;

namespace LilyFrame.Style.Moss.Semantics;

/// <summary>The four interaction states, in precedence order (later wins when several apply).</summary>
public enum StyleState
{
    Hover,
    Focus,
    Active,
    Disabled,

    /// <summary>The element has the focus, however it got it (CSS <c>:focus</c>; <see cref="Focus"/> is
    /// <c>:focus-visible</c>).</summary>
    Focused,
}

public static class StyleStates
{
    public static ImmutableArray<StyleState> InOrder { get; } =
        ImmutableArray.Create(StyleState.Hover, StyleState.Focused, StyleState.Focus, StyleState.Active,
            StyleState.Disabled);

    /// <summary>The position of a state in <see cref="InOrder"/>.</summary>
    public static int Index(this StyleState state) => InOrder.IndexOf(state);

    public static StyleState Parse(string name) => name switch
    {
        "hover" => StyleState.Hover,
        "focus" => StyleState.Focus,
        "active" => StyleState.Active,
        "disabled" => StyleState.Disabled,
        "focused" => StyleState.Focused,
        _ => throw new ArgumentException($"Unknown state '{name}'.", nameof(name)),
    };

    public static string MossName(this StyleState state) => state.ToString().ToLowerInvariant();

    /// <summary>
    /// CSS pseudo-class. <c>focus</c> maps to <c>:focus-visible</c> (docs/spec.md §4.6): keyboard focus rings only,
    /// which is what native pointers already do.
    /// </summary>
    public static string CssPseudoClass(this StyleState state) => state switch
    {
        StyleState.Hover => ":hover",
        StyleState.Focus => ":focus-visible",
        StyleState.Active => ":active",
        StyleState.Focused => ":focus",
        _ => ":disabled",
    };
}
