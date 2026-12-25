// A platform for Avalonia with no screen, no Dock icon and no focus to take: its windows are composed into memory by
// Avalonia's own renderer, and what a mouse or a keyboard says enters where the platforms' does. (Avalonia.Headless does
// the like, in a package of its own.)
using System.Diagnostics;
using System.Reflection;
using System.Runtime.InteropServices;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Platform;
using Avalonia.Controls.Platform.Surfaces;
using Avalonia.Input;
using Avalonia.Input.Platform;
using Avalonia.Input.Raw;
using Avalonia.Input.TextInput;
using Avalonia.Platform;
using Avalonia.Rendering;
using Avalonia.Rendering.Composition;
using Avalonia.Threading;

/// <summary>The platform, and the loop an application would be in.</summary>
sealed class OffScreen : IWindowingPlatform, ICursorFactory
{
    private static readonly OffScreen PLATFORM = new();

    /// <summary>How many times the dispatcher was given something to do.</summary>
    public static int Signals { get; private set; }

    public static Compositor Compositor { get; private set; } = null!;

    public static void Start<TApplication>() where TApplication : Application, new() =>
        AppBuilder.Configure<TApplication>()
            .UseStandardRuntimePlatformSubsystem()
            .UseSkia()
            .UseWindowingSubsystem(Bind, "off screen")
            .SetupWithoutStarting();

    /// <summary>Runs the application's loop until something is so; false when that takes too long.</summary>
    public static bool Until(Func<bool> so, double seconds = 30)
    {
        var frame = new DispatcherFrame();
        var time = Stopwatch.StartNew();
        bool answer = false;
        var timer = new DispatcherTimer(TimeSpan.FromMilliseconds(4), DispatcherPriority.Background, (_, _) =>
        {
            answer = answer || so();
            frame.Continue = !answer && time.Elapsed.TotalSeconds < seconds;
        });
        timer.Start();
        Dispatcher.UIThread.PushFrame(frame);
        timer.Stop();
        return answer;
    }

    /// <summary>Runs it for a time, asking nothing of it.</summary>
    public static void Rest(double seconds)
    {
        var frame = new DispatcherFrame();
        DispatcherTimer.RunOnce(() => frame.Continue = false, TimeSpan.FromSeconds(seconds));
        Dispatcher.UIThread.PushFrame(frame);
    }

    private static void Bind()
    {
        var dispatcher = new ManagedDispatcherImpl(null);
        dispatcher.Signaled += () => Signals++;
        bool mac = OperatingSystem.IsMacOS();
        AvaloniaLocator.CurrentMutable
            .Bind<IDispatcherImpl>().ToConstant(dispatcher)
            .Bind<IWindowingPlatform>().ToConstant(PLATFORM)
            .Bind<ICursorFactory>().ToConstant(PLATFORM)
            .Bind<IPlatformSettings>().ToConstant(new DefaultPlatformSettings())
            .Bind<PlatformHotkeyConfiguration>()
            .ToConstant(new PlatformHotkeyConfiguration(mac ? KeyModifiers.Meta : KeyModifiers.Control))
            .Bind<IKeyboardDevice>().ToConstant(new KeyboardDevice())
            .Bind<IRenderTimer>().ToConstant(new DefaultRenderTimer(60));
        Compositor = new Compositor(null);
    }

    public IWindowImpl CreateWindow() => DispatchProxy.Create<IWindowImpl, OffScreenWindow>();

    public IWindowImpl CreateEmbeddableWindow() => throw new NotSupportedException();

    public ITopLevelImpl CreateEmbeddableTopLevel() => throw new NotSupportedException();

    public ITrayIconImpl? CreateTrayIcon() => null;

    public ICursorImpl GetCursor(StandardCursorType type) => new NamedCursor(type);

    public ICursorImpl CreateCursor(IBitmapImpl cursor, PixelPoint hotSpot) => throw new NotSupportedException();
}

sealed record NamedCursor(StandardCursorType Type) : ICursorImpl
{
    public void Dispose()
    {
    }
}

/// <summary>A window of this platform: Avalonia sets most of what it is told, and reads it back.</summary>
class OffScreenWindow : DispatchProxy, IFramebufferPlatformSurface, ITextInputMethodImpl
{
    private static readonly MouseDevice MOUSE = new();
    private static readonly IKeyboardDevice KEYBOARD = AvaloniaLocator.Current.GetRequiredService<IKeyboardDevice>();

