#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using Godot;
using LilyFrame.Embed;

namespace LilyFrame;

/// <summary>
/// A Control that shows a page in Froglet or HTML, bound to the game, at its own size; or a page of the web, by its
/// address, which has nothing of the game's but what <see cref="Allow"/> gives its site. The page opens when the node
/// first enters the tree, before the _Ready of its parents, is hidden while the node is out of it, and ends with the
/// node.
/// </summary>
/// <remarks>
/// The page takes the mouse where it is not transparent: elsewhere it is for what is behind. A script in C# has the
/// whole of the page in <see cref="Page"/>, with C#'s own values. GDScript has the methods and the signals of this
/// node, with Godot's.
/// </remarks>
[GlobalClass]
public partial class LilyFrameView : Control
{
    /// <summary>A page that talks without end waits for the next frame.</summary>
    private const int MAX_EVENTS = 256;
    private const int MAX_LINE = 1000;
    /// <summary>A site may give a function any number.</summary>
    private const int MAX_ARGUMENTS = 32;

    /// <summary>What Godot multiplies a trackpad's points by on macOS, for InputEventPanGesture.</summary>
    private const float PAN = 0.03f;

    private byte[] _pixels = Array.Empty<byte>();
    private Frame _picture;
    private Image? _image;
    private ImageTexture? _texture;
    private (int, int, float) _size;
    private PageEvent _caret;
    private string _composed = "";
    private bool _inputMethod;
    private int _pressed;

    /// <summary>The page is there.</summary>
    [Signal]
    public delegate void LoadedEventHandler(string title);

    /// <summary>The page cannot be shown, or a fault ended it.</summary>
    [Signal]
    public delegate void FailedEventHandler(string why);

    /// <summary>The picture is of another address: show it to the user, who sees by it whose page this is. "": the page
    /// is the game's own. Told too when only <see cref="CanGoBack"/> or <see cref="CanGoForward"/> changed.</summary>
    [Signal]
    public delegate void AddressChangedEventHandler(string address);

    /// <summary>The JSON that the page gave to lilyframe.postMessage.</summary>
    [Signal]
    public delegate void MessageEventHandler(string json);

    /// <summary>The user asked for a web or mail address: whether to open it is the application's to say.</summary>
    [Signal]
    public delegate void OpenRequestedEventHandler(string address);

    /// <summary>The page changed a value. What the game sets is not told.</summary>
    [Signal]
    public delegate void ValueChangedEventHandler(string name, Variant value);

    /// <summary>The page called a function that nothing defines. When it waits for an answer, which <paramref
    /// name="ask"/> is not 0 for, <see cref="Answer"/> gives it, now or later.</summary>
    [Signal]
    public delegate void CalledEventHandler(string function, Godot.Collections.Array arguments, int ask);

    /// <summary>The page: a .fletx or .html file, or a folder, where <see cref="LilyFrameFiles.PathOf"/> says; or an
    /// address, https://example.com.</summary>
    [Export(PropertyHint.File, "*.fletx,*.html,*.flet")]
    public string File { get; set; } = "";

    /// <summary>The picture's pixels per unit of this control; 0: as many as the window shows.</summary>
    [Export(PropertyHint.Range, "0,8,0.25")]
    public float PageScale { get; set; }

    // ---- What follows is read when the page opens. ----

    /// <summary>A press gives the page the keyboard, and so does Tab. Without it, for a hud, the keys stay the game's.
    /// </summary>
    [Export]
    public bool Keyboard { get; set; } = true;

    /// <summary>In a game run by the editor, a page whose files are saved is loaded again, with its values. A mistake
    /// in them is told in the Debugger, with its file, line and column.</summary>
    [Export]
    public bool Watch { get; set; } = true;

    /// <summary>What the page does not paint stays transparent, else white.</summary>
    [Export]
    public bool Transparent { get; set; }

    /// <summary>The page runs on a thread of its own and never slows a frame. The functions given to it run there too,
    /// where the scene cannot be used. Else it all runs on the main thread, in _Process.</summary>
    [Export]
    public bool Threaded { get; set; }

    [Export]
    public bool Scripts { get; set; } = true;

    [Export]
    public ColorScheme PageColors { get; set; }

    /// <summary>What the page may reach beyond its folder.</summary>
    [Export]
    public Grants PageGrants { get; set; }

    /// <summary>The page itself: its values, functions and styles. Null until the node has been in the tree.</summary>
    public Page? Page { get; private set; }

