using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace LillyFrame.UI.Interop.Tests;

public sealed class NativeLayoutTests
{
    private static readonly UiRect SENTINEL = new(-1, -2, -3, -4, 0xabcdef01, uint.MaxValue);
    private static readonly UiNode ROOT = new(UiNode.ROOT, UiDirection.Row, 80, 60, 2.5, 1, 0x11223344);
    private static readonly UiNode CHILD = new(0, UiDirection.Column, 10, 4, rgba: 0x55667788);

    internal static RustUiLayout Open()
    {
        string? path = Environment.GetEnvironmentVariable("LILLYFRAME_RUST_UI_LIBRARY");
        if (path is null || !Path.IsPathFullyQualified(path) || !File.Exists(path))
        {
            throw new InvalidOperationException("Real Rust library required: run scripts/test-rust-ui.sh, or set " +
                "LILLYFRAME_RUST_UI_LIBRARY to the absolute path of a trusted compiled lillyframe_ui library.");
        }
        string? expectedPath = Environment.GetEnvironmentVariable("LILLYFRAME_RUST_UI_EXPECTED_LIBRARY");
        if (expectedPath is not null)
        {
            // Supplied independently by the isolated stale-artifact regression, not by the build script.
            Assert.Equal(expectedPath, path);
        }
        return new RustUiLayout(path);
    }

    [Fact]
    public void RealModuleHasExpectedAbiAndManagedLayouts()
    {
        using RustUiLayout layout = Open();
        Assert.Equal(1u, layout.AbiVersion);
        Assert.Equal(48, Unsafe.SizeOf<UiNode>());
        Assert.Equal(40, Unsafe.SizeOf<UiRect>());
        Assert.False(RuntimeHelpers.IsReferenceOrContainsReferences<UiNode>());
        Assert.False(RuntimeHelpers.IsReferenceOrContainsReferences<UiRect>());
        AssertOffsets<UiNode>((nameof(UiNode.ParentIndex), 0), (nameof(UiNode.Direction), 4),
            (nameof(UiNode.Width), 8), (nameof(UiNode.Height), 16), (nameof(UiNode.Padding), 24),
            (nameof(UiNode.Gap), 32), (nameof(UiNode.Rgba), 40), (nameof(UiNode.Reserved), 44));
        AssertOffsets<UiRect>((nameof(UiRect.X), 0), (nameof(UiRect.Y), 8), (nameof(UiRect.Width), 16),
            (nameof(UiRect.Height), 24), (nameof(UiRect.Rgba), 32), (nameof(UiRect.NodeIndex), 36));
    }

