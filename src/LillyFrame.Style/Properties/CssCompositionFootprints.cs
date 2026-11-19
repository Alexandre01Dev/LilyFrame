using System.Collections.Immutable;

namespace LillyFrame.Style.Properties;

/// <summary>
/// Audited CSS write sets for the closed typed registry, not a general CSS parser. Expanding shorthands here prevents
/// composition from mistaking different CSS names for independent properties. An unknown output name fails closed.
/// Keep reset-only longhands too (for example border-image); a future exposed longhand must collide with its shorthand.
/// </summary>
internal static class CssCompositionFootprints
{
    public static ImmutableDictionary<string, ImmutableArray<string>> All { get; } = Create();

    private static ImmutableDictionary<string, ImmutableArray<string>> Create()
    {
        Dictionary<string, ImmutableArray<string>> effects = new(StringComparer.Ordinal);
        string[] longhands =
        {
            "display", "flex-direction", "flex-wrap", "justify-content", "align-items", "align-self", "flex-grow",
            "flex-shrink", "flex-basis", "width", "height", "min-width", "max-width", "min-height", "max-height",
            "box-shadow", "opacity", "cursor", "font-family", "font-size", "font-weight", "line-height",
            "letter-spacing", "text-align", "color", "text-overflow", "outline-offset", "transform", "filter",
            "backdrop-filter", "mix-blend-mode", "grid-template-columns", "position",
        };
        foreach (string property in longhands)
        {
            effects.Add(property, ImmutableArray.Create(property));
        }

        effects.Add("-webkit-backdrop-filter", effects["backdrop-filter"]);
        Add("gap", "row-gap", "column-gap");
        Add("padding", "padding-top", "padding-right", "padding-bottom", "padding-left");
        Add("margin", "margin-top", "margin-right", "margin-bottom", "margin-left");
        Add("overflow", "overflow-x", "overflow-y");
        Add("white-space", "white-space-collapse", "text-wrap-mode", "white-space-trim");
        Add("background", "background-image", "background-position-x", "background-position-y", "background-size",
            "background-repeat", "background-origin", "background-clip", "background-attachment", "background-color");
        Add("border", "border-top-width", "border-right-width", "border-bottom-width", "border-left-width",
            "border-top-style", "border-right-style", "border-bottom-style", "border-left-style",
            "border-top-color", "border-right-color", "border-bottom-color", "border-left-color",
            "border-image-source", "border-image-slice", "border-image-width", "border-image-outset",
            "border-image-repeat");
        Add("border-radius", "border-top-left-radius", "border-top-right-radius", "border-bottom-right-radius",
            "border-bottom-left-radius");
        Add("outline", "outline-width", "outline-style", "outline-color");
        Add("transition", "transition-property", "transition-duration", "transition-timing-function",
            "transition-delay", "transition-behavior");
        Add("animation", "animation-name", "animation-duration", "animation-timing-function", "animation-delay",
            "animation-iteration-count", "animation-direction", "animation-fill-mode", "animation-play-state",
            "animation-timeline", "animation-range-start", "animation-range-end");
        return effects.ToImmutableDictionary(StringComparer.Ordinal);

        void Add(string shorthand, params string[] longhandNames)
        {
            effects.Add(shorthand, ImmutableArray.Create(longhandNames));
        }
    }
}