    /// <summary>The address of the page of the web in the picture; "" for a page of the game's own.</summary>
    public string Address => Page?.Address ?? "";

    /// <summary>Whether <see cref="GoBack"/> has a use, for the user's button: <see cref="SignalName.AddressChanged"/>
    /// tells when it changes.</summary>
    public bool CanGoBack => Page?.CanGoBack ?? false;

    /// <summary>The same of <see cref="GoForward"/>.</summary>
    public bool CanGoForward => Page?.CanGoForward ?? false;

    /// <summary>Shows another page, now or when the node enters the tree.</summary>
    /// <param name="file">As for <see cref="File"/>.</param>
    /// <exception cref="EmbedException">Why it cannot be shown, which <see cref="SignalName.Failed"/> tells too.
    /// </exception>
    public void Open(string file)
    {
        File = file;
        try
        {
            Page?.Show(LilyFrameFiles.PathOf(file));
        }
        catch (EmbedException e)
        {
            // (GDScript has no exceptions: a script hears of it by the signal.)
            EmitSignal(SignalName.Failed, e.Message);
            throw;
        }
    }

    // ---- The page's values and functions, with Godot's values, for GDScript. ----

    public void SetValue(string name, Variant value) => Opened.SetJson(name, LilyFrameVariants.ToJson(value));

    /// <summary>The last value, the game's or the page's.</summary>
    public Variant GetValue(string name) => LilyFrameVariants.FromJson(Opened.GetJson(name));

    /// <summary>Calls a function of the page's, and waits for its answer.</summary>
    public Variant CallFunction(string function, Godot.Collections.Array arguments) =>
        LilyFrameVariants.FromJson(Opened.CallJson(function, LilyFrameVariants.ToJson(arguments)));

    /// <summary>The same while the game goes on: `await $Page.CallFunctionAsync("discount", [25])`. A failure is null,
    /// and an error in the Debugger. When the page ends first, nothing after the `await` runs.</summary>
    public Signal CallFunctionAsync(string function, Godot.Collections.Array arguments) =>
        Later(Opened.CallJsonAsync(function, LilyFrameVariants.ToJson(arguments)));

    /// <summary>Calls a function of the page's without waiting.</summary>
    public void Send(string function, Godot.Collections.Array arguments) =>
        Opened.SendJson(function, LilyFrameVariants.ToJson(arguments));

    /// <summary>Gives the page a function by its name: an `extern "app" fun` of Froglet's, lilyframe.app in
    /// JavaScript.</summary>
    /// <param name="name">Its name in the page.</param>
    /// <param name="function">A Callable: a method, or a lambda. It takes what the page gives it, and returns at
    /// once. Arguments that do not fit it are an error for the page. One that GDScript stops at an error answers null,
    /// or what is empty of the type it returns.</param>
    public void Define(string name, Variant function)
    {
        // (Taken as a Callable, C#'s own type for it, a lambda of GDScript's would be lost.)
        if (function.VariantType != Variant.Type.Callable)
        {
            throw new ArgumentException($"{name} is to be a Callable, not {function.VariantType}");
        }
        Opened.DefineJson(name, json =>
        {
            Godot.Collections.Array given = LilyFrameVariants.FromJson(json).AsGodotArray();
            if (given.Count > MAX_ARGUMENTS)
            {
                throw Wrong();
            }
            // (One by one: callv would say nothing of those that do not fit.)
            IEnumerable<string> each = Enumerable.Range(0, given.Count).Select(i => $"given[{i}]");
            var call = new Expression();
            call.Parse($"function.call({string.Join(", ", each)})", ["function", "given"]);
            Variant answer = call.Execute([function, given], showError: false);
            return call.HasExecuteFailed() ? throw Wrong() : LilyFrameVariants.ToJson(answer);

            Exception Wrong() => new ArgumentException($"{name} cannot be called with {Line(json)}");
        });
    }

    public void Undefine(string name) => Opened.DefineJson(name, null);

    /// <summary>Answers a <see cref="SignalName.Called"/>.</summary>
    public void Answer(int ask, Variant value) => Opened.AnswerJson(ask, LilyFrameVariants.ToJson(value));

    /// <summary>The same with an error, thrown where the page called.</summary>
    public void AnswerError(int ask, string why) => Opened.AnswerError(ask, why);

