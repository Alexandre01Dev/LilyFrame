using System.Diagnostics;
using System.Globalization;
using System.Runtime.InteropServices;

using LilyFrame.UI.Interop;

using static LilyFrame.UI.Interop.UiStyle;

// Measures the real C#→Rust path of the retained document: one RustUiDocument call per batch, reused buffers.
// Kernels form a ladder (each adds one kind of work to the cheapest round trip) so a regression points at one step.
// Managed bytes are exact; timings are wall-clock medians on an unpinned, shared machine and only indicative.
if (args.Length != 3 || !Path.IsPathFullyQualified(args[0]) ||
    !int.TryParse(args[1], NumberStyles.None, CultureInfo.InvariantCulture, out int calls) || calls < 1 ||
    !int.TryParse(args[2], NumberStyles.None, CultureInfo.InvariantCulture, out int rounds) || rounds < 2)
{
    Console.Error.WriteLine(
        "Usage: RustUiRetainedBench <trusted absolute library path> <calls per sample> <rounds>=2+");
    return 2;
}
const int WARMUP = 200;
string library = args[0];
Console.WriteLine($"OS: {RuntimeInformation.OSDescription}; architecture: {RuntimeInformation.ProcessArchitecture}; " +
    $"runtime: {RuntimeInformation.FrameworkDescription}");
Console.WriteLine($"Single thread; {WARMUP} warmup calls per kernel, {rounds} samples of {calls} calls.");
Console.WriteLine("Times are per call (a pair counts as one call) and include lock, pinning, overlap checks, the");
Console.WriteLine("native call, decoding, staging, layout, commit and output copies.");
Console.WriteLine("Bytes are managed bytes per call.");
Console.WriteLine("placed = nodes whose layout the batch computed (reused layouts are not counted); commands = edits written.");