    [Fact]
    public void BindingRejectsARelativeLibraryPath()
    {
        ArgumentException error = Assert.Throws<ArgumentException>(() => new RustUiLayout("./lillyframe_ui"));
        Assert.Contains("absolute", error.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void OneBatchUsesTheProvidedSlicesAndLeavesInputAndUnusedOutputUntouched()
    {
        using RustUiLayout layout = Open();
        UiNode[] nodes = [default, ROOT, CHILD, new(1, UiDirection.Row, 8, 2), CHILD, default];
        byte[] before = MemoryMarshal.AsBytes(nodes.AsSpan()).ToArray();
        UiRect[] rects = [SENTINEL, SENTINEL, SENTINEL, SENTINEL, SENTINEL, SENTINEL];
        Assert.Equal(UiLayoutStatus.Ok, layout.Layout(nodes.AsSpan(1, 4), rects.AsSpan(1), out uint count));
        Assert.Equal(4u, count);
        Assert.True(before.AsSpan().SequenceEqual(MemoryMarshal.AsBytes(nodes.AsSpan())));
        Assert.Equal(SENTINEL, rects[0]);
        Assert.Equal(new UiRect(0, 0, 80, 60, ROOT.Rgba, 0), rects[1]);
        Assert.Equal(new UiRect(2.5, 2.5, 10, 4, CHILD.Rgba, 1), rects[2]);
        Assert.Equal(new UiRect(2.5, 2.5, 8, 2, 0, 2), rects[3]);
        Assert.Equal(new UiRect(13.5, 2.5, 10, 4, CHILD.Rgba, 3), rects[4]);
        Assert.Equal(SENTINEL, rects[5]);
    }

    [Theory]
    [InlineData(0)]
    [InlineData(40)]
    public void ManagedCheckRejectsOverlappingViewsOfOneBufferBeforeCallingRust(int outputOffset)
    {
        using RustUiLayout layout = Open();
        byte[] shared = new byte[128];
        MemoryMarshal.Cast<byte, UiNode>(shared.AsSpan(0, 48))[0] = ROOT;
        byte[] before = (byte[])shared.Clone();
        uint count = 50;
        // The managed guard throws, not the native InvalidArgument status. Even the count is unchanged.
        ArgumentException error = Assert.Throws<ArgumentException>(() => layout.Layout(
            MemoryMarshal.Cast<byte, UiNode>(shared.AsSpan(0, 48)),
            MemoryMarshal.Cast<byte, UiRect>(shared.AsSpan(outputOffset, 40)), out count));
        Assert.Contains("overlap", error.Message, StringComparison.Ordinal);
        Assert.Equal(50u, count);
        Assert.Equal(before, shared);
    }

    [Fact]
    public void AdjacentViewsOfOneBufferAreAllowed()
    {
        using RustUiLayout layout = Open();
        Span<ulong> words = stackalloc ulong[11];
        Span<byte> shared = MemoryMarshal.AsBytes(words);
        Span<UiNode> input = MemoryMarshal.Cast<byte, UiNode>(shared[..48]);
        Span<UiRect> output = MemoryMarshal.Cast<byte, UiRect>(shared[48..]);
        input[0] = ROOT;
        Assert.Equal(UiLayoutStatus.Ok, layout.Layout(input, output, out uint count));
        Assert.Equal(1u, count);
        Assert.Equal(ROOT, input[0]);
        Assert.Equal(new UiRect(0, 0, 80, 60, ROOT.Rgba, 0), output[0]);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void ManagedCheckRejectsCountThatAliasesEitherDataBuffer(bool useInput)
    {
        using RustUiLayout layout = Open();
        UiNode[] nodes = [ROOT];
        UiRect[] rects = [SENTINEL];
        Assert.Throws<ArgumentException>(() =>
        {
            Span<uint> words = useInput ? MemoryMarshal.Cast<UiNode, uint>(nodes.AsSpan())
                : MemoryMarshal.Cast<UiRect, uint>(rects.AsSpan());
            layout.Layout(nodes, rects, out words[0]);
        });
        Assert.Equal(ROOT, nodes[0]);
        Assert.Equal(SENTINEL, rects[0]);
    }

    [Fact]
    public void InputAndOutputCanBeReusedWithoutNativeStateOrRetainedReferences()
    {
        using RustUiLayout layout = Open();
        UiNode[] nodes = [ROOT, CHILD];
        UiRect[] reused = new UiRect[nodes.Length];
        UiRect[] other = new UiRect[nodes.Length];
        Assert.Equal(UiLayoutStatus.Ok, layout.Layout(nodes, reused, out uint count));
        Assert.Equal(2u, count);
        UiRect first = reused[1];

        nodes[1] = new UiNode(0, UiDirection.Row, 20, 6, rgba: 0xcafe0010);
        Assert.Equal(first, reused[1]);
        Assert.Equal(UiLayoutStatus.Ok, layout.Layout(nodes, other, out count));
        Assert.Equal(2u, count);
        Assert.Equal(first, reused[1]);
        Assert.Equal(new UiRect(2.5, 2.5, 20, 6, 0xcafe0010, 1), other[1]);
        reused[1] = SENTINEL;
        Assert.Equal(UiLayoutStatus.Ok, layout.Layout(nodes, reused, out count));
        Assert.Equal(2u, count);
        Assert.Equal(other, reused);
    }

    [Fact]
    public void UndersizedBufferReportsRequiredCountWithoutWrites()
    {
        using RustUiLayout layout = Open();
        UiNode[] nodes = [ROOT, CHILD];
        UiRect[] rects = [SENTINEL, SENTINEL];
        Assert.Equal(UiLayoutStatus.BufferTooSmall, layout.Layout(nodes, rects.AsSpan(0, 1), out uint count));
        Assert.Equal(2u, count);
        Assert.Equal(new[] { SENTINEL, SENTINEL }, rects);
        Assert.Equal(UiLayoutStatus.BufferTooSmall, layout.Layout(nodes, Span<UiRect>.Empty, out count));
        Assert.Equal(2u, count);
    }

    [Fact]
    public void LateInvalidNodeWinsOverCapacityAndLeavesOutputUnchanged()
    {
        using RustUiLayout layout = Open();
        UiNode[] nodes = [ROOT, CHILD, new(0, UiDirection.Row, double.NaN, 1)];
        UiRect[] rects = [SENTINEL, SENTINEL, SENTINEL];
        foreach (int capacity in new[] { 1, 3 })
        {
            Assert.Equal(UiLayoutStatus.InvalidNode, layout.Layout(nodes, rects.AsSpan(0, capacity), out uint count));
            Assert.Equal(0u, count);
            Assert.Equal(new[] { SENTINEL, SENTINEL, SENTINEL }, rects);
        }
    }

    [Fact]
    public void StatusCodesForCountAndTreeArePreserved()
    {
        using RustUiLayout layout = Open();
        UiRect[] rects = [SENTINEL];
        Assert.Equal(UiLayoutStatus.InvalidCount, layout.Layout(ReadOnlySpan<UiNode>.Empty, rects, out uint count));
        Assert.Equal(0u, count);
        Assert.Equal(UiLayoutStatus.InvalidTree, layout.Layout([CHILD], rects, out count));
        Assert.Equal(0u, count);
        Assert.Equal(SENTINEL, rects[0]);
    }

    [Fact]
    public void DisposeIsIdempotentAndLaterLayoutThrows()
    {
        using RustUiLayout layout = Open();
        layout.Dispose();
        layout.Dispose();
        Assert.Throws<ObjectDisposedException>(() => layout.Layout([ROOT], new UiRect[1], out _));
    }

    [Fact]
    public async Task CallsOnDistinctInstancesShareReadOnlyInputButNotOutput()
    {
        UiNode[] nodes = [ROOT, CHILD];
        using RustUiLayout first = Open();
        using RustUiLayout second = Open();
        await Task.WhenAll(new[] { first, second }.Select(layout => Task.Run(() =>
        {
            UiRect[] output = new UiRect[nodes.Length];
            for (int i = 0; i < 128; i++)
            {
                Assert.Equal(UiLayoutStatus.Ok, layout.Layout(nodes, output, out uint count));
                Assert.Equal(2u, count);
                Assert.Equal(new UiRect(2.5, 2.5, 10, 4, CHILD.Rgba, 1), output[1]);
            }
        })));
    }

    [Fact]
    public async Task ConcurrentDisposeAndCallsEitherCompleteOrThrowBeforeWriting()
    {
        using RustUiLayout layout = Open();
        UiNode[] nodes = new UiNode[5000];
        nodes[0] = new UiNode(UiNode.ROOT, UiDirection.Row, nodes.Length, 1);
        nodes.AsSpan(1).Fill(new UiNode(0, UiDirection.Column, 1, 1));
        TaskCompletionSource start = new(TaskCreationOptions.RunContinuationsAsynchronously);
        Task[] workers = Enumerable.Range(0, 4).Select(async _ =>
        {
            UiRect[] output = new UiRect[nodes.Length];
            Assert.Equal(UiLayoutStatus.Ok, layout.Layout(nodes, output, out uint count));
            Assert.Equal(5000u, count);
            await start.Task;
            for (int i = 0; i < 16; i++)
            {
                output.AsSpan().Fill(SENTINEL);
                UiLayoutStatus status;
                try
                {
                    status = layout.Layout(nodes, output, out count);
                }
                catch (ObjectDisposedException)
                {
                    Assert.All(output, rect => Assert.Equal(SENTINEL, rect));
                    return;
                }
                Assert.Equal(UiLayoutStatus.Ok, status);
                Assert.Equal(5000u, count);
                Assert.Equal(new UiRect(4998, 0, 1, 1, 0, 4999), output[^1]);
            }
        }).ToArray();
        Task disposer = Task.Run(async () =>
        {
            await start.Task;
            layout.Dispose();
        });
        start.SetResult();
        await Task.WhenAll(workers.Append(disposer));
        Assert.Throws<ObjectDisposedException>(() => layout.Layout(nodes, new UiRect[nodes.Length], out _));
    }

    private static void AssertOffsets<T>(params (string Name, int Offset)[] fields) where T : struct
    {
        foreach ((string name, int offset) in fields)
        {
            Assert.Equal(offset, Marshal.OffsetOf<T>(name).ToInt32());
        }
    }
}