    /// <summary>Changes a MOSS token ("color.accent") or a CSS custom property ("--accent"); "" gives it back.
    /// </summary>
    public void SetStyle(string name, string value) => Opened.SetStyle(name, value);

    /// <summary>Gives the page a message, JSON, for its lilyframe.onmessage.</summary>
    public void Post(string json) => Opened.Post(json);

    // ---- A page of the web. ----

    /// <summary>Gives a site these functions, by the names <see cref="Define"/> gave them, these values, by those of
    /// <see cref="SetValue"/>, and messages: its pages have the lilyframe object of a page of the game's, for them alone.
    /// The last call for a site counts. Any script the site loads speaks for it: check what the functions are given.
    /// </summary>
    /// <remarks>Call it before <see cref="Open"/>: the scripts of a page that is there ran without it.</remarks>
    /// <param name="origin">"https://docs.example.com", or "https://*.example.com" for all that is under it.</param>
    /// <param name="functions">None: [].</param>
    /// <param name="values">None: [].</param>
    public void Allow(string origin, string[] functions, string[] values) => Opened.Allow(origin, functions, values);

    // (GDScript does not see C#'s optional parameters.)

    public void Allow(string origin, string[] functions) => Opened.Allow(origin, functions);

    public void Allow(string origin) => Opened.Allow(origin);

    /// <summary>Takes back all that <see cref="Allow"/> gave.</summary>
    public void Disallow(string origin) => Opened.Disallow(origin);

    /// <summary>Runs JavaScript in the page of the web there, and waits for its last value.</summary>
    /// <param name="script">"document.title". No <see cref="Allow"/> is needed.</param>
    /// <param name="origin">The site it is for: it is an error when the page there is another's. "": any.</param>
    public Variant Run(string script, string origin) =>
        LilyFrameVariants.FromJson(Opened.RunJson(script, origin == "" ? null : origin));

    public Variant Run(string script) => Run(script, "");

    /// <summary>The same while the game goes on, as <see cref="CallFunctionAsync"/>: a site may be slow, and
    /// <see cref="Run(string, string)"/> holds the game for as long, 10 seconds at most.</summary>
    public Signal RunAsync(string script, string origin) =>
        Later(Opened.RunJsonAsync(script, origin == "" ? null : origin));

    public Signal RunAsync(string script) => RunAsync(script, "");

    /// <summary>To the page of the web before this one. False: there is none.</summary>
    public bool GoBack() => Opened.Go(Step.Back);

    public bool GoForward() => Opened.Go(Step.Forward);

    public bool Reload() => Opened.Go(Step.Reload);

    /// <summary>Gives up the page on its way: the one there stays.</summary>
    public bool Stop() => Opened.Go(Step.Stop);

    /// <summary>A signal that gives an answer once it is there, for GDScript's `await`.</summary>
    private static Signal Later(Task<string> answer)
    {
        const string DONE = "done";
        // (The answer keeps it: a Signal does not.)
        var told = new RefCounted();
        told.AddUserSignal(DONE);
        Tell();
        return new Signal(told, DONE);

        async void Tell()
        {
            Variant value = default;
            try
            {
                value = LilyFrameVariants.FromJson(await answer);
            }
            catch (OperationCanceledException)
            {
                // The page has ended.
                return;
            }
            catch (EmbedException e)
            {
                GD.PushError($"LilyFrame: {Line(e.Message)}");
            }
            told.EmitSignal(DONE, value);
        }
    }

    private Page Opened => Page ?? throw new InvalidOperationException("a page opens when its node enters the tree");

    // ---- Its life. ----

    public override void _EnterTree()
    {
        if (Page == null)
        {
            Start();
        }
        Page?.SetVisible(IsVisibleInTree());
    }

    public override void _ExitTree()
    {
        SetInputMethod(false);
        Page?.SetVisible(false);
    }

