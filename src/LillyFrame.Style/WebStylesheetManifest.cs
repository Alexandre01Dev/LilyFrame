using System.Collections.Immutable;
using System.Globalization;

using LillyFrame.Style.Moss;

namespace LillyFrame.Style;

/// <summary>Provenance of a stylesheet link, not a classification of its CSS syntax.</summary>
public enum WebStylesheetKind
{
    /// <summary>A project asset to be served at a caller-supplied web URL.</summary>
    Local,

    /// <summary>A stylesheet linked directly at an external HTTPS URL.</summary>
    Remote,

    /// <summary>An in-memory pass-through CSS document, to be served as its own asset.</summary>
    Generated,
}

/// <summary>How the plan identifies the browser location of the stylesheet.</summary>
public enum WebStylesheetAddressing
{
    /// <summary>An exact absolute HTTPS URL.</summary>
    AbsoluteHttps,

    /// <summary>An exact browser path only. The backend must verify the effective origin and hosting.</summary>
    RootRelative,

    /// <summary>Development-only HTTP on a literal loopback host with an explicit non-default port.</summary>
    LoopbackHttp,
}

/// <summary>
/// A planned stylesheet link and its provenance. This programmer-facing API does not parse CSS, access assets, or
/// authorize URLs. Hrefs are data, not HTML; the emitter must apply its own security policy and attribute encoding.
/// </summary>
public sealed record WebStylesheetReference
{
    private const string HTTPS_PREFIX = "https://";
    private const string HTTP_PREFIX = "http://";

    private WebStylesheetReference(WebStylesheetKind kind, WebStylesheetAddressing addressing, string href,
        string sourceUrl, string? sourcePath = null, string? outputAssetPath = null,
        MossCssWebDocument? document = null)
    {
        Kind = kind;
        Addressing = addressing;
        Href = href;
        SourceUrl = sourceUrl;
        SourcePath = sourcePath;
        OutputAssetPath = outputAssetPath;
        Document = document;
    }

    /// <summary>Gets the reference's provenance kind.</summary>
    public WebStylesheetKind Kind { get; }

    /// <summary>Gets the addressing mode, including whether the origin is unchecked or for development only.</summary>
    public WebStylesheetAddressing Addressing { get; }

    /// <summary>Gets the absolute link, or a root-relative link that needs the effective HTML base origin.</summary>
    public string Href { get; }

    /// <summary>Gets the original or intended browser URL, or browser path in root-relative mode.</summary>
    public string SourceUrl { get; }

    /// <summary>Gets the logical project-relative source path for a local file; never a browser base.</summary>
    public string? SourcePath { get; }

    /// <summary>Gets the local or generated asset path relative to the output base; null for remote links.</summary>
    public string? OutputAssetPath { get; }

    /// <summary>Gets the original pass-through document for a generated asset; otherwise null.</summary>
    public MossCssWebDocument? Document { get; }

    /// <summary>
    /// Plans a project asset at the exact original or intended browser location, separate from the source file path.
    /// The output base must be a directory ending in '/'. It is absolute HTTPS by default; opt into root-relative
    /// paths to preserve the path only, or absolute loopback HTTP for development.
    /// </summary>
    public static WebStylesheetReference Local(string sourcePath, string sourceUrl, string outputBaseUrl,
        string outputAssetPath, WebStylesheetAddressing addressing = WebStylesheetAddressing.AbsoluteHttps)
    {
        RequireRelativePath(sourcePath, nameof(sourcePath));
        string href = PlanUnchangedUrl(sourceUrl, outputBaseUrl, outputAssetPath, addressing);
        return new WebStylesheetReference(WebStylesheetKind.Local, addressing, href, sourceUrl, sourcePath,
            outputAssetPath);
    }

    /// <summary>
    /// Declares a direct HTTPS link, without inspecting its response or dependencies. The URL must use the supported
    /// canonical ASCII subset, without credentials or fragments; the manifest requires separate remote opt-in.
    /// </summary>
    public static WebStylesheetReference Remote(string url)
    {
        RequireStylesheetUrl(RequireAbsoluteUrl(url, nameof(url), loopbackHttp: false), nameof(url));
        return new WebStylesheetReference(WebStylesheetKind.Remote, WebStylesheetAddressing.AbsoluteHttps, url, url);
    }

