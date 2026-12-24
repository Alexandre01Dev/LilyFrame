using System.Collections.Generic;
using LilyFrame.Embed;
using UnityEngine;
#if !ENABLE_LEGACY_INPUT_MANAGER && ENABLE_INPUT_SYSTEM && LILYFRAME_INPUT_SYSTEM
using UnityEngine.InputSystem;
using UnityEngine.InputSystem.LowLevel;
#endif

namespace LilyFrame
{
    /// <summary>
    /// The keyboard and the input method, for the page that has them. The keys and their text come from the queue that
    /// Unity's own text fields read, which is there with both of its input systems. The rest is the Input class's, or
    /// the Input System package's where that class is off.
    /// </summary>
    internal sealed class LilyFrameKeyboard
    {
        private static Dictionary<KeyCode, uint> _places;

        private readonly Event _event = new Event();
        private readonly HashSet<KeyCode> _down = new HashSet<KeyCode>();
        private KeyCode _waiting;
        private Modifiers _waitingModifiers;
        private char _high;
        private string _composed = "";
        private bool _inputMethod;

        /// <summary>Gives the page the keys, the text and the composition of this frame.</summary>
        public void Read(View view)
        {
            while (Event.PopEvent(_event))
            {
                switch (_event.rawType)
                {
                    case EventType.KeyDown:
                        Down(view);
                        break;
                    case EventType.KeyUp when _down.Remove(_event.keyCode):
                        view.KeyUp(Place(_event.keyCode), ModifiersOf(_event));
                        break;
                    case EventType.ValidateCommand when _event.commandName == "SelectAll":
                    case EventType.ExecuteCommand when _event.commandName == "SelectAll":
                        // The Editor's menu takes these keys, and says so.
                        view.KeyDown(Place(KeyCode.A), Command, "a");
                        break;
                }
            }
            Press(view, null);
            string composed = Composition;
            if (composed != _composed)
            {
                _composed = composed;
                view.Compose(composed);
            }
        }

        /// <summary>The keyboard goes elsewhere: what was begun is dropped.</summary>
        public void Leave(View view)
        {
            _down.Clear();
            _waiting = KeyCode.None;
            if (_composed.Length > 0)
            {
                _composed = "";
                view?.Compose("");
            }
        }

        // Unity gives a key and the text it types as two events, one after the other: the key waits for its text.
        private void Down(View view)
        {
            char typed = _event.character;
            Modifiers modifiers = ModifiersOf(_event);
            if (_event.keyCode != KeyCode.None)
            {
                Press(view, null);
                // (While a text is composed, the keys are the input method's.)
                if (_composed.Length == 0)
                {
                    _waiting = _event.keyCode;
                    _waitingModifiers = modifiers;
                }
            }
            if (typed == '\0')
            {
                return;
            }
            if (char.IsHighSurrogate(typed))
            {
                _high = typed;
                return;
            }
            string text = char.IsLowSurrogate(typed) ? new string(new[] { _high, typed }) : typed.ToString();
            if (_waiting != KeyCode.None)
            {
                Press(view, text);
            }
            else if (!char.IsControl(typed) && !IsShortcut(modifiers))
            {
                view.Text(text);
            }
        }

        private void Press(View view, string text)
        {
            if (_waiting == KeyCode.None)
            {
                return;
            }
            KeyCode key = _waiting;
            _waiting = KeyCode.None;
            if (text == null && IsShortcut(_waitingModifiers) && key >= KeyCode.A && key <= KeyCode.Z)
            {
                // (A letter's KeyCode is its character.)
                text = ((char)key).ToString();
            }
            bool pastes = key == KeyCode.Insert
                ? _waitingModifiers == Modifiers.Shift
                : IsShortcut(_waitingModifiers) && (_waitingModifiers & Command) != 0
                    && (text == "v" || text == "V" || text == "\u0016");
            if (pastes)
            {
                view.SetClipboard(GUIUtility.systemCopyBuffer);
            }
            view.KeyDown(Place(key), _waitingModifiers, text, repeat: !_down.Add(key));
        }

        private static Modifiers ModifiersOf(Event e) =>
            (e.shift ? Modifiers.Shift : 0) | (e.control ? Modifiers.Control : 0) | (e.alt ? Modifiers.Alt : 0)
                | (e.command ? Modifiers.Super : 0);

