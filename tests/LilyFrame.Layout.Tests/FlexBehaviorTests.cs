using LilyFrame.Layout;
using Xunit;

namespace LilyFrame.Layout.Tests;

public sealed class FlexBehaviorTests
{
    private static Length P(double value) => Length.Points(value);
    private static LayoutNode Leaf(double width, double height, LayoutStyle? extra = null) =>
        new((extra ?? new LayoutStyle()) with { Width = P(width), Height = P(height) });
    private static LayoutBox Flex(LayoutStyle style, params LayoutNode[] children) =>
        LayoutEngine.Calculate(new LayoutNode(style, children));
    private static LayoutStyle Container(double width = 200, double height = 100) =>
        new() { Width = P(width), Height = P(height) };
    private static void Equal(double expected, double actual) => Assert.Equal(expected, actual, 7);

    [Theory]
    [InlineData(JustifyContent.FlexStart, 0, 20)]
    [InlineData(JustifyContent.FlexEnd, 160, 180)]
    [InlineData(JustifyContent.Center, 80, 100)]
    [InlineData(JustifyContent.SpaceBetween, 0, 180)]
    [InlineData(JustifyContent.SpaceAround, 40, 140)]
    // 160 / 3 in 1/64 px, truncated (Chromium's layout unit).
    [InlineData(JustifyContent.SpaceEvenly, 53.328125, 126.65625)]
    public void JustificationDistributesRemainingSpace(JustifyContent justify, double first, double second) {
        LayoutBox result = Flex(Container() with { JustifyContent = justify }, Leaf(20, 10), Leaf(20, 10));
        Equal(first, result.Children[0].Bounds.X);
        Equal(second, result.Children[1].Bounds.X);
    }

    [Theory]
    [InlineData(JustifyContent.FlexStart, 0)]
    [InlineData(JustifyContent.FlexEnd, -40)]
    [InlineData(JustifyContent.Center, -20)]
    [InlineData(JustifyContent.SpaceBetween, 0)]
    // Safe center (CSS Box Alignment, as Chromium does): an overflowing line starts at the start.
    [InlineData(JustifyContent.SpaceAround, 0)]
    [InlineData(JustifyContent.SpaceEvenly, 0)]
    public void OverflowJustificationUsesCssFallback(JustifyContent justify, double x) {
        LayoutBox result = Flex(Container(100) with { JustifyContent = justify },
            Leaf(140, 10, new LayoutStyle { Shrink = 0 }));
        Equal(x, result.Children[0].Bounds.X);
    }

    [Theory]
    [InlineData(Align.FlexStart, 0)]
    [InlineData(Align.FlexEnd, 80)]
    [InlineData(Align.Center, 40)]
    [InlineData(Align.Stretch, 0)]
    [InlineData(Align.Baseline, 80)]
    public void AlignSelfOverridesParent(Align align, double y) {
        LayoutBox result = Flex(Container() with { AlignItems = Align.Center },
            Leaf(20, 20, new LayoutStyle { AlignSelf = align }));
        Equal(y, result.Children[0].Bounds.Y);
        Equal(20, result.Children[0].Bounds.Height); // Explicit sizes are never stretched.
    }

    [Theory]
    [InlineData(AlignContent.FlexStart, 0, 20)]
    [InlineData(AlignContent.FlexEnd, 60, 80)]
    [InlineData(AlignContent.Center, 30, 50)]
    [InlineData(AlignContent.SpaceBetween, 0, 80)]
    [InlineData(AlignContent.SpaceAround, 15, 65)]
    [InlineData(AlignContent.SpaceEvenly, 20, 60)]
    [InlineData(AlignContent.Stretch, 0, 50)]
    public void AlignContentPositionsLines(AlignContent align, double first, double second) {
        LayoutBox result = Flex(Container(100) with { Wrap = FlexWrap.Wrap, AlignContent = align },
            Leaf(60, 20), Leaf(60, 20));
        Equal(first, result.Children[0].Bounds.Y);
        Equal(second, result.Children[1].Bounds.Y);
    }

    [Theory]
    [InlineData(FlexDirection.Row, 20, 0)]
    [InlineData(FlexDirection.RowReverse, 160, 0)]
    [InlineData(FlexDirection.Column, 0, 20)]
    [InlineData(FlexDirection.ColumnReverse, 0, 60)]
    public void ReverseUsesPhysicalMargins(FlexDirection direction, double x, double y) {
        LayoutBox result = Flex(Container() with { Direction = direction },
            Leaf(20, 20, new LayoutStyle { Margin = EdgeLengths.All(P(20)) }));
        // Both axes have 20px margins. The main-start margin is on the physical reversed side.
        Equal(x == 0 ? 20 : x, result.Children[0].Bounds.X);
        Equal(y == 0 ? 20 : y, result.Children[0].Bounds.Y);
    }

    [Fact]
    public void AutoMarginsAreSharedAndReturnedAsUsedValues() {
        LayoutBox result = Flex(Container(),
            Leaf(20, 20, new LayoutStyle { Margin = EdgeLengths.Auto }),
            Leaf(20, 20, new LayoutStyle { Margin = EdgeLengths.Auto }));
        Equal(40, result.Children[0].Margins.Left);
        Equal(40, result.Children[0].Margins.Right);
        Equal(40, result.Children[0].Margins.Top);
        Equal(40, result.Children[0].Margins.Bottom);
        Equal(40, result.Children[0].Bounds.X);
        Equal(140, result.Children[1].Bounds.X);
    }