    /// <summary>
    /// Plans a link to a pass-through document with the same addressing rules as <see cref="Local"/>.
    /// The document's asset path must equal the output asset path relative to the output base directory.
    /// No CSS is rewritten or inlined.
    /// </summary>
    public static WebStylesheetReference Generated(MossCssWebDocument document, string sourceUrl,
        string outputBaseUrl, string outputAssetPath,
        WebStylesheetAddressing addressing = WebStylesheetAddressing.AbsoluteHttps)
    {
        ArgumentNullException.ThrowIfNull(document);
        string href = PlanUnchangedUrl(sourceUrl, outputBaseUrl, outputAssetPath, addressing);
        if (!string.Equals(document.AssetPath, outputAssetPath, StringComparison.Ordinal))
        {
            throw new ArgumentException("Unchanged CSS must retain the document's asset path.",
                nameof(outputAssetPath));
        }

        return new WebStylesheetReference(WebStylesheetKind.Generated, addressing, href, sourceUrl,
            outputAssetPath: outputAssetPath, document: document);
    }

    private static string PlanUnchangedUrl(string sourceUrl, string outputBaseUrl, string outputAssetPath,
        WebStylesheetAddressing addressing)
    {
        switch (addressing)
        {
            case WebStylesheetAddressing.RootRelative:
                ArgumentNullException.ThrowIfNull(sourceUrl);
                ArgumentNullException.ThrowIfNull(outputBaseUrl);
                if (!sourceUrl.StartsWith('/') || !IsRelativePath(sourceUrl[1..]))
                {
                    throw new ArgumentException("Expected a root-relative stylesheet path.", nameof(sourceUrl));
                }

                RequireDirectoryPath(outputBaseUrl, nameof(outputBaseUrl));
                break;
            case WebStylesheetAddressing.AbsoluteHttps:
            case WebStylesheetAddressing.LoopbackHttp:
                bool loopbackHttp = addressing == WebStylesheetAddressing.LoopbackHttp;
                RequireStylesheetUrl(RequireAbsoluteUrl(sourceUrl, nameof(sourceUrl), loopbackHttp), nameof(sourceUrl));
                Uri baseUrl = RequireAbsoluteUrl(outputBaseUrl, nameof(outputBaseUrl), loopbackHttp);
                if (baseUrl.Query.Length != 0)
                {
                    throw new ArgumentException("The output directory URL cannot have a query.", nameof(outputBaseUrl));
                }

                RequireDirectoryPath(baseUrl.AbsolutePath, nameof(outputBaseUrl));
                break;
            default:
                throw new ArgumentOutOfRangeException(nameof(addressing));
        }

        RequireRelativePath(outputAssetPath, nameof(outputAssetPath));
        // Both components are canonical and the relative path cannot escape the declared directory.
        string href = outputBaseUrl + outputAssetPath;
        if (!string.Equals(sourceUrl, href, StringComparison.Ordinal))
        {
            throw new ArgumentException(
                "Unchanged CSS must keep its declared browser location. Preserve it or rebase with CSS-aware tooling.",
                nameof(sourceUrl));
        }

        return href;
    }

    private static void RequireDirectoryPath(string path, string parameterName)
    {
        if (!path.StartsWith('/') || !path.EndsWith('/') || (path.Length > 1 && !IsRelativePath(path[1..^1])))
        {
            throw new ArgumentException("Expected a root-relative directory path ending in '/'.", parameterName);
        }
    }

    private static void RequireStylesheetUrl(Uri url, string parameterName)
    {
        string query = url.Query;
        if (!IsRelativePath(url.AbsolutePath[1..]) ||
            (query.Length != 0 && (query.Length == 1 || !query[1..].All(IsQueryCharacter))))
        {
            throw new ArgumentException("Expected a stylesheet path and an optional non-empty ASCII query.",
                parameterName);
        }
    }