        /// <summary>The key that makes a letter a command on this system.</summary>
        private static Modifiers Command =>
            Application.platform == RuntimePlatform.OSXEditor || Application.platform == RuntimePlatform.OSXPlayer
                ? Modifiers.Super
                : Modifiers.Control;

        /// <summary>Command or Control is held, but not Control with Alt, which is AltGr and types.</summary>
        private static bool IsShortcut(Modifiers held) =>
            (held & Modifiers.Super) != 0 || (held & (Modifiers.Control | Modifiers.Alt)) == Modifiers.Control;

        // ---- Keys, by their place on a US keyboard. ----

        private static uint Place(KeyCode key)
        {
            _places ??= Places();
            return _places.TryGetValue(key, out uint place) ? place : 0;
        }

        private static Dictionary<KeyCode, uint> Places()
        {
            var places = new Dictionary<KeyCode, uint>
            {
                [KeyCode.Backspace] = Keys.FromName("Backspace"),
                [KeyCode.Delete] = Keys.FromName("Delete"),
                [KeyCode.Tab] = Keys.FromName("Tab"),
                [KeyCode.Return] = Keys.FromName("Enter"),
                [KeyCode.Pause] = Keys.FromName("Pause"),
                [KeyCode.Escape] = Keys.FromName("Escape"),
                [KeyCode.Space] = Keys.FromName("Space"),
                [KeyCode.KeypadPeriod] = Keys.FromName("NumpadDecimal"),
                [KeyCode.KeypadDivide] = Keys.FromName("NumpadDivide"),
                [KeyCode.KeypadMultiply] = Keys.FromName("NumpadMultiply"),
                [KeyCode.KeypadMinus] = Keys.FromName("NumpadSubtract"),
                [KeyCode.KeypadPlus] = Keys.FromName("NumpadAdd"),
                [KeyCode.KeypadEnter] = Keys.FromName("NumpadEnter"),
                [KeyCode.KeypadEquals] = Keys.FromName("NumpadEqual"),
                [KeyCode.UpArrow] = Keys.FromName("ArrowUp"),
                [KeyCode.DownArrow] = Keys.FromName("ArrowDown"),
                [KeyCode.RightArrow] = Keys.FromName("ArrowRight"),
                [KeyCode.LeftArrow] = Keys.FromName("ArrowLeft"),
                [KeyCode.Insert] = Keys.FromName("Insert"),
                [KeyCode.Home] = Keys.FromName("Home"),
                [KeyCode.End] = Keys.FromName("End"),
                [KeyCode.PageUp] = Keys.FromName("PageUp"),
                [KeyCode.PageDown] = Keys.FromName("PageDown"),
                [KeyCode.Quote] = Keys.FromName("Quote"),
                [KeyCode.Comma] = Keys.FromName("Comma"),
                [KeyCode.Minus] = Keys.FromName("Minus"),
                [KeyCode.Period] = Keys.FromName("Period"),
                [KeyCode.Slash] = Keys.FromName("Slash"),
                [KeyCode.Semicolon] = Keys.FromName("Semicolon"),
                [KeyCode.Equals] = Keys.FromName("Equal"),
                [KeyCode.LeftBracket] = Keys.FromName("BracketLeft"),
                [KeyCode.Backslash] = Keys.FromName("Backslash"),
                [KeyCode.RightBracket] = Keys.FromName("BracketRight"),
                [KeyCode.BackQuote] = Keys.FromName("Backquote"),
                [KeyCode.Numlock] = Keys.FromName("NumLock"),
                [KeyCode.CapsLock] = Keys.FromName("CapsLock"),
                [KeyCode.ScrollLock] = Keys.FromName("ScrollLock"),
                [KeyCode.LeftShift] = Keys.FromName("ShiftLeft"),
                [KeyCode.RightShift] = Keys.FromName("ShiftRight"),
                [KeyCode.LeftControl] = Keys.FromName("ControlLeft"),
                [KeyCode.RightControl] = Keys.FromName("ControlRight"),
                [KeyCode.LeftAlt] = Keys.FromName("AltLeft"),
                [KeyCode.RightAlt] = Keys.FromName("AltRight"),
                [KeyCode.AltGr] = Keys.FromName("AltRight"),
                [KeyCode.LeftCommand] = Keys.FromName("MetaLeft"),
                [KeyCode.RightCommand] = Keys.FromName("MetaRight"),
                [KeyCode.LeftWindows] = Keys.FromName("MetaLeft"),
                [KeyCode.RightWindows] = Keys.FromName("MetaRight"),
                [KeyCode.Print] = Keys.FromName("PrintScreen"),
                [KeyCode.Menu] = Keys.FromName("ContextMenu"),
            };
            for (int i = 0; i < 26; i++)
            {
                places[KeyCode.A + i] = Keys.FromName("Key" + (char)('A' + i));
            }
            for (int i = 0; i < 10; i++)
            {
                places[KeyCode.Alpha0 + i] = Keys.FromName("Digit" + i);
                places[KeyCode.Keypad0 + i] = Keys.FromName("Numpad" + i);
            }
            for (int i = 0; i < 15; i++)
            {
                places[KeyCode.F1 + i] = Keys.FromName("F" + (i + 1));
            }
            return places;
        }

