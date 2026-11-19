using System.Collections.Immutable;
using LillyFrame.Style.Moss;
using LillyFrame.Style.Moss.Semantics;
using LillyFrame.Style.Values;

namespace LillyFrame.Style.Properties;

/// <summary>
/// One persistent write set, optionally shared by all blocks selecting the same emitted keyframe offset.
/// </summary>
internal sealed class CssWriteSetValidator
{
    private readonly Dictionary<string, ResolvedDeclaration> _writes = new(StringComparer.Ordinal);
    private readonly string _scope;
    private readonly bool _allowSameProperty;

    public CssWriteSetValidator(string scope, bool allowSameProperty = false)
    {
        _scope = scope;
        _allowSameProperty = allowSameProperty;
    }

    /// <summary>
    /// Audits mappings once and retains their actual output; multiple write sets never re-invoke delegates.
    /// </summary>
    public static ImmutableArray<CssDeclaration> Emit(IEnumerable<ResolvedDeclaration> declarations,
        CssEmitContext context, DiagnosticBag diagnostics, string scope, IReadOnlySet<string> keyframeNames,
        IReadOnlyList<CssWriteSetValidator>? writeSets = null)
    {
        writeSets ??= new[] { new CssWriteSetValidator(scope) };
        ImmutableArray<CssDeclaration>.Builder output = ImmutableArray.CreateBuilder<CssDeclaration>();
        foreach (ResolvedDeclaration declaration in declarations.OrderBy(item => item.Property.Order))
        {
            if (!ReferenceEquals(declaration.Property, PropertyRegistry.Find(declaration.Property.Name)))
            {
                ReportUnreviewed(declaration, declaration.Property.Name);
                continue;
            }

            if (declaration.Value is AnimationValue animation && !CssIdentifier.IsRepresentable(animation.Keyframes))
            {
                diagnostics.Report(MossDiagnostics.InvalidKeyframes, declaration.Span,
                    $"{scope}: animation name cannot be represented injectively as a CSS identifier",
                    "use a nonempty name containing valid Unicode scalars, without NUL");
                continue;
            }

            if (declaration.Value is AnimationValue reference && !keyframeNames.Contains(reference.Keyframes))
            {
                diagnostics.Report(MossDiagnostics.UnknownKeyframes, declaration.Span,
                    $"{scope}: animation references missing keyframes `{reference.Keyframes}`",
                    "provide the referenced keyframes in this resolved sheet or correct the animation name");
                continue;
            }

            ImmutableArray<CssDeclaration> emitted = declaration.Property.EmitCss(declaration.Value, context);
            foreach (CssDeclaration css in emitted)
            {
                if (!CssCompositionFootprints.All.ContainsKey(css.Property))
                {
                    ReportUnreviewed(declaration, css.Property);
                }
            }

            foreach (CssWriteSetValidator writeSet in writeSets)
            {
                writeSet.Check(declaration, emitted, diagnostics);
            }

            output.AddRange(emitted);
        }

        return output.ToImmutable();

        void ReportUnreviewed(ResolvedDeclaration declaration, string cssName) =>
            diagnostics.Report(MossDiagnostics.UnreviewedCompositionMapping, declaration.Span,
                $"{scope}: CSS mapping `{cssName}` has no reviewed composition write set",
                "add and test its shorthand/longhand effects in the property registry before emitting it");
    }

    private void Check(ResolvedDeclaration declaration, ImmutableArray<CssDeclaration> emitted,
        DiagnosticBag diagnostics)
    {
        HashSet<string> reported = new(StringComparer.Ordinal);
        foreach (CssDeclaration css in emitted)
        {
            if (!CssCompositionFootprints.All.TryGetValue(css.Property, out ImmutableArray<string> effects))
            {
                continue;
            }

            foreach (string effect in effects)
            {
                if (_writes.TryGetValue(effect, out ResolvedDeclaration? previous) && previous != declaration
                    && !(_allowSameProperty && previous.Property.Name == declaration.Property.Name))
                {
                    if (reported.Add(previous.Property.Name))
                    {
                        diagnostics.Report(MossDiagnostics.OverlappingComposition, declaration.Span,
                            $"{_scope}: `{previous.Property.MossName}` (from `{previous.DeclaredIn}`) and " +
                            $"`{declaration.Property.MossName}` (from `{declaration.DeclaredIn}`) " +
                            $"both write CSS `{effect}`",
                            "remove one of the overlapping MOSS properties; emission does not invent an " +
                            "ordering between different properties, even if their CSS values agree");
                    }
                }
                else
                {
                    _writes[effect] = declaration;
                }
            }
        }
    }
}
