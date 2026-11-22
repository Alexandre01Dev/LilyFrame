using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace LilyFrame.UI.Interop.Tests;

/// <summary>The accessibility tree through the C# binding (document ABI 7).</summary>
[Collection(NativeLifetimeCollection.NAME)]
public sealed class RustUiAccessibilityTests
{
    private static readonly UiFontMetrics METRICS = new(16, 12, -4, 2);

    private static UiStyle Box(UiRole role = UiRole.None)
    {
        UiStyle style = UiStyle.Initial;
        style.Width = UiLength.Points(100);
        style.Height = UiLength.Points(20);
        style.Shrink = 0;
        style.AlignItems = UiAlign.FlexStart;
        style.BoxSizing = UiBoxSizing.BorderBox;
        style.Role = role;
        return style;
    }

    [Fact]
    public void AccessibilityStructuresMatchTheCHeaderLayout()
    {
        Assert.Equal(56, Unsafe.SizeOf<UiAccessNode>());
        Assert.Equal(24, Unsafe.SizeOf<UiAccessInfo>());
        Assert.Equal(16, Marshal.OffsetOf<UiAccessNode>(nameof(UiAccessNode.Parent)).ToInt32());
        Assert.Equal(32, Marshal.OffsetOf<UiAccessNode>(nameof(UiAccessNode.NameStart)).ToInt32());
        Assert.Equal(40, Marshal.OffsetOf<UiAccessNode>(nameof(UiAccessNode.Bounds)).ToInt32());
        Assert.Equal(16, Marshal.OffsetOf<UiAccessInfo>(nameof(UiAccessInfo.Focused)).ToInt32());
        Assert.Equal((4u, 15u), ((uint)UiSemanticFields.Label, (uint)UiSemanticFields.All));
        Assert.Equal((1u << 16, 1u << 17), ((uint)UiAccess.Focusable, (uint)UiAccess.Focused));
    }

    [Fact]
    public void ADialogOfControlsIsExportedWithNamesStatesAndBounds()
    {
        using RustTextEngine engine = new(RustUiDocumentTests.Library);
        Assert.Equal(UiTextStatus.Ok, engine.CreateFont(METRICS,
            [.. Enumerable.Range(32, 95).Select(c => new UiGlyphAdvance((uint)c, 8))], out RustTextFont? font));
        using RustUiDocument document = new(RustUiDocumentTests.Library);
        Assert.Equal(UiDocumentStatus.Ok, document.AddFont(font!, out uint fontNumber));
        UiBatchText text = new();
        UiStyle dialog = Box(UiRole.Dialog);
        dialog.Width = UiLength.Points(400);
        dialog.Height = UiLength.Points(300);
        dialog.Direction = UiFlexDirection.Column;
        dialog.SetLabel(text.Append("Preferences"));
        UiStyle heading = Box(UiRole.Heading);
        UiStyle title = UiStyle.Initial;
        title.SetText(fontNumber, text.Append("General   settings"), new UiTextStyle(16));
        UiStyle check = Box(UiRole.Checkbox) with { Access = UiAccess.Checked };
        check.SetFocusable();
        check.SetLabel(text.Append("Dark mode"));
        UiStyle button = Box(UiRole.Button);
        button.SetFocusable();
        UiStyle caption = UiStyle.Initial;
        caption.SetText(fontNumber, text.Append("Apply"), new UiTextStyle(16));
        UiStyle hidden = Box(UiRole.Group) with { Access = UiAccess.Hidden };
        UiNodeId[] ids = new UiNodeId[8];
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(0,
        [
            UiOperation.Insert(UiNodeRef.None, dialog),
            UiOperation.Insert(UiNodeRef.Inserted(0), heading),
            UiOperation.Insert(UiNodeRef.Inserted(1), title),
            UiOperation.Insert(UiNodeRef.Inserted(0), check),
            UiOperation.Insert(UiNodeRef.Inserted(0), button),
            UiOperation.Insert(UiNodeRef.Inserted(4), caption),
            UiOperation.Insert(UiNodeRef.Inserted(0), hidden),
            UiOperation.Insert(UiNodeRef.Inserted(6), Box(UiRole.Button)),
        ], text.Utf8, ids, new UiSceneCommand[32], null, out _));

        UiAccessibilityTree tree = new(nodeCapacity: 1, nameCapacity: 1);
        Assert.True(tree.Refresh(document));
        Assert.False(tree.Refresh(document));
        Assert.Equal(UiAccessInfo.NONE, tree.Info.Focused);
        (UiNodeId, uint, UiRole, string)[] entries = [.. tree.Nodes.ToArray()
            .Select(node => (node.Node, node.Parent, node.Role, tree.NameOf(node)))];
        Assert.Equal(
        [
            (ids[0], UiAccessNode.NO_PARENT, UiRole.Dialog, "Preferences"),
            (ids[1], 0u, UiRole.Heading, "General settings"),
            (ids[2], 1u, UiRole.Text, "General settings"),
            (ids[3], 0u, UiRole.Checkbox, "Dark mode"),
            (ids[4], 0u, UiRole.Button, "Apply"),
        ], entries);
        Assert.Equal(UiAccess.Checked | UiAccess.Focusable, tree.Nodes[3].States);
        Assert.Equal(new UiPaintRect(0, 20, 100, 20), tree.Nodes[3].Bounds);

        // Focus moves without a new document revision: Refresh still sees it.
        Assert.Equal(UiDocumentStatus.Ok, document.DispatchKeys([UiKeyInput.FocusNext()], new UiKeyEvent[4],
            new UiNodeId[8], out _));
        Assert.True(tree.Refresh(document));
        Assert.Equal(3u, tree.Info.Focused);
        Assert.True(tree.Nodes[3].States.HasFlag(UiAccess.Focused));

        // A label patch renames; a style claiming an output-only state is malformed.
        text.Clear();
        UiStyle renamed = UiStyle.Initial;
        renamed.SetLabel(text.Append("Night mode"));
        document.ReadScene([], out UiSceneInfo info);
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(info.DocumentRevision,
            [UiOperation.Patch(UiNodeRef.Existing(ids[3]), UiStyleFields.None, UiSemanticFields.Label, renamed)],
            text.Utf8, new UiNodeId[1], new UiSceneCommand[8], null, out _));
        Assert.True(tree.Refresh(document));
        Assert.Equal("Night mode", tree.NameOf(tree.Nodes[3]));
        UiStyle claim = UiStyle.Initial with { Access = UiAccess.Focused };
        document.ReadScene([], out info);
        Assert.Equal(UiDocumentStatus.MalformedOperation, document.Apply(info.DocumentRevision,
            [UiOperation.Patch(UiNodeRef.Existing(ids[3]), UiStyleFields.None, UiSemanticFields.Role, claim)],
            new UiNodeId[1], new UiSceneCommand[8], out _));

        // Reading again allocates nothing.
        tree.Read(document);
        long before = GC.GetAllocatedBytesForCurrentThread();
        for (int round = 0; round < 50; round++)
        {
            tree.Read(document);
            tree.Refresh(document);
        }
        Assert.Equal(0, GC.GetAllocatedBytesForCurrentThread() - before);
    }
}
