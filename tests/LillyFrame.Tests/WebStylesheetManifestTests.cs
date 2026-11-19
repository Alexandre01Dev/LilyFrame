using System.Collections.Immutable;

using LillyFrame.Style;
using LillyFrame.Style.Moss;

namespace LillyFrame.Tests;

public sealed class WebStylesheetManifestTests
{
    private const string OUTPUT_BASE = "https://site.test:8443/preview/v2/";
    private const string ASSET_PATH = "assets/app.css";
    private const string ASSET_URL = OUTPUT_BASE + ASSET_PATH;
    private const string CDN_URL = "https://cdn.test/npm/@scope/theme@4.1/styles.css?v=4&mode=full";

    [Fact]
    public void PlanPreservesTheExactSequenceIncludingRepeatedReferences()
    {
        WebStylesheetReference local = WebStylesheetReference.Local("src/z.css", ASSET_URL, OUTPUT_BASE, ASSET_PATH);
        WebStylesheetReference remote = WebStylesheetReference.Remote(CDN_URL);
        WebStylesheetReference generated = WebStylesheetReference.Generated(
            MossCssWebCompiler.Preserve("@layer base;", "assets/a.css"), OUTPUT_BASE + "assets/a.css", OUTPUT_BASE,
            "assets/a.css");
        WebStylesheetReference repeatedRemote = WebStylesheetReference.Remote(CDN_URL);
        Assert.Equal(remote, repeatedRemote);
        Assert.NotSame(remote, repeatedRemote);

        ImmutableArray<WebStylesheetReference> plan =
            WebStylesheetManifest.Plan([local, remote, generated, local, repeatedRemote], allowRemote: true);

        Assert.Collection(plan,
            item => Assert.Same(local, item),
            item => Assert.Same(remote, item),
            item => Assert.Same(generated, item),
            item => Assert.Same(local, item),
            item => Assert.Same(repeatedRemote, item));
    }

    [Fact]
    public void PlanSnapshotsTheInputAndIsDeterministicByOrderedContents()
    {
        WebStylesheetReference first = WebStylesheetReference.Remote(CDN_URL);
        WebStylesheetReference[] input = [first, first];
        ImmutableArray<WebStylesheetReference> plan = WebStylesheetManifest.Plan(input, allowRemote: true);
        input[0] = WebStylesheetReference.Remote("https://cdn.test/other.css");
        ImmutableArray<WebStylesheetReference> second = WebStylesheetManifest.Plan(
            [WebStylesheetReference.Remote(CDN_URL), WebStylesheetReference.Remote(CDN_URL)], allowRemote: true);

        Assert.Same(first, plan[0]);
        Assert.Equal<WebStylesheetReference>(plan, second);
        Assert.Throws<NotSupportedException>(() => ((IList<WebStylesheetReference>)plan)[0] = input[0]);
    }

    [Fact]
    public void EmptyPlanIsValid()
    {
        ImmutableArray<WebStylesheetReference> plan = WebStylesheetManifest.Plan([]);

        Assert.False(plan.IsDefault);
        Assert.Empty(plan);
    }

    [Fact]
    public void LocalPathIsProvenanceNotTheBrowserBase()
    {
        const string sourcePath = "authoring/.themes/App+Dark.css";
        WebStylesheetReference item = Assert.Single(WebStylesheetManifest.Plan(
            [WebStylesheetReference.Local(sourcePath, ASSET_URL, OUTPUT_BASE, ASSET_PATH)]));

        Assert.Equal(WebStylesheetKind.Local, item.Kind);
        Assert.Equal(sourcePath, item.SourcePath);
        Assert.Equal(ASSET_URL, item.SourceUrl);
        Assert.Equal(ASSET_URL, item.Href);
        Assert.Equal(ASSET_PATH, item.OutputAssetPath);
        Assert.Null(item.Document);
    }

    [Fact]
    public void GeneratedCssIsAnUnchangedExternalAssetAtTheExplicitBase()
    {
        const string css = "\uFEFF@import url('./theme.css') layer(theme);\r\n@import \"tailwindcss\";\r\n" +
            "@layer theme, base, utilities;\r\n" +
            "@layer utilities { .md\\:grid { --label: 'été 🐸'; background: url(../img/mark%20one.svg) } }\r\n";
        MossCssWebDocument document = MossCssWebCompiler.Preserve(css, ASSET_PATH);
        WebStylesheetReference item = Assert.Single(WebStylesheetManifest.Plan(
            [WebStylesheetReference.Generated(document, ASSET_URL, OUTPUT_BASE, ASSET_PATH)]));

        Assert.Equal(WebStylesheetKind.Generated, item.Kind);
        Assert.Equal(ASSET_URL, item.Href);
        Assert.Equal(ASSET_URL, item.SourceUrl);
        Assert.Equal(ASSET_PATH, item.OutputAssetPath);
        Assert.Null(item.SourcePath);
        MossCssWebDocument plannedDocument = Assert.IsType<MossCssWebDocument>(item.Document);
        Assert.Same(document, plannedDocument);
        Assert.Equal(ASSET_PATH, plannedDocument.AssetPath);
        Assert.Equal(MossCssWebProcessing.PassThrough, plannedDocument.Processing);
        Assert.Same(css, plannedDocument.GetCssForEmission(Assert.IsType<string>(item.OutputAssetPath)));
    }

