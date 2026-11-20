using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace LillyFrame.UI.Interop.Tests;

/// <summary>Real C#→Rust tests of the retained-document ABI through <see cref="RustUiDocument"/>.</summary>
[Collection(NativeLifetimeCollection.NAME)]
public sealed class RustUiDocumentTests
{
    internal static string Library => Environment.GetEnvironmentVariable("LILLYFRAME_RUST_UI_LIBRARY")
        ?? throw new InvalidOperationException("Run scripts/test-rust-ui.sh.");

    [Fact]
    public void AbiStructuresMatchTheCHeaderLayout()
    {
        Assert.Equal(16, Unsafe.SizeOf<UiNodeId>());
        Assert.Equal(24, Unsafe.SizeOf<UiNodeRef>());
        Assert.Equal(120, Unsafe.SizeOf<UiOperation>());
        Assert.Equal(88, Unsafe.SizeOf<UiSceneCommand>());
        Assert.Equal(56, Unsafe.SizeOf<UiSceneItem>());
        Assert.Equal(48, Unsafe.SizeOf<UiBatchResult>());
        Assert.Equal(24, Unsafe.SizeOf<UiSceneInfo>());
        AssertOffsets<UiNodeId>(("Document", 0), ("Slot", 8), ("Generation", 12));
        AssertOffsets<UiNodeRef>(("Kind", 0), ("Operation", 4), ("Id", 8));
        AssertOffsets<UiOperation>(("Kind", 0), ("Fields", 4), ("Direction", 8), ("Rgba", 12), ("Target", 16),
            ("Parent", 40), ("Before", 64), ("Width", 88), ("Height", 96), ("Padding", 104), ("Gap", 112));
        AssertOffsets<UiSceneCommand>(("Kind", 0), ("Rgba", 4), ("Node", 8), ("Last", 24), ("After", 40),
            ("X", 56), ("Y", 64), ("Width", 72), ("Height", 80));
        AssertOffsets<UiSceneItem>(("Id", 0), ("X", 16), ("Y", 24), ("Width", 32), ("Height", 40), ("Rgba", 48));
        AssertOffsets<UiBatchResult>(("DocumentRevision", 0), ("SceneRevision", 8), ("ErrorNode", 16),
            ("InsertedCount", 32), ("CommandCount", 36), ("ErrorOperation", 40), ("PlacedCount", 44));
        AssertOffsets<UiSceneInfo>(("DocumentRevision", 0), ("SceneRevision", 8), ("ItemCount", 16));
    }

    [Fact]
    public void OpensWithBothAbiVersionsChecked()
    {
        using RustUiDocument document = new(Library);
        Assert.Equal(1u, document.AbiVersion);
        Assert.Equal(1u, document.DocumentAbiVersion);
        Assert.Throws<ArgumentOutOfRangeException>(() => new RustUiDocument(Library, 10_001));
        Assert.Throws<ArgumentException>(() => new RustUiDocument("relative/library.dylib"));
    }

