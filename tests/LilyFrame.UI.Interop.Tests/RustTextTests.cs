using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;

using LilyFrame.Layout;

namespace LilyFrame.UI.Interop.Tests;

/// <summary>
/// The Rust text measurer through the C# binding: FrogEngine's one-line width, agreement with an independent C#
/// implementation of the same rules, documents of real text laid out like <see cref="LayoutEngine"/>, strict input
/// checks, lifetime, and the zero-allocation steady state.
/// </summary>
[Collection(NativeLifetimeCollection.NAME)]
public sealed class RustTextTests
{
    /// <summary>FrogEngine-like metrics at 16 px: ascent 12, descent -4, line gap 2 (normal lines are 18).</summary>
    private static readonly UiFontMetrics METRICS = new(16, 12, -4, 2);
    private static readonly UiTextStyle BODY = new(16);

    /// <summary>Integer advances as FreeType gives them: space 4, digits 7, letters 8, 'é' 9.</summary>
    private static UiGlyphAdvance[] Glyphs() =>
    [
        new(' ', 4),
        .. Enumerable.Range('0', 10).Select(c => new UiGlyphAdvance((uint)c, 7)),
        .. Enumerable.Range('A', 26).Select(c => new UiGlyphAdvance((uint)c, 8)),
        .. Enumerable.Range('a', 26).Select(c => new UiGlyphAdvance((uint)c, 8)),
        new('é', 9),
    ];

    private static double Advance(char c) => c switch
    {
        ' ' => 4,
        >= '0' and <= '9' => 7,
        >= 'A' and <= 'Z' or >= 'a' and <= 'z' => 8,
        'é' => 9,
        _ => 0,
    };

    private static UiMeasureRequest Request(UiMeasureMode mode, double size = 0) =>
        new(default, 0, new UiMeasureAxis(mode, size), new UiMeasureAxis(UiMeasureMode.Undefined));

    private static (RustTextEngine Engine, RustTextFont Font) Open()
    {
        RustTextEngine engine = new(RustUiDocumentTests.Library);
        Assert.Equal(UiTextStatus.Ok, engine.CreateFont(METRICS, Glyphs(), out RustTextFont? font));
        return (engine, font!);
    }

    private static UiSize Measure(RustTextEngine engine, RustTextFont font, string text, UiMeasureRequest request,
        UiTextStyle? style = null)
    {
        Assert.Equal(UiTextStatus.Ok, engine.Measure(font, Encoding.UTF8.GetBytes(text), style ?? BODY, request,
            out UiSize size));
        return size;
    }

    [Fact]
    public void TextStructuresMatchTheCHeaderLayout()
    {
        Assert.Equal(56, Unsafe.SizeOf<UiFontMetrics>());
        Assert.Equal(16, Unsafe.SizeOf<UiGlyphAdvance>());
        Assert.Equal(24, Unsafe.SizeOf<UiTextStyle>());
        Assert.Equal(8, Marshal.OffsetOf<UiGlyphAdvance>("Advance").ToInt32());
        Assert.Equal(16, Unsafe.SizeOf<UiKernPair>());
        Assert.Equal((32u, 35u), ((uint)UiTextStatus.InvalidFont, (uint)UiTextStatus.MalformedRequest));
    }

    [Fact]
    public void AKernedFontSetsItsPairsBetweenCharactersAndAcrossSpaces()
    {
        using RustTextEngine engine = new(RustUiDocumentTests.Library);
        UiKernPair[] pairs = [new(' ', 'A', -0.5), new('A', 'V', -2), new('T', 'o', -1.5)];
        Assert.Equal(UiTextStatus.Ok, engine.CreateFont(METRICS, Glyphs(), pairs, out RustTextFont? font));
        // "AV": 8 + 8 - 2; "To A": 8 + 8 - 1.5, a space (4) and its pair with A, A; twice the size, twice the pair.
        Assert.Equal(14.0, Measure(engine, font!, "AV", Request(UiMeasureMode.Undefined)).Width);
        Assert.Equal(14.5 + 4 - 0.5 + 8, Measure(engine, font!, "To A", Request(UiMeasureMode.Undefined)).Width);
        Assert.Equal(28.0, Measure(engine, font!, "AV", Request(UiMeasureMode.Undefined), new(32)).Width);
        // Unsorted pairs are refused.
        Assert.Equal(UiTextStatus.InvalidFont, engine.CreateFont(METRICS, Glyphs(), [pairs[1], pairs[0]], out RustTextFont? refused));
        Assert.Null(refused);
    }

