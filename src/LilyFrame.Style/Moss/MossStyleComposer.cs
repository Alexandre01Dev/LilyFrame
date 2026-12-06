using System.Collections.Immutable;
using System.Security.Cryptography;
using System.Text;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Style.Moss.Semantics;
using LilyFrame.Style.Properties;

namespace LilyFrame.Style.Moss;

/// <summary>A checked composition. Errors leave both CSS and classes empty; never render a partial result.</summary>
public sealed record MossComposition(
    string Css,
    ImmutableArray<string> Classes,
    ImmutableArray<LfDiagnostic> Diagnostics)
{
    /// <summary>Whether all requested styles could be composed faithfully.</summary>
    public bool IsSuccess => Diagnostics.IsDefaultOrEmpty || Diagnostics.All(diagnostic => !diagnostic.IsError);
}

/// <summary>
/// Composes base-only typed styles before CSS emission. Later styles replace whole registry properties, including
/// every declaration of compound mappings. Conditional inputs and overlapping CSS write sets fail closed.
/// </summary>
public static class MossStyleComposer
{
    /// <summary>
    /// Composes an ordered list (for example Node.Styles) from one successful compilation. Attach only the returned
    /// Classes, not ClassesFor tokens. Conditional composition is not implemented, even for one requested style.
    /// </summary>
    public static MossComposition Compose(MossCompilation compilation, IEnumerable<string> styleNames) =>
        Compose(compilation, styleNames, CssTokenExports.Default);

    /// <summary>
    /// Composes base-only styles with an explicit CSS token export policy, without changing token expansion.
    /// </summary>
    public static MossComposition Compose(MossCompilation compilation, IEnumerable<string> styleNames,
        CssTokenExports tokenExports)
    {
        ArgumentNullException.ThrowIfNull(compilation);
        ArgumentNullException.ThrowIfNull(styleNames);
        ArgumentNullException.ThrowIfNull(tokenExports);
        compilation = compilation with
        {
            Styles = CssEmissionModel.Normalize(compilation.Styles),
            Diagnostics = compilation.Diagnostics.IsDefault
                ? ImmutableArray<LfDiagnostic>.Empty : compilation.Diagnostics,
        };
        DiagnosticBag diagnostics = new DiagnosticBag(compilation.Styles.Source);
        foreach (LfDiagnostic diagnostic in compilation.Diagnostics)
        {
            diagnostics.Add(diagnostic);
        }

        Dictionary<string, ResolvedDeclaration> winners = new(StringComparer.Ordinal);
        foreach (string name in styleNames)
        {
            ResolvedStyle? style = compilation.Styles.FindStyle(name);
            if (style is null)
            {
                diagnostics.Report(MossDiagnostics.UnknownAppliedStyle, new TextSpan(0, 0),
                    $"unknown applied style `{name}`",
                    "use a style declared in this compilation; names are case-sensitive");
                continue;
            }

            if (style.HasVariants)
            {
                diagnostics.Report(MossDiagnostics.ConditionalComposition, style.Span,
                    $"cannot compose `{name}`: it has variants or `when` blocks",
                    "use styles without variants with Compose; a style with variants is applied alone, through "
                    + "CssEmission.ClassesFor(name, variantValues)");
                continue;
            }

            foreach (ResolvedBlock block in style.Blocks)
            {
                if (!block.Condition.IsBase && !block.Declarations.IsEmpty)
                {
                    diagnostics.Report(MossDiagnostics.ConditionalComposition, block.Declarations[0].Span,
                        $"cannot compose `{name}`: it contains {block.Condition} declarations",
                        "use base-only styles with Compose; conditional composition requires a future explicit " +
                        "precedence contract, not concatenated ClassesFor tokens");
                    continue;
                }

                foreach (ResolvedDeclaration declaration in block.Declarations)
                {
                    winners[declaration.Property.Name] = declaration;
                }
            }
        }

        if (diagnostics.HasErrors)
        {
            return Failure(diagnostics);
        }

        HashSet<string> keyframeNames = compilation.Styles.Keyframes.Select(item => item.Name)
            .ToHashSet(StringComparer.Ordinal);
        ImmutableArray<CssDeclaration> declarations = CssWriteSetValidator.Emit(winners.Values,
            CssEmitContext.Default, diagnostics, "composition", keyframeNames);
        // Assets are emitted even when no selected style refers to them. Validate all of them before returning,
        // including for an empty composition, and never trust only the selected style's declaration write sets.
        ResolvedStyleSheet assetsOnly = compilation.Styles with { Styles = ImmutableArray<ResolvedStyle>.Empty };
        CssEmission assets = AtomicCssEmitter.Emit(assetsOnly, tokenExports);
        foreach (LfDiagnostic diagnostic in assets.Diagnostics)
        {
            diagnostics.Add(diagnostic);
        }

        StringBuilder body = new StringBuilder();
        foreach (CssDeclaration css in declarations)
        {
            body.Append(css.Property).Append(':').Append(css.Value).Append(';');
        }

        if (diagnostics.HasErrors)
        {
            return Failure(diagnostics);
        }

        if (body.Length == 0)
        {
            return new MossComposition("", ImmutableArray<string>.Empty, diagnostics.Items.ToImmutableArray());
        }

        // The entire declaration group is the identity: no losing atoms remain attached to the element, and
        // composition class selectors do not compete. Hosts must keep one consistent export policy for shared
        // root custom properties; those assets are not scoped by the composition class.
        string className = "lf-c-" + Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(body.ToString())))
            .ToLowerInvariant();
        string cssText = assets.Css + "." + className + "{" + body + "}";
        return new MossComposition(cssText, ImmutableArray.Create(className), diagnostics.Items.ToImmutableArray());
    }

    private static MossComposition Failure(DiagnosticBag diagnostics) =>
        new MossComposition("", ImmutableArray<string>.Empty, diagnostics.Items.ToImmutableArray());
}
