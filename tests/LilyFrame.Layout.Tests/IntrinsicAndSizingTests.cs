using System.Collections.Concurrent;
using LilyFrame.Layout;
using Xunit;

namespace LilyFrame.Layout.Tests;

public sealed class IntrinsicAndSizingTests
{
    private static Length P(double value) => Length.Points(value);
    private static void Equal(double expected, double actual) => Assert.Equal(expected, actual, 7);
    private static LayoutNode Measured(LayoutStyle? style = null, double min = 80, double max = 200) =>
        new(style, measurer: new IntrinsicMeasurer(min, max));

    [Theory]
    [InlineData(Overflow.Visible, 80)]
    [InlineData(Overflow.Clip, 80)]
    [InlineData(Overflow.Hidden, 50)]
    [InlineData(Overflow.Scroll, 50)]
    [InlineData(Overflow.Auto, 50)]
    public void AutomaticMinimumDependsOnComputedOverflow(Overflow overflow, double expected) {
        LayoutStyle item = new() { Overflow = overflow };
        LayoutNode root = new(new LayoutStyle { Width = P(100) }, [Measured(item), Measured(item)]);
        LayoutBox result = LayoutEngine.Calculate(root);
        Equal(expected, result.Children[0].Bounds.Width);
        Equal(expected, result.Children[1].Bounds.Width);
    }

    [Fact]
    public void ExplicitZeroMinimumAllowsContentToShrink() {
        LayoutStyle item = new() { MinWidth = P(0) };
        LayoutBox result = LayoutEngine.Calculate(new LayoutNode(new LayoutStyle { Width = P(100) },
            [Measured(item), Measured(item)]));
        Equal(50, result.Children[0].Bounds.Width);
    }

    [Fact]
    public void SpecifiedMainSizeCapsAutomaticMinimum() {
        LayoutStyle item = new() { Width = P(60) };
        LayoutBox result = LayoutEngine.Calculate(new LayoutNode(new LayoutStyle { Width = P(100) },
            [Measured(item), Measured(item)]));
        Equal(60, result.Children[0].Bounds.Width);
        Equal(60, result.Children[1].Bounds.Width);
    }

    [Fact]
    public void MaxMainSizeCapsAutomaticMinimum() {
        LayoutStyle item = new() { MaxWidth = P(30) };
        LayoutBox result = LayoutEngine.Calculate(new LayoutNode(new LayoutStyle { Width = P(40) },
            [Measured(item), Measured(item)]));
        Equal(30, result.Children[0].Bounds.Width);
    }

    [Fact]
    public void AutoBasisIgnoresMaxWhenComputingScaledShrinkWeights() {
        LayoutBox result = LayoutEngine.Calculate(new LayoutNode(new LayoutStyle { Width = P(150) }, [
            Measured(new LayoutStyle { MaxWidth = P(100), MinWidth = P(0) }, min: 0),
            new LayoutNode(new LayoutStyle { Width = P(100), MinWidth = P(0) })
        ]));
        Equal(100, result.Children[0].Bounds.Width);
        Equal(50, result.Children[1].Bounds.Width);
    }

    [Fact]
    public void TextIsRemeasuredAfterFlexingMainAxis() {
        IntrinsicMeasurer measurer = new(40, 200);
        LayoutBox result = LayoutEngine.Calculate(new LayoutNode(new LayoutStyle { Width = P(150) }, [
            new LayoutNode(measurer: measurer),
            new LayoutNode(new LayoutStyle { Width = P(50), Shrink = 0 })
        ]));
        Equal(100, result.Children[0].Bounds.Width);
        Equal(40, result.Children[0].Bounds.Height);
        Equal(40, result.Bounds.Height);
        Assert.Contains(measurer.Requests, request => request.Width.Mode == MeasureMode.MinContent);
        Assert.Contains(measurer.Requests, request => request.Width == new MeasureAxis(MeasureMode.Exactly, 100));
    }

