using System.Diagnostics;
using System.Globalization;
using System.Runtime.InteropServices;

using LillyFrame.UI.Interop;

if (args.Length != 3 || !Path.IsPathFullyQualified(args[0]) ||
    !int.TryParse(args[1], NumberStyles.None, CultureInfo.InvariantCulture, out int calls) || calls < 1 ||
    !int.TryParse(args[2], NumberStyles.None, CultureInfo.InvariantCulture, out int rounds) || rounds < 2)
{
    Console.Error.WriteLine("Usage: RustUiReuseBench <trusted absolute library path> <calls per sample> <rounds>=2+");
    return 2;
}
const int WARMUP = 200;
using RustUiLayout stateless = new(args[0]);
using RustUiContext context = new(args[0]);
Console.WriteLine($"OS: {RuntimeInformation.OSDescription}; architecture: {RuntimeInformation.ProcessArchitecture}; " +
    $"runtime: {RuntimeInformation.FrameworkDescription}");
Console.WriteLine($"Single thread; {WARMUP} paired warmups, {rounds} samples/mode, {calls} calls/sample.");
Console.WriteLine("Same C# buffers for both modes; measurement order alternates each round.");
Console.WriteLine("A context first-call sample precedes warmup; its scratch may have grown in prior cases.");
Console.WriteLine("Timing includes interop, validation, layout, and copy. GC bytes exclude native allocations.");

foreach (int size in new[] { 1, 100, 1000, 5000, 10000, 120 })
{
    bool nested = size == 120;
    UiNode[] nodes = Workload(size, nested);
    UiRect[] rects = new UiRect[nodes.Length];
    string label = nested ? $"nested depth {size}" : $"row {size}";
    double[] statelessSamples = new double[rounds];
    double[] contextSamples = new double[rounds];
    long firstBytes = GC.GetAllocatedBytesForCurrentThread();
    long firstStart = Stopwatch.GetTimestamp();
    Call(true, context, stateless, nodes, rects);
    long firstTicks = Stopwatch.GetTimestamp() - firstStart;
    firstBytes = GC.GetAllocatedBytesForCurrentThread() - firstBytes;
    Console.WriteLine(FormattableString.Invariant(
        $"{label}, context first-call: {firstTicks * 1_000_000.0 / Stopwatch.Frequency:F3} us; managed bytes {firstBytes}"));

    for (int i = 0; i < WARMUP; i++)
    {
        bool firstContext = (i & 1) != 0;
        Call(firstContext, context, stateless, nodes, rects);
        Call(!firstContext, context, stateless, nodes, rects);
    }
    long statelessBytes = 0;
    long contextBytes = 0;
    for (int sample = 0; sample < rounds; sample++)
    {
        bool firstContext = (sample & 1) != 0;
        Measure(firstContext, sample);
        Measure(!firstContext, sample);
    }
    Report(label, "stateless", statelessSamples, statelessBytes);
    Report(label, "context", contextSamples, contextBytes);
    continue;

    void Measure(bool reuse, int sample)
    {
        long allocated = GC.GetAllocatedBytesForCurrentThread();
        long start = Stopwatch.GetTimestamp();
        for (int i = 0; i < calls; i++)
        {
            Call(reuse, context, stateless, nodes, rects);
        }
        long elapsed = Stopwatch.GetTimestamp() - start;
        allocated = GC.GetAllocatedBytesForCurrentThread() - allocated;
        double perCall = elapsed * 1_000_000.0 / Stopwatch.Frequency / calls;
        if (reuse)
        {
            contextSamples[sample] = perCall;
            contextBytes += allocated;
        }
        else
        {
            statelessSamples[sample] = perCall;
            statelessBytes += allocated;
        }
    }
}
return 0;

static void Report(string label, string mode, double[] samples, long allocated)
{
    double mean = samples.Average();
    Array.Sort(samples);
    double median = (samples[(samples.Length - 1) / 2] + samples[samples.Length / 2]) / 2;
    Console.WriteLine(FormattableString.Invariant(
        $"{label}, {mode}: mean {mean:F3} us; median {median:F3} us; range {samples[0]:F3}-{samples[^1]:F3} us; managed bytes {allocated}"));
}

static void Call(bool reuse, RustUiContext context, RustUiLayout stateless, UiNode[] nodes, UiRect[] rects)
{
    UiLayoutStatus status = reuse ? context.Layout(nodes, rects, out uint count) :
        stateless.Layout(nodes, rects, out count);
    if (status != UiLayoutStatus.Ok || count != nodes.Length)
    {
        throw new InvalidOperationException($"Layout failed: {status}, count={count}");
    }
}

static UiNode[] Workload(int size, bool nested)
{
    UiNode[] nodes = new UiNode[size];
    nodes[0] = new UiNode(UiNode.ROOT, UiDirection.Row, nested ? 1 : size, 1);
    for (int i = 1; i < size; i++)
    {
        nodes[i] = new UiNode(nested ? (uint)(i - 1) : 0, UiDirection.Column, 1, 1);
    }
    return nodes;
}
