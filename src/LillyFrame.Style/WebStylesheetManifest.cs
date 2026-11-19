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

/// <summary>
/// A planned stylesheet link and its provenance. This programmer-facing API does not parse CSS, access assets, or
/// authorize URLs. Hrefs are data, not HTML; the emitter must apply its own security policy and attribute encoding.
/// </summary>
public sealed record WebStylesheetReference
{
    private const string HTTPS_PREFIX = "https://";

    private WebStylesheetReference(WebStylesheetKind kind, string href, string sourceUrl,
        string? sourcePath = null, string? outputAssetPath = null, MossCssWebDocument? document = null)
    {
        Kind = kind;
        Href = href;
        SourceUrl = sourceUrl;
        SourcePath = sourcePath;
        OutputAssetPath = outputAssetPath;
        Document = document;
    }

    /// <summary>Gets the reference's provenance kind.</summary>
    public WebStylesheetKind Kind { get; }

    /// <summary>Gets the absolute HTTPS link target, independent of the HTML document base.</summary>
    public string Href { get; }

    /// <summary>Gets the original or explicitly intended browser URL of the stylesheet.</summary>
    public string SourceUrl { get; }

    /// <summary>Gets the logical project-relative source path for a local file; never a browser base.</summary>
    public string? SourcePath { get; }

    /// <summary>Gets the local or generated asset path relative to the output base; null for remote links.</summary>
    public string? OutputAssetPath { get; }

    /// <summary>Gets the original pass-through document for a generated asset; otherwise null.</summary>
    public MossCssWebDocument? Document { get; }

    /// <summary>
    /// Plans a link to a project asset without moving its browser URL. Specify the original or explicitly intended
    /// stylesheet URL separately from the project source path. The output base is an absolute HTTPS directory URL
    /// ending in a slash; the output asset path is relative to that directory. A different final URL is rejected.
    /// </summary>
    public static WebStylesheetReference Local(string sourcePath, string sourceUrl, string outputBaseUrl,
        string outputAssetPath)
    {
        RequireRelativePath(sourcePath, nameof(sourcePath));
        string href = PlanUnchangedUrl(sourceUrl, outputBaseUrl, outputAssetPath);
        return new WebStylesheetReference(WebStylesheetKind.Local, href, sourceUrl, sourcePath, outputAssetPath);
    }

    /// <summary>
    /// Declares a direct HTTPS link, without inspecting its response or dependencies. The URL must use the supported
    /// canonical ASCII subset, without credentials or fragments; the manifest requires separate remote opt-in.
    /// </summary>
    public static WebStylesheetReference Remote(string url)
    {
        RequireStylesheetUrl(url, nameof(url));
        return new WebStylesheetReference(WebStylesheetKind.Remote, url, url);
    }

    /// <summary>
    /// Plans a link to a pass-through document. The document's asset path must equal the output asset path, relative
    /// to the specified HTTPS output base directory. The caller must also supply the original or intended browser URL;
    /// matching asset paths alone do not prove that the browser base is unchanged. No CSS is rewritten or inlined.
    /// </summary>
    public static WebStylesheetReference Generated(MossCssWebDocument document, string sourceUrl,
        string outputBaseUrl, string outputAssetPath)
    {
        ArgumentNullException.ThrowIfNull(document);
        string href = PlanUnchangedUrl(sourceUrl, outputBaseUrl, outputAssetPath);
        if (!string.Equals(document.AssetPath, outputAssetPath, StringComparison.Ordinal))
        {
            throw new ArgumentException("Unchanged CSS must retain the document's asset path.",
                nameof(outputAssetPath));
        }

        return new WebStylesheetReference(WebStylesheetKind.Generated, href, sourceUrl,
            outputAssetPath: outputAssetPath, document: document);
    }

    private static string PlanUnchangedUrl(string sourceUrl, string outputBaseUrl, string outputAssetPath)
    {
        RequireStylesheetUrl(sourceUrl, nameof(sourceUrl));
        Uri baseUrl = RequireHttpsUrl(outputBaseUrl, nameof(outputBaseUrl));
        string basePath = baseUrl.AbsolutePath;
        if (baseUrl.Query.Length != 0 || !basePath.EndsWith('/') ||
            (basePath.Length > 1 && !IsRelativePath(basePath[1..^1])))
        {
            throw new ArgumentException("Expected an HTTPS directory URL ending in '/', without a query.",
                nameof(outputBaseUrl));
        }

        RequireRelativePath(outputAssetPath, nameof(outputAssetPath));
        // Both components are canonical and the relative path cannot escape the declared directory.
        string href = outputBaseUrl + outputAssetPath;
        if (!string.Equals(sourceUrl, href, StringComparison.Ordinal))
        {
            throw new ArgumentException(
                "Unchanged CSS must keep its exact browser URL. Preserve that URL or rebase with CSS-aware tooling.",
                nameof(sourceUrl));
        }

        return href;
    }

    private static void RequireStylesheetUrl(string value, string parameterName)
    {
        Uri url = RequireHttpsUrl(value, parameterName);
        string query = url.Query;
        if (!IsRelativePath(url.AbsolutePath[1..]) ||
            (query.Length != 0 && (query.Length == 1 || !query[1..].All(IsQueryCharacter))))
        {
            throw new ArgumentException("Expected a stylesheet path and an optional non-empty ASCII query.",
                parameterName);
        }
    }

    private static Uri RequireHttpsUrl(string value, string parameterName)
    {
        ArgumentNullException.ThrowIfNull(value, parameterName);
        if (!value.StartsWith(HTTPS_PREFIX, StringComparison.Ordinal) ||
            value.Any(c => c is < '!' or > '~' or '\\' or '%' or '#') ||
            !Uri.TryCreate(value, UriKind.Absolute, out Uri? url) ||
            !url.IsWellFormedOriginalString() || url.HostNameType != UriHostNameType.Dns ||
            !IsDnsHost(url.Host) || url.Port == 0)
        {
            throw new ArgumentException("Expected a canonical HTTPS URL with a plain ASCII DNS host.", parameterName);
        }

        // Reject normalization rather than comparing normalized URLs. Rebuilding without user info also excludes
        // empty credentials (https://@host/...), which are not distinguishable via UserInfo alone.
        string port = url.IsDefaultPort ? string.Empty : ":" + url.Port.ToString(CultureInfo.InvariantCulture);
        if (!string.Equals(value, HTTPS_PREFIX + url.Host + port + url.AbsolutePath + url.Query,
                StringComparison.Ordinal))
        {
            throw new ArgumentException("The HTTPS URL must be canonical, without credentials or fragments.",
                parameterName);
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
    /// </summary>
    public static ImmutableArray<WebStylesheetReference> Plan(IEnumerable<WebStylesheetReference> references,
        bool allowRemote = false)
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

            entries.Add(reference);
        }

        return entries.ToImmutable();
    }
}
