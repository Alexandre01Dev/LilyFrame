using System.Collections.Immutable;

using LillyFrame.Style;
using LillyFrame.Style.Moss;

namespace LillyFrame.Tests;

public sealed class WebStylesheetAddressingTests
{
    private const string OUTPUT_ASSET = "css/app.css";
    private const string ROOT_DIRECTORY = "/preview/";
    private const string ROOT_STYLESHEET = ROOT_DIRECTORY + OUTPUT_ASSET;
    private const string DEV_DIRECTORY = "http://127.0.0.1:8000" + ROOT_DIRECTORY;
    private const string DEV_STYLESHEET = DEV_DIRECTORY + OUTPUT_ASSET;
    private const string CSS = "@import './tokens.css' layer(tokens);\r\n" +
        "@layer utilities { .md\\:grid { --label: 'été 🐸'; background: url(../img/a%20b.svg) } }\r\n";

    [Fact]
    public void RootRelativePlanRetainsTheWebPathAndKeepsTheSourcePathSeparate()
    {
        const string sourcePath = "authoring/app.css";
        WebStylesheetReference local = Assert.Single(WebStylesheetManifest.Plan(
            [WebStylesheetReference.Local(sourcePath, ROOT_STYLESHEET, ROOT_DIRECTORY, OUTPUT_ASSET,
                addressing: WebStylesheetAddressing.RootRelative)]));

        Assert.Equal(WebStylesheetAddressing.RootRelative, local.Addressing);
        Assert.Equal(sourcePath, local.SourcePath);
        Assert.Equal(ROOT_STYLESHEET, local.SourceUrl);
        Assert.Equal(ROOT_STYLESHEET, local.Href);
        Assert.Equal(OUTPUT_ASSET, local.OutputAssetPath);
        Assert.Throws<ArgumentException>("sourceUrl",
            () => WebStylesheetReference.Local(sourcePath, ROOT_STYLESHEET, ROOT_DIRECTORY, OUTPUT_ASSET));
    }

    [Fact]
    public void RootRelativeGeneratedPlanAtSiteRootRetainsTheDocumentAndExactSourceText()
    {
        MossCssWebDocument document = MossCssWebCompiler.Preserve(CSS, OUTPUT_ASSET);
        WebStylesheetReference generated = Assert.Single(WebStylesheetManifest.Plan(
            [WebStylesheetReference.Generated(document, "/" + OUTPUT_ASSET, "/", OUTPUT_ASSET,
                addressing: WebStylesheetAddressing.RootRelative)]));

        Assert.Equal(WebStylesheetAddressing.RootRelative, generated.Addressing);
        Assert.Equal("/" + OUTPUT_ASSET, generated.Href);
        Assert.Equal(generated.Href, generated.SourceUrl);
        Assert.Same(document, generated.Document);
        Assert.Same(CSS, document.GetCssForEmission(Assert.IsType<string>(generated.OutputAssetPath)));
    }

    [Theory]
    [InlineData("/other/css/app.css")]
    [InlineData("/preview/css/App.css")]
    [InlineData("/preview/other/app.css")]
    public void RootRelativeRequiresTheSameWebPath(string sourceUrl)
    {
        MossCssWebDocument document = MossCssWebCompiler.Preserve(CSS, OUTPUT_ASSET);

        Assert.Throws<ArgumentException>("sourceUrl", () => WebStylesheetReference.Local("src/app.css", sourceUrl,
            ROOT_DIRECTORY, OUTPUT_ASSET, WebStylesheetAddressing.RootRelative));
        Assert.Throws<ArgumentException>("sourceUrl", () => WebStylesheetReference.Generated(document, sourceUrl,
            ROOT_DIRECTORY, OUTPUT_ASSET, WebStylesheetAddressing.RootRelative));
    }

    [Theory]
    [InlineData(WebStylesheetAddressing.RootRelative, ROOT_DIRECTORY)]
    [InlineData(WebStylesheetAddressing.LoopbackHttp, DEV_DIRECTORY)]
    public void GeneratedDocumentMustStillRetainItsRelativeAssetPath(WebStylesheetAddressing addressing,
        string outputBase)
    {
        MossCssWebDocument document = MossCssWebCompiler.Preserve(CSS, "app.css");

        Assert.Throws<ArgumentException>("outputAssetPath", () => WebStylesheetReference.Generated(document,
            outputBase + OUTPUT_ASSET, outputBase, OUTPUT_ASSET, addressing));
    }