    [Fact]
    public void ColumnStretchesWidthBeforeMeasuringAutoHeight() {
        LayoutBox result = LayoutEngine.Calculate(new LayoutNode(new LayoutStyle {
            Width = P(100), Direction = FlexDirection.Column
        }, [Measured(min: 40)]));
        Equal(100, result.Children[0].Bounds.Width);
        Equal(40, result.Children[0].Bounds.Height);
        Equal(40, result.Bounds.Height);
    }

    [Fact]
    public void LeafMaxWidthRemeasuresWrappingHeight() {
        LayoutBox result = LayoutEngine.Calculate(Measured(new LayoutStyle { MaxWidth = P(100) }, min: 40));
        Equal(100, result.Bounds.Width);
        Equal(40, result.Bounds.Height);
    }

    [Fact]
    public void IndefinitePercentBasisUsesContentNotPreferredWidth() {
        LayoutBox result = LayoutEngine.Calculate(new LayoutNode(children: [
            Measured(new LayoutStyle { Width = P(10), Basis = Length.Percent(50) }, min: 0, max: 100)
        ]));
        Equal(100, result.Bounds.Width);
        Equal(100, result.Children[0].Bounds.Width);
    }

    [Fact]
    public void IndefinitePercentHeightBehavesLikeAuto() {
        LayoutBox result = LayoutEngine.Calculate(new LayoutNode(new LayoutStyle { Width = P(200) }, [
            Measured(new LayoutStyle { Width = P(100), Height = Length.Percent(50) }, min: 40)
        ]));
        Equal(40, result.Children[0].Bounds.Height);
    }

    [Fact]
    public void AvailableRootWidthFillsButHeightFitsContent() {
        LayoutBox result = LayoutEngine.Calculate(new LayoutNode(children: [
            new LayoutNode(new LayoutStyle { Width = Length.Percent(50), Height = P(20) })
        ]), new LayoutConstraints(300, 500));
        Equal(300, result.Bounds.Width);
        Equal(20, result.Bounds.Height);
        Equal(150, result.Children[0].Bounds.Width);
    }

    [Fact]
    public void RootPercentSizesUseAvailableDimensions() {
        LayoutBox result = LayoutEngine.Calculate(new LayoutNode(new LayoutStyle {
            Width = Length.Percent(50), Height = Length.Percent(25)
        }), new LayoutConstraints(300, 400));
        Equal(150, result.Bounds.Width);
        Equal(100, result.Bounds.Height);
    }

    [Theory]
    [InlineData(BoxSizing.ContentBox, 120, 70)]
    [InlineData(BoxSizing.BorderBox, 100, 50)]
    public void AspectRatioUsesSelectedSizingBox(BoxSizing sizing, double width, double height) {
        LayoutBox result = LayoutEngine.Calculate(new LayoutNode(new LayoutStyle {
            Width = P(100), AspectRatio = 2, Padding = EdgeLengths.All(P(10)), BoxSizing = sizing
        }));
        Equal(width, result.Bounds.Width);
        Equal(height, result.Bounds.Height);
    }

    [Fact]
    public void AspectRatioTransfersFromHeightToWidth() {
        LayoutBox result = LayoutEngine.Calculate(new LayoutNode(new LayoutStyle { Height = P(30), AspectRatio = 2 }));
        Equal(60, result.Bounds.Width);
    }

    [Fact]
    public void ExplicitBothDimensionsOverrideAspectRatio() {
        LayoutBox result = LayoutEngine.Calculate(new LayoutNode(new LayoutStyle {
            Width = P(100), Height = P(100), AspectRatio = 2
        }));
        Equal(100, result.Bounds.Height);
    }