    [Fact]
    public void OneLineIsTheSumOfAdvancesAsFrogEngineMeasuresIt()
    {
        (RustTextEngine engine, RustTextFont font) = Open();
        using RustTextEngine owner = engine;
        Assert.Equal(3u, engine.TextAbiVersion);
        // FrogEngine's font_measure_text: the sum of the glyphs' advances, no kerning, a missing glyph skipped.
        foreach (string text in new[] { "Hello", "Hello world", "2026 été", "a\U0001F438b" })
        {
            UiSize size = Measure(engine, font, text, Request(UiMeasureMode.Undefined));
            Assert.Equal(text.Sum(Advance), size.Width);
            Assert.Equal(18.0, size.Height);
        }
        // Lines of a style's line height, letter spacing after every character, advances scaled to the font size.
        Assert.Equal(new UiSize(16, 24), Measure(engine, font, "ab", Request(UiMeasureMode.Undefined), new(16, 1.5)));
        Assert.Equal(new UiSize(18, 18), Measure(engine, font, "ab", Request(UiMeasureMode.Undefined), new(16, 0, 1)));
        Assert.Equal(new UiSize(32, 36), Measure(engine, font, "ab", Request(UiMeasureMode.Undefined), new(32)));
    }

    [Fact]
    public void SeededSentencesWrapLikeAnIndependentImplementationOfTheRules()
    {
        (RustTextEngine engine, RustTextFont font) = Open();
        using RustTextEngine owner = engine;
        Random random = new(0x7e47);
        const string LETTERS = "abcdefghijklmnopqrstuvwxyzé0123456789";
        for (int sentence = 0; sentence < 200; sentence++)
        {
            StringBuilder builder = new();
            for (int word = random.Next(1, 15); word > 0; word--)
            {
                builder.Append(random.Next(4) == 0 ? "  \n" : " ");
                for (int letter = random.Next(1, 11); letter > 0; letter--)
                {
                    builder.Append(LETTERS[random.Next(LETTERS.Length)]);
                }
            }
            string text = builder.ToString();
            Assert.Equal(Reference(text, UiMeasureMode.Undefined, 0),
                Measure(engine, font, text, Request(UiMeasureMode.Undefined)));
            Assert.Equal(Reference(text, UiMeasureMode.MinContent, 0),
                Measure(engine, font, text, Request(UiMeasureMode.MinContent)));
            for (int width = 0; width < 400; width += 13)
            {
                Assert.Equal(Reference(text, UiMeasureMode.Exactly, width),
                    Measure(engine, font, text, Request(UiMeasureMode.Exactly, width)));
                Assert.Equal(Reference(text, UiMeasureMode.AtMost, width),
                    Measure(engine, font, text, Request(UiMeasureMode.AtMost, width)));
            }
        }
    }

    /// <summary>The rules of <c>lilyframe_ui.h</c>, written separately in C# with string operations.</summary>
    private static UiSize Reference(string text, UiMeasureMode mode, double size)
    {
        string[] words = text.Split([' ', '\t', '\n', '\r', '\f'], StringSplitOptions.RemoveEmptyEntries);
        if (words.Length == 0)
        {
            return default;
        }
        double[] widths = words.Select(word => word.Sum(Advance)).ToArray();
        double oneLine = widths.Sum() + 4 * (words.Length - 1);
        double limit = mode switch
        {
            UiMeasureMode.Undefined => double.PositiveInfinity,
            UiMeasureMode.MinContent => widths.Max(),
            _ => size,
        };
        List<double> lines = [widths[0]];
        foreach (double width in widths.Skip(1))
        {
            if (lines[^1] + 4 + width <= limit + 1e-7)
            {
                lines[^1] += 4 + width;
            }
            else
            {
                lines.Add(width);
            }
        }
        double used = mode switch
        {
            UiMeasureMode.Undefined => oneLine,
            UiMeasureMode.MinContent => widths.Max(),
            UiMeasureMode.Exactly => size,
            _ => lines.Max(),
        };
        return new UiSize(used, lines.Count * 18);
    }