    [Theory]
    [InlineData("")]
    [InlineData("/")]
    [InlineData("css/app.css")]
    [InlineData("https://site.test/css/app.css")]
    [InlineData("//evil.test/app.css")]
    [InlineData("///evil.test/app.css")]
    [InlineData("/one//app.css")]
    [InlineData("/./app.css")]
    [InlineData("/one/../app.css")]
    [InlineData("/\\evil.test/app.css")]
    [InlineData("/%2Fevil.test/app.css")]
    [InlineData("/%5Cevil.test/app.css")]
    [InlineData("/one/%2e%2E/app.css")]
    [InlineData("/one/%252E%252E/app.css")]
    [InlineData("/one/%00.css")]
    [InlineData("/one/a\t.css")]
    [InlineData("/one/a\u007F.css")]
    [InlineData("/one/é.css")]
    [InlineData("/app.css?theme=1")]
    [InlineData("/app.css#theme")]
    public void RootRelativeRejectsMalformedSourcePaths(string path)
    {
        ArgumentException error = Assert.Throws<ArgumentException>("sourceUrl", () => WebStylesheetReference.Local(
            "src/app.css", path, ROOT_DIRECTORY, OUTPUT_ASSET, WebStylesheetAddressing.RootRelative));

        Assert.StartsWith("Expected a root-relative stylesheet path.", error.Message, StringComparison.Ordinal);
    }

    [Theory]
    [InlineData("")]
    [InlineData("preview/")]
    [InlineData("https://site.test/preview/")]
    [InlineData("/preview")]
    [InlineData("//evil.test/")]
    [InlineData("/preview//")]
    [InlineData("/preview/../")]
    [InlineData("/preview/%2E/")]
    [InlineData("/preview/\\/")]
    [InlineData("/preview/\r/")]
    [InlineData("/preview/?query=1")]
    [InlineData("/preview/#fragment")]
    public void RootRelativeRejectsMalformedDirectoryPaths(string path)
    {
        Assert.Throws<ArgumentException>("outputBaseUrl", () => WebStylesheetReference.Local(
            "src/app.css", ROOT_STYLESHEET, path, OUTPUT_ASSET, WebStylesheetAddressing.RootRelative));
    }

    [Theory]
    [InlineData("http://localhost:8000")]
    [InlineData("http://127.0.0.1:8000")]
    [InlineData("http://[::1]:65535")]
    public void LoopbackDevelopmentAcceptsOnlyAnExplicitlySelectedAddressAndKeepsCssUnchanged(string origin)
    {
        string outputBase = origin + ROOT_DIRECTORY;
        string sourceUrl = outputBase + OUTPUT_ASSET;
        MossCssWebDocument document = MossCssWebCompiler.Preserve(CSS, OUTPUT_ASSET);
        Assert.Throws<ArgumentException>("sourceUrl",
            () => WebStylesheetReference.Generated(document, sourceUrl, outputBase, OUTPUT_ASSET));
        WebStylesheetReference generated = WebStylesheetReference.Generated(document, sourceUrl, outputBase,
            OUTPUT_ASSET, addressing: WebStylesheetAddressing.LoopbackHttp);

        Assert.Throws<ArgumentException>("references", () => WebStylesheetManifest.Plan([generated]));
        WebStylesheetReference item = Assert.Single(WebStylesheetManifest.Plan([generated], allowLoopbackHttp: true));
        Assert.Equal(WebStylesheetAddressing.LoopbackHttp, item.Addressing);
        Assert.Equal(sourceUrl, item.Href);
        Assert.Equal(sourceUrl, item.SourceUrl);
        Assert.Same(document, item.Document);
        Assert.Same(CSS, document.GetCssForEmission(Assert.IsType<string>(item.OutputAssetPath)));
    }

