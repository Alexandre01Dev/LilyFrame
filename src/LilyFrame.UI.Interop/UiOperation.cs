using System.Runtime.InteropServices;

namespace LilyFrame.UI.Interop;

/// <summary>Mutation kinds of the retained-document ABI.</summary>
public enum UiOperationKind : uint
{
    /// <summary>Create a node with a complete style.</summary>
    Insert = 1,
    /// <summary>Replace selected style fields.</summary>
    Patch = 2,
    /// <summary>Reparent or reorder a node and its subtree.</summary>
    Move = 3,
    /// <summary>Remove a node and all its descendants.</summary>
    RemoveSubtree = 4,
}

/// <summary>Members of a <see cref="UiStyle"/> named by an operation's mask (<c>LF_UI_FIELD_*</c>).</summary>
[Flags]
public enum UiStyleFields : uint
{
    /// <summary>No field.</summary>
    None = 0,
    /// <summary><see cref="UiStyle.Display"/>.</summary>
    Display = 1u << 0,
    /// <summary><see cref="UiStyle.Direction"/>.</summary>
    Direction = 1u << 1,
    /// <summary><see cref="UiStyle.Wrap"/>.</summary>
    Wrap = 1u << 2,
    /// <summary><see cref="UiStyle.JustifyContent"/>.</summary>
    JustifyContent = 1u << 3,
    /// <summary><see cref="UiStyle.AlignItems"/>.</summary>
    AlignItems = 1u << 4,
    /// <summary><see cref="UiStyle.AlignSelf"/>.</summary>
    AlignSelf = 1u << 5,
    /// <summary><see cref="UiStyle.AlignContent"/>.</summary>
    AlignContent = 1u << 6,
    /// <summary><see cref="UiStyle.Position"/>.</summary>
    Position = 1u << 7,
    /// <summary><see cref="UiStyle.Overflow"/>.</summary>
    Overflow = 1u << 8,
    /// <summary><see cref="UiStyle.BoxSizing"/>.</summary>
    BoxSizing = 1u << 9,
    /// <summary><see cref="UiStyle.Order"/>.</summary>
    Order = 1u << 10,
    /// <summary><see cref="UiStyle.Rgba"/>, the only field that never runs layout.</summary>
    Rgba = 1u << 11,
    /// <summary><see cref="UiStyle.Grow"/>.</summary>
    Grow = 1u << 12,
    /// <summary><see cref="UiStyle.Shrink"/>.</summary>
    Shrink = 1u << 13,
    /// <summary><see cref="UiStyle.AspectRatio"/>.</summary>
    AspectRatio = 1u << 14,
    /// <summary><see cref="UiStyle.Basis"/>.</summary>
    Basis = 1u << 15,
    /// <summary><see cref="UiStyle.Width"/>.</summary>
    Width = 1u << 16,
    /// <summary><see cref="UiStyle.Height"/>.</summary>
    Height = 1u << 17,
    /// <summary><see cref="UiStyle.MinWidth"/>.</summary>
    MinWidth = 1u << 18,
    /// <summary><see cref="UiStyle.MinHeight"/>.</summary>
    MinHeight = 1u << 19,
    /// <summary><see cref="UiStyle.MaxWidth"/>.</summary>
    MaxWidth = 1u << 20,
    /// <summary><see cref="UiStyle.MaxHeight"/>.</summary>
    MaxHeight = 1u << 21,
    /// <summary><see cref="UiStyle.RowGap"/>.</summary>
    RowGap = 1u << 22,
    /// <summary><see cref="UiStyle.ColumnGap"/>.</summary>
    ColumnGap = 1u << 23,
    /// <summary><see cref="UiStyle.Padding"/>, all four edges.</summary>
    Padding = 1u << 24,
    /// <summary><see cref="UiStyle.Margin"/>, all four edges.</summary>
    Margin = 1u << 25,
    /// <summary><see cref="UiStyle.Inset"/>, all four edges.</summary>
    Inset = 1u << 26,
    /// <summary><see cref="UiStyle.Border"/>, all four edges.</summary>
    Border = 1u << 27,
    /// <summary>
    /// The content: <see cref="UiStyle.ContentKind"/>, <see cref="UiStyle.Content"/> and a text leaf's font, string and
    /// text style, together.
    /// </summary>
    Content = 1u << 28,
    /// <summary><see cref="UiStyle.BorderRgba"/>.</summary>
    BorderRgba = 1u << 29,
    /// <summary><see cref="UiStyle.Radii"/>.</summary>
    Radii = 1u << 30,
    /// <summary><see cref="UiStyle.TextRgba"/>.</summary>
    TextRgba = 1u << 31,
    /// <summary>Every field; required by inserts.</summary>
    All = uint.MaxValue,
}

