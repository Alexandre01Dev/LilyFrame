using LilyFrame.Layout;
using LilyFrame.Style.Page;

namespace LilyFrame.Style.Native;

/// <summary>Supplies the content measurer of a measured leaf (a text block or an image); null leaves it unmeasured.
/// </summary>
public delegate IContentMeasurer? NativeMeasurerFactory(NativeNode node);

/// <summary>
/// Builds the <see cref="LayoutNode"/> tree of a resolved page for <see cref="LayoutEngine"/>: the page box
/// (<see cref="NativeStyleResolver.PageBox"/>, the web page's <c>body</c>) holding the root node. Box nodes keep
/// their children; text blocks and images are measured leaves; inline runs have no layout node, because they are
/// part of their parent's text. Each layout node's id is its node path (<c>$</c>, <c>$[0]</c>…); the page box's
/// id is <see cref="PageBoxId"/>.
/// </summary>
public static class NativeLayoutTree
{
    /// <summary>The id of the page box layout node.</summary>
    public const string PageBoxId = "page";

    /// <summary>Builds the layout tree of <paramref name="tree"/>.</summary>
    /// <exception cref="ArgumentException">The tree was not resolved (<see cref="NativeStyleTree.IsSuccess"/>).
    /// </exception>
    public static LayoutNode Build(NativeStyleTree tree, NativeMeasurerFactory? measure = null)
    {
        ArgumentNullException.ThrowIfNull(tree);
        if (tree.Root is null)
        {
            throw new ArgumentException("The tree has errors and no resolved root.", nameof(tree));
        }

        return new LayoutNode(NativeStyleResolver.PageBox, new[] { Build(tree.Root, measure) }, id: PageBoxId);
    }

    /// <summary>The constraints to lay the page out with: the viewport width, an indefinite height (the page grows
    /// with its content, as a document does).</summary>
    public static LayoutConstraints Constraints(NativeViewport viewport) => new LayoutConstraints(viewport.Width);

    private static LayoutNode Build(NativeNode node, NativeMeasurerFactory? measure)
    {
        if (node.Role == NodeRole.Box)
        {
            return new LayoutNode(node.Style.Layout,
                node.Children.Where(child => child.Role != NodeRole.InlineRun).Select(child => Build(child, measure)),
                id: node.Path);
        }

        return new LayoutNode(node.Style.Layout, measurer: measure?.Invoke(node), id: node.Path);
    }
}
