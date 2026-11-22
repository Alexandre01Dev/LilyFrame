using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace LilyFrame.UI.Interop.Tests;

/// <summary>Real C#→Rust tests of hit-testing and batched pointer events.</summary>
[Collection(NativeLifetimeCollection.NAME)]
public sealed class RustUiPointerTests
{
    [Fact]
    public void PointerStructuresMatchTheCHeaderLayout()
    {
        Assert.Equal(32, Unsafe.SizeOf<UiPointerInput>());
        Assert.Equal(80, Unsafe.SizeOf<UiPointerEvent>());
        Assert.Equal(16, Unsafe.SizeOf<UiPoint>());
        Assert.Equal(24, Unsafe.SizeOf<UiPointerResult>());
        Assert.Equal(16, Marshal.OffsetOf<UiPointerInput>("X").ToInt32());
        Assert.Equal(16, Marshal.OffsetOf<UiPointerEvent>("Target").ToInt32());
        Assert.Equal(48, Marshal.OffsetOf<UiPointerEvent>("LocalX").ToInt32());
        Assert.Equal(64, Marshal.OffsetOf<UiPointerEvent>("Flags").ToInt32());
        Assert.Equal(68, Marshal.OffsetOf<UiPointerEvent>("Buttons").ToInt32());
        Assert.Equal(72, Marshal.OffsetOf<UiPointerEvent>("PathStart").ToInt32());
        Assert.Equal(76, Marshal.OffsetOf<UiPointerEvent>("PathLength").ToInt32());
        Assert.Equal(8, Marshal.OffsetOf<UiPointerResult>("Count").ToInt32());
        Assert.Equal(16, Marshal.OffsetOf<UiPointerResult>("PathCount").ToInt32());
        Assert.Equal((6u, 7u, 8u), ((uint)UiPointerEventKind.Press, (uint)UiPointerEventKind.Release,
            (uint)UiPointerEventKind.Click));
        Assert.Equal((1u, 2u), ((uint)UiNodeStates.Hovered, (uint)UiNodeStates.Pressed));
    }

