using System.Collections.Immutable;
using LillyFrame.Style.Moss;
using LillyFrame.Style.Moss.Semantics;

namespace LillyFrame.Style.Properties;

/// <summary>Audits and retains the actual emitted declarations for one composition or one keyframe block.</summary>
internal static class CssWriteSetValidator
{
    public static ImmutableArray<CssDeclaration> Emit(IEnumerable<ResolvedDeclaration> declarations,
        CssEmitContext context, DiagnosticBag diagnostics, string scope)
    {
        ImmutableArray<CssDeclaration>.Builder output = ImmutableArray.CreateBuilder<CssDeclaration>();
        Dictionary<string, ResolvedDeclaration> writes = new(StringComparer.Ordinal);
        foreach (ResolvedDeclaration declaration in declarations.OrderBy(item => item.Property.Order))
        {
            if (!ReferenceEquals(declaration.Property, PropertyRegistry.Find(declaration.Property.Name)))
            {
                ReportUnreviewed(declaration, declaration.Property.Name);
                continue;
            }

            HashSet<string> reported = new(StringComparer.Ordinal);
            foreach (CssDeclaration css in declaration.Property.EmitCss(declaration.Value, context))
            {
                if (!CssCompositionFootprints.All.TryGetValue(css.Property, out ImmutableArray<string> effects))
                {
                    ReportUnreviewed(declaration, css.Property);
                    continue;
                }

                foreach (string effect in effects)
                {
                    if (writes.TryGetValue(effect, out ResolvedDeclaration? previous) && previous != declaration)
                    {
                        if (reported.Add(previous.Property.Name))
                        {
                            diagnostics.Report(MossDiagnostics.OverlappingComposition, declaration.Span,
                                $"{scope}: `{previous.Property.MossName}` (from `{previous.DeclaredIn}`) and " +
                                $"`{declaration.Property.MossName}` (from `{declaration.DeclaredIn}`) " +
                                $"both write CSS `{effect}`",
                                "remove one of the overlapping MOSS properties; emission does not invent an " +
                                "ordering between different properties, even if their CSS values agree");
                        }
                    }
                    else
                    {
                        writes[effect] = declaration;
                    }
                }

                output.Add(css);
            }
        }

        return output.ToImmutable();

        void ReportUnreviewed(ResolvedDeclaration declaration, string cssName) =>
            diagnostics.Report(MossDiagnostics.UnreviewedCompositionMapping, declaration.Span,
                $"{scope}: CSS mapping `{cssName}` has no reviewed composition write set",
                "add and test its shorthand/longhand effects in the property registry before emitting it");
    }
}
