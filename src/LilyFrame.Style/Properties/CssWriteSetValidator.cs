using System.Collections.Immutable;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Moss.Semantics;
using LilyFrame.Style.Values;

namespace LilyFrame.Style.Properties;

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
        ResolvedDeclaration[] block = declarations.OrderBy(item => item.Property.Order).ToArray();
        foreach (ResolvedDeclaration declaration in block)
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
                writeSet.Check(declaration, emitted, diagnostics, block);
            }

            output.AddRange(emitted);
        }

        return output.ToImmutable();

        void ReportUnreviewed(ResolvedDeclaration declaration, string cssName) =>
            diagnostics.Report(MossDiagnostics.UnreviewedCompositionMapping, declaration.Span,
                $"{scope}: CSS mapping `{cssName}` has no reviewed composition write set",
                "add and test its shorthand/longhand effects in the property registry before emitting it");
    }

    /// <summary>
    /// Whether <paramref name="declaration"/> is a part written beside its whole (<c>margin-top</c> with
    /// <c>margin</c>): in the same emitted block and declared by the same style or keyframes, the part refines the
    /// whole, and the registry order emits it after. That is an ordering the author wrote, not one emission
    /// invents; a part and a whole that come from different styles, or from two keyframe blocks selecting the same
    /// offset, still collide.
    /// </summary>
    private static bool Refines(ResolvedDeclaration declaration, ResolvedDeclaration previous,
        ResolvedDeclaration[] block) =>
        declaration.DeclaredIn == previous.DeclaredIn
        && declaration.Property.Refines.Contains(previous.Property.Name, StringComparer.Ordinal)
        && Array.IndexOf(block, previous) >= 0;

    private void Check(ResolvedDeclaration declaration, ImmutableArray<CssDeclaration> emitted,
        DiagnosticBag diagnostics, ResolvedDeclaration[] block)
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
                    && !(_allowSameProperty && previous.Property.Name == declaration.Property.Name)
                    && !Refines(declaration, previous, block))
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