    [Fact]
    public void CommandsReplayOntoARendererListAndMatchTheCommittedScene()
    {
        using Harness harness = new();
        UiOperation[] build =
        [
            UiOperation.Insert(UiNodeRef.None, new UiStyle(40, 30, Padding: 2, Gap: 3, Rgba: 0x11223344)),
            UiOperation.Insert(UiNodeRef.Inserted(0), new UiStyle(8, 10, Direction: UiDirection.Column,
                Rgba: 0x55667788)),
            UiOperation.Insert(UiNodeRef.Inserted(0), new UiStyle(4, 6, Rgba: 0x99aabbcc)),
            UiOperation.Insert(UiNodeRef.Inserted(1), new UiStyle(2, 2, Rgba: 0x01020304)),
        ];
        UiBatchResult result = harness.ApplyOk(build);
        Assert.Equal(4u, result.InsertedCount);
        Assert.Equal(8u, result.CommandCount);
        Assert.Equal(1ul, result.DocumentRevision);
        Assert.Equal(4u, result.PlacedCount);
        UiNodeId root = harness.Inserted[0];
        UiNodeId column = harness.Inserted[1];
        UiNodeId leaf = harness.Inserted[2];
        UiNodeId grandchild = harness.Inserted[3];
        Assert.Equal(UiSceneCommandKind.Insert, harness.Commands[3].Kind);
        Assert.Equal(column, harness.Commands[3].After); // Painter order: root, column, grandchild, leaf.
        harness.AssertMirror();

        // Same expected boxes as the stateless C11 smoke: padding 2, gap 3.
        UiSceneItem[] scene = harness.Scene();
        Assert.Equal(new UiSceneItem(root, 0, 0, 40, 30, 0x11223344), scene[0]);
        Assert.Equal(new UiSceneItem(column, 2, 2, 8, 10, 0x55667788), scene[1]);
        Assert.Equal(new UiSceneItem(grandchild, 2, 2, 2, 2, 0x01020304), scene[2]);
        Assert.Equal(new UiSceneItem(leaf, 13, 2, 4, 6, 0x99aabbcc), scene[3]);
        AssertMatchesStatelessLayout(scene,
        [
            new(UiNode.ROOT, UiDirection.Row, 40, 30, 2, 3, 0x11223344),
            new(0, UiDirection.Column, 8, 10, rgba: 0x55667788),
            new(1, UiDirection.Row, 2, 2, rgba: 0x01020304),
            new(0, UiDirection.Row, 4, 6, rgba: 0x99aabbcc),
        ]);

        // Color only: exactly one update.
        result = harness.ApplyOk([UiOperation.Patch(UiNodeRef.Existing(leaf), rgba: 0xffffffff)]);
        Assert.Equal(1u, result.CommandCount);
        Assert.Equal(UiSceneCommandKind.Update, harness.Commands[0].Kind);
        Assert.Equal(leaf, harness.Commands[0].Node);
        harness.AssertMirror();

        // Move the column subtree after the leaf: one run move, then updates for the shifted boxes.
        result = harness.ApplyOk([UiOperation.Move(UiNodeRef.Existing(column), UiNodeRef.Existing(root))]);
        Assert.Equal(UiSceneCommandKind.Move, harness.Commands[0].Kind);
        Assert.Equal(column, harness.Commands[0].Node);
        Assert.Equal(grandchild, harness.Commands[0].Last);
        Assert.Equal(leaf, harness.Commands[0].After);
        Assert.Equal(4u, result.CommandCount);
        harness.AssertMirror();

        // A padding-only change on a leaf advances the document but not the scene, and emits nothing.
        ulong sceneRevision = result.SceneRevision;
        result = harness.ApplyOk([UiOperation.Patch(UiNodeRef.Existing(leaf), padding: 1)]);
        Assert.Equal(0u, result.CommandCount);
        Assert.Equal(sceneRevision, result.SceneRevision);

        result = harness.ApplyOk([UiOperation.RemoveSubtree(UiNodeRef.Existing(column))]);
        Assert.Equal(UiSceneCommandKind.Remove, harness.Commands[0].Kind);
        Assert.Equal(grandchild, harness.Commands[0].Last);
        harness.AssertMirror();
        Assert.Equal(2, harness.Scene().Length);
    }