    [Theory]
    [InlineData("http://localhost" + ROOT_DIRECTORY)]
    [InlineData("http://localhost:80" + ROOT_DIRECTORY)]
    [InlineData("http://localhost:08000" + ROOT_DIRECTORY)]
    [InlineData("http://localhost:+8000" + ROOT_DIRECTORY)]
    [InlineData("http://localhost:-8000" + ROOT_DIRECTORY)]
    [InlineData("http://localhost:0" + ROOT_DIRECTORY)]
    [InlineData("http://localhost:65536" + ROOT_DIRECTORY)]
    [InlineData("http://localhost:" + ROOT_DIRECTORY)]
    [InlineData("HTTP://localhost:8000" + ROOT_DIRECTORY)]
    [InlineData("http://LOCALHOST:8000" + ROOT_DIRECTORY)]
    [InlineData("http://localhost.:8000" + ROOT_DIRECTORY)]
    [InlineData("http://dev.localhost:8000" + ROOT_DIRECTORY)]
    [InlineData("http://my-preview.test:8000" + ROOT_DIRECTORY)]
    [InlineData("http://127.1:8000" + ROOT_DIRECTORY)]
    [InlineData("http://2130706433:8000" + ROOT_DIRECTORY)]
    [InlineData("http://0x7f000001:8000" + ROOT_DIRECTORY)]
    [InlineData("http://0177.0.0.1:8000" + ROOT_DIRECTORY)]
    [InlineData("http://127.0.0.2:8000" + ROOT_DIRECTORY)]
    [InlineData("http://0.0.0.0:8000" + ROOT_DIRECTORY)]
    [InlineData("http://192.168.1.1:8000" + ROOT_DIRECTORY)]
    [InlineData("http://[::ffff:127.0.0.1]:8000" + ROOT_DIRECTORY)]
    [InlineData("http://[0:0:0:0:0:0:0:1]:8000" + ROOT_DIRECTORY)]
    [InlineData("http://[::1%25lo0]:8000" + ROOT_DIRECTORY)]
    [InlineData("http://[::]:8000" + ROOT_DIRECTORY)]
    [InlineData("http://user:pass@localhost:8000" + ROOT_DIRECTORY)]
    [InlineData("http://@localhost:8000" + ROOT_DIRECTORY)]
    [InlineData("http://localhost:8000@evil.test:8000" + ROOT_DIRECTORY)]
    [InlineData("http://%6Cocalhost:8000" + ROOT_DIRECTORY)]
    [InlineData("http://localhost:8000\\" + ROOT_DIRECTORY)]
    [InlineData("http://localhost:8000//evil.test" + ROOT_DIRECTORY)]
    [InlineData("http://localhost:8000/../preview/")]
    [InlineData("http://localhost:8000/preview/%2f/")]
    [InlineData("http://localhost:8000/preview/@/")]
    [InlineData("http://localhost:8000/preview/\n/")]
    [InlineData("http://localhost:8000" + ROOT_DIRECTORY + "#")]
    public void LoopbackDevelopmentRejectsMalformedOrNonliteralOriginsAndPaths(string outputBase)
    {
        string sourceUrl = outputBase + OUTPUT_ASSET;

        Assert.Throws<ArgumentException>("sourceUrl", () => WebStylesheetReference.Local("src/app.css", sourceUrl,
            outputBase, OUTPUT_ASSET, WebStylesheetAddressing.LoopbackHttp));
        Assert.Throws<ArgumentException>("outputBaseUrl", () => WebStylesheetReference.Local("src/app.css",
            DEV_STYLESHEET, outputBase, OUTPUT_ASSET, WebStylesheetAddressing.LoopbackHttp));
    }

    [Theory]
    [InlineData("http://localhost:8000" + ROOT_STYLESHEET)]
    [InlineData("http://127.0.0.1:8001" + ROOT_STYLESHEET)]
    [InlineData("http://127.0.0.1:8000/other/" + OUTPUT_ASSET)]
    public void LoopbackDevelopmentDoesNotPermitRelocation(string sourceUrl)
    {
        Assert.Throws<ArgumentException>("sourceUrl", () => WebStylesheetReference.Local("src/app.css", sourceUrl,
            DEV_DIRECTORY, OUTPUT_ASSET, WebStylesheetAddressing.LoopbackHttp));
    }

    [Theory]
    [InlineData(DEV_STYLESHEET)]
    [InlineData("http://cdn.test:8000/remote.css")]
    public void RemoteHttpIsRejectedEvenWithBothOptIns(string url)
    {
        Assert.Throws<ArgumentException>("url", () => WebStylesheetManifest.Plan(
            [WebStylesheetReference.Remote(url)], allowRemote: true, allowLoopbackHttp: true));
    }

    [Fact]
    public void PlansKeepOrderAndDuplicatesAndRequireIndependentOptIns()
    {
        WebStylesheetReference root = WebStylesheetReference.Local("src/app.css", ROOT_STYLESHEET, ROOT_DIRECTORY,
            OUTPUT_ASSET, WebStylesheetAddressing.RootRelative);
        WebStylesheetReference dev = WebStylesheetReference.Local("src/app.css", DEV_STYLESHEET, DEV_DIRECTORY,
            OUTPUT_ASSET, WebStylesheetAddressing.LoopbackHttp);
        WebStylesheetReference remote = WebStylesheetReference.Remote("https://cdn.test/theme.css");
        WebStylesheetReference[] input = [dev, root, remote, dev, root, remote];

        Assert.Throws<ArgumentException>("references", () => WebStylesheetManifest.Plan(input, allowRemote: true));
        Assert.Throws<ArgumentException>("references",
            () => WebStylesheetManifest.Plan(input, allowLoopbackHttp: true));
        ImmutableArray<WebStylesheetReference> plan = WebStylesheetManifest.Plan(input, allowRemote: true,
            allowLoopbackHttp: true);
        Assert.Equal(input, plan);
    }

    [Fact]
    public void RootRelativeRejectsNullWebPaths()
    {
        // Bypass the non-nullable contract to exercise the runtime guards.
        Assert.Throws<ArgumentNullException>("sourceUrl", () => WebStylesheetReference.Local("src/app.css", null!,
            ROOT_DIRECTORY, OUTPUT_ASSET, WebStylesheetAddressing.RootRelative));
        Assert.Throws<ArgumentNullException>("outputBaseUrl", () => WebStylesheetReference.Local("src/app.css",
            ROOT_STYLESHEET, null!, OUTPUT_ASSET, WebStylesheetAddressing.RootRelative));
    }
}