    [Fact]
    public void CrossAutoOverflowStartsAtZeroRatherThanCentering() {
        LayoutBox result = Flex(Container(100, 50), Leaf(20, 80, new LayoutStyle { Margin = EdgeLengths.Auto }));
        Equal(0, result.Children[0].Bounds.Y);
        Equal(-30, result.Children[0].Margins.Bottom);
    }

    [Fact]
    public void StretchHonorsMaxCrossSizeAndMargins() {
        LayoutNode child = new(new LayoutStyle {
            Width = P(20), MaxHeight = P(40), Margin = EdgeLengths.All(P(10))
        });
        LayoutBox result = Flex(Container(), child);
        Equal(40, result.Children[0].Bounds.Height);
        Equal(10, result.Children[0].Bounds.Y);
    }

    [Fact]
    public void NoWrapIgnoresAlignContentEvenIfCrossSizeIsLarger() {
        LayoutBox result = Flex(Container() with { AlignContent = AlignContent.FlexEnd }, Leaf(20, 10));
        Equal(0, result.Children[0].Bounds.Y);
    }

    [Fact]
    public void WrapWithOneLineStillAppliesAlignContent() {
        LayoutBox result = Flex(Container() with { Wrap = FlexWrap.Wrap, AlignContent = AlignContent.FlexEnd }, Leaf(20, 10));
        Equal(90, result.Children[0].Bounds.Y);
    }

    [Fact]
    public void ShrinkWeightsUseContentBaseNotPadding() {
        LayoutBox result = Flex(Container(180, 20),
            new LayoutNode(new LayoutStyle { Width = P(100), Padding = EdgeLengths.All(P(10)), MinWidth = P(0) }),
            new LayoutNode(new LayoutStyle { Width = P(100), MinWidth = P(0) }));
        Equal(100, result.Children[0].Bounds.Width);
        Equal(80, result.Children[1].Bounds.Width);
    }

    [Fact]
    public void FractionalShrinkDoesNotNecessarilyConsumeAllNegativeFreeSpace() {
        LayoutBox result = Flex(Container(100, 20),
            Leaf(100, 20, new LayoutStyle { Shrink = 0.25, MinWidth = P(0) }),
            Leaf(100, 20, new LayoutStyle { Shrink = 0.25, MinWidth = P(0) }));
        Equal(75, result.Children[0].Bounds.Width);
        Equal(75, result.Children[1].Bounds.Width);
    }

    [Fact]
    public void OversizeFirstItemGetsItsOwnLineAndStillShrinks() {
        LayoutBox result = Flex(Container(100, 100) with { Wrap = FlexWrap.Wrap, AlignContent = AlignContent.FlexStart },
            Leaf(150, 20, new LayoutStyle { MinWidth = P(0) }), Leaf(20, 20));
        Equal(100, result.Children[0].Bounds.Width);
        Equal(20, result.Children[1].Bounds.Y);
    }

    [Fact]
    public void WrappingUsesHypotheticalSizeNotUnclampedBasis() {
        LayoutBox result = Flex(Container(100, 100) with { Wrap = FlexWrap.Wrap, AlignContent = AlignContent.FlexStart },
            Leaf(80, 20, new LayoutStyle { MaxWidth = P(40) }), Leaf(40, 20));
        Equal(40, result.Children[1].Bounds.X);
        Equal(0, result.Children[1].Bounds.Y);
    }

    [Fact]
    public void PercentageGapsResolveAgainstContentBox() {
        LayoutBox result = Flex(Container() with { Padding = EdgeLengths.All(P(10)), ColumnGap = Length.Percent(10) },
            Leaf(20, 20), Leaf(20, 20));
        Equal(50, result.Children[1].Bounds.X);
    }

    [Fact]
    public void NegativeMarginsAffectSiblingPositions() {
        LayoutBox result = Flex(Container(), Leaf(40, 20, new LayoutStyle {
            Margin = new EdgeLengths(P(-10), P(0), P(-5), P(0))
        }), Leaf(20, 20));
        Equal(-10, result.Children[0].Bounds.X);
        Equal(25, result.Children[1].Bounds.X);
    }

    [Fact]
    public void EmptyAndHiddenItemsDoNotIntroduceGaps() {
        LayoutBox result = Flex(Container() with { ColumnGap = P(10) },
            new LayoutNode(new LayoutStyle { Display = Display.None }), Leaf(20, 20));
        Equal(0, result.Children[1].Bounds.X);
        Equal(0, result.Children[0].Bounds.Width);
    }

    [Fact]
    public void ZeroSizedItemsStillIntroduceGaps() {
        LayoutBox result = Flex(Container() with { ColumnGap = P(10) }, new LayoutNode(), Leaf(20, 20));
        Equal(10, result.Children[1].Bounds.X);
    }

    [Fact]
    public void SeededGrowAndShrinkConserveSpaceWithoutClamps() {
        Random random = new(5721);
        for (int trial = 0; trial < 500; trial++) {
            int count = random.Next(2, 12);
            LayoutNode[] nodes = Enumerable.Range(0, count).Select(_ => new LayoutNode(new LayoutStyle {
                Basis = P(random.Next(20, 300)), Grow = random.Next(1, 5), Shrink = random.Next(1, 5), MinWidth = P(0)
            })).ToArray();
            double available = random.Next(20, 2000);
            LayoutBox result = Flex(Container(available, 20), nodes);
            Equal(available, result.Children.Sum(box => box.Bounds.Width));
            double cursor = 0;
            foreach (LayoutBox child in result.Children) {
                Assert.True(double.IsFinite(child.Bounds.Width));
                Assert.True(child.Bounds.Width >= 0);
                Equal(cursor, child.Bounds.X);
                cursor += child.Bounds.Width;
            }
        }
    }
}