    [Fact]
    public void AutomaticMinimumIncludesTransferredAspectSuggestion() {
        LayoutBox result = LayoutEngine.Calculate(new LayoutNode(new LayoutStyle { Width = P(100), Height = P(30) }, [
            Measured(new LayoutStyle { Height = P(30), AspectRatio = 4 }, min: 20),
            new LayoutNode(new LayoutStyle { Width = P(20) })
        ]));
        Equal(120, result.Children[0].Bounds.Width);
    }

    [Fact]
    public void BorderBoxNeverBecomesSmallerThanPaddingAndBorder() {
        LayoutBox result = LayoutEngine.Calculate(new LayoutNode(new LayoutStyle {
            Width = P(5), Height = P(5), BoxSizing = BoxSizing.BorderBox,
            Padding = EdgeLengths.All(P(10)), Border = Edges.All(2)
        }));
        Equal(24, result.Bounds.Width);
        Equal(24, result.Bounds.Height);
        Equal(0, result.ContentBounds.Width);
        Equal(12, result.ContentBounds.X);
    }

    [Fact]
    public void MinConstraintWinsOverMaxAndPreferredSize() {
        LayoutBox result = LayoutEngine.Calculate(new LayoutNode(new LayoutStyle {
            Width = P(10), MinWidth = P(80), MaxWidth = P(20)
        }));
        Equal(80, result.Bounds.Width);
    }

    [Fact]
    public void AutoContainerMaxWidthCausesWrapping() {
        LayoutBox result = LayoutEngine.Calculate(new LayoutNode(new LayoutStyle {
            MaxWidth = P(100), Wrap = FlexWrap.Wrap, RowGap = P(5)
        }, [new LayoutNode(new LayoutStyle { Width = P(60), Height = P(20) }),
            new LayoutNode(new LayoutStyle { Width = P(60), Height = P(20) })]));
        // Fit-content, as CSS: max-content (120) within the max width; L5 used the longest line (60).
        Equal(100, result.Bounds.Width);
        Equal(45, result.Bounds.Height);
    }

    [Fact]
    public void NestedContentMinimumPropagatesThroughContainers() {
        LayoutNode nested = new(children: [Measured(min: 120, max: 200)]);
        LayoutBox result = LayoutEngine.Calculate(new LayoutNode(new LayoutStyle { Width = P(100) }, [nested]));
        Equal(120, result.Children[0].Bounds.Width);
    }

    [Fact]
    public void TextAdapterForwardsTextStyleAndConstraint() {
        RecordingTextMeasurer host = new();
        TextStyle style = new("Shared font", 18);
        LayoutBox result = LayoutEngine.Calculate(new LayoutNode(new LayoutStyle { Width = P(100) },
            measurer: new TextContent("hello", style, host)));
        Equal(100, result.Bounds.Width);
        Assert.Equal("hello", host.Text);
        Assert.Same(style, host.Style);
        Assert.Equal(MeasureMode.Exactly, host.Request.Width.Mode);
    }

    internal sealed class IntrinsicMeasurer(double minimum, double maximum) : IContentMeasurer
    {
        internal ConcurrentBag<MeasureRequest> Requests { get; } = [];
        public LayoutSize Measure(MeasureRequest request) {
            Requests.Add(request);
            double width = request.Width.Mode switch {
                MeasureMode.MinContent => minimum,
                MeasureMode.Exactly => request.Width.Size,
                MeasureMode.AtMost => Math.Min(maximum, request.Width.Size),
                _ => maximum
            };
            double height = width > 0 ? Math.Ceiling(maximum / width) * 20 : 20;
            return new LayoutSize(width, height);
        }
    }

    private sealed class RecordingTextMeasurer : ITextMeasurer
    {
        internal string? Text { get; private set; }
        internal TextStyle? Style { get; private set; }
        internal MeasureRequest Request { get; private set; }
        public LayoutSize Measure(string text, TextStyle style, MeasureRequest request) {
            Text = text;
            Style = style;
            Request = request;
            return new LayoutSize(50, 20);
        }
    }
}