    private void Start()
    {
        // (Not in a constructor: a scene gives a node its script last, and what the script sets then hides the
        // scene's.)
        if (Keyboard && FocusMode == FocusModeEnum.None)
        {
            FocusMode = FocusModeEnum.All;
        }
        // The page's picture is premultiplied by alpha.
        Material ??= new CanvasItemMaterial { BlendMode = CanvasItemMaterial.BlendModeEnum.PremultAlpha };
        LilyFramePlugin.Open();
        _size = Wanted();
        Page = new Page(new ViewOptions
        {
            Width = _size.Item1,
            Height = _size.Item2,
            Scale = _size.Item3,
            Transparent = Transparent,
            Threaded = Threaded,
            Scripts = Scripts,
            ColorScheme = PageColors,
            Grants = PageGrants,
            Format = PictureFormat.Rgba,
            Watch = Watch && OS.HasFeature("editor"),
            Report = text => GD.PushError($"LilyFrame: {Line(text)}"),
        });
        Page.ValueChanged += (name, json) =>
            EmitSignal(SignalName.ValueChanged, name, LilyFrameVariants.FromJson(json));
        // From here on what a site says waits for _Process, also when a script's _Ready calls it before the first one.
        Page.Poll(out _);
        Page.SetFocused(false);
        if (File == "")
        {
            return;
        }
        try
        {
            Open(File);
        }
        catch (EmbedException e)
        {
            GD.PushError($"LilyFrame: the page cannot be shown: {e.Message}");
        }
    }

    private void Close()
    {
        Page?.Dispose();
        Page = null;
        _picture = default;
        _pixels = Array.Empty<byte>();
        _caret = default;
        _composed = "";
        _pressed = 0;
        _texture = null;
    }

    // ---- Each frame. ----

    public override void _Process(double delta)
    {
        if (Page == null)
        {
            return;
        }
        if (_size != Wanted())
        {
            _size = Wanted();
            Page.Resize(_size.Item1, _size.Item2, _size.Item3);
        }
        try
        {
            if (!Page.Threaded)
            {
                Page.Update(out _);
            }
            // (What the page has just told may have ended it.)
            if (Page != null && Page.CopyPixels(ref _pixels, ref _picture))
            {
                Upload();
            }
        }
        catch (EmbedException e) when (e.Status is Status.Unsupported or Status.WrongThread)
        {
            // Each frame would fail as this one did.
            Fail(e.Message);
            return;
        }
        catch (EmbedException e) when (e.Status == Status.Panic)
        {
            // The page has ended, and the last of its events, taken below, says why.
        }
        for (int i = 0; i < MAX_EVENTS && Page != null && Page.Poll(out PageEvent said); i++)
        {
            Hear(said);
        }
    }

    public override void _Draw()
    {
        if (_texture != null)
        {
            DrawTextureRect(_texture, new Rect2(Vector2.Zero, Size), false);
        }
    }

    private void Upload()
    {
        _image ??= new Image();
        _image.SetData(_picture.Width, _picture.Height, false, Image.Format.Rgba8, _pixels);
        if (_texture == null)
        {
            _texture = ImageTexture.CreateFromImage(_image);
            QueueRedraw();
        }
        else if (_texture.GetWidth() == _picture.Width && _texture.GetHeight() == _picture.Height)
        {
            _texture.Update(_image);
        }
        else
        {
            _texture.SetImage(_image);
        }
    }

    /// <summary>The page's size and scale for the control as it is.</summary>
    private (int, int, float) Wanted()
    {
        float scale = PageScale > 0 ? PageScale : ToWindow().Scale.X;
        return (Math.Max(1, Mathf.RoundToInt(Size.X)), Math.Max(1, Mathf.RoundToInt(Size.Y)),
            Mathf.Clamp(scale, 0.25f, 8));
    }

    /// <summary>From this control's units to the window's pixels.</summary>
    private Transform2D ToWindow() => GetViewport().GetFinalTransform() * GetGlobalTransformWithCanvas();

    private void Hear(PageEvent said)
    {
        // (The page reports its own mistakes while it is watched.)
        bool reported = Watch && OS.HasFeature("editor");
        switch (said.Kind)
        {
            case EventKind.Address:
                EmitSignal(SignalName.AddressChanged, said.Text);
                break;
            case EventKind.Loaded:
                EmitSignal(SignalName.Loaded, said.Text);
                break;
            case EventKind.LoadFailed:
                if (!reported)
                {
                    GD.PushError($"LilyFrame: the page cannot be shown: {Line(said.Text)}");
                }
                EmitSignal(SignalName.Failed, said.Text);
                break;
            case EventKind.Message:
                EmitSignal(SignalName.Message, said.Text);
                break;
            case EventKind.Open:
                EmitSignal(SignalName.OpenRequested, said.Text);
                break;
            case EventKind.Console when said.Value == 0:
                GD.Print($"LilyFrame: {Line(said.Text)}");
                break;
            case EventKind.Console when said.Value == 1:
                GD.PushWarning($"LilyFrame: {Line(said.Text)}");
                break;
            case EventKind.Console when !reported:
                GD.PushError($"LilyFrame: {Line(said.Text)}");
                break;
            case EventKind.Call:
                int end = said.Text.IndexOf('=');
                EmitSignal(SignalName.Called, said.Text.Substring(0, end),
                    LilyFrameVariants.FromJson(said.Text.Substring(end + 1)), said.Value);
                break;
            case EventKind.Clipboard:
                DisplayServer.ClipboardSet(said.Text);
                break;
            case EventKind.Cursor:
                MouseDefaultCursorShape = ShapeOf(said.Text);
                break;
            case EventKind.Caret:
                _caret = said;
                SetInputMethod(HasFocus());
                break;
            case EventKind.Dead:
                Fail(said.Text);
                break;
        }
    }