// 100, 1,001 and 9,901 nodes; the largest stays below the 10,000-node cap so the insert kernel fits.
foreach ((int panels, int leaves) in new[] { (1, 98), (10, 99), (99, 99) })
{
    using RustUiDocument document = new(library, 10_000);
    UiNodeId[] ids = new UiNodeId[10_000];
    UiSceneCommand[] commands = new UiSceneCommand[20_000];
    UiSceneItem[] items = new UiSceneItem[10_000];
    UiOperation[] build = Tree(panels, leaves);
    Check(document.Apply(0, build, ids, commands, out UiBatchResult result), "build");
    ulong revision = result.DocumentRevision;
    int nodes = build.Length;
    UiNodeId firstPanel = ids[1];
    UiNodeId firstLeaf = ids[2];
    UiNodeId lastLeaf = ids[nodes - 1];
    UiNodeId lastPanel = ids[nodes - 1 - leaves];
    UiNodeId lastPanelFirstLeaf = ids[nodes - leaves];
    Console.WriteLine($"-- tree: {nodes} nodes ({panels} column panel(s) of {leaves} leaves under a row root)");

    UiOperation[] empty = [];
    UiOperation[] colorA = [Patch(lastLeaf, UiStyleFields.Rgba, Initial with { Rgba = 0xff0000ff })];
    UiOperation[] colorB = [Patch(lastLeaf, UiStyleFields.Rgba, Initial with { Rgba = 0x00ff00ff })];
    UiOperation[] leafTall = [Patch(firstLeaf, UiStyleFields.Height, Initial with { Height = UiLength.Points(2) })];
    UiOperation[] leafShort = [Patch(firstLeaf, UiStyleFields.Height, Initial with { Height = UiLength.Points(1) })];
    UiOperation[] panelNarrow = [Patch(firstPanel, UiStyleFields.Width, Initial with { Width = UiLength.Points(90) })];
    UiOperation[] panelWide = [Patch(firstPanel, UiStyleFields.Width, Initial with { Width = UiLength.Points(100) })];
    UiOperation[] panelCenter = [Patch(firstPanel, UiStyleFields.JustifyContent,
        Initial with { JustifyContent = UiJustifyContent.Center })];
    UiOperation[] panelStart = [Patch(firstPanel, UiStyleFields.JustifyContent, Initial)];
    UiOperation[] insert = [UiOperation.Insert(UiNodeRef.Existing(lastPanel), Box(10, 1, false, 7))];
    UiOperation[] remove = new UiOperation[1];
    UiOperation[] moveFront = [UiOperation.Move(UiNodeRef.Existing(lastLeaf), UiNodeRef.Existing(lastPanel),
        UiNodeRef.Existing(lastPanelFirstLeaf))];
    UiOperation[] moveBack = [UiOperation.Move(UiNodeRef.Existing(lastLeaf), UiNodeRef.Existing(lastPanel))];
    // The first panel's first two leaves are at y 0..1 and 1..2, x 0..10 (panels have no padding).
    UiPointerInput[] hoverPair = [UiPointerInput.Move(1, 5, 0.5), UiPointerInput.Move(1, 5, 1.5)];
    UiPointerInput[] clickPair = [UiPointerInput.Down(1, 0, 5, 1.5), UiPointerInput.Up(1, 0, 5, 1.5)];
    UiPoint[] onePoint = [new(5, 1.5)];
    UiPointerEvent[] events = new UiPointerEvent[64];
    UiNodeId[] hits = new UiNodeId[1];

    Kernel("0 empty loop (control)", () => 0);
    Kernel("1 scene info (no items)", () =>
    {
        // A zero-capacity read is a size query: BufferTooSmall with the revisions and the item count.
        if (document.ReadScene([], out _) != UiDocumentStatus.BufferTooSmall)
        {
            throw new InvalidOperationException("A size query on a nonempty scene must report BufferTooSmall.");
        }
        return 0;
    });
    Kernel("2 empty batch", () => Apply(empty));
    Kernel("3 recolor one leaf", () => Pair(colorA, colorB));
    Kernel("4 resize first leaf (siblings shift)", () => Pair(leafTall, leafShort));
    Kernel("5 resize first panel (all later shift)", () => Pair(panelNarrow, panelWide));
    Kernel("6 insert + remove one leaf", () =>
    {
        Apply(insert);
        remove[0] = UiOperation.RemoveSubtree(UiNodeRef.Existing(ids[0]));
        return Apply(remove);
    });
    Kernel("7 move last leaf to front + back", () => Pair(moveFront, moveBack));
    Kernel($"8 read full scene ({nodes} items)", () =>
    {
        Check(document.ReadScene(items, out _), "read");
        return 0;
    });
    Kernel("9 hit-test one point", () =>
    {
        Check(document.HitTest(onePoint, hits, out _), "hit test");
        return 0;
    });
    Kernel("10 pointer moves between two leaves (2 inputs)", () =>
    {
        Check(document.DispatchPointer(hoverPair, events, out UiPointerResult pointer), "hover");
        return (int)pointer.Count;
    });
    Kernel("11 press and release on a leaf (2 inputs)", () =>
    {
        Check(document.DispatchPointer(clickPair, events, out UiPointerResult pointer), "click");
        return (int)pointer.Count;
    });
    Kernel("12 centre the first panel's leaves + back (flexbox)", () => Pair(panelCenter, panelStart));
    Check(document.DispatchPointer([UiPointerInput.Leave(1)], events, out _), "leave");
    continue;

    // Applies one batch and returns its command count; the result also records the placed count.
    int Apply(UiOperation[] operations)
    {
        Check(document.Apply(revision, operations, ids, commands, out result), "apply");
        revision = result.DocumentRevision;
        return (int)result.CommandCount;
    }

    int Pair(UiOperation[] first, UiOperation[] second)
    {
        Apply(first);
        return Apply(second);
    }

    void Kernel(string name, Func<int> call)
    {
        for (int i = 0; i < WARMUP; i++)
        {
            call();
        }
        result = default;
        int emitted = call();
        uint placed = result.PlacedCount;
        double[] samples = new double[rounds];
        long bytes = 0;
        for (int sample = 0; sample < rounds; sample++)
        {
            long allocated = GC.GetAllocatedBytesForCurrentThread();
            long start = Stopwatch.GetTimestamp();
            for (int i = 0; i < calls; i++)
            {
                call();
            }
            long elapsed = Stopwatch.GetTimestamp() - start;
            bytes += GC.GetAllocatedBytesForCurrentThread() - allocated;
            samples[sample] = elapsed * 1_000_000.0 / Stopwatch.Frequency / calls;
        }
        double mean = samples.Average();
        Array.Sort(samples);
        double median = (samples[(samples.Length - 1) / 2] + samples[samples.Length / 2]) / 2;
        double bytesPerCall = (double)bytes / ((long)rounds * calls);
        CultureInfo invariant = CultureInfo.InvariantCulture;
        Console.WriteLine(string.Create(invariant, $"{name}: median {median:F3} us; mean {mean:F3} us; ") +
            string.Create(invariant, $"range {samples[0]:F3}-{samples[^1]:F3} us; ") +
            string.Create(invariant, $"managed bytes/call {bytesPerCall:F1}; ") +
            string.Create(invariant, $"last batch placed {placed}, commands {emitted}"));
    }
}

