using LillyFrame.Model.Diagnostics;

namespace LillyFrame.Style.Moss.Semantics;

/// <summary>Legacy token-name normalization and collision checks, shared by resolution and CSS emission.</summary>
internal static class TokenCssNames
{
    public static string For(string name) => "--lf-" + name.Replace('.', '-');

    public static void Validate(IEnumerable<(string Name, TextSpan Span)> tokens, DiagnosticBag diagnostics)
    {
        Dictionary<string, string> owners = new(StringComparer.Ordinal);
        foreach ((string name, TextSpan span) in tokens.OrderBy(token => token.Name, StringComparer.Ordinal))
        {
            string cssName = For(name);
            if (owners.TryGetValue(cssName, out string? previous))
            {
                diagnostics.Report(MossDiagnostics.TokenCssNameCollision, span,
                    $"tokens `{previous}` and `{name}` both normalize to CSS `{cssName}`",
                    "rename one token and update its references so their names remain distinct after dots " +
                    "are replaced by hyphens; no automatic fix can choose the intended public name");
            }
            else
            {
                owners.Add(cssName, name);
            }
        }
    }
}
