using System.Diagnostics;
using System.Globalization;
using System.Runtime.InteropServices;

using LillyFrame.UI.Interop;

if (args.Length != 2 || !Path.IsPathFullyQualified(args[0]) ||
    !int.TryParse(args[1], NumberStyles.None, CultureInfo.InvariantCulture, out int iterations) || iterations < 1)
{
    Console.Error.WriteLine("Usage: RustUiReuseBench <trusted absolute library path> <iterations>");
    return 2;
}
const int WARMUP = 2000;
using RustUiLayout stateless = new(args[0]);
using RustUiContext context = new(args[0]);
Console.WriteLine($"OS: {RuntimeInformation.OSDescription}; architecture: {RuntimeInformation.ProcessArchitecture}; " +
    $"runtime: {RuntimeInformation.FrameworkDescription}");
Console.WriteLine($"Single thread; {WARMUP} warmups, {iterations} measured calls per case; reused buffers.");
Console.WriteLine("Times include interop, validation, layout, and copy. GC bytes exclude native allocations.");
foreach (bool nested in new[] { false, true })
{
    UiNode[] nodes = Workload(nested);
    UiRect[] rects = new UiRect[nodes.Length];
    foreach (bool reuse in new[] { false, true })
    {
        long[] samples = new long[iterations];
        for (int i = 0; i < WARMUP; i++) { Call(); }
        long allocated = GC.GetAllocatedBytesForCurrentThread();
        for (int i = 0; i < iterations; i++)
        {
            long before = Stopwatch.GetTimestamp();
            Call();
            samples[i] = Stopwatch.GetTimestamp() - before;
        }
        allocated = GC.GetAllocatedBytesForCurrentThread() - allocated;
        double mean = samples.Average() * 1_000_000.0 / Stopwatch.Frequency;
        Array.Sort(samples);
        double median = (samples[(iterations - 1) / 2] / 2.0 + samples[iterations / 2] / 2.0)
            * 1_000_000.0 / Stopwatch.Frequency;
        string caseName = $"{(nested ? "nested" : "row")} {nodes.Length} {(reuse ? "context" : "stateless")}";
        Console.WriteLine(FormattableString.Invariant(
            $"{caseName}: mean {mean:F3} us; median {median:F3} us; managed thread bytes {allocated}"));
        continue;

        void Call()
        {
            UiLayoutStatus status = reuse ? context.Layout(nodes, rects, out uint _) :
                stateless.Layout(nodes, rects, out _);
            if (status != UiLayoutStatus.Ok) { throw new InvalidOperationException($"Layout failed: {status}"); }
        }
    }
}
return 0;

static UiNode[] Workload(bool nested)
{
    if (!nested)
    {
        UiNode[] nodes = new UiNode[1001];
        nodes[0] = new UiNode(UiNode.ROOT, UiDirection.Row, 1000, 1);
        nodes.AsSpan(1).Fill(new UiNode(0, UiDirection.Column, 1, 1));
        return nodes;
    }
    UiNode[] tree = new UiNode[1101];
    tree[0] = new UiNode(UiNode.ROOT, UiDirection.Row, 100, 10);
    for (int group = 0; group < 100; group++)
    {
        int parent = 1 + group * 11;
        tree[parent] = new UiNode(0, UiDirection.Column, 1, 10);
        tree.AsSpan(parent + 1, 10).Fill(new UiNode((uint)parent, UiDirection.Row, 1, 1));
    }
    return tree;
}
