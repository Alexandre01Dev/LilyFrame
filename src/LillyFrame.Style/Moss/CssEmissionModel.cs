using System.Collections.Immutable;
using LillyFrame.Style.Moss.Semantics;

namespace LillyFrame.Style.Moss;

/// <summary>
/// Normalizes optional immutable collections at the public emission boundary, not arbitrary model data.
/// </summary>
internal static class CssEmissionModel
{
    public static ResolvedStyleSheet Normalize(ResolvedStyleSheet sheet) => sheet with
    {
        Tokens = OrEmpty(sheet.Tokens),
        Breakpoints = OrEmpty(sheet.Breakpoints),
        Styles = OrEmpty(sheet.Styles).Select(style => style with
        {
            Blocks = OrEmpty(style.Blocks).Select(block => block with
            {
                Declarations = OrEmpty(block.Declarations),
            }).ToImmutableArray(),
        }).ToImmutableArray(),
        Keyframes = OrEmpty(sheet.Keyframes).Select(keyframes => keyframes with
        {
            Frames = OrEmpty(keyframes.Frames).Select(frame => frame with
            {
                Offsets = OrEmpty(frame.Offsets),
                Declarations = OrEmpty(frame.Declarations),
            }).ToImmutableArray(),
        }).ToImmutableArray(),
    };

    private static ImmutableArray<T> OrEmpty<T>(ImmutableArray<T> values) =>
        values.IsDefault ? ImmutableArray<T>.Empty : values;
}
