namespace LillyFrame.Layout;

internal static class LayoutValidation
{
    internal static void Validate(LayoutNode node, int depth = 0) {
        if (depth > 128) {
            throw new ArgumentException("Layout trees are limited to 128 levels.", nameof(node));
        }
        LayoutStyle style = node.Style;
        Nonnegative(style.Grow);
        Nonnegative(style.Shrink);
        Nonnegative(style.Border.Left);
        Nonnegative(style.Border.Top);
        Nonnegative(style.Border.Right);
        Nonnegative(style.Border.Bottom);
        if (style.AspectRatio.HasValue && (!double.IsFinite(style.AspectRatio.Value) || style.AspectRatio <= 0)) {
            throw new ArgumentException("AspectRatio must be finite and positive.", nameof(node));
        }
        Length[] nonnegative = [style.Width, style.Height, style.MinWidth, style.MinHeight,
            style.MaxWidth, style.MaxHeight, style.Basis, style.RowGap, style.ColumnGap,
            style.Padding.Left, style.Padding.Top, style.Padding.Right, style.Padding.Bottom];
        foreach (Length length in nonnegative) {
            Nonnegative(length.Value);
        }
        if (!Enum.IsDefined(style.Display) || !Enum.IsDefined(style.Direction) || !Enum.IsDefined(style.Wrap)
            || !Enum.IsDefined(style.JustifyContent) || !Enum.IsDefined(style.AlignItems)
            || !Enum.IsDefined(style.AlignSelf) || !Enum.IsDefined(style.AlignContent)
            || !Enum.IsDefined(style.BoxSizing) || !Enum.IsDefined(style.Position) || !Enum.IsDefined(style.Overflow)) {
            throw new ArgumentException("Style contains an undefined enumeration value.", nameof(node));
        }
        if (style.AlignItems == Align.Auto) {
            throw new ArgumentException("AlignItems cannot be Auto; use AlignSelf for inheritance.", nameof(node));
        }
        foreach (LayoutNode child in node.Children) {
            Validate(child, depth + 1);
        }
    }

    private static void Nonnegative(double value) {
        if (!double.IsFinite(value) || value < 0) {
            throw new ArgumentException("Dimensions, borders, padding and flex factors must be finite and nonnegative.");
        }
    }
}