/// <summary>Semantic fields an operation sets (<c>LF_UI_SEMANTIC_*</c>), beside the style fields.</summary>
[Flags]
public enum UiSemanticFields : uint
{
    /// <summary>No semantic field.</summary>
    None = 0,
    /// <summary><see cref="UiStyle.Focus"/> and <see cref="UiStyle.TabIndex"/>.</summary>
    Focus = 1,
    /// <summary><see cref="UiStyle.Role"/> and <see cref="UiStyle.Access"/>.</summary>
    Role = 2,
    /// <summary><see cref="UiStyle.LabelOffset"/> and <see cref="UiStyle.LabelLength"/>: the accessible name.</summary>
    Label = 4,
    /// <summary><see cref="UiStyle.Cursor"/>, <see cref="UiStyle.CursorImage"/>, <see cref="UiStyle.UserSelect"/> and
    /// <see cref="UiStyle.Pointer"/> (document ABI 17).</summary>
    Pointer = 8,
    /// <summary>Every semantic field; required by inserts.</summary>
    All = 15,
}

/// <summary>
/// One mutation of a batch (<c>lf_ui_op</c>, 1184 bytes since document ABI 52). Build values with the factory methods,
/// which zero every member the kind does not use; Rust validates every raw field and rejects anything malformed.
/// Style values are validated against the batch's final tree.
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public readonly struct UiOperation
{
    /// <summary>Mutation kind.</summary>
    public readonly UiOperationKind Kind;
    /// <summary>Style fields carried by this operation.</summary>
    public readonly UiStyleFields Fields;
    /// <summary>Patched, moved or removed node.</summary>
    public readonly UiNodeRef Target;
    /// <summary>Parent of an inserted or moved node.</summary>
    public readonly UiNodeRef Parent;
    /// <summary>Direct child of <see cref="Parent"/> to insert before; absent appends.</summary>
    public readonly UiNodeRef Before;
    /// <summary>The style members named by <see cref="Fields"/>; every other member is zero.</summary>
    public readonly UiStyle Style;
    /// <summary>Semantic fields carried by this operation.</summary>
    public readonly UiSemanticFields Semantics;
    /// <summary>The fields beside the style it sets (document ABI 42).</summary>
    public readonly UiExtras Extras;
    /// <summary>A MathML box's layout, with <see cref="UiExtras.Math"/> (document ABI 42); zero otherwise.</summary>
    public readonly UiMath Math;
    /// <summary>A box's columns, with <see cref="UiExtras.Multicol"/> (document ABI 44); zero otherwise.</summary>
    public readonly UiMulticol Multicol;
    /// <summary>Where a float's shape starts in the batch's text, with <see cref="UiExtras.Shape"/> (document ABI 52); zero otherwise.</summary>
    public readonly uint ShapeOffset;
    /// <summary>The shape's length in bytes.</summary>
    public readonly uint ShapeLength;
    /// <summary>Where what the node is to depth starts in the batch's text, with <see cref="UiExtras.Depth"/> (document ABI 52); zero otherwise.</summary>
    public readonly uint DepthOffset;
    /// <summary>Its length in bytes.</summary>
    public readonly uint DepthLength;

    private UiOperation(UiOperationKind kind, UiStyleFields fields, UiNodeRef target, UiNodeRef parent,
        UiNodeRef before, in UiStyle style, UiSemanticFields semantics = UiSemanticFields.None,
        UiExtras extras = UiExtras.None, in UiMath math = default, in UiMulticol multicol = default)
    {
        Kind = kind;
        Fields = fields;
        Target = target;
        Parent = parent;
        Before = before;
        Style = style;
        Semantics = semantics;
        Extras = extras;
        Math = (extras & UiExtras.Math) != 0 ? math : default;
        Multicol = (extras & UiExtras.Multicol) != 0 ? multicol : default;
        ShapeOffset = 0;
        ShapeLength = 0;
        DepthOffset = 0;
        DepthLength = 0;
    }

    /// <summary>
    /// Inserts a node with the complete <paramref name="style"/> under <paramref name="parent"/> (none for the
    /// root of an empty document). Start the style from <see cref="UiStyle.Initial"/>.
    /// </summary>
    public static UiOperation Insert(UiNodeRef parent, in UiStyle style, UiNodeRef before = default) =>
        new(UiOperationKind.Insert, UiStyleFields.All, default, parent, before, style, UiSemanticFields.All);

    /// <summary>
    /// Inserts a MathML box (a <see cref="UiDisplay.Math"/> one, or an <c>mtable</c>'s inline table) with its layout
    /// (document ABI 42); a <see cref="UiMathKind.None"/> layout inserts it as <see cref="Insert"/> does.
    /// </summary>
    public static UiOperation Insert(UiNodeRef parent, in UiStyle style, in UiMath math, UiNodeRef before = default) =>
        new(UiOperationKind.Insert, UiStyleFields.All, default, parent, before, style, UiSemanticFields.All,
            math.Kind == UiMathKind.None ? UiExtras.None : UiExtras.Math, math);

    /// <summary>
    /// Inserts a box with its columns or its place among its parent's (document ABI 44): a multi-column container when
    /// <paramref name="multicol"/> has a count or a width.
    /// </summary>
    public static UiOperation Insert(UiNodeRef parent, in UiStyle style, in UiMulticol multicol, UiNodeRef before = default) =>
        new(UiOperationKind.Insert, UiStyleFields.All, default, parent, before, style, UiSemanticFields.All,
            multicol == default ? UiExtras.None : UiExtras.Multicol, default, multicol);

    /// <summary>
    /// Replaces <paramref name="target"/>'s columns (none with the default), with the style members named by
    /// <paramref name="fields"/> (document ABI 44).
    /// </summary>
    public static UiOperation PatchMulticol(UiNodeRef target, in UiMulticol multicol,
        UiStyleFields fields = UiStyleFields.None, in UiStyle style = default) =>
        new(UiOperationKind.Patch, fields, target, default, default, style.Masked(fields, UiSemanticFields.None),
            UiSemanticFields.None, UiExtras.Multicol, default, multicol);

    /// <summary>
    /// Replaces <paramref name="target"/>'s MathML layout (none with <see cref="UiMathKind.None"/>), with the style
    /// members named by <paramref name="fields"/> (document ABI 42).
    /// </summary>
    public static UiOperation PatchMath(UiNodeRef target, in UiMath math, UiStyleFields fields = UiStyleFields.None,
        in UiStyle style = default) =>
        new(UiOperationKind.Patch, fields, target, default, default, style.Masked(fields, UiSemanticFields.None),
            UiSemanticFields.None, UiExtras.Math, math.Kind == UiMathKind.None ? default : math);

    /// <summary>
    /// Replaces the members of <paramref name="target"/>'s style named by <paramref name="fields"/> with those of
    /// <paramref name="style"/>; the other members of <paramref name="style"/> are ignored and sent as zero. With
    /// no field it is a no-op.
    /// </summary>
    public static UiOperation Patch(UiNodeRef target, UiStyleFields fields, in UiStyle style) =>
        Patch(target, fields, UiSemanticFields.None, style);

    /// <summary>
    /// Replaces the members named by <paramref name="fields"/> and <paramref name="semantics"/>; the others are sent
    /// as zero and ignored.
    /// </summary>
    public static UiOperation Patch(UiNodeRef target, UiStyleFields fields, UiSemanticFields semantics,
        in UiStyle style) =>
        new(UiOperationKind.Patch, fields, target, default, default, style.Masked(fields, semantics), semantics);

    /// <summary>Moves <paramref name="target"/> and its subtree under <paramref name="parent"/>.</summary>
    public static UiOperation Move(UiNodeRef target, UiNodeRef parent, UiNodeRef before = default) =>
        new(UiOperationKind.Move, UiStyleFields.None, target, parent, before, default);

    /// <summary>Removes <paramref name="target"/> and all its descendants.</summary>
    public static UiOperation RemoveSubtree(UiNodeRef target) =>
        new(UiOperationKind.RemoveSubtree, UiStyleFields.None, target, default, default, default);
}