    private void Fail(string why)
    {
        GD.PushError($"LilyFrame: the page has ended: {Line(why)}");
        SetInputMethod(false);
        bool web = Address != "";
        Close();
        QueueRedraw();
        if (web)
        {
            EmitSignal(SignalName.AddressChanged, "");
        }
        EmitSignal(SignalName.Failed, why);
    }

    private static string Line(string text) => text.Length > MAX_LINE ? text.Substring(0, MAX_LINE) : text;

    // ---- What the user does. ----

    public override void _GuiInput(InputEvent @event)
    {
        if (Page == null)
        {
            return;
        }
        switch (@event)
        {
            case InputEventMouseMotion motion:
                Vector2 at = Place(motion.Position);
                Page.PointerMove(at.X, at.Y, ModifiersOf(motion));
                break;
            case InputEventMouseButton button:
                Press(Page, button);
                break;
            case InputEventPanGesture pan:
                Vector2 over = Place(pan.Position);
                Vector2 pixels = pan.Delta / PAN;
                Page.Wheel(over.X, over.Y, pixels.X, pixels.Y, WheelUnit.Pixels, ModifiersOf(pan));
                break;
            case InputEventKey key:
                Type(Page, key);
                break;
            default:
                return;
        }
        AcceptEvent();
    }

    public override bool _HasPoint(Vector2 point)
    {
        Vector2 at = Place(point);
        return Page != null && (_pressed > 0 || Page.AlphaAt(at.X, at.Y) != 0);
    }

    public override void _Notification(int what)
    {
        switch ((long)what)
        {
            case NotificationFocusEnter:
                Page?.SetFocused(true);
                SetInputMethod(true);
                break;
            case NotificationFocusExit:
                SetInputMethod(false);
                Compose("", 0, 0);
                Page?.SetFocused(false);
                break;
            case NotificationMouseExit when _pressed == 0:
                Page?.PointerLeave();
                break;
            case NotificationApplicationFocusIn when HasFocus():
                Page?.SetFocused(true);
                break;
            case NotificationApplicationFocusOut when HasFocus():
                Page?.SetFocused(false);
                break;
            case NotificationVisibilityChanged:
                Page?.SetVisible(IsVisibleInTree());
                break;
            case NotificationPredelete:
                try
                {
                    Close();
                }
                catch (EmbedException e) when (e.Status == Status.Busy)
                {
                    // (Freed by a function that the page is calling: it is once that is over.)
                    CancelFree();
                    QueueFree();
                }
                break;
            case NotificationOsImeUpdate when HasFocus():
                Vector2I selected = DisplayServer.ImeGetSelection();
                Compose(DisplayServer.ImeGetText(), selected.X, selected.Y);
                break;
        }
    }

    /// <summary>The place on the page, in its CSS pixels, of a point of this control.</summary>
    private Vector2 Place(Vector2 point) =>
        new(point.X * _size.Item1 / Math.Max(1, Size.X), point.Y * _size.Item2 / Math.Max(1, Size.Y));

