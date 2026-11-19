using System.Globalization;
using System.Runtime.InteropServices;

using LillyFrame.UI.Interop;

const int WARMUP_ITERATIONS = 2000;
int iterations = 0;
bool benchmark = args.Length == 4 && args[1] == "--benchmark"
    && int.TryParse(args[2], NumberStyles.None, CultureInfo.InvariantCulture, out iterations) && iterations > 0
    && !string.IsNullOrWhiteSpace(args[3]);
if (args.Length != 1 && !benchmark)
{
    Console.Error.WriteLine("Usage: RustUiProbe <trusted library path> [--benchmark <iterations> <rustc label>]");
    return 2;
}

try
{
    // The CLI accepts repo-relative paths; the binding itself requires an explicit absolute path.
    using RustUiLayout layout = new(Path.GetFullPath(args[0]));
    if (benchmark)
    {
        Console.WriteLine($"OS: {RuntimeInformation.OSDescription}; process: {RuntimeInformation.ProcessArchitecture}");
        Console.WriteLine($".NET: {RuntimeInformation.FrameworkDescription}; Rust build label (caller): {args[3]}");
        Console.WriteLine($"Experimental ABI {layout.AbiVersion}; {WARMUP_ITERATIONS} warmup calls per size.");
        Console.WriteLine($"Wide row (root + direct leaves); {iterations} repetitions per size; one thread.");
        Console.WriteLine("Reused C# buffers; 1 ABI layout call/calculation. Wall time includes layout and checks.");
        Console.WriteLine("Rust allocates one scratch Vec per batch and copies verified rects into caller storage.");
        Console.WriteLine("Thread GC counters do not measure Rust allocations. Means only, no distribution.");
        Console.WriteLine("Shared-machine timings may vary; this is not a latency guarantee.");
        foreach (int nodeCount in new[] { 1, 100, 1000, 5000 })
        {
            RunBenchmark(layout, nodeCount, iterations);
        }
        return 0;
    }

    UiNode[] nodes =
    [
        new(UiNode.ROOT, UiDirection.Row, 120, 100, 10.25, 5.5, 0x18202aff),
        new(0, UiDirection.Column, 50, 60, 4.5, 3.25, 0x36b5f0ff),
        new(1, UiDirection.Row, 12, 10, rgba: 0xf1ba4aff),
        new(1, UiDirection.Row, 17, 15, rgba: 0x53e097ff),
        new(0, UiDirection.Row, 20, 12, rgba: 0x954bd580),
    ];
    UiRect[] rects = new UiRect[nodes.Length];
    UiLayoutStatus status = layout.Layout(nodes, rects, out uint count);
    if (status != UiLayoutStatus.Ok)
    {
        Console.Error.WriteLine($"Native layout failed: {status} ({(uint)status}), count={count}.");
        return 1;
    }
    Console.WriteLine($"Experimental ABI {layout.AbiVersion}: {count} rects (painter order)");
    foreach (UiRect rect in rects.AsSpan(0, (int)count))
    {
        Console.WriteLine(FormattableString.Invariant(
            $"{rect.NodeIndex}: ({rect.X}, {rect.Y}) {rect.Width} x {rect.Height} RGBA=0x{rect.Rgba:X8}"));
    }
    return 0;
}
catch (Exception error) when (error is ArgumentException or IOException or DllNotFoundException
    or BadImageFormatException or EntryPointNotFoundException or NotSupportedException or InvalidOperationException)
{
    Console.Error.WriteLine(error.Message);
    return 1;
}

static void RunBenchmark(RustUiLayout layout, int nodeCount, int iterations)
{
    UiNode[] nodes = new UiNode[nodeCount];
    UiRect[] rects = new UiRect[nodeCount];
    nodes[0] = new UiNode(UiNode.ROOT, UiDirection.Row, nodeCount, 1);
    nodes.AsSpan(1).Fill(new UiNode(0, UiDirection.Column, 1, 1));
    RunBatchLoop(layout, nodes, rects, WARMUP_ITERATIONS);

    long allocatedBefore = GC.GetAllocatedBytesForCurrentThread();
    long start = System.Diagnostics.Stopwatch.GetTimestamp();
    RunBatchLoop(layout, nodes, rects, iterations);
    TimeSpan elapsed = System.Diagnostics.Stopwatch.GetElapsedTime(start);
    long allocated = GC.GetAllocatedBytesForCurrentThread() - allocatedBefore;
    double mean = elapsed.TotalMicroseconds / iterations;
    string timing = FormattableString.Invariant($"{elapsed.TotalMilliseconds:F3} ms total | {mean:F3} us mean");
    Console.WriteLine($"{nodeCount,4} nodes | {iterations} calculations | {timing} | {allocated} GC bytes total");
}

static void RunBatchLoop(RustUiLayout layout, UiNode[] nodes, UiRect[] rects, int iterations)
{
    for (int i = 0; i < iterations; i++)
    {
        UiLayoutStatus status = layout.Layout(nodes, rects, out uint count);
        if (status != UiLayoutStatus.Ok || count != nodes.Length)
        {
            throw new InvalidOperationException($"Benchmark layout failed: {status}, count={count}.");
        }
    }
}
