using System.Runtime.InteropServices;

namespace LillyFrame.UI.Interop;

/// <summary>
/// Identity of a retained node (<c>lf_ui_node_id</c>), stable while the node lives. Identities from one loaded
/// module process never collide; they do not survive unloading the module. <see cref="None"/> is all zero.
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public readonly struct UiNodeId : IEquatable<UiNodeId>
{
    /// <summary>Process-unique document epoch; never zero for a real node.</summary>
    public readonly ulong Document;
    /// <summary>Arena slot, meaningful only together with <see cref="Generation"/>.</summary>
    public readonly uint Slot;
    /// <summary>Slot generation; never zero for a real node.</summary>
    public readonly uint Generation;

    /// <summary>Constructs an identity value; validity is checked by Rust when it is used.</summary>
    public UiNodeId(ulong document, uint slot, uint generation)
    {
        Document = document;
        Slot = slot;
        Generation = generation;
    }

    /// <summary>The all-zero "no node" value.</summary>
    public static UiNodeId None => default;

    /// <summary>True for the all-zero "no node" value.</summary>
    public bool IsNone => Document == 0 && Slot == 0 && Generation == 0;

    /// <inheritdoc />
    public bool Equals(UiNodeId other) =>
        Document == other.Document && Slot == other.Slot && Generation == other.Generation;

    /// <inheritdoc />
    public override bool Equals(object? obj) => obj is UiNodeId other && Equals(other);

    /// <inheritdoc />
    public override int GetHashCode() => HashCode.Combine(Document, Slot, Generation);

    /// <summary>Value equality.</summary>
    public static bool operator ==(UiNodeId left, UiNodeId right) => left.Equals(right);

    /// <summary>Value inequality.</summary>
    public static bool operator !=(UiNodeId left, UiNodeId right) => !left.Equals(right);

    /// <inheritdoc />
    public override string ToString() => IsNone ? "none" : $"{Document}:{Slot}:{Generation}";
}

/// <summary>How a <see cref="UiNodeRef"/> names its node.</summary>
public enum UiNodeRefKind : uint
{
    /// <summary>No node (root insert, append, or an unused reference).</summary>
    None = 0,
    /// <summary>A committed node, by identity.</summary>
    Existing = 1,
    /// <summary>The node created by an earlier insert operation of the same batch.</summary>
    Inserted = 2,
}

/// <summary>A node reference inside an operation (<c>lf_ui_node_ref</c>).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly struct UiNodeRef
{
    /// <summary>How the node is named.</summary>
    public readonly UiNodeRefKind Kind;
    /// <summary>For <see cref="UiNodeRefKind.Inserted"/>: index of an earlier insert operation in the batch.</summary>
    public readonly uint Operation;
    /// <summary>For <see cref="UiNodeRefKind.Existing"/>: the committed node.</summary>
    public readonly UiNodeId Id;

    private UiNodeRef(UiNodeRefKind kind, uint operation, UiNodeId id)
    {
        Kind = kind;
        Operation = operation;
        Id = id;
    }

    /// <summary>The absent reference.</summary>
    public static UiNodeRef None => default;

    /// <summary>References a committed node.</summary>
    /// <exception cref="ArgumentException"><paramref name="id"/> is <see cref="UiNodeId.None"/>.</exception>
    public static UiNodeRef Existing(UiNodeId id)
    {
        if (id.IsNone)
        {
            throw new ArgumentException("An existing reference needs a real node identity.", nameof(id));
        }
        return new UiNodeRef(UiNodeRefKind.Existing, 0, id);
    }

    /// <summary>References the node inserted by earlier operation <paramref name="operationIndex"/>.</summary>
    public static UiNodeRef Inserted(int operationIndex)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(operationIndex);
        return new UiNodeRef(UiNodeRefKind.Inserted, (uint)operationIndex, default);
    }
}
