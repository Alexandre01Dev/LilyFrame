using System;
using System.Collections;
using System.Linq;
using LilyFrame;
using LilyFrame.Embed;
using NUnit.Framework;
using UnityEngine;
using UnityEngine.EventSystems;
using UnityEngine.InputSystem;
using UnityEngine.InputSystem.UI;
using UnityEngine.TestTools;

/// <summary>The keyboard, the input method, the clipboard and the mouse, with each of Unity's input systems.</summary>
internal sealed class InputTests : SceneTests
{
    /// <summary>A red square in a page that is transparent elsewhere, and tells what the pointer does.</summary>
    private const string SQUARE = @"
        <style>body{margin:0} div{position:absolute;left:100px;top:100px;width:50px;height:50px;background:#f00}</style>
        <div></div>
        <script>
        for (const kind of ['pointerdown', 'pointerup', 'pointermove', 'contextmenu', 'wheel'])
            document.addEventListener(kind, (e) => lilyframe.postMessage(
                [kind, Math.round(e.clientX), Math.round(e.clientY), e.button, e.shiftKey, e.deltaY].join(' ')));
        lilyframe.postMessage('up');
        </script>";

    private static readonly EventModifiers COMMAND = Application.platform == RuntimePlatform.OSXPlayer
        ? EventModifiers.Command
        : EventModifiers.Control;

    // ---- What a person does, as each input system tells it. ----

#if ENABLE_LEGACY_INPUT_MANAGER
    private static bool HasInputSystem => true;

    private static bool InputMethodIsOn => Input.imeCompositionMode == IMECompositionMode.On;

    private static Vector2 InputMethodPlace => Input.compositionCursorPos;

    private static void Compose(string text) => Input.compositionString = text;

    private static void HoldShift() => Input.Held.Add(KeyCode.RightShift);

    private static void LetGo() => Input.Held.Clear();
#elif ENABLE_INPUT_SYSTEM && LILYFRAME_INPUT_SYSTEM
    private static bool HasInputSystem => true;

    private static bool InputMethodIsOn => Keyboard.current.Composing;

    private static Vector2 InputMethodPlace => Keyboard.current.Cursor;

    private static void Compose(string text) => Keyboard.current.Compose(text);

    private static void HoldShift() => Keyboard.current.shiftKey.isPressed = true;

    private static void LetGo() => Keyboard.current.shiftKey.isPressed = false;
#else
    private static bool HasInputSystem => false;

    private static bool InputMethodIsOn => false;

    private static Vector2 InputMethodPlace => default;

    private static void Compose(string text)
    {
    }

    private static void HoldShift()
    {
    }

    private static void LetGo()
    {
    }
#endif

    private static void Down(KeyCode key, EventModifiers held = 0) =>
        Event.Waiting.Enqueue(new Event { rawType = EventType.KeyDown, keyCode = key, modifiers = held });

    private static void Up(KeyCode key, EventModifiers held = 0) =>
        Event.Waiting.Enqueue(new Event { rawType = EventType.KeyUp, keyCode = key, modifiers = held });

    /// <summary>A text without its key, a UTF-16 unit at a time.</summary>
    private static void Type(string text, EventModifiers held = 0)
    {
        foreach (char unit in text)
        {
            Event.Waiting.Enqueue(new Event { rawType = EventType.KeyDown, character = unit, modifiers = held });
        }
    }

    /// <summary>A key, then the text it types.</summary>
    private static void Stroke(KeyCode key, string typed = "", EventModifiers held = 0)
    {
        Down(key, held);
        Type(typed, held);
        Up(key, held);
    }

    /// <summary>The page with its field clicked.</summary>
    private IEnumerator Field()
    {
        Open<LilyFrameRawImage>("page");
        yield return Until(() => Says("ready") && Shown.Texture.width == 480, "the page");
        Click(200, 180);
        Assert.AreEqual(Shown.gameObject, Events.currentSelectedGameObject);
        yield return Until(() => Said.Exists(e => e.Kind == EventKind.Caret && e.Value == 1), "the field is typed in");
        yield return null;
    }

    private IEnumerator Holds(string name) => Until(
        () => Said.LastOrDefault(e => e.Kind == EventKind.Message).Text == $"{{\"kind\":\"name\",\"name\":\"{name}\"}}",
        $"the field holds {name}");

    // ---- The tests. ----

    [UnityTest]
    public IEnumerator KeysAndTheirTextAreThePages()
    {
        yield return Field();
        Stroke(KeyCode.Z, "Z", EventModifiers.Shift);
        Stroke(KeyCode.O, "o");
        Type("ë");
        yield return Holds("Zoë");
        // Two UTF-16 units.
        const string FACE = "\U0001F600";
        Type(FACE);
        yield return Holds($"Zoë{FACE}");
        Stroke(KeyCode.Backspace, "\b");
        yield return Holds("Zoë");
        Down(KeyCode.Backspace);
        Down(KeyCode.Backspace);
        Up(KeyCode.Backspace);
        yield return Holds("Z");
        // (Unity gives an arrow a character, of its private use.)
        Stroke(KeyCode.LeftArrow, "\uf702");
        Stroke(KeyCode.A, "A", EventModifiers.Shift);
        yield return Holds("AZ");
        // AltGr.
        Stroke(KeyCode.Q, "@", EventModifiers.Control | EventModifiers.Alt);
        yield return Holds("A@Z");

        Events.SetSelectedGameObject(null);
        Said.Clear();
        Stroke(KeyCode.A, "a");
        yield return Frames(10);
        Assert.IsTrue(!Says(""), "once something else is selected, the keys are not the page's");
    }

    [UnityTest]
    public IEnumerator AnInputMethodComposes()
    {
        if (!HasInputSystem)
        {
            Assert.Ignore("not checked: no input system");
        }
        yield return Field();
        PageEvent caret = Said.FindLast(e => e.Kind == EventKind.Caret);
        Assert.IsTrue(caret.X > 100 && caret.X < 350 && caret.Y > 160 && caret.Y + caret.Height < 210, "the caret's place");
        // Under the caret, from the screen's top left corner: the page's is at 720, 400.
        Vector2 place = InputMethodPlace;
        Assert.Less(Math.Abs(place.x - 720 - caret.X), 0.01f, "the input method's place");
        Assert.Less(Math.Abs(place.y - 400 - caret.Y - caret.Height), 0.01f, "the input method's height");
        Assert.IsTrue(InputMethodIsOn, "the input method is on");

        Compose("に");
        yield return null;
        Stroke(KeyCode.Return);
        yield return null;
        Compose("日本");
        yield return null;
        Down(KeyCode.Return);
        Type("日本");
        Compose("");
        yield return Holds("日本");
        Compose("か");
        yield return null;
        Compose("");
        yield return null;
        Stroke(KeyCode.B, "b");
        yield return Holds("日本b");

        Events.SetSelectedGameObject(null);
        Assert.IsTrue(!InputMethodIsOn, "off once something else is selected");
    }

    [UnityTest]
    public IEnumerator TextIsCopiedAndPasted()
    {
        yield return Field();
        Type("Ada");
        yield return Holds("Ada");
        // The editor's menu takes these keys, and tells it so.
        Event.Waiting.Enqueue(new Event { rawType = EventType.ValidateCommand, commandName = "SelectAll" });
        Stroke(KeyCode.C, "c", COMMAND);
        yield return Until(() => GUIUtility.systemCopyBuffer == "Ada", "a copy");
        GUIUtility.systemCopyBuffer = "Grace";
        Stroke(KeyCode.A, "", COMMAND);
        Stroke(KeyCode.V, "", COMMAND);
        yield return Holds("Grace");
    }

    [UnityTest]
    public IEnumerator ATransparentPageTakesThePointerWhereItIsPainted()
    {
        ICanvasRaycastFilter filter = Square();
        bool Takes(float x, float y) => filter.IsRaycastLocationValid(At(x, y).position, null);
        yield return Until(() => Says("up") && Shown.Texture.width == 480, "a transparent page");
        Assert.IsTrue(Takes(120, 120) && !Takes(300, 300) && !Takes(-5, 10), "where it is painted, there alone");

        HoldShift();
        PointerEventData press = At(120, 120);
        Tell(press, ExecuteEvents.pointerEnterHandler);
        Tell(press, ExecuteEvents.initializePotentialDrag);
        Assert.IsTrue(!press.useDragThreshold, "a drag starts at once");
        Tell(press, ExecuteEvents.pointerDownHandler);
        yield return Until(() => Says($"pointerdown 120 120 0 {(HasInputSystem ? "true" : "false")}"), "a press, with Shift");
        LetGo();

        Assert.IsTrue(Takes(300, 300), "while a button is held the pointer is the page's everywhere");
        Tell(At(490, 380), ExecuteEvents.pointerExitHandler);
        Tell(At(460, 390), ExecuteEvents.dragHandler);
        yield return Until(() => Says("pointermove 460 390"), "a drag");
        Tell(At(470, 390), ExecuteEvents.pointerUpHandler);
        yield return Until(() => Says("pointerup 470 390 0 false"), "its end");
        Assert.IsTrue(!Takes(300, 300), "and the pointer is given back");

        Click(At(110, 110, PointerEventData.InputButton.Right));
        yield return Until(() => Says("contextmenu 110 110 2"), "the right button");
        Click(At(110, 110, PointerEventData.InputButton.Middle));
        yield return Until(() => Says("pointerdown 110 110 1"), "the middle button");
    }

    [UnityTest]
    public IEnumerator TheWheelTurnsThePage()
    {
        Square();
        yield return Until(() => Says("up") && Shown.Texture.width == 480, "a page");
        string Turn() => Said.FindLast(e => e.Kind == EventKind.Message && e.Text.Contains("wheel")).Text;
        PointerEventData turn = At(120, 120);
        turn.scrollDelta = new Vector2(0, -2);
        Tell(turn, ExecuteEvents.scrollHandler);
        yield return Until(() => Turn() != null, "two notches");
        string two = Turn();
        Assert.IsTrue(!two.Contains("-"), $"towards the page's end: {two}");
#if ENABLE_INPUT_SYSTEM && LILYFRAME_INPUT_SYSTEM
        // The new input system's module counts six for a notch.
        Said.Clear();
        turn.currentInputModule = Scene.AddComponent<InputSystemUIInputModule>();
        turn.scrollDelta = new Vector2(0, -12);
        Tell(turn, ExecuteEvents.scrollHandler);
        yield return Until(() => Turn() != null, "the same");
        Assert.AreEqual(two, Turn());
#endif
    }

    private LilyFrameRawImage Square()
    {
        LilyFrameRawImage image = Open<LilyFrameRawImage>("", page => page.Transparent = true);
        Page.LoadHtml(SQUARE);
        return image;
    }
}