// Measured leaves (document ABI 3): column pages of wrapping rows of paragraphs, sized by a managed measurer through
// the callback. Answers are kept per leaf, so a resize already seen asks nothing; a changed text is measured again.
Console.WriteLine("Text kernels: host calls = measurer calls per call (a pair counts as one call).");
foreach ((int panels, int paragraphs) in new[] { (1, 98), (10, 99), (99, 99) })
{
    using RustUiDocument document = new(library, 10_000);
    UiNodeId[] ids = new UiNodeId[10_000];
    UiSceneCommand[] commands = new UiSceneCommand[20_000];
    KeyedText measurer = new();
    List<UiOperation> build =
    [
        UiOperation.Insert(UiNodeRef.None, Initial with { Width = UiLength.Points(800), Direction = UiFlexDirection.Column }),
    ];
    for (int panel = 0; panel < panels; panel++)
    {
        int panelOperation = build.Count;
        build.Add(UiOperation.Insert(UiNodeRef.Inserted(0), Initial with
        {
            Wrap = UiFlexWrap.Wrap,
            ColumnGap = UiLength.Points(6),
        }));
        for (int paragraph = 0; paragraph < paragraphs; paragraph++)
        {
            build.Add(UiOperation.Insert(UiNodeRef.Inserted(panelOperation), Initial with
            {
                Grow = 1,
                ContentKind = UiContentKind.Measured,
                Content = Text(20 + (paragraph % 40), 60 + (paragraph * 37 % 400)),
            }));
        }
    }
    Check(document.Apply(0, build.ToArray(), ids, commands, measurer, out UiBatchResult result), "text build");
    ulong revision = result.DocumentRevision;
    int nodes = build.Count;
    Console.WriteLine($"-- text: {nodes} nodes ({panels} wrapping row(s) of {paragraphs} paragraphs in a column)");
    UiNodeId firstPanel = ids[1];
    UiNodeId paragraph0 = ids[2];
    UiOperation[] narrow = [Patch(firstPanel, UiStyleFields.Width, Initial with { Width = UiLength.Points(700) })];
    UiOperation[] wide = [Patch(firstPanel, UiStyleFields.Width, Initial with { Width = UiLength.Points(800) })];
    UiOperation[] textA = [Patch(paragraph0, UiStyleFields.Content,
        Initial with { ContentKind = UiContentKind.Measured, Content = Text(25, 300) })];
    UiOperation[] textB = [Patch(paragraph0, UiStyleFields.Content,
        Initial with { ContentKind = UiContentKind.Measured, Content = Text(25, 340) })];
    UiOperation[] recolorA = [Patch(paragraph0, UiStyleFields.Rgba, Initial with { Rgba = 1 })];
    UiOperation[] recolorB = [Patch(paragraph0, UiStyleFields.Rgba, Initial with { Rgba = 2 })];
    TextKernel("13 recolor a paragraph (pair)", () => Pair(recolorA, recolorB));
    TextKernel("14 resize the first row + back (pair; answers kept)", () => Pair(narrow, wide));
    TextKernel("15 change a paragraph's text + back (pair; measured again)", () => Pair(textA, textB));
    continue;

    int Pair(UiOperation[] first, UiOperation[] second)
    {
        Check(document.Apply(revision, first, ids, commands, measurer, out result), "text apply");
        Check(document.Apply(result.DocumentRevision, second, ids, commands, measurer, out result), "text apply");
        revision = result.DocumentRevision;
        return (int)result.CommandCount;
    }

    void TextKernel(string name, Func<int> call)
    {
        for (int i = 0; i < WARMUP; i++)
        {
            call();
        }
        double[] samples = new double[rounds];
        long bytes = 0;
        int hostCalls = measurer.Calls;
        for (int sample = 0; sample < rounds; sample++)
        {
            long allocated = GC.GetAllocatedBytesForCurrentThread();
            long start = Stopwatch.GetTimestamp();
            for (int i = 0; i < calls; i++)
            {
                call();
            }
            long elapsed = Stopwatch.GetTimestamp() - start;
            bytes += GC.GetAllocatedBytesForCurrentThread() - allocated;
            samples[sample] = elapsed * 1_000_000.0 / Stopwatch.Frequency / calls;
        }
        double perCall = (double)(measurer.Calls - hostCalls) / ((long)rounds * calls);
        Array.Sort(samples);
        double median = (samples[(samples.Length - 1) / 2] + samples[samples.Length / 2]) / 2;
        CultureInfo invariant = CultureInfo.InvariantCulture;
        Console.WriteLine(string.Create(invariant, $"{name}: median {median:F3} us; ") +
            string.Create(invariant, $"range {samples[0]:F3}-{samples[^1]:F3} us; ") +
            string.Create(invariant, $"managed bytes/call {(double)bytes / ((long)rounds * calls):F1}; ") +
            string.Create(invariant, $"host calls/call {perCall:F2}; last batch placed {result.PlacedCount}"));
    }
}