    [Fact]
    public void FailuresCommitNothingAndWriteNoOutput()
    {
        using Harness harness = new();
        harness.ApplyOk([UiOperation.Insert(UiNodeRef.None, new UiStyle(20, 20))]);
        UiNodeId root = harness.Inserted[0];
        UiSceneItem[] before = harness.Scene();
        harness.Document.ReadScene([], out UiSceneInfo info);

        UiOperation[] stale = [UiOperation.Patch(UiNodeRef.Existing(root), rgba: 5)];
        Assert.Equal(UiDocumentStatus.StaleRevision,
            harness.Apply(info.DocumentRevision + 1, stale, out UiBatchResult result));
        Assert.Equal(info.DocumentRevision, result.DocumentRevision);

        UiOperation[] cycleAfterInsert =
        [
            UiOperation.Insert(UiNodeRef.Existing(root), new UiStyle(5, 5)),
            UiOperation.Move(UiNodeRef.Existing(root), UiNodeRef.Inserted(0)),
        ];
        Assert.Equal(UiDocumentStatus.RootOperation, harness.Apply(info.DocumentRevision, cycleAfterInsert,
            out result));
        Assert.Equal(1u, result.ErrorOperation);

        UiOperation[] overflow = [UiOperation.Insert(UiNodeRef.Existing(root), new UiStyle(50, 5))];
        Assert.Equal(UiDocumentStatus.GeometryLimit, harness.Apply(info.DocumentRevision, overflow, out result));
        Assert.Equal(UiBatchResult.NO_OPERATION, result.ErrorOperation);
        Assert.False(result.ErrorNode.IsNone);

        UiOperation[] nan = [UiOperation.Patch(UiNodeRef.Existing(root), width: double.NaN)];
        Assert.Equal(UiDocumentStatus.InvalidStyle, harness.Apply(info.DocumentRevision, nan, out result));
        Assert.Equal(root, result.ErrorNode);

        // A raw operation C# factories cannot produce: an unknown kind, written as bytes.
        UiOperation[] malformed = [UiOperation.Patch(UiNodeRef.Existing(root), rgba: 1), default];
        MemoryMarshal.AsBytes(malformed.AsSpan(1))[0] = 9;
        Assert.Equal(UiDocumentStatus.MalformedOperation, harness.Apply(info.DocumentRevision, malformed,
            out result));
        Assert.Equal(1u, result.ErrorOperation);
        Assert.All(harness.Commands, command => Assert.Equal(default, command));
        Assert.Equal(before, harness.Scene());
        harness.Document.ReadScene([], out UiSceneInfo after);
        Assert.Equal(info, after);
    }

