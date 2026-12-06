using System.Collections.Immutable;
using LilyFrame.Style.Moss.Semantics;

namespace LilyFrame.Style.Moss;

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
            Blocks = Blocks(style.Blocks),
            Markers = OrEmpty(style.Markers),
            Variants = OrEmpty(style.Variants).Select(variant => variant with
            {
                Blocks = Blocks(variant.Blocks),
                Options = OrEmpty(variant.Options).Select(option => option with
                {
                    Blocks = Blocks(option.Blocks),
                }).ToImmutableArray(),
            }).ToImmutableArray(),
            Combinations = OrEmpty(style.Combinations).Select(combination => combination with
            {
                Terms = OrEmpty(combination.Terms),
                Ancestors = OrEmpty(combination.Ancestors),
                Blocks = Blocks(combination.Blocks),
            }).ToImmutableArray(),
        }).ToImmutableArray(),
        PageRules = OrEmpty(sheet.PageRules).Select(rule => rule with
        {
            Selectors = OrEmpty(rule.Selectors),
            Blocks = Blocks(rule.Blocks),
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

    private static ImmutableArray<ResolvedBlock> Blocks(ImmutableArray<ResolvedBlock> blocks) =>
        OrEmpty(blocks).Select(block => block with
        {
            Declarations = OrEmpty(block.Declarations),
        }).ToImmutableArray();

    private static ImmutableArray<T> OrEmpty<T>(ImmutableArray<T> values) =>
        values.IsDefault ? ImmutableArray<T>.Empty : values;
}