    [Fact]
    public void HoverPressAndReleaseProduceOrderedEventsOnTheTopmostNode()
    {
        using RustUiDocument document = new(RustUiDocumentTests.Library);
        (UiNodeId root, UiNodeId a, UiNodeId b, UiNodeId a1) = Scene(document);
        UiPointerEvent[] events = new UiPointerEvent[16];

        Assert.Equal(UiDocumentStatus.Ok, document.DispatchPointer([UiPointerInput.Move(1, 15, 15)], events,
            out UiPointerResult result));
        Assert.Equal(4u, result.Count);
        Assert.Equal(1ul, result.SceneRevision);
        AssertEvents(events, result,
            (UiPointerEventKind.Enter, root), (UiPointerEventKind.Enter, a), (UiPointerEventKind.Enter, a1),
            (UiPointerEventKind.Move, a1));
        Assert.Equal((5.0, 5.0), (events[3].LocalX, events[3].LocalY));

        Assert.Equal(UiDocumentStatus.Ok, document.DispatchPointer(
        [
            UiPointerInput.Down(1, 0, 15, 15),
            UiPointerInput.Move(1, 45, 15),
            UiPointerInput.Up(1, 0, 45, 15),
        ], events, out result));
        // The press stays with A1's chain while hover moves to B; the click goes to their common ancestor.
        AssertEvents(events, result,
            (UiPointerEventKind.Press, root), (UiPointerEventKind.Press, a), (UiPointerEventKind.Press, a1),
            (UiPointerEventKind.Down, a1), (UiPointerEventKind.Leave, a1), (UiPointerEventKind.Leave, a),
            (UiPointerEventKind.Enter, b), (UiPointerEventKind.Move, b), (UiPointerEventKind.Up, b),
            (UiPointerEventKind.Click, root), (UiPointerEventKind.Release, a1), (UiPointerEventKind.Release, a),
            (UiPointerEventKind.Release, root));
        Assert.Equal((1u, 0u), (events[3].Buttons, events[3].Input));
        Assert.Equal((0u, 2u), (events[8].Buttons, events[8].Input));

        // Releasing a released button is rejected and nothing changes.
        Assert.Equal(UiDocumentStatus.PointerSequence, document.DispatchPointer(
            [UiPointerInput.Move(1, 15, 15), UiPointerInput.Up(1, 0, 15, 15)], events, out result));
        Assert.Equal(1u, result.ErrorInput);
        Assert.Equal(UiDocumentStatus.MalformedInput, document.DispatchPointer(
            [UiPointerInput.Move(1, double.NaN, 0)], events, out result));

        // Removing the hovered node: its leave carries the flag on the next input.
        UiNodeId[] ids = new UiNodeId[1];
        UiSceneCommand[] commands = new UiSceneCommand[8];
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(1, [UiOperation.RemoveSubtree(UiNodeRef.Existing(b))], ids,
            commands, out _));
        Assert.Equal(UiDocumentStatus.Ok, document.DispatchPointer([UiPointerInput.Leave(1)], events, out result));
        AssertEvents(events, result, (UiPointerEventKind.Leave, b), (UiPointerEventKind.Leave, root));
        Assert.Equal(UiPointerEventFlags.TargetRemoved, events[0].Flags);
        Assert.Equal(UiPointerEventFlags.None, events[1].Flags);
    }

    [Fact]
    public void TooSmallEventBuffersCommitNoHoverState()
    {
        using RustUiDocument document = new(RustUiDocumentTests.Library);
        (UiNodeId root, _, _, _) = Scene(document);
        UiPointerEvent[] events = new UiPointerEvent[2];
        Assert.Equal(UiDocumentStatus.BufferTooSmall, document.DispatchPointer([UiPointerInput.Move(9, 15, 15)],
            events, out UiPointerResult result));
        Assert.Equal(4u, result.Count);
        Assert.All(events, e => Assert.Equal(default, e));
        events = new UiPointerEvent[4];
        Assert.Equal(UiDocumentStatus.Ok, document.DispatchPointer([UiPointerInput.Move(9, 15, 15)], events,
            out result));
        Assert.Equal((UiPointerEventKind.Enter, root), (events[0].Kind, events[0].Target));
    }

    [Fact]
    public void HitTestBatchesReturnOneIdentityPerPoint()
    {
        using RustUiDocument document = new(RustUiDocumentTests.Library);
        (UiNodeId root, UiNodeId a, UiNodeId b, UiNodeId a1) = Scene(document);
        UiNodeId[] hits = new UiNodeId[5];
        Assert.Equal(UiDocumentStatus.Ok, document.HitTest(
            [new(5, 5), new(10, 10), new(20, 15), new(40, 20), new(100, 0)], hits, out UiPointerResult result));
        Assert.Equal(5u, result.Count);
        Assert.Equal([root, a1, a, b, UiNodeId.None], hits);
        Assert.Equal(UiDocumentStatus.BufferTooSmall, document.HitTest([new(1, 1), new(2, 2)], hits.AsSpan(0, 1),
            out result));
        Assert.Equal(2u, result.Count);
        Assert.Equal(UiDocumentStatus.MalformedInput, document.HitTest([new(1, double.PositiveInfinity)], hits,
            out result));
        Assert.Equal(0u, result.ErrorInput);
    }

    [Fact]
    public void HitTestingFollowsFlexGeometryOverlapAndOverflow()
    {
        // Root 100×100; A 60×60; B 60×60 pulled 30 points left over A by a negative margin; C 10×10 inside A,
        // pushed 120 points down, out of both A and the root. Painter order: root, A, C, B.
        using RustUiDocument document = new(RustUiDocumentTests.Library);
        UiLength zero = UiLength.Zero;
        UiNodeId[] ids = new UiNodeId[4];
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(0,
        [
            TestStyles.Insert(UiNodeRef.None, 100, 100),
            TestStyles.Insert(UiNodeRef.Inserted(0), 60, 60),
            UiOperation.Insert(UiNodeRef.Inserted(0), TestStyles.Fixed(60, 60) with
            {
                Margin = new UiEdgeLengths(UiLength.Points(-30), zero, zero, zero),
            }),
            UiOperation.Insert(UiNodeRef.Inserted(1), TestStyles.Fixed(10, 10) with
            {
                Margin = new UiEdgeLengths(zero, UiLength.Points(120), zero, zero),
            }),
        ], ids, new UiSceneCommand[8], out _));
        (UiNodeId root, UiNodeId a, UiNodeId b, UiNodeId c) = (ids[0], ids[1], ids[2], ids[3]);
        UiNodeId[] hits = new UiNodeId[5];
        Assert.Equal(UiDocumentStatus.Ok, document.HitTest(
            [new(15, 30), new(45, 30), new(5, 125), new(95, 95), new(5, 135)], hits, out _));
        // The later sibling is on top where they overlap; an overflowing child is hit outside its ancestors.
        Assert.Equal([a, b, c, root, UiNodeId.None], hits);

        // Hovering the overflowing child enters its whole ancestry, which does not contain the point.
        UiPointerEvent[] events = new UiPointerEvent[8];
        Assert.Equal(UiDocumentStatus.Ok, document.DispatchPointer([UiPointerInput.Move(1, 5, 125)], events,
            out UiPointerResult result));
        AssertEvents(events, result,
            (UiPointerEventKind.Enter, root), (UiPointerEventKind.Enter, a), (UiPointerEventKind.Enter, c),
            (UiPointerEventKind.Move, c));
        Assert.Equal((5.0, 5.0), (events[3].LocalX, events[3].LocalY));
    }

    [Fact]
    public void SteadyStatePointerBatchesAndHitTestsAllocateNoManagedMemory()
    {
        using RustUiDocument document = new(RustUiDocumentTests.Library, 1024);
        UiNodeId[] ids = new UiNodeId[1024];
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(0, RustUiDocumentTests.Panels(10, 99), ids,
            new UiSceneCommand[4096], out _));
        UiPointerInput[] inputs =
        [
            UiPointerInput.Move(1, 15, 5),
            UiPointerInput.Down(1, 0, 15, 5),
            UiPointerInput.Move(1, 115, 7),
            UiPointerInput.Up(1, 0, 115, 7),
            UiPointerInput.Move(2, 515, 50),
            UiPointerInput.Leave(1),
            UiPointerInput.Leave(2),
        ];
        UiPoint[] points = [new(15, 5), new(515, 50), new(5000, 5)];
        UiPointerEvent[] events = new UiPointerEvent[64];
        UiNodeId[] hits = new UiNodeId[3];
        Run(10);
        long before = GC.GetAllocatedBytesForCurrentThread();
        Run(500);
        Assert.Equal(0, GC.GetAllocatedBytesForCurrentThread() - before);
        return;

        void Run(int rounds)
        {
            for (int round = 0; round < rounds; round++)
            {
                if (document.DispatchPointer(inputs, events, out _) != UiDocumentStatus.Ok
                    || document.HitTest(points, hits, out _) != UiDocumentStatus.Ok)
                {
                    throw new InvalidOperationException("Unexpected pointer status.");
                }
            }
        }
    }

    /// <summary>Root 100×100 with padding 10; A and B (30×30) side by side; A1 (10×10) inside A.</summary>
    [Fact]
    public void BubblingPathsNodeStatesAndClipsCrossTheBinding()
    {
        using RustUiDocument document = new(RustUiDocumentTests.Library);
        (UiNodeId root, UiNodeId a, UiNodeId b, UiNodeId a1) = Scene(document);
        UiPointerEvent[] events = new UiPointerEvent[16];
        UiNodeId[] paths = new UiNodeId[64];
        Assert.Equal(UiDocumentStatus.Ok, document.DispatchPointer([UiPointerInput.Down(1, 0, 15, 15)], events, paths,
            out UiPointerResult result));
        // Enter x3, Press x3, Down: only the Down bubbles, from A1 to the root.
        Assert.Equal((7u, 3u), (result.Count, result.PathCount));
        Assert.Equal([a1, a, root], events[6].Path(paths).ToArray());
        Assert.True(events[0].Path(paths).IsEmpty);

        UiNodeStates[] states = new UiNodeStates[4];
        Assert.Equal(UiDocumentStatus.Ok, document.ReadNodeStates([root, a, b, a1], states, out result));
        UiNodeStates both = UiNodeStates.Hovered | UiNodeStates.Pressed;
        Assert.Equal([both, both, UiNodeStates.None, both], states);
        Assert.Equal(UiDocumentStatus.BufferTooSmall, document.ReadNodeStates([root, a], states.AsSpan(0, 1),
            out result));
        Assert.Equal(2u, result.Count);

        // A path buffer too small: the required counts, nothing committed; the overload without paths still works.
        Assert.Equal(UiDocumentStatus.BufferTooSmall, document.DispatchPointer([UiPointerInput.Up(1, 0, 15, 15)],
            events, paths.AsSpan(0, 1), out result));
        Assert.Equal((5u, 6u), (result.Count, result.PathCount));
        Assert.Equal(UiDocumentStatus.Ok, document.ReadNodeStates([a1], states, out _));
        Assert.Equal(both, states[0]);
        Assert.Equal(UiDocumentStatus.Ok, document.DispatchPointer([UiPointerInput.Up(1, 0, 15, 15)], events,
            out result));
        Assert.Equal(UiPointerEventKind.Click, events[1].Kind);
        Assert.Equal(UiDocumentStatus.Ok, document.ReadNodeStates([a1], states, out _));
        Assert.Equal(UiNodeStates.Hovered, states[0]);

        // Clipping A to its box (radius 0): A1 moved partly outside it is hit only inside A.
        UiStyle clip = UiStyle.Initial with { Overflow = UiOverflow.Hidden };
        UiStyle shifted = UiStyle.Initial with { Margin = UiEdgeLengths.All(UiLength.Points(25)) };
        UiNodeId[] ids = new UiNodeId[1];
        document.ReadScene([], out UiSceneInfo info);
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(info.DocumentRevision,
        [
            UiOperation.Patch(UiNodeRef.Existing(a), UiStyleFields.Overflow, clip),
            UiOperation.Patch(UiNodeRef.Existing(a1), UiStyleFields.Margin, shifted),
        ], ids, new UiSceneCommand[8], out _));
        UiNodeId[] hits = new UiNodeId[2];
        // A1 now spans (35, 35)..(45, 45); A ends at 40.
        Assert.Equal(UiDocumentStatus.Ok, document.HitTest([new UiPoint(37, 37), new UiPoint(42, 42)], hits,
            out _));
        // (42, 42) is outside A's clip and below B (which ends at y = 40): the root.
        Assert.Equal([a1, root], hits);
    }

    private static (UiNodeId Root, UiNodeId A, UiNodeId B, UiNodeId A1) Scene(RustUiDocument document)
    {
        UiNodeId[] ids = new UiNodeId[4];
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(0,
        [
            TestStyles.Insert(UiNodeRef.None, 100, 100, padding: 10),
            TestStyles.Insert(UiNodeRef.Inserted(0), 30, 30),
            TestStyles.Insert(UiNodeRef.Inserted(0), 30, 30),
            TestStyles.Insert(UiNodeRef.Inserted(1), 10, 10),
        ], ids, new UiSceneCommand[8], out _));
        return (ids[0], ids[1], ids[2], ids[3]);
    }

    private static void AssertEvents(UiPointerEvent[] events, UiPointerResult result,
        params (UiPointerEventKind Kind, UiNodeId Target)[] expected)
    {
        Assert.Equal((uint)expected.Length, result.Count);
        for (int i = 0; i < expected.Length; i++)
        {
            Assert.Equal(expected[i], (events[i].Kind, events[i].Target));
        }
    }
}