// The display list (document ABI 4): rounded, bordered cards, each holding a text leaf the library sets in a document
// font, inside clipping panels. Reading the list is a full rebuild: every line is set again from the committed boxes.
Console.WriteLine("Paint kernels: a full display-list read into reused buffers (UiDisplayList.Read).");
using (RustTextEngine engine = new(library))
{
    UiGlyphAdvance[] glyphs = [.. Enumerable.Range(32, 95).Select(c => new UiGlyphAdvance((uint)c, c == 32 ? 4 : 8))];
    Check(engine.CreateFont(new UiFontMetrics(16, 12, -4, 2), glyphs, out RustTextFont? font) == UiTextStatus.Ok
        ? UiDocumentStatus.Ok : UiDocumentStatus.InvalidFont, "font");
    foreach ((int panels, int cards) in new[] { (1, 49), (10, 49), (99, 49) })
    {
        using RustUiDocument document = new(library, 10_000);
        Check(document.AddFont(font!, out uint fontNumber), "add font");
        UiNodeId[] ids = new UiNodeId[10_000];
        UiSceneCommand[] commands = new UiSceneCommand[20_000];
        UiBatchText text = new();
        List<UiOperation> build =
        [
            UiOperation.Insert(UiNodeRef.None, Initial with { Width = UiLength.Points(1200), Wrap = UiFlexWrap.Wrap }),
        ];
        for (int panel = 0; panel < panels; panel++)
        {
            int panelOperation = build.Count;
            build.Add(UiOperation.Insert(UiNodeRef.Inserted(0), Initial with
            {
                Width = UiLength.Points(400),
                Direction = UiFlexDirection.Column,
                Overflow = UiOverflow.Hidden,
                Radii = UiCorners.All(6),
                Rgba = 0x1e1e_1eff,
            }));
            for (int card = 0; card < cards; card++)
            {
                UiStyle leaf = Initial with
                {
                    Padding = UiEdgeLengths.All(UiLength.Points(4)),
                    Border = UiEdges.All(1),
                    BorderRgba = 0x5050_50ff,
                    Radii = UiCorners.All(4),
                    Rgba = 0x2a2a_2aff,
                    TextRgba = 0xeeee_eeff,
                };
                leaf.SetText(fontNumber, text.Append($"card {card} of panel {panel}: some words to wrap over lines"),
                    new UiTextStyle(16));
                build.Add(UiOperation.Insert(UiNodeRef.Inserted(panelOperation), leaf));
            }
        }
        Check(document.Apply(0, build.ToArray(), text.Utf8, ids, commands, null, out UiBatchResult built),
            "paint build");
        UiDisplayList list = new();
        list.Read(document);
        Console.WriteLine($"-- paint: {build.Count} nodes ({panels} clipping panel(s) of {cards} text cards); " +
            $"{list.Commands.Length} commands, {list.Glyphs.Length} glyphs");
        PaintKernel("16 read the whole display list", () => list.Read(document));
        PaintKernel("17 refresh an unchanged document (revision probe)", () => list.Refresh(document));
        _ = built;

        void PaintKernel(string name, Action call)
        {
            for (int i = 0; i < WARMUP; i++)
            {
                call();
            }
            double[] samples = new double[rounds];
            long bytes = 0;
            for (int sample = 0; sample < rounds; sample++)
            {
                long allocated = GC.GetAllocatedBytesForCurrentThread();
                long start = Stopwatch.GetTimestamp();
                for (int i = 0; i < calls; i++)
                {
                    call();
                }
                long elapsed = Stopwatch.GetTimestamp() - start;
                bytes += GC.GetAllocatedBytesForCurrentThread() - allocated;
                samples[sample] = elapsed * 1_000_000.0 / Stopwatch.Frequency / calls;
            }
            Array.Sort(samples);
            double median = (samples[(samples.Length - 1) / 2] + samples[samples.Length / 2]) / 2;
            CultureInfo invariant = CultureInfo.InvariantCulture;
            Console.WriteLine(string.Create(invariant, $"{name}: median {median:F3} us; ") +
                string.Create(invariant, $"range {samples[0]:F3}-{samples[^1]:F3} us; ") +
                string.Create(invariant, $"managed bytes/call {(double)bytes / ((long)rounds * calls):F1}"));
        }
    }
}
return 0;