    [Fact]
    public void GeneratedCssPlanningDoesNotValidateCss()
    {
        const string css = "@layer { .unfinished { color:";
        MossCssWebDocument document = MossCssWebCompiler.Preserve(css, "app.css");
        WebStylesheetReference item = Assert.Single(WebStylesheetManifest.Plan(
            [WebStylesheetReference.Generated(document, "https://site.test/app.css", "https://site.test/",
                "app.css")]));

        Assert.Equal(css, item.Document?.Css);
    }

    [Fact]
    public void RemoteLinksRequireExplicitOptInAndRemainUnescapedData()
    {
        WebStylesheetReference remote = WebStylesheetReference.Remote(CDN_URL);

        Assert.Throws<ArgumentException>("references", () => WebStylesheetManifest.Plan([remote]));
        WebStylesheetReference item = Assert.Single(WebStylesheetManifest.Plan([remote], allowRemote: true));
        Assert.Equal(WebStylesheetKind.Remote, item.Kind);
        Assert.Equal(CDN_URL, item.Href);
        Assert.Equal(CDN_URL, item.SourceUrl);
        Assert.Null(item.SourcePath);
        Assert.Null(item.OutputAssetPath);
        Assert.Null(item.Document);
    }

    [Theory]
    [InlineData("https://other.test:8443/preview/v2/assets/app.css")]
    [InlineData("https://site.test:8444/preview/v2/assets/app.css")]
    [InlineData("https://site.test:8443/preview/v1/assets/app.css")]
    [InlineData("https://site.test:8443/preview/v2/assets/APP.css")]
    [InlineData(ASSET_URL + "?version=1")]
    public void UnchangedOutputRejectsChangesToTheActualStylesheetUrl(string sourceUrl)
    {
        MossCssWebDocument document = MossCssWebCompiler.Preserve("@import './theme.css';", ASSET_PATH);

        Assert.Throws<ArgumentException>("sourceUrl",
            () => WebStylesheetReference.Local("src/app.css", sourceUrl, OUTPUT_BASE, ASSET_PATH));
        Assert.Throws<ArgumentException>("sourceUrl",
            () => WebStylesheetReference.Generated(document, sourceUrl, OUTPUT_BASE, ASSET_PATH));
    }

    [Fact]
    public void GeneratedOutputRejectsADifferentAssetPathEvenWhenTheBrowserUrlMatches()
    {
        MossCssWebDocument document = MossCssWebCompiler.Preserve(".a { color: red }", "source/app.css");

        Assert.Throws<ArgumentException>("outputAssetPath",
            () => WebStylesheetReference.Generated(document, ASSET_URL, OUTPUT_BASE, ASSET_PATH));
    }

    [Theory]
    [InlineData("")]
    [InlineData(" ")]
    [InlineData("assets/app.css ")]
    [InlineData("/assets/app.css")]
    [InlineData("assets/app.css/")]
    [InlineData("assets//app.css")]
    [InlineData("assets/./app.css")]
    [InlineData("assets/../app.css")]
    [InlineData("assets/dir./app.css")]
    [InlineData("assets\\app.css")]
    [InlineData("assets/a\n.css")]
    [InlineData("assets/a\0.css")]
    [InlineData("assets/é.css")]
    [InlineData("assets/a%20b.css")]
    [InlineData("assets/%2e%2e/app.css")]
    [InlineData("assets/app.css?x=1")]
    [InlineData("assets/app.css#x")]
    [InlineData("C:/app.css")]
    [InlineData("file:///assets/app.css")]
    [InlineData("https://site.test/app.css")]
    public void LocalSourceAndOutputPathsRejectAmbiguousInput(string path)
    {
        Assert.Throws<ArgumentException>("sourcePath",
            () => WebStylesheetReference.Local(path, ASSET_URL, OUTPUT_BASE, ASSET_PATH));
        Assert.Throws<ArgumentException>("outputAssetPath",
            () => WebStylesheetReference.Local("src/app.css", ASSET_URL, OUTPUT_BASE, path));
    }

