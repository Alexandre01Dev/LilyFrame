using System.Runtime.InteropServices;

namespace LillyFrame.UI.Interop;

/// <summary>What happened to a pointer.</summary>
public enum UiPointerAction : uint
{
    /// <summary>The pointer is now at (x, y).</summary>
    Move = 1,
    /// <summary>A button was pressed at (x, y).</summary>
    Down = 2,
    /// <summary>A button was released at (x, y).</summary>
    Up = 3,
    /// <summary>The pointer left the surface or was cancelled; its hover chain is left, buttons released.</summary>
    Leave = 4,
}

/// <summary>One host pointer input in scene coordinates (<c>lf_ui_pointer_input</c>, 32 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly struct UiPointerInput
{
    /// <summary>Action.</summary>
    public readonly UiPointerAction Action;
    /// <summary>Host pointer identifier.</summary>
    public readonly uint Pointer;
    /// <summary>For <see cref="UiPointerAction.Down"/> and <see cref="UiPointerAction.Up"/>: 0 to 31.</summary>
    public readonly uint Button;
    /// <summary>Reserved; zero.</summary>
    public readonly uint Reserved;
    /// <summary>Scene x.</summary>
    public readonly double X;
    /// <summary>Scene y.</summary>
    public readonly double Y;

    private UiPointerInput(UiPointerAction action, uint pointer, uint button, double x, double y)
    {
        Action = action;
        Pointer = pointer;
        Button = button;
        Reserved = 0;
        X = x;
        Y = y;
    }

    /// <summary>The pointer moved to (x, y).</summary>
    public static UiPointerInput Move(uint pointer, double x, double y) =>
        new(UiPointerAction.Move, pointer, 0, x, y);

    /// <summary><paramref name="button"/> was pressed at (x, y).</summary>
    public static UiPointerInput Down(uint pointer, uint button, double x, double y) =>
        new(UiPointerAction.Down, pointer, button, x, y);

    /// <summary><paramref name="button"/> was released at (x, y).</summary>
    public static UiPointerInput Up(uint pointer, uint button, double x, double y) =>
        new(UiPointerAction.Up, pointer, button, x, y);

    /// <summary>The pointer left the surface or was cancelled.</summary>
    public static UiPointerInput Leave(uint pointer) => new(UiPointerAction.Leave, pointer, 0, 0, 0);
}

/// <summary>Event kinds delivered to nodes.</summary>
public enum UiPointerEventKind : uint
{
    /// <summary>The pointer started hovering the target (outermost first).</summary>
    Enter = 1,
    /// <summary>The pointer stopped hovering the target (deepest first).</summary>
    Leave = 2,
    /// <summary>A button was pressed over the target.</summary>
    Down = 3,
    /// <summary>A button was released over the target.</summary>
    Up = 4,
    /// <summary>The pointer moved over the target.</summary>
    Move = 5,
}

/// <summary>Pointer event flags.</summary>
[Flags]
public enum UiPointerEventFlags : uint
{
    /// <summary>No flag.</summary>
    None = 0,
    /// <summary>The target was removed while hovered; local coordinates are zero.</summary>
    TargetRemoved = 1,
}

/// <summary>One event targeted at one node (<c>lf_ui_pointer_event</c>, 72 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly struct UiPointerEvent
{
    /// <summary>Event kind.</summary>
    public readonly UiPointerEventKind Kind;
    /// <summary>Host pointer identifier.</summary>
    public readonly uint Pointer;
    /// <summary>For down and up events, the button; otherwise 0.</summary>
    public readonly uint Button;
    /// <summary>Index of the input that produced the event.</summary>
    public readonly uint Input;
    /// <summary>Target node.</summary>
    public readonly UiNodeId Target;
    /// <summary>Scene x of the input (zero for a leave input).</summary>
    public readonly double X;
    /// <summary>Scene y of the input (zero for a leave input).</summary>
    public readonly double Y;
    /// <summary>X relative to the target's box origin.</summary>
    public readonly double LocalX;
    /// <summary>Y relative to the target's box origin.</summary>
    public readonly double LocalY;
    /// <summary>Flags.</summary>
    public readonly UiPointerEventFlags Flags;
    /// <summary>Pressed-button mask after the input.</summary>
    public readonly uint Buttons;
}

/// <summary>A scene point to hit-test (<c>lf_ui_point</c>, 16 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct UiPoint(double X, double Y);

/// <summary>Outcome of a pointer or hit-test batch (<c>lf_ui_pointer_result</c>, 16 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly struct UiPointerResult
{
    /// <summary>The committed scene revision the inputs were tested against.</summary>
    public readonly ulong SceneRevision;
    /// <summary>On success, events or hits written; on BufferTooSmall, the required capacity.</summary>
    public readonly uint Count;
    /// <summary>Index of the failing input or point, or <see cref="UiBatchResult.NO_OPERATION"/>.</summary>
    public readonly uint ErrorInput;
}
