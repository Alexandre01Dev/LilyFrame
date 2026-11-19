using System.Collections.Immutable;
using System.Security.Cryptography;
using System.Text;
using LillyFrame.Model.Diagnostics;
using LillyFrame.Style.Moss.Semantics;
using LillyFrame.Style.Properties;

namespace LillyFrame.Style.Moss;

/// <summary>A checked composition. Errors leave both CSS and classes empty; never render a partial result.</summary>
public sealed record MossComposition(
    string Css,
    ImmutableArray<string> Classes,
    ImmutableArray<LfDiagnostic> Diagnostics)
{
    /// <summary>Whether all requested styles could be composed faithfully.</summary>
    public bool IsSuccess => Diagnostics.All(diagnostic => !diagnostic.IsError);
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
    public static MossComposition Compose(MossCompilation compilation, IEnumerable<string> styleNames)
    {
        ArgumentNullException.ThrowIfNull(compilation);
        ArgumentNullException.ThrowIfNull(styleNames);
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

        StringBuilder body = new StringBuilder();
        Dictionary<string, ResolvedDeclaration> writes = new(StringComparer.Ordinal);
        foreach (ResolvedDeclaration declaration in winners.Values.OrderBy(item => item.Property.Order))
        {
            // A hand-built or future registry mapping is not silently assumed composition-safe.
            if (!ReferenceEquals(declaration.Property, PropertyRegistry.Find(declaration.Property.Name)))
            {
                ReportUnreviewed(declaration, declaration.Property.Name, diagnostics);
                continue;
            }

            HashSet<string> reported = new(StringComparer.Ordinal);
            foreach (CssDeclaration css in declaration.Property.EmitCss(declaration.Value, CssEmitContext.Default))
            {
                if (!CssCompositionFootprints.All.TryGetValue(css.Property, out ImmutableArray<string> effects))
                {
                    ReportUnreviewed(declaration, css.Property, diagnostics);
                    continue;
                }

                foreach (string effect in effects)
                {
                    if (writes.TryGetValue(effect, out ResolvedDeclaration? previous) && previous != declaration)
                    {
                        if (reported.Add(previous.Property.Name))
                        {
                            diagnostics.Report(MossDiagnostics.OverlappingComposition, declaration.Span,
                                $"`{previous.Property.MossName}` (from `{previous.DeclaredIn}`) and " +
                                $"`{declaration.Property.MossName}` (from `{declaration.DeclaredIn}`) " +
                                $"both write CSS `{effect}`",
                                "remove one of the overlapping MOSS properties; Compose does not invent an " +
                                "ordering between different properties, even if their CSS values agree");
                        }
                    }
                    else
                    {
                        writes[effect] = declaration;
                    }
                }

                body.Append(css.Property).Append(':').Append(css.Value).Append(';');
            }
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
        // independently emitted compositions can be placed in either stylesheet order without competing selectors.
        string className = "lf-c-" + Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(body.ToString())))
            .ToLowerInvariant();
        ResolvedStyleSheet assetsOnly = compilation.Styles with { Styles = ImmutableArray<ResolvedStyle>.Empty };
        string cssText = AtomicCssEmitter.Emit(assetsOnly).Css + "." + className + "{" + body + "}";
        return new MossComposition(cssText, ImmutableArray.Create(className), diagnostics.Items.ToImmutableArray());
    }

    private static MossComposition Failure(DiagnosticBag diagnostics) =>
        new MossComposition("", ImmutableArray<string>.Empty, diagnostics.Items.ToImmutableArray());

    private static void ReportUnreviewed(ResolvedDeclaration declaration, string cssName, DiagnosticBag diagnostics) =>
        diagnostics.Report(MossDiagnostics.UnreviewedCompositionMapping, declaration.Span,
            $"CSS mapping `{cssName}` has no reviewed composition write set",
            "add and test its shorthand/longhand effects in the property registry before composing it");
}