    [Theory]
    [InlineData("https://site.test")]
    [InlineData("https://site.test/preview")]
    [InlineData("https://site.test//preview/")]
    [InlineData("https://site.test/preview/../")]
    [InlineData("https://site.test/preview/?version=1")]
    [InlineData("https://site.test/preview/#here")]
    [InlineData("https://site.test/preview%2f/")]
    [InlineData("http://site.test/preview/")]
    [InlineData("/preview/")]
    public void OutputBaseMustBeAnExplicitHttpsDirectoryUrl(string outputBaseUrl)
    {
        Assert.Throws<ArgumentException>("outputBaseUrl",
            () => WebStylesheetReference.Local("src/app.css", ASSET_URL, outputBaseUrl, ASSET_PATH));
    }

    [Theory]
    [InlineData("")]
    [InlineData("https://")]
    [InlineData("https:///cdn.test/a.css")]
    [InlineData("https://cdn.test/")]
    [InlineData("//cdn.test/a.css")]
    [InlineData("http://cdn.test/a.css")]
    [InlineData("file:///a.css")]
    [InlineData("javascript:alert(1)")]
    [InlineData("data:text/css,a{}")]
    [InlineData("HTTPS://cdn.test/a.css")]
    [InlineData("https://CDN.test/a.css")]
    [InlineData("https://cdn.test:443/a.css")]
    [InlineData("https://cdn.test:0/a.css")]
    [InlineData("https://cdn.test:65536/a.css")]
    [InlineData("https://cdn.test:08443/a.css")]
    [InlineData("https://cdn.test./a.css")]
    [InlineData("https://cdn.0x40/a.css")]
    [InlineData("https://127.0.0.1/a.css")]
    [InlineData("https://cdn..test/a.css")]
    [InlineData("https://münich.test/a.css")]
    [InlineData("https://xn--mnich-kva.test/a.css")]
    [InlineData("https://user:pass@cdn.test/a.css")]
    [InlineData("https://@cdn.test/a.css")]
    [InlineData("https://cdn.test/a.css#fragment")]
    [InlineData("https://cdn.test/a.css#")]
    [InlineData("https://cdn.test/a/../b.css")]
    [InlineData("https://cdn.test/a/%2e%2E/b.css")]
    [InlineData("https://cdn.test/a%2fb.css")]
    [InlineData("https://cdn.test/a%252fb.css")]
    [InlineData("https://cdn.test/a.css?x=%0A")]
    [InlineData("https://cdn.test/a.css?x=%zz")]
    [InlineData("https://cdn.test/a.css?")]
    [InlineData("https://cdn.test\\@else.test/a.css")]
    [InlineData("https://cdn.test/a\r\n.css")]
    [InlineData("https://cdn.test/a.css\u007F")]
    [InlineData("https://cdn.test/é.css")]
    [InlineData("https://cdn.test/a.css\"onload=\"x")]
    [InlineData("https://cdn.test/a.css?x=<style>")]
    public void RemoteUrlsRejectMalformedUnsafeOrNoncanonicalForms(string url)
    {
        Assert.Throws<ArgumentException>("url", () => WebStylesheetReference.Remote(url));
    }

    [Fact]
    public void NullArgumentsAndNullEntriesAreRejected()
    {
        // Null-forgiving operators deliberately bypass the type contract to test runtime guards.
        Assert.Throws<ArgumentNullException>("references", () => WebStylesheetManifest.Plan(null!));
        Assert.Throws<ArgumentException>("references", () => WebStylesheetManifest.Plan([null!]));
        Assert.Throws<ArgumentNullException>("url", () => WebStylesheetReference.Remote(null!));
        Assert.Throws<ArgumentNullException>("document",
            () => WebStylesheetReference.Generated(null!, ASSET_URL, OUTPUT_BASE, ASSET_PATH));
        Assert.Throws<ArgumentNullException>("sourcePath",
            () => WebStylesheetReference.Local(null!, ASSET_URL, OUTPUT_BASE, ASSET_PATH));
        Assert.Throws<ArgumentNullException>("sourceUrl",
            () => WebStylesheetReference.Local("src/app.css", null!, OUTPUT_BASE, ASSET_PATH));
        Assert.Throws<ArgumentNullException>("outputBaseUrl",
            () => WebStylesheetReference.Local("src/app.css", ASSET_URL, null!, ASSET_PATH));
        Assert.Throws<ArgumentNullException>("outputAssetPath",
            () => WebStylesheetReference.Local("src/app.css", ASSET_URL, OUTPUT_BASE, null!));
    }
}
