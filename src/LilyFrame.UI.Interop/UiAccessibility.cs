using System.Runtime.InteropServices;
using System.Text;

namespace LilyFrame.UI.Interop;

/// <summary>
/// One node of the accessibility tree (<c>lf_ui_access_node</c>, 56 bytes): what a host hands to the platform's
/// accessibility API.
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public readonly struct UiAccessNode
{
    /// <summary>No parent: the root's <see cref="Parent"/>.</summary>
    public const uint NO_PARENT = uint.MaxValue;

    /// <summary>The document node.</summary>
    public readonly UiNodeId Node;
    /// <summary>The parent's entry, or <see cref="NO_PARENT"/> for the root.</summary>
    public readonly uint Parent;
    /// <summary>Depth in the exported tree (the root is 0).</summary>
    public readonly uint Depth;
    /// <summary>The role; a text leaf without one is <see cref="UiRole.Text"/>.</summary>
    public readonly UiRole Role;
    /// <summary>The accessibility states, with <see cref="UiAccess.Focusable"/> and <see cref="UiAccess.Focused"/>.</summary>
    public readonly UiAccess States;
    /// <summary>The name's first byte in the names.</summary>
    public readonly uint NameStart;
    /// <summary>The name's length in bytes of UTF-8.</summary>
    public readonly uint NameLength;
    /// <summary>The border box, in scene coordinates.</summary>
    public readonly UiPaintRect Bounds;
}

/// <summary>What an accessibility tree holds (<c>lf_ui_access_info</c>, 24 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly struct UiAccessInfo
{
    /// <summary>No focused entry.</summary>
    public const uint NONE = uint.MaxValue;

    /// <summary>The document revision it was read at.</summary>
    public readonly ulong DocumentRevision;
    /// <summary>Entries written, or required on <see cref="UiDocumentStatus.BufferTooSmall"/>.</summary>
    public readonly uint NodeCount;
    /// <summary>Name bytes written, or required.</summary>
    public readonly uint NameBytes;
    /// <summary>The focused node's entry, or <see cref="NONE"/>.</summary>
    public readonly uint Focused;
    private readonly uint _reserved;
}

/// <summary>
/// A document's accessibility tree in buffers kept across reads, grown when the tree outgrows them.
/// <see cref="Refresh"/> reads it again only when the document revision or the focus changed; a steady-state read
/// allocates nothing (<see cref="NameOf"/> makes a string).
/// </summary>
public sealed class UiAccessibilityTree
{
    private static readonly UTF8Encoding STRICT_UTF8 = new(encoderShouldEmitUTF8Identifier: false,
        throwOnInvalidBytes: true);
    private UiAccessNode[] _nodes;
    private byte[] _names;
    private UiAccessInfo _info;
    private UiNodeId _focus;
    private bool _read;

    /// <summary>Empty buffers of the given capacities.</summary>
    public UiAccessibilityTree(int nodeCapacity = 128, int nameCapacity = 4096)
    {
        _nodes = new UiAccessNode[Math.Max(1, nodeCapacity)];
        _names = new byte[Math.Max(1, nameCapacity)];
    }

    /// <summary>The entries of the last read, in tree order; each names its parent's entry.</summary>
    public ReadOnlySpan<UiAccessNode> Nodes => _nodes.AsSpan(0, (int)_info.NodeCount);

    /// <summary>What the last read held.</summary>
    public UiAccessInfo Info => _info;

    /// <summary>An entry's name as UTF-8.</summary>
    public ReadOnlySpan<byte> NameBytes(in UiAccessNode node) =>
        _names.AsSpan((int)node.NameStart, (int)node.NameLength);

    /// <summary>An entry's name.</summary>
    public string NameOf(in UiAccessNode node) => STRICT_UTF8.GetString(NameBytes(node));

    /// <summary>
    /// Reads the tree if the document or its focus changed since the last read (or on the first call); returns
    /// whether it did.
    /// </summary>
    /// <exception cref="InvalidOperationException">The library refused the read.</exception>
    public bool Refresh(RustUiDocument document)
    {
        ArgumentNullException.ThrowIfNull(document);
        UiDocumentStatus status = document.ReadScene([], out UiSceneInfo probe);
        if (status is not (UiDocumentStatus.Ok or UiDocumentStatus.BufferTooSmall))
        {
            throw new InvalidOperationException($"Reading the accessibility tree failed: {status}.");
        }
        UiNodeId focus = document.Focused(out _);
        if (_read && probe.DocumentRevision == _info.DocumentRevision && focus == _focus)
        {
            return false;
        }
        Read(document);
        return true;
    }

    /// <summary>Reads the tree now, growing the buffers as needed.</summary>
    /// <exception cref="InvalidOperationException">The library refused the read.</exception>
    public void Read(RustUiDocument document)
    {
        ArgumentNullException.ThrowIfNull(document);
        while (true)
        {
            UiDocumentStatus status = document.ReadAccessibility(_nodes, _names, out UiAccessInfo info);
            if (status == UiDocumentStatus.Ok)
            {
                _info = info;
                _focus = document.Focused(out _);
                _read = true;
                return;
            }
            if (status != UiDocumentStatus.BufferTooSmall)
            {
                throw new InvalidOperationException($"Reading the accessibility tree failed: {status}.");
            }
            if (info.NodeCount > _nodes.Length)
            {
                _nodes = new UiAccessNode[Math.Max(info.NodeCount, (uint)_nodes.Length * 2)];
            }
            if (info.NameBytes > _names.Length)
            {
                _names = new byte[Math.Max(info.NameBytes, (uint)_names.Length * 2)];
            }
        }
    }
}
