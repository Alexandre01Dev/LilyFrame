namespace LillyFrame.Style.Moss;

/// <summary>Describes how a standard CSS document was handled for browser delivery.</summary>
public enum MossCssWebProcessing
{
    /// <summary>The CSS is preserved verbatim; LillyFrame does not parse, validate, or transform it.</summary>
    PassThrough,
}

/// <summary>
/// A standard CSS asset preserved for browser use. Its asset path is part of the document because CSS imports and
/// relative URLs resolve from the stylesheet's location.
/// </summary>
public sealed record MossCssWebDocument
{
    internal MossCssWebDocument(string css, string assetPath)
    {
        Css = css;
        AssetPath = assetPath;
    }

    /// <summary>Gets the exact source text supplied to <see cref="MossCssWebCompiler.Preserve"/>.</summary>
    public string Css { get; }

    /// <summary>Gets the stable asset path that must be retained for unchanged relative URL semantics.</summary>
    public string AssetPath { get; }

    /// <summary>Gets the processing provenance. Standard CSS documents are pass-through only.</summary>
    public MossCssWebProcessing Processing => MossCssWebProcessing.PassThrough;

    /// <summary>
    /// Gets the CSS for emission at its original asset path. A different path requires explicit asset-aware handling
    /// by the caller because imports and relative URLs may otherwise resolve differently.
    /// </summary>
    /// <param name="outputAssetPath">The path where the CSS asset will be emitted.</param>
    /// <returns>The original CSS source, unchanged.</returns>
    /// <exception cref="ArgumentException">The output path is null, empty, or whitespace.</exception>
    /// <exception cref="InvalidOperationException">The output path differs from <see cref="AssetPath"/>.</exception>
    public string GetCssForEmission(string outputAssetPath)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(outputAssetPath);
        if (!string.Equals(AssetPath, outputAssetPath, StringComparison.Ordinal))
        {
            throw new InvalidOperationException(
                "Standard CSS must keep its original asset path unless the caller explicitly rebases its assets.");
        }

        return Css;
    }
}

/// <summary>
/// Explicit entry point for standard CSS intended for browser use. This API never guesses between CSS and typed MOSS.
/// </summary>
public static class MossCssWebCompiler
{
    /// <summary>
    /// Preserves standard CSS without parsing, validating, reordering, scoping, or rewriting it.
    /// </summary>
    /// <param name="sourceText">The CSS source, retained exactly as provided.</param>
    /// <param name="assetPath">The stable output asset path used as the base for relative URLs and imports.</param>
    /// <returns>A pass-through CSS document for browser delivery at <paramref name="assetPath"/>.</returns>
    /// <exception cref="ArgumentNullException"><paramref name="sourceText"/> is null.</exception>
    /// <exception cref="ArgumentException"><paramref name="assetPath"/> is null, empty, or whitespace.</exception>
    public static MossCssWebDocument Preserve(string sourceText, string assetPath)
    {
        ArgumentNullException.ThrowIfNull(sourceText);
        ArgumentException.ThrowIfNullOrWhiteSpace(assetPath);
        return new MossCssWebDocument(sourceText, assetPath);
    }
}