        // ---- What each input system says of the modifier keys and the input method. ----

#if ENABLE_LEGACY_INPUT_MANAGER
        /// <summary>The modifier keys held now, for what the pointer does.</summary>
        public static Modifiers Held =>
            (Holds(KeyCode.LeftShift, KeyCode.RightShift) ? Modifiers.Shift : 0)
                | (Holds(KeyCode.LeftControl, KeyCode.RightControl) ? Modifiers.Control : 0)
                | (Holds(KeyCode.LeftAlt, KeyCode.RightAlt) ? Modifiers.Alt : 0)
                | (Holds(KeyCode.LeftCommand, KeyCode.RightCommand) ? Modifiers.Super : 0)
                | (Holds(KeyCode.LeftWindows, KeyCode.RightWindows) ? Modifiers.Super : 0);

        /// <summary>Whether a field of the page is typed in, and where the input method shows its window: in pixels,
        /// from the screen's top left corner.</summary>
        public void SetInputMethod(bool on, Vector2 at)
        {
            if (_inputMethod != on)
            {
                _inputMethod = on;
                Input.imeCompositionMode = on ? IMECompositionMode.On : IMECompositionMode.Auto;
            }
            if (on)
            {
                Input.compositionCursorPos = at;
            }
        }

        private string Composition => _inputMethod ? Input.compositionString : "";

        private static bool Holds(KeyCode left, KeyCode right) => Input.GetKey(left) || Input.GetKey(right);
#elif ENABLE_INPUT_SYSTEM && LILYFRAME_INPUT_SYSTEM
        private Keyboard _keyboard;

        /// <summary>The modifier keys held now, for what the pointer does.</summary>
        public static Modifiers Held
        {
            get
            {
                Keyboard keyboard = Keyboard.current;
                return keyboard == null
                    ? Modifiers.None
                    : (keyboard.shiftKey.isPressed ? Modifiers.Shift : 0)
                        | (keyboard.ctrlKey.isPressed ? Modifiers.Control : 0)
                        | (keyboard.altKey.isPressed ? Modifiers.Alt : 0)
                        | (keyboard.leftMetaKey.isPressed || keyboard.rightMetaKey.isPressed ? Modifiers.Super : 0);
            }
        }

        /// <summary>Whether a field of the page is typed in, and where the input method shows its window: in pixels,
        /// from the screen's top left corner.</summary>
        public void SetInputMethod(bool on, Vector2 at)
        {
            if (_inputMethod != on)
            {
                _inputMethod = on;
                if (_keyboard != null)
                {
                    _keyboard.onIMECompositionChange -= Hear;
                    _keyboard.SetIMEEnabled(false);
                }
                Composition = "";
                _keyboard = on ? Keyboard.current : null;
                if (_keyboard != null)
                {
                    _keyboard.onIMECompositionChange += Hear;
                    _keyboard.SetIMEEnabled(true);
                }
            }
            _keyboard?.SetIMECursorPosition(at);
        }

        private string Composition { get; set; } = "";

        private void Hear(IMECompositionString composed) => Composition = composed.ToString();
#else
        /// <summary>The modifier keys held now, for what the pointer does.</summary>
        public static Modifiers Held => Modifiers.None;

        /// <summary>No input system: no input method.</summary>
        public void SetInputMethod(bool on, Vector2 at) => _inputMethod = on;

        private string Composition => "";
#endif
    }
}