    private void Press(View view, InputEventMouseButton button)
    {
        Vector2 at = Place(button.Position);
        Modifiers modifiers = ModifiersOf(button);
        PointerButton which;
        switch (button.ButtonIndex)
        {
            case MouseButton.Left:
                which = PointerButton.Left;
                break;
            case MouseButton.Right:
                which = PointerButton.Right;
                break;
            case MouseButton.Middle:
                which = PointerButton.Middle;
                break;
            case MouseButton.WheelUp:
            case MouseButton.WheelDown:
            case MouseButton.WheelLeft:
            case MouseButton.WheelRight:
                if (button.Pressed)
                {
                    // (A wheel without fine steps gives no factor.)
                    float notches = button.Factor > 0 ? button.Factor : 1;
                    float dx = button.ButtonIndex == MouseButton.WheelRight ? notches
                        : button.ButtonIndex == MouseButton.WheelLeft ? -notches : 0;
                    float dy = button.ButtonIndex == MouseButton.WheelDown ? notches
                        : button.ButtonIndex == MouseButton.WheelUp ? -notches : 0;
                    view.Wheel(at.X, at.Y, dx, dy, WheelUnit.Notches, modifiers);
                }
                return;
            default:
                return;
        }
        if (button.Pressed)
        {
            _pressed++;
            view.PointerDown(at.X, at.Y, which, modifiers);
        }
        else
        {
            _pressed = Math.Max(0, _pressed - 1);
            view.PointerUp(at.X, at.Y, which, modifiers);
            if (_pressed == 0 && !_HasPoint(button.Position))
            {
                view.PointerLeave();
            }
        }
    }

    private void Type(View view, InputEventKey key)
    {
        uint place = Places.TryGetValue(key.PhysicalKeycode, out uint known) ? known : 0;
        Modifiers modifiers = ModifiersOf(key);
        if (!key.Pressed)
        {
            view.KeyUp(place, modifiers);
            return;
        }
        // (Control with Alt is AltGr, which types.)
        bool shortcut = key.MetaPressed || (key.CtrlPressed && !key.AltPressed);
        string? text = shortcut ? LetterOf(key.Keycode) : TextOf(key.Unicode);
        if (key.PhysicalKeycode == Key.None && text != null && !shortcut)
        {
            // What an input method ends with, which takes the place of what it composed.
            view.Text(text);
            return;
        }
        bool pastes = key.PhysicalKeycode == Key.Insert
            ? modifiers == Modifiers.Shift
            : text == "v" && (OS.HasFeature("macos") ? key.MetaPressed : shortcut && !key.MetaPressed);
        if (pastes)
        {
            view.SetClipboard(DisplayServer.ClipboardGet());
        }
        view.KeyDown(place, modifiers, text, key.Echo);
    }

    private static string? TextOf(long character) =>
        character >= ' ' && character <= 0x10FFFF && (character < 0xD800 || character > 0xDFFF)
            ? char.ConvertFromUtf32((int)character)
            : null;

    /// <summary>What a key of the user's keyboard is named by, "c": a Keycode is its character for these.</summary>
    private static string? LetterOf(Key key) =>
        (long)key > ' ' && (long)key < 127 ? ((char)key).ToString().ToLowerInvariant() : null;

    private static Modifiers ModifiersOf(InputEventWithModifiers e) =>
        (e.ShiftPressed ? Modifiers.Shift : 0) | (e.CtrlPressed ? Modifiers.Control : 0)
            | (e.AltPressed ? Modifiers.Alt : 0) | (e.MetaPressed ? Modifiers.Super : 0);

    /// <summary>The input method is on while a field of the page is typed in, its window under the caret.</summary>
    private void SetInputMethod(bool focused)
    {
        bool typing = focused && _caret.Value == 1 && DisplayServer.HasFeature(DisplayServer.Feature.Ime);
        if (!typing && !_inputMethod)
        {
            // It may be on for another control.
            return;
        }
        _inputMethod = typing;
        Window window = GetWindow();
        window.SetImeActive(typing);
        if (typing)
        {
            var under = new Vector2(_caret.X * Size.X / _size.Item1, (_caret.Y + _caret.Height) * Size.Y / _size.Item2);
            window.SetImePosition((Vector2I)(ToWindow() * under));
        }
    }

    private void Compose(string text, int start, int length)
    {
        if (text != _composed)
        {
            _composed = text;
            start = Math.Clamp(start, 0, text.Length);
            Page?.Compose(text, start, Math.Clamp(start + length, start, text.Length));
        }
    }

