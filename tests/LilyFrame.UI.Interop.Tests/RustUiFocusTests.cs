using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;

namespace LilyFrame.UI.Interop.Tests;

/// <summary>Focus and keyboard through the C# binding (document ABI 6).</summary>
[Collection(NativeLifetimeCollection.NAME)]
public sealed class RustUiFocusTests
{
    private static UiStyle Box(double width, int? tabIndex = null)
    {
        UiStyle style = UiStyle.Initial;
        style.Width = UiLength.Points(width);
        style.Height = UiLength.Points(20);
        style.Shrink = 0;
        style.AlignItems = UiAlign.FlexStart;
        style.BoxSizing = UiBoxSizing.BorderBox;
        if (tabIndex is { } index)
        {
            style.SetFocusable(index);
        }
        return style;
    }

    /// <summary>Root 300 wide: A (tab 0) holding A1, B (tab 1), C (tab -1), D (disabled, tab 0).</summary>
    private static UiNodeId[] Build(RustUiDocument document)
    {
        UiStyle disabled = Box(50, 0) with { Access = UiAccess.Disabled, Role = UiRole.Button };
        UiNodeId[] ids = new UiNodeId[6];
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(0,
        [
            UiOperation.Insert(UiNodeRef.None, Box(300)),
            UiOperation.Insert(UiNodeRef.Inserted(0), Box(100, 0)),
            UiOperation.Insert(UiNodeRef.Inserted(1), Box(40)),
            UiOperation.Insert(UiNodeRef.Inserted(0), Box(50, 1)),
            UiOperation.Insert(UiNodeRef.Inserted(0), Box(50, -1)),
            UiOperation.Insert(UiNodeRef.Inserted(0), disabled),
        ], ids, new UiSceneCommand[16], out _));
        return ids;
    }

    [Fact]
    public void KeyStructuresMatchTheCHeaderLayout()
    {
        Assert.Equal(40, Unsafe.SizeOf<UiKeyInput>());
        Assert.Equal(48, Unsafe.SizeOf<UiKeyEvent>());
        Assert.Equal(24, Marshal.OffsetOf<UiKeyInput>(nameof(UiKeyInput.Node)).ToInt32());
        Assert.Equal(16, Marshal.OffsetOf<UiKeyInput>(nameof(UiKeyInput.Codepoint)).ToInt32());
        Assert.Equal(24, Marshal.OffsetOf<UiKeyEvent>(nameof(UiKeyEvent.Target)).ToInt32());
        Assert.Equal(40, Marshal.OffsetOf<UiKeyEvent>(nameof(UiKeyEvent.PathStart)).ToInt32());
        Assert.Equal((7u, 5u, 36u), ((uint)UiKeyAction.Blur, (uint)UiKeyEventKind.Text,
            (uint)UiDocumentStatus.NotFocusable));
        Assert.Equal((9u, 10u, 16u), ((uint)UiPointerEventKind.FocusOut, (uint)UiPointerEventKind.FocusIn,
            (uint)UiNodeStates.FocusWithin));
    }

    [Fact]
    public void TabKeysTextAndClicksMoveAndUseTheFocus()
    {
        using RustUiDocument document = new(RustUiDocumentTests.Library);
        UiNodeId[] ids = Build(document);
        (UiNodeId root, UiNodeId a, UiNodeId a1, UiNodeId b) = (ids[0], ids[1], ids[2], ids[3]);
        UiKeyEvent[] events = new UiKeyEvent[16];
        UiNodeId[] paths = new UiNodeId[64];

        // B (index 1) comes first, then A (index 0); C (-1) and D (disabled) are skipped, then it wraps to B.
        List<UiNodeId> order = [];
        for (int step = 0; step < 3; step++)
        {
            Assert.Equal(UiDocumentStatus.Ok, document.DispatchKeys([UiKeyInput.FocusNext()], events, paths,
                out UiPointerResult result));
            UiKeyEvent focusIn = events[(int)result.Count - 1];
            Assert.Equal(UiKeyEventKind.FocusIn, focusIn.Kind);
            Assert.True(focusIn.Flags.HasFlag(UiKeyEventFlags.FocusVisible));
            order.Add(focusIn.Target);
        }
        Assert.Equal([b, a, b], order);

        // Focus A (not visibly), then a key and text go to A and bubble to the root.
        Assert.Equal(UiDocumentStatus.Ok, document.DispatchKeys(
        [
            UiKeyInput.Focus(a),
            UiKeyInput.Down(13, modifiers: 1, repeat: true),
            UiKeyInput.Text(new Rune('é')),
            UiKeyInput.Up(13),
        ], events, paths, out UiPointerResult keys));
        Assert.Equal(5u, keys.Count);
        Assert.Equal([UiKeyEventKind.FocusOut, UiKeyEventKind.FocusIn, UiKeyEventKind.KeyDown, UiKeyEventKind.Text,
            UiKeyEventKind.KeyUp], events.Take(5).Select(e => e.Kind));
        Assert.Equal((13u, 1u, UiKeyEventFlags.Repeat), (events[2].Key, events[2].Modifiers, events[2].Flags));
        Assert.Equal((uint)'é', events[3].Codepoint);
        Assert.Equal([a, root], events[3].Path(paths).ToArray());
        Assert.Equal(a, document.Focused(out bool visible));
        Assert.False(visible);

        UiNodeStates[] states = new UiNodeStates[3];
        Assert.Equal(UiDocumentStatus.Ok, document.ReadNodeStates([root, a, a1], states, out _));
        Assert.Equal([UiNodeStates.FocusWithin, UiNodeStates.Focused | UiNodeStates.FocusWithin, UiNodeStates.None],
            states);

        // A1 does not take focus: refused, nothing changes.
        Assert.Equal(UiDocumentStatus.NotFocusable, document.DispatchKeys(
            [UiKeyInput.Blur(), UiKeyInput.Focus(a1)], events, paths, out UiPointerResult refused));
        Assert.Equal(1u, refused.ErrorInput);
        Assert.Equal(a, document.Focused(out _));

        // A press on B focuses it; a press on the root's empty area blurs.
        UiPointerEvent[] pointer = new UiPointerEvent[32];
        Assert.Equal(UiDocumentStatus.Ok, document.DispatchPointer(
            [UiPointerInput.Down(1, 0, 110, 5), UiPointerInput.Up(1, 0, 110, 5)], pointer, out UiPointerResult press));
        Assert.Contains(pointer.Take((int)press.Count),
            e => e.Kind == UiPointerEventKind.FocusIn && e.Target == b);
        Assert.Equal(b, document.Focused(out _));
        Assert.Equal(UiDocumentStatus.Ok, document.DispatchPointer(
            [UiPointerInput.Down(1, 0, 290, 5), UiPointerInput.Up(1, 0, 290, 5)], pointer, out _));
        Assert.Equal(UiNodeId.None, document.Focused(out _));

        // Disabling A through a semantic patch takes it out of the order.
        document.ReadScene([], out UiSceneInfo info);
        UiStyle disable = UiStyle.Initial with { Role = UiRole.Button, Access = UiAccess.Disabled };
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(info.DocumentRevision,
            [UiOperation.Patch(UiNodeRef.Existing(a), UiStyleFields.None, UiSemanticFields.Role, disable)],
            new UiNodeId[1], new UiSceneCommand[8], out _));
        for (int step = 0; step < 2; step++)
        {
            Assert.Equal(UiDocumentStatus.Ok, document.DispatchKeys([UiKeyInput.FocusNext()], events, paths, out _));
            Assert.Equal(b, document.Focused(out _));
        }
    }

    [Fact]
    public void SteadyKeyBatchesAllocateNothing()
    {
        using RustUiDocument document = new(RustUiDocumentTests.Library);
        Build(document);
        UiKeyInput[] batch =
        [
            UiKeyInput.FocusNext(), UiKeyInput.Down(65), UiKeyInput.Text(new Rune('a')), UiKeyInput.Up(65),
        ];
        UiKeyEvent[] events = new UiKeyEvent[16];
        UiNodeId[] paths = new UiNodeId[64];
        for (int warm = 0; warm < 4; warm++)
        {
            Assert.Equal(UiDocumentStatus.Ok, document.DispatchKeys(batch, events, paths, out _));
            document.Focused(out _);
        }
        long before = GC.GetAllocatedBytesForCurrentThread();
        for (int round = 0; round < 100; round++)
        {
            document.DispatchKeys(batch, events, paths, out _);
            document.Focused(out _);
        }
        Assert.Equal(0, GC.GetAllocatedBytesForCurrentThread() - before);
    }
}
