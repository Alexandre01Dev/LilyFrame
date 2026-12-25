// Stand-ins for Unity, written for this check: enough to run the package's components, no proof that Unity does the same.
// What is internal is the check's own, not Unity's.
using System;
using System.Collections.Generic;

namespace UnityEngine
{
    public enum KeyCode
    {
        None = 0, Backspace = 8, Tab = 9, Return = 13, Pause = 19, Escape = 27, Space = 32, Quote = 39, Comma = 44, Minus,
        Period, Slash, Alpha0 = 48, Semicolon = 59, Equals = 61, LeftBracket = 91, Backslash, RightBracket, BackQuote = 96,
        A = 97, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P, Q, R, S, T, U, V, W, X, Y, Z, Delete = 127, Keypad0 = 256,
        KeypadPeriod = 266, KeypadDivide, KeypadMultiply, KeypadMinus, KeypadPlus, KeypadEnter, KeypadEquals, UpArrow,
        DownArrow, RightArrow, LeftArrow, Insert, Home, End, PageUp, PageDown, F1, Numlock = 300, CapsLock, ScrollLock,
        RightShift, LeftShift, RightControl, LeftControl, RightAlt, LeftAlt, RightCommand, LeftCommand, LeftWindows,
        RightWindows, AltGr, Print = 316, Menu = 319,
    }

    public enum EventType { KeyDown = 4, KeyUp = 5, ValidateCommand = 13, ExecuteCommand = 14 }

    [Flags]
    public enum EventModifiers { None = 0, Shift = 1, Control = 2, Alt = 4, Command = 8 }

    public sealed class Event
    {
        /// <summary>What the user typed in this frame.</summary>
        internal static readonly Queue<Event> Waiting = new Queue<Event>();

        public EventType rawType { get; internal set; }

        public KeyCode keyCode { get; set; }

        public char character { get; set; }

        public EventModifiers modifiers { get; set; }

        public string commandName { get; set; }

        public bool shift => (modifiers & EventModifiers.Shift) != 0;

        public bool control => (modifiers & EventModifiers.Control) != 0;

        public bool alt => (modifiers & EventModifiers.Alt) != 0;

        public bool command => (modifiers & EventModifiers.Command) != 0;

        public static bool PopEvent(Event outEvent)
        {
            if (Waiting.Count == 0)
            {
                return false;
            }
            Event next = Waiting.Dequeue();
            outEvent.rawType = next.rawType;
            outEvent.keyCode = next.keyCode;
            outEvent.character = next.character;
            outEvent.modifiers = next.modifiers;
            outEvent.commandName = next.commandName;
            return true;
        }
    }

    public static class GUIUtility
    {
        public static string systemCopyBuffer { get; set; } = "";
    }

    public enum IMECompositionMode { Auto, On, Off }

    /// <summary>The old input system.</summary>
    public static class Input
    {
        internal static readonly HashSet<KeyCode> Held = new HashSet<KeyCode>();

        public static string compositionString { get; internal set; } = "";

        public static IMECompositionMode imeCompositionMode { get; set; }

        public static Vector2 compositionCursorPos { get; set; }

        public static bool GetKey(KeyCode key) => Held.Contains(key);
    }
}
