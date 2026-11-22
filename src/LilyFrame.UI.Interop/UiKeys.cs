using System.Runtime.InteropServices;
using System.Text;

namespace LilyFrame.UI.Interop;

/// <summary>Key and focus input kinds (<c>LF_UI_KEY_*</c>).</summary>
public enum UiKeyAction : uint
{
    /// <summary>A key was pressed (or repeats).</summary>
    Down = 1,
    /// <summary>A key was released.</summary>
    Up = 2,
    /// <summary>Text was entered.</summary>
    Text = 3,
    /// <summary>Move focus forward in the sequential order: send it for a Tab the host's handlers left alone.</summary>
    FocusNext = 4,
    /// <summary>Move focus backward: an unhandled Shift+Tab.</summary>
    FocusPrevious = 5,
    /// <summary>Focus a node that takes focus.</summary>
    FocusNode = 6,
    /// <summary>Focus nothing.</summary>
    Blur = 7,
}

/// <summary>Key input flags (<c>LF_UI_KEY_INPUT_*</c>).</summary>
[Flags]
public enum UiKeyInputFlags : uint
{
    /// <summary>No flag.</summary>
    None = 0,
    /// <summary><see cref="UiKeyAction.Down"/>: the key repeats.</summary>
    Repeat = 1,
    /// <summary><see cref="UiKeyAction.FocusNode"/>: show the focus as the keyboard does.</summary>
    FocusVisible = 2,
}

/// <summary>One key or focus input (<c>lf_ui_key_input</c>, 40 bytes). Build values with the factory methods.</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly struct UiKeyInput
{
    /// <summary>Input kind.</summary>
    public readonly UiKeyAction Action;
    /// <summary>The host's key code (down and up); passed through.</summary>
    public readonly uint Key;
    /// <summary>The host's modifier bits (down, up, text); passed through.</summary>
    public readonly uint Modifiers;
    /// <summary>Flags.</summary>
    public readonly UiKeyInputFlags Flags;
    /// <summary>Text: a Unicode scalar value.</summary>
    public readonly uint Codepoint;
    private readonly uint _reserved;
    /// <summary>Focus node: the node.</summary>
    public readonly UiNodeId Node;

    private UiKeyInput(UiKeyAction action, uint key = 0, uint modifiers = 0, UiKeyInputFlags flags = 0,
        uint codepoint = 0, UiNodeId node = default)
    {
        Action = action;
        Key = key;
        Modifiers = modifiers;
        Flags = flags;
        Codepoint = codepoint;
        _reserved = 0;
        Node = node;
    }

    /// <summary>A key was pressed (<paramref name="repeat"/>: it repeats).</summary>
    public static UiKeyInput Down(uint key, uint modifiers = 0, bool repeat = false) =>
        new(UiKeyAction.Down, key, modifiers, repeat ? UiKeyInputFlags.Repeat : 0);

    /// <summary>A key was released.</summary>
    public static UiKeyInput Up(uint key, uint modifiers = 0) => new(UiKeyAction.Up, key, modifiers);

    /// <summary>Text was entered.</summary>
    public static UiKeyInput Text(Rune text, uint modifiers = 0) =>
        new(UiKeyAction.Text, 0, modifiers, 0, (uint)text.Value);

    /// <summary>Move focus forward in the sequential order.</summary>
    public static UiKeyInput FocusNext() => new(UiKeyAction.FocusNext);

    /// <summary>Move focus backward in the sequential order.</summary>
    public static UiKeyInput FocusPrevious() => new(UiKeyAction.FocusPrevious);

    /// <summary>Focus <paramref name="node"/>, which must take focus.</summary>
    public static UiKeyInput Focus(UiNodeId node, bool visible = false) =>
        new(UiKeyAction.FocusNode, flags: visible ? UiKeyInputFlags.FocusVisible : 0, node: node);

    /// <summary>Focus nothing.</summary>
    public static UiKeyInput Blur() => new(UiKeyAction.Blur);
}

/// <summary>Key and focus event kinds (<c>LF_UI_KEY_EVENT_*</c>).</summary>
public enum UiKeyEventKind : uint
{
    /// <summary>The target lost the focus.</summary>
    FocusOut = 1,
    /// <summary>The target took the focus.</summary>
    FocusIn = 2,
    /// <summary>A key went down at the focused node (or the root); bubbles.</summary>
    KeyDown = 3,
    /// <summary>A key went up; bubbles.</summary>
    KeyUp = 4,
    /// <summary>Text was entered; bubbles.</summary>
    Text = 5,
}

/// <summary>Key event flags (<c>LF_UI_KEY_EVENT_*</c>).</summary>
[Flags]
public enum UiKeyEventFlags : uint
{
    /// <summary>No flag.</summary>
    None = 0,
    /// <summary>A repeating key down.</summary>
    Repeat = 1,
    /// <summary>The focus is shown (moved by the keyboard).</summary>
    FocusVisible = 2,
    /// <summary>A focus out for a node that no longer exists.</summary>
    TargetRemoved = 4,
}

/// <summary>One key or focus event (<c>lf_ui_key_event</c>, 48 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly struct UiKeyEvent
{
    /// <summary>Event kind.</summary>
    public readonly UiKeyEventKind Kind;
    /// <summary>Index of the input that produced it.</summary>
    public readonly uint Input;
    /// <summary>Key down and up: the host's key code.</summary>
    public readonly uint Key;
    /// <summary>Key down, up and text: the host's modifier bits.</summary>
    public readonly uint Modifiers;
    /// <summary>Text: a Unicode scalar value.</summary>
    public readonly uint Codepoint;
    /// <summary>Flags.</summary>
    public readonly UiKeyEventFlags Flags;
    /// <summary>The node.</summary>
    public readonly UiNodeId Target;
    /// <summary>A key event's first entry in the batch's paths; 0 otherwise.</summary>
    public readonly uint PathStart;
    /// <summary>A key event's path length (the target, then each ancestor to the root); 0 otherwise.</summary>
    public readonly uint PathLength;

    /// <summary>This event's propagation path in the batch's <paramref name="paths"/>; empty for focus events.</summary>
    public ReadOnlySpan<UiNodeId> Path(ReadOnlySpan<UiNodeId> paths) =>
        paths.Slice((int)PathStart, (int)PathLength);
}