    private static Uri RequireAbsoluteUrl(string value, string parameterName, bool loopbackHttp)
    {
        ArgumentNullException.ThrowIfNull(value, parameterName);
        string prefix = loopbackHttp ? HTTP_PREFIX : HTTPS_PREFIX;
        if (!value.StartsWith(prefix, StringComparison.Ordinal) ||
            value.Any(c => c is < '!' or > '~' or '\\' or '%' or '#') ||
            !Uri.TryCreate(value, UriKind.Absolute, out Uri? url) || !url.IsWellFormedOriginalString())
        {
            throw new ArgumentException("Expected a canonical absolute URL for the selected addressing mode.",
                parameterName);
        }

        if (loopbackHttp)
        {
            // These are exact host spellings after the raw-input comparison below, not a DNS or IP-range check.
            if (url.Host is not ("localhost" or "127.0.0.1" or "[::1]") || url.IsDefaultPort || url.Port == 0 ||
                value.Contains('@'))
            {
                throw new ArgumentException("Development HTTP requires localhost, 127.0.0.1, or [::1], a canonical " +
                    "explicit non-default port, and no '@' characters.", parameterName);
            }
        }
        else if (url.HostNameType != UriHostNameType.Dns || !IsDnsHost(url.Host) || url.Port == 0)
        {
            throw new ArgumentException("Expected a canonical HTTPS URL with a plain ASCII DNS host.", parameterName);
        }

        // Reject aliases, escapes, and other normalization rather than comparing normalized URLs. Rebuilding without
        // user info also excludes empty credentials (https://@host/...), which UserInfo alone does not distinguish.
        string port = url.IsDefaultPort ? string.Empty : ":" + url.Port.ToString(CultureInfo.InvariantCulture);
        if (!string.Equals(value, prefix + url.Host + port + url.AbsolutePath + url.Query, StringComparison.Ordinal))
        {
            throw new ArgumentException("The URL must be canonical, without credentials or fragments.", parameterName);
        }

        return url;
    }

    private static bool IsDnsHost(string host)
    {
        string[] labels = host.Split('.');
        // A letter at the start of the final label avoids browser numeric-host interpretation.
        return host.Length <= 253 && labels.All(label =>
            label.Length is > 0 and <= 63 && label[0] != '-' && label[^1] != '-' &&
            !label.StartsWith("xn--", StringComparison.Ordinal) &&
            label.All(c => char.IsAsciiLetterLower(c) || char.IsAsciiDigit(c) || c == '-')) &&
            char.IsAsciiLetterLower(labels[^1][0]);
    }

    private static void RequireRelativePath(string value, string parameterName)
    {
        ArgumentNullException.ThrowIfNull(value, parameterName);
        if (!IsRelativePath(value))
        {
            throw new ArgumentException("Expected a non-empty, slash-separated relative ASCII asset path.",
                parameterName);
        }
    }

    private static bool IsRelativePath(string value) => value.Split('/').All(segment =>
        segment.Length > 0 && !segment.EndsWith('.') && segment.All(IsPathCharacter));

    private static bool IsPathCharacter(char c) => char.IsAsciiLetterOrDigit(c) || c is '-' or '_' or '.' or '~' or
        '@' or '+';

    private static bool IsQueryCharacter(char c) => IsPathCharacter(c) || c is '&' or '=' or ':' or ',' or ';' or '/';
}

/// <summary>Snapshots programmer-supplied stylesheet references as an ordered, read-only web emission plan.</summary>
public static class WebStylesheetManifest
{
    /// <summary>
    /// Retains every reference in enumeration order, including repeated links. An empty plan is allowed. Set
    /// <paramref name="allowRemote"/> only with explicit user consent; it does not authorize or resolve CSS imports.
    /// Set <paramref name="allowLoopbackHttp"/> only for an explicitly selected local development plan.
    /// </summary>
    public static ImmutableArray<WebStylesheetReference> Plan(IEnumerable<WebStylesheetReference> references,
        bool allowRemote = false, bool allowLoopbackHttp = false)
    {
        ArgumentNullException.ThrowIfNull(references);
        ImmutableArray<WebStylesheetReference>.Builder entries = ImmutableArray.CreateBuilder<WebStylesheetReference>();
        foreach (WebStylesheetReference reference in references)
        {
            if (reference is null)
            {
                throw new ArgumentException("A stylesheet reference cannot be null.", nameof(references));
            }

            if (reference.Kind == WebStylesheetKind.Remote && !allowRemote)
            {
                throw new ArgumentException("Remote stylesheet links require explicit opt-in.", nameof(references));
            }

            if (reference.Addressing == WebStylesheetAddressing.LoopbackHttp && !allowLoopbackHttp)
            {
                throw new ArgumentException("Development HTTP stylesheet links require explicit opt-in.",
                    nameof(references));
            }

            entries.Add(reference);
        }

        return entries.ToImmutable();
    }
}
