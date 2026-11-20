using System.Runtime.InteropServices;

namespace LillyFrame.UI.Interop;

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

/// <summary>Style fields named by an operation's mask.</summary>
[Flags]
public enum UiStyleFields : uint
{
    /// <summary>No field.</summary>
    None = 0,
    /// <summary>Border-box width.</summary>
    Width = 1,
    /// <summary>Border-box height.</summary>
    Height = 2,
    /// <summary>Uniform padding.</summary>
    Padding = 4,
    /// <summary>Gap between direct children.</summary>
    Gap = 8,
    /// <summary>Child direction.</summary>
    Direction = 16,
    /// <summary>Packed straight RGBA.</summary>
    Rgba = 32,
    /// <summary>Every field; required by inserts.</summary>
    All = 63,
}

/// <summary>A complete fixed-box style, used to build insert operations.</summary>
public readonly record struct UiStyle(double Width, double Height, double Padding = 0, double Gap = 0,
    UiDirection Direction = UiDirection.Row, uint Rgba = 0);

/// <summary>
/// One mutation of a batch (<c>lf_ui_op</c>, 120 bytes). Build values with the factory methods; Rust validates
/// every raw field and rejects anything malformed. Style values are validated against the batch's final tree.
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public readonly struct UiOperation
{
    /// <summary>Mutation kind.</summary>
    public readonly UiOperationKind Kind;
    /// <summary>Style fields carried by this operation.</summary>
    public readonly UiStyleFields Fields;
    /// <summary>Child direction, when <see cref="UiStyleFields.Direction"/> is set.</summary>
    public readonly UiDirection Direction;
    /// <summary>Packed straight RGBA, when <see cref="UiStyleFields.Rgba"/> is set.</summary>
    public readonly uint Rgba;
    /// <summary>Patched, moved or removed node.</summary>
    public readonly UiNodeRef Target;
    /// <summary>Parent of an inserted or moved node.</summary>
    public readonly UiNodeRef Parent;
    /// <summary>Direct child of <see cref="Parent"/> to insert before; absent appends.</summary>
    public readonly UiNodeRef Before;
    /// <summary>Border-box width.</summary>
    public readonly double Width;
    /// <summary>Border-box height.</summary>
    public readonly double Height;
    /// <summary>Uniform padding.</summary>
    public readonly double Padding;
    /// <summary>Gap between direct children.</summary>
    public readonly double Gap;

    private UiOperation(UiOperationKind kind, UiStyleFields fields, UiNodeRef target, UiNodeRef parent,
        UiNodeRef before, double width, double height, double padding, double gap, UiDirection direction, uint rgba)
    {
        Kind = kind;
        Fields = fields;
        Direction = direction;
        Rgba = rgba;
        Target = target;
        Parent = parent;
        Before = before;
        Width = width;
        Height = height;
        Padding = padding;
        Gap = gap;
    }

    /// <summary>Inserts a node under <paramref name="parent"/> (none for the root of an empty document).</summary>
    public static UiOperation Insert(UiNodeRef parent, UiStyle style, UiNodeRef before = default) =>
        new(UiOperationKind.Insert, UiStyleFields.All, default, parent, before, style.Width, style.Height,
            style.Padding, style.Gap, style.Direction, style.Rgba);

    /// <summary>Replaces only the given fields; with no field it is a no-op.</summary>
    public static UiOperation Patch(UiNodeRef target, double? width = null, double? height = null,
        double? padding = null, double? gap = null, UiDirection? direction = null, uint? rgba = null)
    {
        UiStyleFields fields = UiStyleFields.None;
        fields |= width.HasValue ? UiStyleFields.Width : 0;
        fields |= height.HasValue ? UiStyleFields.Height : 0;
        fields |= padding.HasValue ? UiStyleFields.Padding : 0;
        fields |= gap.HasValue ? UiStyleFields.Gap : 0;
        fields |= direction.HasValue ? UiStyleFields.Direction : 0;
        fields |= rgba.HasValue ? UiStyleFields.Rgba : 0;
        // Absent values stay +0.0 / zero, as the ABI requires for unused fields.
        return new UiOperation(UiOperationKind.Patch, fields, target, default, default, width ?? 0, height ?? 0,
            padding ?? 0, gap ?? 0, direction ?? 0, rgba ?? 0);
    }

    /// <summary>Moves <paramref name="target"/> and its subtree under <paramref name="parent"/>.</summary>
    public static UiOperation Move(UiNodeRef target, UiNodeRef parent, UiNodeRef before = default) =>
        new(UiOperationKind.Move, UiStyleFields.None, target, parent, before, 0, 0, 0, 0, 0, 0);

    /// <summary>Removes <paramref name="target"/> and all its descendants.</summary>
    public static UiOperation RemoveSubtree(UiNodeRef target) =>
        new(UiOperationKind.RemoveSubtree, UiStyleFields.None, target, default, default, 0, 0, 0, 0, 0, 0);
}