// A text's key: min-content width in the high 32 bits, max-content width in the low 32.
static ulong Text(int minimum, int maximum) => ((ulong)minimum << 32) | (uint)maximum;

static void Check(UiDocumentStatus status, string what)
{
    if (status != UiDocumentStatus.Ok)
    {
        throw new InvalidOperationException($"{what} failed: {status}");
    }
}

static UiOperation Patch(UiNodeId target, UiStyleFields fields, in UiStyle style) =>
    UiOperation.Patch(UiNodeRef.Existing(target), fields, style);

// A fixed box: exactly its border-box size (no shrink, no stretch, no margins); children start at its corner.
static UiStyle Box(double width, double height, bool column, uint rgba) => Initial with
{
    Width = UiLength.Points(width),
    Height = UiLength.Points(height),
    Direction = column ? UiFlexDirection.Column : UiFlexDirection.Row,
    BoxSizing = UiBoxSizing.BorderBox,
    Shrink = 0,
    AlignItems = UiAlign.FlexStart,
    Rgba = rgba,
};

// Row root of column panels, each 100 wide; leaves are 10×1 and fit in every panel.
static UiOperation[] Tree(int panels, int leaves)
{
    List<UiOperation> operations =
    [
        UiOperation.Insert(UiNodeRef.None, Box(100.0 * panels + 100, leaves + 20.0, false, 0xff)),
    ];
    for (int panel = 0; panel < panels; panel++)
    {
        int panelOperation = operations.Count;
        operations.Add(UiOperation.Insert(UiNodeRef.Inserted(0), Box(100, leaves + 10.0, true,
            0x10000000u + (uint)panel)));
        for (int leaf = 0; leaf < leaves; leaf++)
        {
            operations.Add(UiOperation.Insert(UiNodeRef.Inserted(panelOperation), Box(10, 1, false,
                (uint)leaf)));
        }
    }
    return [.. operations];
}

/// <summary>A pure, allocation-free text measurer over keys from <c>Text</c>: 20-point lines, greedy width.</summary>
sealed class KeyedText : IUiMeasurer
{
    public int Calls { get; private set; }

    public UiSize Measure(in UiMeasureRequest request)
    {
        Calls++;
        double minimum = request.Content >> 32;
        double maximum = request.Content & 0xffff_ffff;
        double width = request.Width.Mode switch
        {
            UiMeasureMode.MinContent => minimum,
            UiMeasureMode.Exactly => request.Width.Size,
            UiMeasureMode.AtMost => Math.Min(maximum, request.Width.Size),
            _ => maximum,
        };
        return new UiSize(width, width > 0 ? Math.Ceiling(maximum / width) * 20 : 20);
    }
}