    private static CursorShape ShapeOf(string name) => name switch
    {
        "pointer" => CursorShape.PointingHand,
        "text" or "vertical-text" => CursorShape.Ibeam,
        "crosshair" or "cell" => CursorShape.Cross,
        "wait" => CursorShape.Wait,
        "progress" => CursorShape.Busy,
        "help" => CursorShape.Help,
        "grabbing" => CursorShape.Drag,
        "grab" => CursorShape.CanDrop,
        "no-drop" or "not-allowed" => CursorShape.Forbidden,
        "move" or "all-scroll" => CursorShape.Move,
        "col-resize" => CursorShape.Hsplit,
        "row-resize" => CursorShape.Vsplit,
        "ns-resize" or "n-resize" or "s-resize" => CursorShape.Vsize,
        "ew-resize" or "e-resize" or "w-resize" => CursorShape.Hsize,
        "nesw-resize" or "ne-resize" or "sw-resize" => CursorShape.Bdiagsize,
        "nwse-resize" or "nw-resize" or "se-resize" => CursorShape.Fdiagsize,
        _ => CursorShape.Arrow,
    };

    // ---- Keys, by their place on a US keyboard. ----

    private static Dictionary<Key, uint>? _places;

    private static Dictionary<Key, uint> Places => _places ??= MakePlaces();

    private static Dictionary<Key, uint> MakePlaces()
    {
        var places = new Dictionary<Key, uint>
        {
            [Key.Escape] = Keys.FromName("Escape"),
            [Key.Tab] = Keys.FromName("Tab"),
            [Key.Backspace] = Keys.FromName("Backspace"),
            [Key.Enter] = Keys.FromName("Enter"),
            [Key.KpEnter] = Keys.FromName("NumpadEnter"),
            [Key.Insert] = Keys.FromName("Insert"),
            [Key.Delete] = Keys.FromName("Delete"),
            [Key.Pause] = Keys.FromName("Pause"),
            [Key.Print] = Keys.FromName("PrintScreen"),
            [Key.Home] = Keys.FromName("Home"),
            [Key.End] = Keys.FromName("End"),
            [Key.Left] = Keys.FromName("ArrowLeft"),
            [Key.Up] = Keys.FromName("ArrowUp"),
            [Key.Right] = Keys.FromName("ArrowRight"),
            [Key.Down] = Keys.FromName("ArrowDown"),
            [Key.Pageup] = Keys.FromName("PageUp"),
            [Key.Pagedown] = Keys.FromName("PageDown"),
            [Key.Shift] = Keys.FromName("ShiftLeft"),
            [Key.Ctrl] = Keys.FromName("ControlLeft"),
            [Key.Meta] = Keys.FromName("MetaLeft"),
            [Key.Alt] = Keys.FromName("AltLeft"),
            [Key.Capslock] = Keys.FromName("CapsLock"),
            [Key.Numlock] = Keys.FromName("NumLock"),
            [Key.Scrolllock] = Keys.FromName("ScrollLock"),
            [Key.Menu] = Keys.FromName("ContextMenu"),
            [Key.KpMultiply] = Keys.FromName("NumpadMultiply"),
            [Key.KpDivide] = Keys.FromName("NumpadDivide"),
            [Key.KpSubtract] = Keys.FromName("NumpadSubtract"),
            [Key.KpPeriod] = Keys.FromName("NumpadDecimal"),
            [Key.KpAdd] = Keys.FromName("NumpadAdd"),
            [Key.Space] = Keys.FromName("Space"),
            [Key.Apostrophe] = Keys.FromName("Quote"),
            [Key.Comma] = Keys.FromName("Comma"),
            [Key.Minus] = Keys.FromName("Minus"),
            [Key.Period] = Keys.FromName("Period"),
            [Key.Slash] = Keys.FromName("Slash"),
            [Key.Semicolon] = Keys.FromName("Semicolon"),
            [Key.Equal] = Keys.FromName("Equal"),
            [Key.Bracketleft] = Keys.FromName("BracketLeft"),
            [Key.Backslash] = Keys.FromName("Backslash"),
            [Key.Bracketright] = Keys.FromName("BracketRight"),
            [Key.Quoteleft] = Keys.FromName("Backquote"),
        };
        for (int i = 0; i < 26; i++)
        {
            places[Key.A + i] = Keys.FromName("Key" + (char)('A' + i));
        }
        for (int i = 0; i < 10; i++)
        {
            places[Key.Key0 + i] = Keys.FromName("Digit" + i);
            places[Key.Kp0 + i] = Keys.FromName("Numpad" + i);
        }
        for (int i = 0; i < 24; i++)
        {
            places[Key.F1 + i] = Keys.FromName("F" + (i + 1));
        }
        return places;
    }
}