    private readonly Dictionary<string, object?> _told = [];
    private readonly MemoryClipboard _clipboard = new();
    private Size _size = new(480, 400);
    private double _scale = 1;
    private RawInputModifiers _held;
    private IInputRoot? _root;
    private byte[] _picture = [];
    private PixelSize _pixels;

    public static OffScreenWindow Of(Window window) => (OffScreenWindow)(object)window.PlatformImpl!;

    // ---- What a person would see. ----

    /// <summary>How many times the window was drawn.</summary>
    public int Frames { get; private set; }

    public StandardCursorType? Cursor { get; private set; }

    public TextInputMethodClient? InputMethodClient { get; private set; }

    /// <summary>Where the input method's own window would be.</summary>
    public Rect InputMethodPlace { get; private set; }

    public string? Clipboard
    {
        get => _clipboard.Text;
        set => _clipboard.Text = value;
    }

    public PixelSize Pixels => _pixels;

    /// <summary>A pixel of the window, as 0xRRGGBB.</summary>
    public int Colour(int x, int y)
    {
        lock (this)
        {
            return x < _pixels.Width && y < _pixels.Height
                ? BitConverter.ToInt32(_picture, (y * _pixels.Width + x) * 4) & 0xFFFFFF
                : -1;
        }
    }

    public void Save(string png)
    {
        lock (this)
        {
            using var bitmap = new Avalonia.Media.Imaging.Bitmap(PixelFormats.Bgra8888, AlphaFormat.Premul,
                Marshal.UnsafeAddrOfPinnedArrayElement(_picture, 0), _pixels, new Vector(96, 96), _pixels.Width * 4);
            bitmap.Save(png);
        }
    }

    // ---- What a person would do. ----

    public void Scale(double scale)
    {
        _scale = scale;
        Told<Action<double>>("ScalingChanged")?.Invoke(scale);
        Told<Action<Size, WindowResizeReason>>("Resized")?.Invoke(_size, WindowResizeReason.DpiChange);
    }

    public void Resize(double width, double height)
    {
        _size = new Size(width, height);
        Told<Action<Size, WindowResizeReason>>("Resized")?.Invoke(_size, WindowResizeReason.User);
    }

    public void Activate(bool active)
    {
        Told<Action>(active ? "Activated" : "Deactivated")?.Invoke();
        if (!active)
        {
            Told<Action>("LostFocus")?.Invoke();
        }
    }

    public void Move(double x, double y) => Mouse(RawPointerEventType.Move, x, y);

    public void Press(double x, double y, bool right = false)
    {
        _held |= right ? RawInputModifiers.RightMouseButton : RawInputModifiers.LeftMouseButton;
        Mouse(right ? RawPointerEventType.RightButtonDown : RawPointerEventType.LeftButtonDown, x, y);
    }

    public void Release(double x, double y, bool right = false)
    {
        _held &= ~(right ? RawInputModifiers.RightMouseButton : RawInputModifiers.LeftMouseButton);
        Mouse(right ? RawPointerEventType.RightButtonUp : RawPointerEventType.LeftButtonUp, x, y);
    }

    public void Click(double x, double y)
    {
        Move(x, y);
        Press(x, y);
        Release(x, y);
    }

    /// <summary>The system takes the mouse away.</summary>
    public void LoseCapture()
    {
        _held = RawInputModifiers.None;
        MOUSE.TryGetPointer(null!)!.Capture(null);
    }

    public void Wheel(double x, double y, Vector delta) =>
        Give(new RawMouseWheelEventArgs(MOUSE, Now(), _root!, new Point(x, y), delta, _held));

    /// <summary>A key goes down and up; the platforms make a text of it when nothing took it.</summary>
    public bool Key(Key key, PhysicalKey place, string? symbol, RawInputModifiers held = RawInputModifiers.None,
        int times = 1)
    {
        bool taken = false;
        for (int i = 0; i < times; i++)
        {
            taken = Give(new RawKeyEventArgs(KEYBOARD, Now(), _root!, RawKeyEventType.KeyDown, key, held, place, symbol));
            if (!taken && symbol != null)
            {
                Text(symbol);
            }
        }
        Give(new RawKeyEventArgs(KEYBOARD, Now(), _root!, RawKeyEventType.KeyUp, key, held, place, symbol));
        return taken;
    }

