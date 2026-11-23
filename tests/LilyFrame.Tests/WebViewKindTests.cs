using LilyFrame.Model.Nodes;
using LilyFrame.Style.Core;
using LilyFrame.UI.Interop;
using LilyFrame.Web;

namespace LilyFrame.Tests;

/// <summary>
/// The WebView kind (the optional lilyframe_webview package): its declaration as data, a plain iframe on the web, a
/// focusable named box of Chromium's iframe size for the native core (the host's web view module draws in it).
/// </summary>
public sealed class WebViewKindTests
{
    private static Node WebView(string? src = null, string? html = null, string? title = "Docs")
    {
        Node node = new Node(NodeKind.WebView);
        if (src is not null)
            node = node.WithProp("src", PropValue.From(src));
        if (html is not null)
            node = node.WithProp("html", PropValue.From(html));
        if (title is not null)
            node = node.WithProp("title", PropValue.From(title));
        return node;
    }

    [Fact]
    public void ItIsDeclaredWithItsPropsEventsAndTitleRequirement()
    {
        NodeKindInfo info = NodeKinds.Get(NodeKind.WebView);
        Assert.Equal(("iframe", "webView", ChildPolicy.None, true), (info.WebElement, info.NativeRole, info.Children, info.Focusable));
        Assert.Equal(["focus", "blur", "navigated", "titleChanged", "message"], info.Events.ToArray());
        foreach (string prop in new[] { "src", "html", "title", "keepAlive", "suspendAfter", "unloadAfter" })
            Assert.NotNull(info.FindProp(prop));
        Assert.Contains(info.A11y, requirement => requirement.Id == "frame-title");
        Assert.NotEmpty(A11yEvaluator.Evaluate(WebView("https://example.com/", title: null)));
        Assert.Empty(A11yEvaluator.Evaluate(WebView("https://example.com/")));
        Assert.Throws<ArgumentException>(() => WebView("https://example.com/").WithChildren(new Node(NodeKind.Text)));
    }

    [Fact]
    public void OnTheWebItIsAPlainLazyIframe()
    {
        HtmlEmissionResult address = StaticHtmlEmitter.Emit(WebView("https://example.com/docs").WithProp("keepAlive", PropValue.From(true)));
        Assert.True(address.IsSuccess, string.Join("\n", address.Diagnostics));
        Assert.Equal("<iframe src=\"https://example.com/docs\" title=\"Docs\" loading=\"lazy\"></iframe>", address.Html);

        HtmlEmissionResult inline = StaticHtmlEmitter.Emit(WebView("https://example.com/", html: "<p>Hi & bye</p>"));
        Assert.True(inline.IsSuccess, string.Join("\n", inline.Diagnostics));
        Assert.Equal("<iframe srcdoc=\"&lt;p&gt;Hi &amp; bye&lt;/p&gt;\" title=\"Docs\" loading=\"lazy\"></iframe>", inline.Html);
    }

    [Fact]
    public void ForTheNativeCoreItIsAFocusableNamedBoxOfAnIframesSize()
    {
        Node page = new Node(NodeKind.Box).WithStyles("page").WithChildren(
            WebView("https://example.com/"),
            WebView("https://example.com/", title: "Sized").WithStyles("sized"));
        CoreBatch batch = NativeCoreBridgeTests.Batch(
            "style page { direction: column } style sized { width: 640px; height: 360px }", page, new CoreBridgeOptions());

        Assert.True(batch.IsSuccess, string.Join("\n", batch.Diagnostics));
        UiStyle plain = batch.Operations[2].Style, sized = batch.Operations[3].Style;
        Assert.Equal((300.0, 150.0), (plain.Width.Value, plain.Height.Value));
        Assert.Equal((640.0, 360.0), (sized.Width.Value, sized.Height.Value));
        Assert.Equal(UiRole.Group, plain.Role);
        Assert.True(plain.LabelLength > 0);
    }
}