    [Fact]
    public void TooSmallBuffersReportRequiredSizesAndARetrySucceeds()
    {
        using RustUiDocument document = new(Library);
        UiOperation[] operations =
        [
            UiOperation.Insert(UiNodeRef.None, new UiStyle(100, 10)),
            UiOperation.Insert(UiNodeRef.Inserted(0), new UiStyle(10, 10)),
            UiOperation.Insert(UiNodeRef.Inserted(0), new UiStyle(10, 10)),
        ];
        UiNodeId sentinel = new(7, 7, 7);
        UiNodeId[] ids = [sentinel, sentinel, sentinel];
        UiSceneCommand[] commands = new UiSceneCommand[6];
        Assert.Equal(UiDocumentStatus.BufferTooSmall, document.Apply(0, operations, ids.AsSpan(0, 2), commands,
            out UiBatchResult result));
        Assert.Equal((3u, 6u, 0ul), (result.InsertedCount, result.CommandCount, result.DocumentRevision));
        Assert.Equal(UiDocumentStatus.BufferTooSmall, document.Apply(0, operations, ids, commands.AsSpan(0, 5),
            out result));
        Assert.All(ids, id => Assert.Equal(sentinel, id));
        Assert.All(commands, command => Assert.Equal(default, command));
        Assert.Equal(UiDocumentStatus.Ok, document.ReadScene([], out UiSceneInfo info));
        Assert.Equal(0u, info.ItemCount); // Nothing was committed.
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(0, operations, ids, commands, out result));
        Assert.Equal(1ul, result.DocumentRevision);
        UiSceneItem[] items = new UiSceneItem[2];
        Assert.Equal(UiDocumentStatus.BufferTooSmall, document.ReadScene(items, out info));
        Assert.Equal(3u, info.ItemCount);
        Assert.All(items, item => Assert.Equal(default, item));
    }

    [Fact]
    public void OverlappingSpansThrowBeforeTheNativeCall()
    {
        using RustUiDocument document = new(Library);
        byte[] shared = new byte[512];
        Span<UiOperation> operations = MemoryMarshal.Cast<byte, UiOperation>(shared.AsSpan(0, 120));
        operations[0] = UiOperation.Insert(UiNodeRef.None, new UiStyle(4, 4));
        byte[] before = (byte[])shared.Clone();
        Assert.Throws<ArgumentException>(() => document.Apply(0,
            MemoryMarshal.Cast<byte, UiOperation>(shared.AsSpan(0, 120)), new UiNodeId[1],
            MemoryMarshal.Cast<byte, UiSceneCommand>(shared.AsSpan(112, 176)), out _));
        Assert.Throws<ArgumentException>(() => document.Apply(0,
            MemoryMarshal.Cast<byte, UiOperation>(shared.AsSpan(0, 120)),
            MemoryMarshal.Cast<byte, UiNodeId>(shared.AsSpan(296, 16)),
            MemoryMarshal.Cast<byte, UiSceneCommand>(shared.AsSpan(128, 176)), out _));
        Assert.Equal(before, shared);
        Assert.Equal(UiDocumentStatus.Ok, document.ReadScene([], out UiSceneInfo info));
        Assert.Equal(0ul, info.DocumentRevision);
    }

    [Fact]
    public void RandomBatchesReplayExactlyThroughTheManagedPath()
    {
        using Harness harness = new();
        UiOperation[] build = Panels(3, 4);
        harness.ApplyOk(build);
        ulong state = 0x9e3779b97f4a7c15;
        int accepted = 0;
        for (int step = 0; step < 300; step++)
        {
            UiSceneItem[] live = harness.Scene();
            UiNodeId root = live[0].Id;
            List<UiOperation> operations = [];
            int count = 1 + Next(ref state, 4);
            for (int i = 0; i < count; i++)
            {
                UiNodeId target = live[Next(ref state, live.Length)].Id;
                UiNodeId other = live[Next(ref state, live.Length)].Id;
                switch (Next(ref state, 6))
                {
                    case 0:
                    case 1:
                        operations.Add(UiOperation.Insert(UiNodeRef.Existing(target), new UiStyle(
                            1 + Next(ref state, 3), 1 + Next(ref state, 3), Direction: (UiDirection)Next(ref state, 2),
                            Rgba: (uint)Next(ref state, int.MaxValue))));
                        break;
                    case 2:
                        operations.Add(UiOperation.Patch(UiNodeRef.Existing(target), rgba: (uint)step));
                        break;
                    case 3:
                        operations.Add(UiOperation.Patch(UiNodeRef.Existing(target), width: 1 + Next(ref state, 40)));
                        break;
                    case 4 when target != root:
                        operations.Add(UiOperation.Move(UiNodeRef.Existing(target), UiNodeRef.Existing(other)));
                        break;
                    case 5 when target != root:
                        operations.Add(UiOperation.RemoveSubtree(UiNodeRef.Existing(target)));
                        break;
                }
            }
            harness.Document.ReadScene([], out UiSceneInfo info);
            UiDocumentStatus status = harness.Apply(info.DocumentRevision, [.. operations], out UiBatchResult result);
            if (status == UiDocumentStatus.Ok)
            {
                accepted++;
                harness.Replay(result);
                Assert.Equal(result.SceneRevision != info.SceneRevision, result.CommandCount != 0);
            }
            else
            {
                Assert.Equal(live, harness.Scene());
            }
            harness.AssertMirror();
        }
        Assert.True(accepted > 80, $"only {accepted} batches were accepted");
    }

    [Fact]
    public void SelectiveLayoutPlacesAndEmitsOnlyWhatABatchCanChange()
    {
        using Harness harness = new();
        harness.ApplyOk(Panels(10, 99));
        UiNodeId[] ids = harness.Inserted[..1001];
        UiNodeId[] panel3Leaves = ids[(1 + 3 * 100 + 1)..(1 + 4 * 100)];
        UiNodeId panel5 = ids[1 + 5 * 100];
        UiNodeId[] panel5Leaves = ids[(1 + 5 * 100 + 1)..(1 + 6 * 100)];

        UiBatchResult result = harness.ApplyOk([UiOperation.Patch(UiNodeRef.Existing(panel3Leaves[^1]), rgba: 9)]);
        Assert.Equal((0u, 1u), (result.PlacedCount, result.CommandCount));
        harness.AssertMirror();

        // Growing the first leaf of a column places its 99 siblings and moves all of them; nothing else.
        result = harness.ApplyOk([UiOperation.Patch(UiNodeRef.Existing(panel3Leaves[0]), height: 2)]);
        Assert.Equal((99u, 99u), (result.PlacedCount, result.CommandCount));
        Assert.All(harness.Commands.AsSpan(0, 99).ToArray(), command => Assert.Contains(command.Node, panel3Leaves));
        harness.AssertMirror();

        result = harness.ApplyOk([UiOperation.Patch(UiNodeRef.Existing(panel5), padding: 1)]);
        Assert.Equal((99u, 99u), (result.PlacedCount, result.CommandCount));
        Assert.All(harness.Commands.AsSpan(0, 99).ToArray(), command => Assert.Contains(command.Node, panel5Leaves));
        harness.AssertMirror();

        // A padding change on a leaf has nothing to place and nothing to show.
        result = harness.ApplyOk([UiOperation.Patch(UiNodeRef.Existing(panel5Leaves[3]), padding: 0.25)]);
        Assert.Equal((0u, 0u), (result.PlacedCount, result.CommandCount));
    }

    [Fact]
    public void SteadyStateBatchesAllocateNoManagedMemory()
    {
        // 1 root + 10 panels × (1 + 99 leaves) = 1,001 nodes.
        using RustUiDocument document = new(Library, 1024);
        UiNodeId[] ids = new UiNodeId[1024];
        UiSceneCommand[] commands = new UiSceneCommand[4096];
        UiSceneItem[] items = new UiSceneItem[1024];
        UiOperation[] build = Panels(10, 99);
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(0, build, ids, commands, out UiBatchResult result));
        UiNodeId leaf = ids[1 + 3 * 100 + 50];
        UiNodeId panel0 = ids[1];
        UiNodeId panel3 = ids[1 + 3 * 100];
        UiNodeId panel4 = ids[1 + 4 * 100];
        UiOperation[][] batches =
        [
            [UiOperation.Patch(UiNodeRef.Existing(leaf), rgba: 0xdeadbeef)],
            [UiOperation.Patch(UiNodeRef.Existing(leaf), rgba: 0x0badf00d)],
            [UiOperation.Patch(UiNodeRef.Existing(panel0), width: 90)],
            [UiOperation.Patch(UiNodeRef.Existing(panel0), width: 100)],
            [UiOperation.Move(UiNodeRef.Existing(leaf), UiNodeRef.Existing(panel4))],
            [UiOperation.Move(UiNodeRef.Existing(leaf), UiNodeRef.Existing(panel3))],
            [],
        ];
        UiOperation[] insert = [UiOperation.Insert(UiNodeRef.Existing(panel4), new UiStyle(10, 1))];
        UiOperation[] remove = new UiOperation[1];
        ulong revision = result.DocumentRevision;
        Run(10);
        long before = GC.GetAllocatedBytesForCurrentThread();
        Run(200);
        long allocated = GC.GetAllocatedBytesForCurrentThread() - before;
        Assert.Equal(0, allocated);
        return;

        void Run(int rounds)
        {
            for (int round = 0; round < rounds; round++)
            {
                foreach (UiOperation[] batch in batches)
                {
                    Check(document.Apply(revision, batch, ids, commands, out result));
                }
                Check(document.Apply(revision, insert, ids, commands, out result));
                remove[0] = UiOperation.RemoveSubtree(UiNodeRef.Existing(ids[0]));
                Check(document.Apply(revision, remove, ids, commands, out result));
                Check(document.ReadScene(items, out _));
                if (document.Apply(revision + 1, remove, ids, commands, out _) != UiDocumentStatus.StaleRevision)
                {
                    throw new InvalidOperationException("Expected a stale revision.");
                }
            }
        }

        void Check(UiDocumentStatus status)
        {
            if (status != UiDocumentStatus.Ok)
            {
                throw new InvalidOperationException($"Unexpected {status}.");
            }
            revision = result.DocumentRevision;
        }
    }

    /// <summary>Root row of <paramref name="panels"/> columns, each with <paramref name="leaves"/> leaves.</summary>
    internal static UiOperation[] Panels(int panels, int leaves)
    {
        List<UiOperation> operations = [UiOperation.Insert(UiNodeRef.None, new UiStyle(2000, 200, Rgba: 0xff))];
        for (int panel = 0; panel < panels; panel++)
        {
            int panelOperation = operations.Count;
            operations.Add(UiOperation.Insert(UiNodeRef.Inserted(0), new UiStyle(100, 150,
                Direction: UiDirection.Column, Rgba: 0x10000000u + (uint)panel)));
            for (int leaf = 0; leaf < leaves; leaf++)
            {
                operations.Add(UiOperation.Insert(UiNodeRef.Inserted(panelOperation), new UiStyle(10, 1,
                    Rgba: (uint)leaf)));
            }
        }
        return [.. operations];
    }

    private static int Next(ref ulong state, int bound)
    {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        return (int)(state % (ulong)bound);
    }

    private static void AssertMatchesStatelessLayout(UiSceneItem[] scene, UiNode[] nodes)
    {
        using RustUiLayout layout = new(Library);
        UiRect[] rects = new UiRect[nodes.Length];
        Assert.Equal(UiLayoutStatus.Ok, layout.Layout(nodes, rects, out uint count));
        Assert.Equal((uint)scene.Length, count);
        for (int i = 0; i < scene.Length; i++)
        {
            Assert.Equal((rects[i].X, rects[i].Y, rects[i].Width, rects[i].Height, rects[i].Rgba),
                (scene[i].X, scene[i].Y, scene[i].Width, scene[i].Height, scene[i].Rgba));
        }
    }

    private static void AssertOffsets<T>(params (string Name, int Offset)[] fields) where T : struct
    {
        foreach ((string name, int offset) in fields)
        {
            Assert.Equal(offset, Marshal.OffsetOf<T>(name).ToInt32());
        }
    }

    /// <summary>A document, reusable buffers, and a renderer-side list that only replays commands.</summary>
    private sealed class Harness : IDisposable
    {
        private readonly List<(UiNodeId Id, UiSceneItem? Item)> _mirror = [];

        public RustUiDocument Document { get; } = new(Library);
        public UiNodeId[] Inserted { get; } = new UiNodeId[1024];
        public UiSceneCommand[] Commands { get; } = new UiSceneCommand[4096];

        public UiDocumentStatus Apply(ulong revision, UiOperation[] operations, out UiBatchResult result)
        {
            Array.Clear(Commands);
            return Document.Apply(revision, operations, Inserted, Commands, out result);
        }

        public UiBatchResult ApplyOk(UiOperation[] operations)
        {
            Document.ReadScene([], out UiSceneInfo info);
            Assert.Equal(UiDocumentStatus.Ok, Apply(info.DocumentRevision, operations, out UiBatchResult result));
            Replay(result);
            return result;
        }

        public void Replay(UiBatchResult result)
        {
            foreach (UiSceneCommand command in Commands.AsSpan(0, (int)result.CommandCount))
            {
                switch (command.Kind)
                {
                    case UiSceneCommandKind.Insert:
                        _mirror.Insert(After(command.After), (command.Node, null));
                        break;
                    case UiSceneCommandKind.Remove:
                        int first = IndexOf(command.Node);
                        _mirror.RemoveRange(first, IndexOf(command.Last) - first + 1);
                        break;
                    case UiSceneCommandKind.Move:
                        int start = IndexOf(command.Node);
                        int length = IndexOf(command.Last) - start + 1;
                        List<(UiNodeId Id, UiSceneItem? Item)> run = _mirror.GetRange(start, length);
                        _mirror.RemoveRange(start, length);
                        _mirror.InsertRange(After(command.After), run);
                        break;
                    case UiSceneCommandKind.Update:
                        _mirror[IndexOf(command.Node)] = (command.Node, new UiSceneItem(command.Node, command.X,
                            command.Y, command.Width, command.Height, command.Rgba));
                        break;
                    default:
                        Assert.Fail($"Unknown command {command.Kind}.");
                        break;
                }
            }
        }

        public UiSceneItem[] Scene()
        {
            UiSceneItem[] items = new UiSceneItem[10_000];
            Assert.Equal(UiDocumentStatus.Ok, Document.ReadScene(items, out UiSceneInfo info));
            return items[..(int)info.ItemCount];
        }

        public void AssertMirror()
        {
            UiSceneItem[] scene = Scene();
            Assert.Equal(scene.Length, _mirror.Count);
            for (int i = 0; i < scene.Length; i++)
            {
                Assert.Equal(scene[i], _mirror[i].Item);
            }
        }

        public void Dispose() => Document.Dispose();

        private int IndexOf(UiNodeId id)
        {
            int index = _mirror.FindIndex(entry => entry.Id == id);
            Assert.True(index >= 0, $"Command names unknown node {id}.");
            return index;
        }

        private int After(UiNodeId after) => after.IsNone ? 0 : IndexOf(after) + 1;
    }
}