    public void Text(string text) => Give(new RawTextInputEventArgs(KEYBOARD, Now(), _root!, text));

    private void Mouse(RawPointerEventType type, double x, double y) =>
        Give(new RawPointerEventArgs(MOUSE, Now(), _root!, type, new Point(x, y), _held));

    private bool Give(RawInputEventArgs e)
    {
        Told<Action<RawInputEventArgs>>("Input")?.Invoke(e);
        return e.Handled;
    }

    private static ulong Now() => (ulong)Environment.TickCount64;

    // ---- What Avalonia asks of a window. ----

    private T? Told<T>(string name) where T : class => _told.GetValueOrDefault(name) as T;

    protected override object? Invoke(MethodInfo? method, object?[]? args)
    {
        string name = method!.Name;
        if (name.StartsWith("set_"))
        {
            _told[name[4..]] = args![0];
            return null;
        }
        switch (name)
        {
            case "get_ClientSize":
                return _size;
            case "get_RenderScaling" or "get_DesktopScaling":
                return _scale;
            case "get_Surfaces":
                return new object[] { this };
            case "get_Compositor":
                return OffScreen.Compositor;
            // (Avalonia asks what is under the pointer again when something moves, from its place on the screen.)
            case "PointToScreen":
                return PixelPoint.FromPoint((Point)args![0]!, _scale);
            case "PointToClient":
                return ((PixelPoint)args![0]!).ToPoint(_scale);
            case "SetInputRoot":
                _root = (IInputRoot)args![0]!;
                return null;
            case "SetCursor":
                Cursor = (args![0] as NamedCursor)?.Type;
                return null;
            case "Resize":
                _size = (Size)args![0]!;
                Told<Action<Size, WindowResizeReason>>("Resized")?.Invoke(_size, (WindowResizeReason)args[1]!);
                return null;
            case "Show" when args![0] is true:
            case "Activate":
                Activate(true);
                return null;
            case "Dispose":
                Told<Action>("Closed")?.Invoke();
                return null;
            case "TryGetFeature":
                return args![0] is Type type && type == typeof(IClipboard) ? _clipboard
                    : args[0] is Type other && other == typeof(ITextInputMethodImpl) ? this
                    : null;
        }
        if (name.StartsWith("get_") && _told.TryGetValue(name[4..], out object? told))
        {
            return told;
        }
        Type answer = method.ReturnType;
        return answer.IsValueType && answer != typeof(void) ? Activator.CreateInstance(answer) : null;
    }

    IFramebufferRenderTarget IFramebufferPlatformSurface.CreateFramebufferRenderTarget() =>
        new FuncFramebufferRenderTarget(() =>
        {
            PixelSize size = PixelSize.FromSize(_size, _scale);
            byte[] drawn = GC.AllocateArray<byte>(size.Width * size.Height * 4, pinned: true);
            return new LockedFramebuffer(Marshal.UnsafeAddrOfPinnedArrayElement(drawn, 0), size, size.Width * 4,
                new Vector(96, 96) * _scale, PixelFormat.Bgra8888, () =>
                {
                    lock (this)
                    {
                        (_picture, _pixels) = (drawn, size);
                        Frames++;
                    }
                });
        });

    void ITextInputMethodImpl.SetClient(TextInputMethodClient? client) => InputMethodClient = client;

    void ITextInputMethodImpl.SetCursorRect(Rect rect) => InputMethodPlace = rect;

    void ITextInputMethodImpl.SetOptions(TextInputOptions options)
    {
    }

    void ITextInputMethodImpl.Reset()
    {
    }
}

/// <summary>A clipboard of the check's own: the user's is not touched.</summary>
sealed class MemoryClipboard : IClipboard
{
    public string? Text { get; set; }

    public Task<string?> GetTextAsync() => Task.FromResult(Text);

    public Task SetTextAsync(string? text)
    {
        Text = text;
        return Task.CompletedTask;
    }

    public Task ClearAsync() => SetTextAsync(null);

    public Task SetDataObjectAsync(IDataObject data) => throw new NotSupportedException();

    public Task<string[]> GetFormatsAsync() => throw new NotSupportedException();

    public Task<object?> GetDataAsync(string format) => throw new NotSupportedException();
}