    [Fact]
    public void ADocumentOfRealTextLaysOutLikeLayoutEngineThroughEditsAndResizes()
    {
        (RustTextEngine engine, RustTextFont font) = Open();
        using RustTextEngine owner = engine;
        RustTextMeasurer measurer = new(engine);
        string[] texts =
        [
            "LilyFrame lays out text",
            "The document asks its host to measure each leaf and keeps the answers until the text changes",
            "Short",
            "tag", "another tag", "a third, longer tag",
        ];
        for (int index = 0; index < texts.Length; index++)
        {
            measurer.Set((ulong)index, texts[index], font, BODY);
        }
        // L5 sets the same texts with the same Rust measure, through its ITextMeasurer seam.
        L5Text shaper = new(engine, font);
        LayoutNode Tree(double width) => new(
            new LayoutStyle { Width = Length.Points(width), Direction = FlexDirection.Column, RowGap = Length.Points(6) },
            [
                Text(0), Text(1), Text(2),
                new LayoutNode(new LayoutStyle { Wrap = FlexWrap.Wrap, ColumnGap = Length.Points(6) },
                    [Text(3), Text(4), Text(5)]),
            ]);
        LayoutNode Text(int index) => new(measurer: new TextContent(texts[index], new TextStyle("Mono", 16), shaper));

        using RustUiDocument document = new(RustUiDocumentTests.Library);
        UiOperation Leaf(int content, int parent) => UiOperation.Insert(UiNodeRef.Inserted(parent), UiStyle.Initial with
        {
            ContentKind = UiContentKind.Measured,
            Content = (ulong)content,
        });
        UiOperation[] build =
        [
            UiOperation.Insert(UiNodeRef.None, UiStyle.Initial with
            {
                Width = UiLength.Points(320), Direction = UiFlexDirection.Column, RowGap = UiLength.Points(6),
            }),
            Leaf(0, 0), Leaf(1, 0), Leaf(2, 0),
            UiOperation.Insert(UiNodeRef.Inserted(0), UiStyle.Initial with
            {
                Wrap = UiFlexWrap.Wrap, ColumnGap = UiLength.Points(6),
            }),
            Leaf(3, 4), Leaf(4, 4), Leaf(5, 4),
        ];
        UiNodeId[] ids = new UiNodeId[build.Length];
        UiSceneCommand[] commands = new UiSceneCommand[64];
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(0, build, ids, commands, measurer, out UiBatchResult result));
        AssertScene(document, Tree(320));
        foreach (double width in new[] { 240.0, 170.0, 320.0 })
        {
            Assert.Equal(UiDocumentStatus.Ok, document.Apply(result.DocumentRevision,
                [UiOperation.Patch(UiNodeRef.Existing(ids[0]), UiStyleFields.Width,
                    UiStyle.Initial with { Width = UiLength.Points(width) })], ids, commands, measurer, out result));
            AssertScene(document, Tree(width));
        }
        // A changed text: a new key (the document keeps answers by key).
        texts[1] = "Edited: now a shorter paragraph";
        measurer.Set(100, texts[1], font, BODY);
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(result.DocumentRevision,
            [UiOperation.Patch(UiNodeRef.Existing(ids[2]), UiStyleFields.Content,
                UiStyle.Initial with { ContentKind = UiContentKind.Measured, Content = 100 })], ids, commands, measurer,
            out result));
        AssertScene(document, Tree(320));
        // A key with no text: the measurer throws, the batch rolls back, and the exception reaches the caller.
        Assert.Throws<KeyNotFoundException>(() => document.Apply(result.DocumentRevision,
            [UiOperation.Patch(UiNodeRef.Existing(ids[3]), UiStyleFields.Content,
                UiStyle.Initial with { ContentKind = UiContentKind.Measured, Content = 999 })], ids, commands, measurer,
            out _));
        AssertScene(document, Tree(320));
    }

    private static void AssertScene(RustUiDocument document, LayoutNode tree)
    {
        LayoutRect[] expected = DocumentLayoutOracleTests.Absolute(LayoutEngine.Calculate(tree)).ToArray();
        UiSceneItem[] scene = new UiSceneItem[expected.Length];
        Assert.Equal(UiDocumentStatus.Ok, document.ReadScene(scene, out UiSceneInfo info));
        Assert.Equal((uint)expected.Length, info.ItemCount);
        for (int i = 0; i < expected.Length; i++)
        {
            Assert.Equal((expected[i].X, expected[i].Y, expected[i].Width, expected[i].Height),
                (scene[i].X, scene[i].Y, scene[i].Width, scene[i].Height));
        }
    }

    /// <summary>L5's text seam over the Rust measure (the same rules L5 would get from a FrogEngine shaper).</summary>
    private sealed class L5Text(RustTextEngine engine, RustTextFont font) : ITextMeasurer
    {
        public LayoutSize Measure(string text, TextStyle style, MeasureRequest request)
        {
            UiMeasureRequest native = new(default, 0, new UiMeasureAxis((UiMeasureMode)request.Width.Mode,
                    request.Width.Mode is MeasureMode.Exactly or MeasureMode.AtMost ? request.Width.Size : 0),
                new UiMeasureAxis(UiMeasureMode.Undefined));
            Assert.Equal(UiTextStatus.Ok, engine.Measure(font, Encoding.UTF8.GetBytes(text),
                new UiTextStyle(style.FontSize), native, out UiSize size));
            return new LayoutSize(size.Width, size.Height);
        }
    }

    [Fact]
    public void InvalidFontsTextStylesAndRequestsAreRefused()
    {
        using RustTextEngine engine = new(RustUiDocumentTests.Library);
        UiGlyphAdvance[] unsorted = [new('b', 8), new('a', 8)];
        foreach ((UiFontMetrics metrics, UiGlyphAdvance[] glyphs) in new (UiFontMetrics, UiGlyphAdvance[])[]
        {
            (METRICS, unsorted),
            (METRICS, [new(0xD800, 8)]),
            (METRICS, [new('a', double.NaN)]),
            (METRICS with { PixelSize = 0 }, Glyphs()),
            (METRICS with { Descent = 2 }, Glyphs()),
            (METRICS with { MissingAdvance = -1 }, Glyphs()),
        })
        {
            Assert.Equal(UiTextStatus.InvalidFont, engine.CreateFont(metrics, glyphs, out RustTextFont? none));
            Assert.Null(none);
        }
        Assert.Equal(UiTextStatus.Ok, engine.CreateFont(METRICS, Glyphs(), out RustTextFont? created));
        RustTextFont font = created!;
        UiSize unwritten = new(-7, -7);
        UiSize size = unwritten;
        Assert.Equal(UiTextStatus.InvalidText, engine.Measure(font, [0x61, 0x80], BODY,
            Request(UiMeasureMode.Undefined), out size));
        Assert.Equal(default, size);
        Assert.Equal(UiTextStatus.InvalidTextStyle, engine.Measure(font, "ab"u8, new UiTextStyle(0),
            Request(UiMeasureMode.Undefined), out _));
        Assert.Equal(UiTextStatus.InvalidTextStyle, engine.Measure(font, "ab"u8, new UiTextStyle(16, 0, double.NaN),
            Request(UiMeasureMode.Undefined), out _));
        // Negative letter spacing narrows: 8 - 1 twice.
        Assert.Equal(UiTextStatus.Ok, engine.Measure(font, "ab"u8, new UiTextStyle(16, 0, -1),
            Request(UiMeasureMode.Undefined), out size));
        Assert.Equal(14, size.Width);
        Assert.Equal(UiTextStatus.MalformedRequest, engine.Measure(font, "ab"u8, BODY,
            Request(UiMeasureMode.Undefined, 5), out _));
        Assert.Equal(UiTextStatus.MalformedRequest, engine.Measure(font, "ab"u8, BODY,
            Request(UiMeasureMode.Exactly, double.NaN), out _));
        Assert.Equal(UiTextStatus.MalformedRequest, engine.Measure(font, "ab"u8, BODY,
            Request((UiMeasureMode)9), out _));
        // Text from C# strings is encoded strictly: a lone surrogate is refused, not replaced.
        RustTextMeasurer measurer = new(engine);
        Assert.ThrowsAny<ArgumentException>(() => measurer.Set(1, "a\uD800b", font, BODY));
        // A font from another engine, or a disposed one, is refused.
        using RustTextEngine other = new(RustUiDocumentTests.Library);
        Assert.Throws<ArgumentException>(() => other.Measure(font, "a"u8, BODY, Request(UiMeasureMode.Undefined),
            out _));
        font.Dispose();
        Assert.Throws<ObjectDisposedException>(() => engine.Measure(font, "a"u8, BODY,
            Request(UiMeasureMode.Undefined), out _));
        engine.Dispose();
        Assert.Throws<ObjectDisposedException>(() => engine.CreateFont(METRICS, Glyphs(), out _));
    }

    [Fact]
    public void SteadyStateMeasuresAndTextBatchesAllocateNoManagedMemory()
    {
        (RustTextEngine engine, RustTextFont font) = Open();
        using RustTextEngine owner = engine;
        RustTextMeasurer measurer = new(engine);
        for (int index = 0; index < 20; index++)
        {
            measurer.Set((ulong)index, $"paragraph {index} with a few more words to wrap", font, BODY);
        }
        using RustUiDocument document = new(RustUiDocumentTests.Library, 32);
        List<UiOperation> build = [UiOperation.Insert(UiNodeRef.None, UiStyle.Initial with
        {
            Width = UiLength.Points(300), Wrap = UiFlexWrap.Wrap, ColumnGap = UiLength.Points(6),
        })];
        for (int index = 0; index < 20; index++)
        {
            build.Add(UiOperation.Insert(UiNodeRef.Inserted(0), UiStyle.Initial with
            {
                ContentKind = UiContentKind.Measured,
                Content = (ulong)index,
            }));
        }
        UiNodeId[] ids = new UiNodeId[32];
        UiSceneCommand[] commands = new UiSceneCommand[128];
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(0, build.ToArray(), ids, commands, measurer,
            out UiBatchResult result));
        UiOperation[][] resizes = new[] { 300.0, 210.0, 260.0 }.Select(width => new[]
        {
            UiOperation.Patch(UiNodeRef.Existing(ids[0]), UiStyleFields.Width,
                UiStyle.Initial with { Width = UiLength.Points(width) }),
        }).ToArray();
        byte[] utf8 = Encoding.UTF8.GetBytes("measured directly, many times over");
        UiMeasureRequest wrap = Request(UiMeasureMode.AtMost, 120);
        ulong revision = result.DocumentRevision;
        Run(20);
        long before = GC.GetAllocatedBytesForCurrentThread();
        Run(200);
        Assert.Equal(0, GC.GetAllocatedBytesForCurrentThread() - before);
        return;

        void Run(int rounds)
        {
            for (int round = 0; round < rounds; round++)
            {
                foreach (UiOperation[] batch in resizes)
                {
                    if (document.Apply(revision, batch, ids, commands, measurer, out result) != UiDocumentStatus.Ok
                        || engine.Measure(font, utf8, BODY, wrap, out _) != UiTextStatus.Ok)
                    {
                        throw new InvalidOperationException("Unexpected status.");
                    }
                    revision = result.DocumentRevision;
                }
            }
        }
    }
}
