using System.Collections.Immutable;
using System.Text;
using LillyFrame.Model.Diagnostics;
using LillyFrame.Style.Moss.Semantics;
using LillyFrame.Style.Properties;
using LillyFrame.Style.Values;

namespace LillyFrame.Style.Moss;

/// <summary>Exports explicit property views or conservative literal views, without guessing a token's type.</summary>
internal static class CssTokenExporter
{
    public static string Emit(ResolvedStyleSheet sheet, CssTokenExports exports, CssEmitContext context,
        IReadOnlySet<string> keyframeNames, DiagnosticBag diagnostics)
    {
        if (exports.PropertyByToken is null)
        {
            diagnostics.Report(MossDiagnostics.CssTokenExport, new TextSpan(0, 0),
                "CSS token export property map cannot be null", "use CssTokenExports.Default or CssTokenExports.None");
            return "";
        }

        ImmutableSortedDictionary<string, string> properties = exports.PropertyByToken
            .WithComparers(StringComparer.Ordinal);
        foreach (string tokenName in properties.Keys)
        {
            if (sheet.FindToken(tokenName) is null)
            {
                diagnostics.Report(MossDiagnostics.UnknownToken, new TextSpan(0, 0),
                    $"CSS export refers to unknown token `{tokenName}`",
                    "use a token declared in this sheet; export policy names are case-sensitive");
            }
        }

        StringBuilder values = new StringBuilder();
        foreach (ResolvedToken token in sheet.Tokens.OrderBy(item => item.Name, StringComparer.Ordinal))
        {
            string? text;
            if (properties.TryGetValue(token.Name, out string? propertyName))
            {
                PropertyDefinition? property = propertyName is null ? null : PropertyRegistry.Find(propertyName)
                    ?? PropertyRegistry.FindByMossName(propertyName);
                if (property is null)
                {
                    diagnostics.Report(MossDiagnostics.CssTokenExport, token.Span,
                        $"CSS export of `{token.Name}` uses unknown property context `{propertyName}`",
                        "choose a property name from PropertyRegistry; CSS properties are not guessed");
                    continue;
                }

                // Parse the already resolved atoms using their original spans, not fabricated MOSS source. Context
                // is explicit: the same token can still expand under a different property in a typed style.
                StyleValue? value = StyleValueParser.Parse(property, token.Value, diagnostics);
                if (value is null)
                {
                    continue;
                }

                ResolvedDeclaration declaration = new ResolvedDeclaration(property, value, token.Span,
                    "CSS token " + token.Name);
                ImmutableArray<CssDeclaration> emitted = CssWriteSetValidator.Emit(new[] { declaration }, context,
                    diagnostics, "CSS token " + token.Name, keyframeNames);
                if (emitted.IsEmpty)
                {
                    continue;
                }

                if (emitted.Length != 1)
                {
                    diagnostics.Report(MossDiagnostics.CssTokenExport, token.Span,
                        $"CSS export of `{token.Name}` as `{property.MossName}` requires multiple declarations",
                        "one custom property cannot preserve this compound mapping; omit its CSS export with " +
                        "CssTokenExports.None and keep using the token in typed MOSS");
                    continue;
                }

                text = emitted[0].Value;
            }
            else if (!exports.IncludeUnspecified)
            {
                continue;
            }
            else if (ContainsKeyframeName(token.Value, keyframeNames))
            {
                diagnostics.Report(MossDiagnostics.CssTokenExport, token.Span,
                    $"untyped token `{token.Name}` contains a keyframe name without a CSS export property context",
                    "choose its intended whole-property CSS view with WithProperty(tokenName, propertyName), " +
                    "or omit untyped CSS exports with CssTokenExports.None; typed MOSS expansion is unchanged");
                continue;
            }
            else
            {
                text = token.Text;
            }

            values.Append(token.CustomPropertyName).Append(':').Append(text).Append(';');
        }

        return values.Length == 0 ? "" : ":root{" + values + "}";
    }

    private static bool ContainsKeyframeName(AtomList value, IReadOnlySet<string> names) =>
        value.Items.SelectMany(item => item).Any(atom => ContainsKeyframeName(atom, names));

    private static bool ContainsKeyframeName(Atom atom, IReadOnlySet<string> names) => atom switch
    {
        KeywordAtom keyword => names.Contains(keyword.Keyword),
        StringAtom text => names.Contains(text.Value),
        FunctionAtom function => function.Arguments.SelectMany(argument => argument)
            .Any(argument => ContainsKeyframeName(argument, names)),
        _ => false,
    };
}
