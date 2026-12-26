// Stand-ins for Unity, written for this check: enough to run the package's components, no proof that Unity does the same.
// What is internal is the check's own, not Unity's.
using System;

namespace UnityEngine.InputSystem.LowLevel
{
    public readonly struct IMECompositionString
    {
        private readonly string _text;

        public IMECompositionString(string characters) => _text = characters;

        public override string ToString() => _text;
    }
}

namespace UnityEngine.InputSystem.Controls
{
    public class ButtonControl
    {
        public bool isPressed { get; internal set; }
    }

    public sealed class KeyControl : ButtonControl
    {
    }
}

namespace UnityEngine.InputSystem
{
    using Controls;
    using LowLevel;

    /// <summary>The new input system: the package com.unity.inputsystem.</summary>
    public sealed class Keyboard
    {
        private bool _enabled;

        public event Action<IMECompositionString> onIMECompositionChange;

        public static Keyboard current { get; } = new Keyboard();

        public ButtonControl shiftKey { get; } = new ButtonControl();

        public ButtonControl ctrlKey { get; } = new ButtonControl();

        public ButtonControl altKey { get; } = new ButtonControl();

        public KeyControl leftMetaKey { get; } = new KeyControl();

        public KeyControl rightMetaKey { get; } = new KeyControl();

        /// <summary>The input method is on, and somebody listens to it.</summary>
        internal bool Composing => _enabled && onIMECompositionChange != null;

        internal Vector2 Cursor { get; private set; }

        public void SetIMEEnabled(bool enabled) => _enabled = enabled;

        public void SetIMECursorPosition(Vector2 position) => Cursor = position;

        internal void Compose(string text) => onIMECompositionChange?.Invoke(new IMECompositionString(text));
    }
}

namespace UnityEngine.InputSystem.UI
{
    public sealed class InputSystemUIInputModule : EventSystems.BaseInputModule
    {
    }
}
