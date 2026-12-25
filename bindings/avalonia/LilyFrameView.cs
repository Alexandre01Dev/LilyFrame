// LilyFrame in Avalonia: a page as a control among the others, over the two files of bindings/csharp. What the page shares
// with a view model is in PageBindings.cs.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Collections;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Input.TextInput;
using Avalonia.Interactivity;
using Avalonia.Logging;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using Avalonia.Metadata;
using Avalonia.Platform;
using Avalonia.Rendering;
using Avalonia.Threading;

namespace LilyFrame.Embed;

/// <summary>
/// Shows a page of the application's own, in Froglet or in HTML, bound to a view model by the <see cref="Bind"/> and the
/// <see cref="Define"/> written inside it. The page starts when the control is first seen in a window, and ends when it
/// leaves it; back in one, it starts anew. To keep the page, hide the control instead (<see cref="Visual.IsVisible"/>).
/// Or a page of the web, by its address: it is bound to what an <see cref="Allow"/> names for its site.
/// </summary>
/// <remarks>
/// It belongs to Avalonia's thread, as any control. With the focus it takes all keys but Control+Tab, which goes to the
/// next control; the application's KeyBindings and HotKeys come before the page.
/// </remarks>
public class LilyFrameView : Control, ICustomHitTest
{
    public static readonly StyledProperty<string?> SourceProperty =
        AvaloniaProperty.Register<LilyFrameView, string?>(nameof(Source));

    public static readonly StyledProperty<string?> HtmlProperty =
        AvaloniaProperty.Register<LilyFrameView, string?>(nameof(Html));

    public static readonly StyledProperty<bool> WatchProperty =
        AvaloniaProperty.Register<LilyFrameView, bool>(nameof(Watch));

    public static readonly StyledProperty<bool> TransparentProperty =
        AvaloniaProperty.Register<LilyFrameView, bool>(nameof(Transparent));

    public static readonly StyledProperty<bool> HasScriptsProperty =
        AvaloniaProperty.Register<LilyFrameView, bool>(nameof(HasScripts), true);

    public static readonly StyledProperty<Grants> GrantsProperty =
        AvaloniaProperty.Register<LilyFrameView, Grants>(nameof(Grants));

    public static readonly StyledProperty<bool> IsThreadedProperty =
        AvaloniaProperty.Register<LilyFrameView, bool>(nameof(IsThreaded));

    public static readonly DirectProperty<LilyFrameView, Page?> PageProperty =
        AvaloniaProperty.RegisterDirect<LilyFrameView, Page?>(nameof(Page), view => view.Page);

    public static readonly DirectProperty<LilyFrameView, string> TitleProperty =
        AvaloniaProperty.RegisterDirect<LilyFrameView, string>(nameof(Title), view => view.Title);

    public static readonly DirectProperty<LilyFrameView, string> AddressProperty =
        AvaloniaProperty.RegisterDirect<LilyFrameView, string>(nameof(Address), view => view.Address);

    public static readonly DirectProperty<LilyFrameView, bool> CanGoBackProperty =
        AvaloniaProperty.RegisterDirect<LilyFrameView, bool>(nameof(CanGoBack), view => view.CanGoBack);

    public static readonly DirectProperty<LilyFrameView, bool> CanGoForwardProperty =
        AvaloniaProperty.RegisterDirect<LilyFrameView, bool>(nameof(CanGoForward), view => view.CanGoForward);

    private const double FRAME = 1 / 60.0;

    private readonly DispatcherTimer _timer = new(DispatcherPriority.Input);
    private readonly HashSet<PhysicalKey> _keys = [];
    private readonly InputMethodClient _inputMethod;
    private readonly Action _awake;

    private Page? _page;
    /// <summary>The page died or never was: nothing starts it again but Reload, or another page.</summary>
    private bool _over;
    private bool _frameAsked;
    private (int Width, int Height, float Scale) _size;
    private bool _visible;
    private WriteableBitmap? _bitmap;
    /// <summary>What the bitmap is on the screen, in the control's units.</summary>
    private Size _shown;
    /// <summary>Which picture of this page the bitmap holds: none yet when it is still that of the page before.</summary>
    private Frame _picture;
    private string _title = "";
    private string _address = "";
    private bool _canGoBack;
    private bool _canGoForward;
    private uint _buttons;

    static LilyFrameView()
    {
        FocusableProperty.OverrideDefaultValue<LilyFrameView>(true);
        ClipToBoundsProperty.OverrideDefaultValue<LilyFrameView>(true);
        TextInputMethodClientRequestedEvent.AddClassHandler<LilyFrameView>((view, e) =>
            e.Client = view._inputMethod.IsTyping ? view._inputMethod : null);
    }

    public LilyFrameView()
    {
        _inputMethod = new InputMethodClient(this);
        _awake = Awake;
        _timer.Tick += (_, _) => Turn();
        Bindings.ForEachItem(Join, Leave, () => { });
        // Avalonia tells neither IsEffectivelyVisible nor a new scale to a control, but lays it out again after both.
        LayoutUpdated += (_, _) => Fit();
        ActualThemeVariantChanged += (_, _) => Give(page => page.SetColorScheme(Scheme));
    }

    /// <summary>"ui/hud.fletx", "ui/menu.html", or a folder with an app.fletx, index.fletx or index.html. Its folder is
    /// all of the disk that the page reads. A relative path starts at the program's folder. Or a page of the web, by its
    /// address: "https://example.com". A change starts the page anew, as one of any property below does.</summary>
    public string? Source
    {
        get => GetValue(SourceProperty);
        set => SetValue(SourceProperty, value);
    }

    /// <summary>A page of HTML given as text, which has no folder. It goes before <see cref="Source"/>.</summary>
    public string? Html
    {
        get => GetValue(HtmlProperty);
        set => SetValue(HtmlProperty, value);
    }

    /// <summary>
    /// Development: the page is loaded again when its files are saved, its values kept, and its mistakes are told on the
    /// error stream and in Avalonia's log, as "file:line:column: message". A relative <see cref="Source"/> is then looked
    /// for above the program's folder first: the project's own files are there, and a build's copies beside the program.
    /// </summary>
    public bool Watch
    {
        get => GetValue(WatchProperty);
        set => SetValue(WatchProperty, value);
    }

    /// <summary>What the page does not paint shows what is under the control, and leaves it the pointer; else it is
    /// white.</summary>
    public bool Transparent
    {
        get => GetValue(TransparentProperty);
        set => SetValue(TransparentProperty, value);
    }

    /// <summary>Whether the page's scripts run.</summary>
    public bool HasScripts
    {
        get => GetValue(HasScriptsProperty);
        set => SetValue(HasScriptsProperty, value);
    }

    /// <summary>What the page may reach beyond its folder: nothing by default.</summary>
    public Grants Grants
    {
        get => GetValue(GrantsProperty);
        set => SetValue(GrantsProperty, value);
    }

    /// <summary>
    /// Whether a thread of the library's runs the page, so that a slow page does not slow the application. The
    /// functions given to the page then run on that thread, where nothing of Avalonia's may be touched, and which may
    /// not wait for Avalonia's: that one waits for them when it takes something back. A <see cref="Define"/>'s Command
    /// still runs on it. Without, all is on Avalonia's thread, which needs 1 MiB of free stack, and 2 MiB for a page of
    /// <see cref="Html"/> with scripts: with less, <see cref="LoadFailed"/> says so.
    /// </summary>
    public bool IsThreaded
    {
        get => GetValue(IsThreadedProperty);
        set => SetValue(IsThreadedProperty, value);
    }

    /// <summary>What the page shares with the control's DataContext: each a <see cref="Bind"/> or a
    /// <see cref="Define"/>; and each site that has some of it, an <see cref="Allow"/>.</summary>
    [Content]
    public AvaloniaList<PageBinding> Bindings { get; } = new() { ResetBehavior = ResetBehavior.Remove };

    /// <summary>The page, to set its values and call its functions; none while the control is not in a window. It is
    /// the control's, which updates, polls and disposes it.</summary>
    public Page? Page => _page;

    /// <summary>The page's title.</summary>
    public string Title => _title;

    /// <summary>The address of the page of the web in the picture, whatever the page says of itself: show it to the user.
    /// Empty for a page of the application's own.</summary>
    public string Address => _address;

    /// <summary>Whether <see cref="GoBack"/> has a page of the web to go to.</summary>
    public bool CanGoBack => _canGoBack;

    /// <summary>Whether <see cref="GoForward"/> has one.</summary>
    public bool CanGoForward => _canGoForward;

    /// <summary>
    /// There is a new <see cref="Page"/>: each time the control comes in a window, and after a change of what it shows.
    /// What is set, defined or called here is there when the page starts. (With <see cref="IsThreaded"/> it may be
    /// starting already: a function its first script calls is given by a <see cref="Define"/>.)
    /// </summary>
    public event EventHandler<Page>? Ready;

    /// <summary>The page is loaded and has started. Text: its title. Value: 1 when it is there again, its files saved.
    /// </summary>
    public event EventHandler<PageEvent>? PageLoaded;

    /// <summary>The page is not there. The message says why: for a mistake in it, the file, the line and the column; for an
    /// address, what is missing to show pages of the web (<see cref="Status.Unsupported"/>), or what went wrong.</summary>
    public event EventHandler<EmbedException>? LoadFailed;

    /// <summary>A fault ended the page: the control is empty until <see cref="Reload"/>, or another page. Text: which.
    /// </summary>
    public event EventHandler<PageEvent>? PageDied;

    /// <summary>Text: the JSON the page gave to lilyframe.postMessage.</summary>
    public event EventHandler<PageEvent>? MessageReceived;

    /// <summary>Text: the title.</summary>
    public event EventHandler<PageEvent>? TitleChanged;

    /// <summary>The user follows a link out of the page's site, which opens nothing by itself. Text: a web or mail
    /// address, chosen by the page.</summary>
    public event EventHandler<PageEvent>? OpenRequested;

    /// <summary>The page went to another of its site. Text: its address there. A page of the web is on its way to another,
    /// of any site: the whole address, which <see cref="Address"/> has once it is there.</summary>
    public event EventHandler<PageEvent>? Navigated;

    /// <summary>Text: a line of the page's console. Value: 0 log, 1 warning, 2 error.</summary>
    public event EventHandler<PageEvent>? ConsoleWritten;

    /// <summary>Starts the page anew.</summary>
    public void Reload()
    {
        End();
        _over = false;
        Fit();
        if (_page == null)
        {
            Clear();
        }
    }

    // The user's buttons for pages of the web: Command="{Binding #Site.GoBack}".

    public void GoBack() => Go(Step.Back);

    public void GoForward() => Go(Step.Forward);

    /// <summary>Asks for the page of the web there again. (<see cref="Reload"/> starts anew, with
    /// <see cref="Source"/>.)</summary>
    public void Refresh() => Go(Step.Reload);

    /// <summary>Gives up the page of the web on its way.</summary>
    public void Stop() => Go(Step.Stop);

    private void Go(Step where) => Give(page => page.Go(where));

    /// <summary>The text of the system's clipboard, asked for when the user pastes and at no other time.</summary>
    protected virtual async Task<string?> ReadClipboardAsync() =>
        TopLevel.GetTopLevel(this)?.Clipboard is { } clipboard ? await clipboard.GetTextAsync() : null;

    /// <summary>Puts in the system's clipboard what the user copied or cut in the page.</summary>
    protected virtual async Task WriteClipboardAsync(string text)
    {
        if (TopLevel.GetTopLevel(this)?.Clipboard is { } clipboard)
        {
            await clipboard.SetTextAsync(text);
        }
    }

    // ---- The page's life. ----

    protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
    {
        base.OnAttachedToVisualTree(e);
        _over = false;
        if (e.Root is Window window)
        {
            window.PropertyChanged += OnWindowChanged;
        }
    }

    protected override void OnDetachedFromVisualTree(VisualTreeAttachmentEventArgs e)
    {
        base.OnDetachedFromVisualTree(e);
        if (e.Root is Window window)
        {
            window.PropertyChanged -= OnWindowChanged;
        }
        End();
        Clear();
    }

    protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
    {
        base.OnPropertyChanged(change);
        if (change.Property == SourceProperty || change.Property == HtmlProperty || change.Property == WatchProperty
            || change.Property == TransparentProperty || change.Property == HasScriptsProperty
            || change.Property == GrantsProperty || change.Property == IsThreadedProperty)
        {
            Reload();
        }
    }

    private void OnWindowChanged(object? sender, AvaloniaPropertyChangedEventArgs change)
    {
        if (change.Property == Window.WindowStateProperty || change.Property == IsVisibleProperty)
        {
            Fit();
        }
        else if (change.Property == WindowBase.IsActiveProperty)
        {
            Give(page => page.SetFocused(HasKeyboard));
        }
    }

    private bool HasPage => Html != null || !string.IsNullOrEmpty(Source);

    private bool HasKeyboard => IsFocused && TopLevel.GetTopLevel(this) is not Window { IsActive: false };

    /// <summary>The scheme of the control's theme, which Avalonia takes away with its parent.</summary>
    private ColorScheme Scheme =>
        ActualThemeVariant is { } theme && (PlatformThemeVariant?)theme == PlatformThemeVariant.Dark
            ? ColorScheme.Dark
            : ColorScheme.Light;

    /// <summary>Tells the page its size, its scale and whether it is seen, where they changed; starts it when it is
    /// first seen.</summary>
    private void Fit()
    {
        if (TopLevel.GetTopLevel(this) is not { } root || Design.IsDesignMode || !HasPage)
        {
            return;
        }
        bool visible = IsEffectivelyVisible && root is not Window { WindowState: WindowState.Minimized };
        if (_page == null)
        {
            if (visible && !_over && Bounds is { Width: > 0, Height: > 0 })
            {
                Start(SizeAt(root.RenderScaling));
            }
            return;
        }
        (int, int, float) size = SizeAt(root.RenderScaling);
        if (size != _size)
        {
            _size = size;
            Give(page => page.Resize(_size.Width, _size.Height, _size.Scale));
        }
        if (visible != _visible)
        {
            _visible = visible;
            Give(page => page.SetVisible(visible));
        }
    }

    /// <summary>The smallest size in whole CSS pixels, which is all that the library takes, whose picture covers the
    /// control at the screen's scale: what is past the control is not drawn.</summary>
    private (int Width, int Height, float Scale) SizeAt(double scale)
    {
        scale = Math.Clamp(scale, 0.25, 8);
        Machine machine = Library.Machine;
        int width = Whole(Bounds.Width, machine.MaxSide);
        int height = Whole(Bounds.Height, Math.Min(machine.MaxSide, machine.MaxPixels / (width * scale + 1)));
        return (width, height, (float)scale);

        int Whole(double length, double most) => Math.Max(1, (int)Math.Min(
            Math.Ceiling((Math.Round(length * scale) - 0.5) / scale), Math.Floor(most / scale)));
    }

    private void Start((int Width, int Height, float Scale) size)
    {
        var page = new Page(new ViewOptions
        {
            Width = size.Width,
            Height = size.Height,
            Scale = size.Scale,
            Transparent = Transparent,
            Scripts = HasScripts,
            Threaded = IsThreaded,
            Watch = Watch,
            Report = text => Report(this, text),
            Grants = Grants,
            ColorScheme = Scheme,
            Wake = () => Dispatcher.UIThread.Post(_awake, DispatcherPriority.Input),
        });
        _size = size;
        _visible = true;
        // The library takes a new view for one that has the keyboard.
        page.SetFocused(HasKeyboard);
        SetAndRaise(PageProperty, ref _page, page);
        foreach (PageBinding one in Bindings)
        {
            one.Begin(page);
        }
        try
        {
            if (Html != null)
            {
                page.LoadHtml(Html);
            }
            else
            {
                page.Show(Located());
            }
        }
        catch (EmbedException why)
        {
            Fail(why);
            return;
        }
        // Only now: the names and the types are checked against the page that was asked for.
        foreach (Bind value in Bindings.OfType<Bind>())
        {
            value.Start();
        }
        Ready?.Invoke(this, page);
    }

    private void Fail(EmbedException why)
    {
        End();
        _over = true;
        Clear();
        Report(this, why.Message);
        LoadFailed?.Invoke(this, why);
    }

    private string Located()
    {
        if (Page.IsAddress(Source!))
        {
            return Source!;
        }
        string program = AppContext.BaseDirectory;
        for (DirectoryInfo? above = Watch ? new DirectoryInfo(program).Parent : null; above != null; above = above.Parent)
        {
            string path = Path.GetFullPath(Source!, above.FullName);
            if (Path.Exists(path))
            {
                return path;
            }
        }
        return Path.GetFullPath(Source!, program);
    }

    private void Join(PageBinding one)
    {
        one.Beside = Bindings;
        if (_page != null)
        {
            one.Begin(_page);
            (one as Bind)?.Start();
        }
    }

    private void Leave(PageBinding one)
    {
        if (_page != null)
        {
            one.TakeBack();
            one.End();
        }
        one.Beside = [];
    }

    private void End()
    {
        if (_page is not { } page)
        {
            return;
        }
        foreach (PageBinding one in Bindings)
        {
            one.End();
        }
        SetAndRaise(PageProperty, ref _page, null);
        try
        {
            page.Dispose();
        }
        catch (EmbedException e) when (e.Status == Status.Busy)
        {
            // A function that the page is calling took the control away: the page ends once it has its answer.
            Dispatcher.UIThread.Post(page.Dispose);
        }
        _timer.Stop();
        // (A window that closes never gives the frame it was asked for.)
        _frameAsked = false;
        _picture = default;
        _buttons = 0;
        _keys.Clear();
        _inputMethod.Show(null);
        SetCurrentValue(CursorProperty, null);
    }

    /// <summary>Shows nothing. (Else the last picture of a page that ended stays, until the next one has its own.)
    /// </summary>
    private void Clear()
    {
        _bitmap?.Dispose();
        _bitmap = null;
        Locate();
        InvalidateVisual();
    }

    private void Locate()
    {
        SetAndRaise(CanGoBackProperty, ref _canGoBack, _page?.CanGoBack == true);
        SetAndRaise(CanGoForwardProperty, ref _canGoForward, _page?.CanGoForward == true);
        SetAndRaise(AddressProperty, ref _address, _page?.Address ?? "");
    }

    /// <summary>Tells the developer: on the error stream, and in Avalonia's log, which an IDE shows.</summary>
    internal static void Report(object source, string text)
    {
        Console.Error.WriteLine(text);
        Logger.TryGet(LogEventLevel.Error, LogArea.Control)?.Log(source, "{Text}", text);
    }

    /// <summary>Asks something of the page, when there is one. That a fault has just ended it is not for this to say
    /// (<see cref="PageDied"/> comes); what a page too slow has no room for is lost.</summary>
    private void Give(Action<Page> ask)
    {
        if (_page == null)
        {
            return;
        }
        try
        {
            ask(_page);
        }
        catch (EmbedException e) when (e.Status is Status.Panic or Status.TooMany)
        {
        }
    }

    // ---- Its turns, its words, its picture. ----

    private void Awake()
    {
        if (_page is { Threaded: false })
        {
            // Whatever comes until the window's next frame is one turn of the page.
            AskFrame();
        }
        else
        {
            Turn();
        }
    }

    private void AskFrame()
    {
        if (!_frameAsked && TopLevel.GetTopLevel(this) is { } root)
        {
            _frameAsked = true;
            root.RequestAnimationFrame(_ =>
            {
                _frameAsked = false;
                Turn();
            });
        }
    }

    private void Turn()
    {
        _timer.Stop();
        if (_page is not { } page)
        {
            return;
        }
        if (!page.Threaded)
        {
            double next = -1;
            try
            {
                Give(_ => page.Update(out next));
            }
            catch (EmbedException why) when (why.Status == Status.Unsupported)
            {
                // Avalonia's thread has too little stack left: it will not have more at the next frame.
                Fail(why);
                return;
            }
            if (_page != page)
            {
                // What it has just said or called took it away.
                return;
            }
            if (next >= FRAME)
            {
                _timer.Interval = TimeSpan.FromSeconds(Math.Min(next, 3600));
                _timer.Start();
            }
            else if (next >= 0)
            {
                AskFrame();
            }
        }
        for (var time = Stopwatch.StartNew(); _page == page && page.Poll(out PageEvent said);)
        {
            Hear(said);
            if (time.Elapsed.TotalSeconds >= FRAME)
            {
                // A page that never stops leaves Avalonia its own time: the rest is heard after it.
                Dispatcher.UIThread.Post(_awake, DispatcherPriority.Input);
                return;
            }
        }
    }

    private void Hear(PageEvent said)
    {
        switch (said.Kind)
        {
            case EventKind.Frame:
                Copy();
                break;
            case EventKind.Address:
                Renew();
                Locate();
                break;
            case EventKind.Loaded:
                // (The address of the page before may still be there: that one was another view's.)
                Locate();
                Entitle(said);
                PageLoaded?.Invoke(this, said);
                break;
            case EventKind.LoadFailed:
                if (_picture.Number == 0)
                {
                    Clear();
                }
                if (!Watch)
                {
                    Report(this, said.Text);
                }
                LoadFailed?.Invoke(this, new EmbedException(Status.LoadFailed, said.Text));
                break;
            case EventKind.Title:
                Entitle(said);
                break;
            case EventKind.Cursor:
                SetCurrentValue(CursorProperty, Cursors.Of(said.Text));
                break;
            case EventKind.Message:
                MessageReceived?.Invoke(this, said);
                break;
            case EventKind.Navigate:
                Renew();
                Navigated?.Invoke(this, said);
                break;
            case EventKind.Open:
                OpenRequested?.Invoke(this, said);
                break;
            case EventKind.Clipboard:
                _ = WriteClipboardAsync(said.Text);
                break;
            case EventKind.Caret:
                _inputMethod.Show(said.Value == 0 ? null : new Rect(said.X, said.Y, said.Width, said.Height));
                break;
            case EventKind.Console:
                ConsoleWritten?.Invoke(this, said);
                break;
            case EventKind.Call:
                string why = $"the page calls {said.Text.Split('=')[0]}, which nothing defines";
                Report(this, why);
                if (said.Value != 0)
                {
                    _page!.AnswerError(said.Value, why);
                }
                break;
            case EventKind.Dead:
                End();
                _over = true;
                Clear();
                PageDied?.Invoke(this, said);
                break;
        }
    }

    /// <summary>The site there is on its way to another page, or was: the next one starts with what the application has.
    /// </summary>
    private void Renew()
    {
        if (_page!.Address != "")
        {
            foreach (Bind value in Bindings.OfType<Bind>())
            {
                value.Renew();
            }
        }
    }

    private void Entitle(PageEvent said)
    {
        if (SetAndRaise(TitleProperty, ref _title, said.Text))
        {
            TitleChanged?.Invoke(this, said);
        }
    }

    /// <summary>Writes in the bitmap what changed of the picture; a new bitmap when its size did.</summary>
    private void Copy()
    {
        while (true)
        {
            Status status;
            if (_bitmap == null)
            {
                status = _page!.CopyPixels(IntPtr.Zero, 0, 0, 0, ref _picture);
            }
            else
            {
                using ILockedFramebuffer to = _bitmap.Lock();
                status = _page!.CopyPixels(to.Address, to.Size.Width, to.Size.Height, to.RowBytes, ref _picture);
            }
            if (status == Status.Nothing)
            {
                return;
            }
            if (status == Status.Ok)
            {
                break;
            }
            _bitmap?.Dispose();
            _bitmap = new WriteableBitmap(new PixelSize(_picture.Width, _picture.Height), new Vector(96, 96),
                PixelFormats.Bgra8888, AlphaFormat.Premul);
        }
        // Each of its pixels is one of the screen's, also while a picture of the control's new size is awaited.
        _shown = new Size(_picture.Width / (double)_picture.Scale, _picture.Height / (double)_picture.Scale);
        InvalidateVisual();
    }

    public override void Render(DrawingContext context)
    {
        if (_bitmap != null)
        {
            context.DrawImage(_bitmap, new Rect(_shown));
        }
    }

    /// <summary>Whether the pointer is the page's at a point: everywhere, or where a transparent page drew something.
    /// </summary>
    public bool HitTest(Point point)
    {
        if (!Transparent)
        {
            return new Rect(Bounds.Size).Contains(point);
        }
        byte alpha = 0;
        Give(page => alpha = page.AlphaAt((float)point.X, (float)point.Y));
        return alpha != 0;
    }

    // ---- The pointer. ----

    protected override void OnPointerPressed(PointerPressedEventArgs e)
    {
        base.OnPointerPressed(e);
        Pass(e);
    }

    protected override void OnPointerMoved(PointerEventArgs e)
    {
        base.OnPointerMoved(e);
        Pass(e);
    }

    protected override void OnPointerReleased(PointerReleasedEventArgs e)
    {
        base.OnPointerReleased(e);
        Pass(e);
    }

    /// <summary>A button pressed or let go while another is held comes as a move, so all three are read alike. The
    /// pointer pressed here is the control's until it is let go: Avalonia captures it.</summary>
    private void Pass(PointerEventArgs e)
    {
        PointerPoint point = e.GetCurrentPoint(this);
        var (x, y) = ((float)point.Position.X, (float)point.Position.Y);
        Modifiers modifiers = Of(e.KeyModifiers);
        PointerUpdateKind kind = point.Properties.PointerUpdateKind;
        PointerButton? button = kind switch
        {
            PointerUpdateKind.LeftButtonPressed or PointerUpdateKind.LeftButtonReleased => PointerButton.Left,
            PointerUpdateKind.RightButtonPressed or PointerUpdateKind.RightButtonReleased => PointerButton.Right,
            PointerUpdateKind.MiddleButtonPressed or PointerUpdateKind.MiddleButtonReleased => PointerButton.Middle,
            _ => null,
        };
        if (button == null)
        {
            Give(page => page.PointerMove(x, y, modifiers));
        }
        else if (kind < PointerUpdateKind.LeftButtonReleased)
        {
            _buttons |= 1u << (int)button;
            Give(page => page.PointerDown(x, y, button.Value, modifiers));
        }
        else
        {
            _buttons &= ~(1u << (int)button);
            Give(page => page.PointerUp(x, y, button.Value, modifiers));
        }
        e.Handled = true;
    }

    protected override void OnPointerCaptureLost(PointerCaptureLostEventArgs e)
    {
        base.OnPointerCaptureLost(e);
        for (var button = PointerButton.Left; button <= PointerButton.Middle; button++)
        {
            if ((_buttons & 1u << (int)button) != 0)
            {
                // Taken away while it was held: let go outside of the page, where it clicks nothing.
                PointerButton held = button;
                Give(page => page.PointerUp(-1, -1, held));
            }
        }
        _buttons = 0;
    }

    protected override void OnPointerExited(PointerEventArgs e)
    {
        base.OnPointerExited(e);
        if (_buttons == 0)
        {
            Give(page => page.PointerLeave());
        }
    }

    protected override void OnPointerWheelChanged(PointerWheelEventArgs e)
    {
        base.OnPointerWheelChanged(e);
        Point at = e.GetPosition(this);
        // Avalonia's signs are the opposite ones. Its unit is a notch, or a part of one, but on macOS 50 pixels.
        (float one, WheelUnit unit) = OperatingSystem.IsMacOS() ? (-50f, WheelUnit.Pixels) : (-1f, WheelUnit.Notches);
        Give(page => page.Wheel((float)at.X, (float)at.Y, (float)e.Delta.X * one, (float)e.Delta.Y * one, unit,
            Of(e.KeyModifiers)));
        e.Handled = true;
    }

    // ---- The keyboard. ----

    protected override void OnGotFocus(GotFocusEventArgs e)
    {
        base.OnGotFocus(e);
        Give(page => page.SetFocused(HasKeyboard));
    }

    protected override void OnLostFocus(RoutedEventArgs e)
    {
        base.OnLostFocus(e);
        _keys.Clear();
        _inputMethod.SetPreeditText(null);
        Give(page => page.SetFocused(false));
    }

    protected override void OnKeyDown(KeyEventArgs e)
    {
        base.OnKeyDown(e);
        if (_page == null || e.Handled || (e.Key == Key.Tab && e.KeyModifiers.HasFlag(KeyModifiers.Control)))
        {
            return;
        }
        uint key = KeyNumbers.Of(e.PhysicalKey);
        Modifiers modifiers = Of(e.KeyModifiers);
        // Control and Alt together are AltGr, which types.
        bool shortcut = modifiers.HasFlag(Modifiers.Super)
            || (modifiers & (Modifiers.Control | Modifiers.Alt)) == Modifiers.Control;
        if (TopLevel.GetTopLevel(this)?.PlatformSettings?.HotkeyConfiguration.Paste.Any(g => g.Matches(e)) == true)
        {
            Paste(key, modifiers, Letter(e));
            e.Handled = true;
            return;
        }
        // (macOS does not tell that a key held with Command was let go.)
        bool repeat = !modifiers.HasFlag(Modifiers.Super) && !_keys.Add(e.PhysicalKey);
        Give(page => page.KeyDown(key, modifiers, shortcut ? Letter(e) : null, repeat));
        // A key that types is left to Avalonia, which gives its text to OnTextInput, or to the input method, only then.
        e.Handled = shortcut || e.KeySymbol is not { Length: > 0 } symbol || char.IsControl(symbol[0]);
    }

    protected override void OnKeyUp(KeyEventArgs e)
    {
        base.OnKeyUp(e);
        _keys.Remove(e.PhysicalKey);
        Give(page => page.KeyUp(KeyNumbers.Of(e.PhysicalKey), Of(e.KeyModifiers)));
        e.Handled = _page != null;
    }

    protected override void OnTextInput(TextInputEventArgs e)
    {
        base.OnTextInput(e);
        // Some systems make a text of Enter, or of Control and a letter, which came as keys.
        if (_page != null && e.Text is { Length: > 0 } text && !char.IsControl(text[0]))
        {
            Give(page => page.Text(text));
            e.Handled = true;
        }
    }

    private async void Paste(uint key, Modifiers modifiers, string? letter)
    {
        string? text = null;
        try
        {
            text = await ReadClipboardAsync();
        }
        catch (Exception)
        {
            // Another program holds the clipboard: there is nothing to paste.
        }
        Give(page =>
        {
            page.SetClipboard(text ?? "");
            page.KeyDown(key, modifiers, letter);
        });
    }

    /// <summary>What says which shortcut a key is on the user's own keyboard: with Control held, a system may give a
    /// control character in place of the letter.</summary>
    private static string? Letter(KeyEventArgs e) =>
        e.Key is >= Key.A and <= Key.Z ? ((char)('a' + (e.Key - Key.A))).ToString() : e.KeySymbol;

    private static Modifiers Of(KeyModifiers held) =>
        (held.HasFlag(KeyModifiers.Shift) ? Modifiers.Shift : 0)
        | (held.HasFlag(KeyModifiers.Control) ? Modifiers.Control : 0)
        | (held.HasFlag(KeyModifiers.Alt) ? Modifiers.Alt : 0)
        | (held.HasFlag(KeyModifiers.Meta) ? Modifiers.Super : 0);

    /// <summary>The keys' numbers. (A class of its own: the library is open by the time a key comes.)</summary>
    private static class KeyNumbers
    {
        private static readonly Dictionary<PhysicalKey, uint> NUMBERS =
            Enum.GetValues<PhysicalKey>().ToDictionary(key => key, key => Keys.FromName(Name(key.ToString())));

        public static uint Of(PhysicalKey key) => NUMBERS.GetValueOrDefault(key);

        /// <summary>Avalonia names a key as KeyboardEvent.code does, but for the letters and the keypad.</summary>
        private static string Name(string key) => key.Length == 1 ? "Key" + key : key.Replace("NumPad", "Numpad");
    }

    private static class Cursors
    {
        private static readonly Dictionary<StandardCursorType, Cursor> MADE = [];

        public static Cursor Of(string css)
        {
            StandardCursorType type = css switch
            {
                "none" => StandardCursorType.None,
                "pointer" or "grab" => StandardCursorType.Hand,
                "text" or "vertical-text" => StandardCursorType.Ibeam,
                "wait" => StandardCursorType.Wait,
                "progress" => StandardCursorType.AppStarting,
                "help" => StandardCursorType.Help,
                "crosshair" or "cell" => StandardCursorType.Cross,
                "move" or "all-scroll" or "grabbing" => StandardCursorType.SizeAll,
                "not-allowed" or "no-drop" => StandardCursorType.No,
                "copy" => StandardCursorType.DragCopy,
                "alias" => StandardCursorType.DragLink,
                "col-resize" or "e-resize" or "w-resize" or "ew-resize" => StandardCursorType.SizeWestEast,
                "row-resize" or "n-resize" or "s-resize" or "ns-resize" => StandardCursorType.SizeNorthSouth,
                "ne-resize" or "nesw-resize" => StandardCursorType.TopRightCorner,
                "sw-resize" => StandardCursorType.BottomLeftCorner,
                "nw-resize" or "nwse-resize" => StandardCursorType.TopLeftCorner,
                "se-resize" => StandardCursorType.BottomRightCorner,
                _ => StandardCursorType.Arrow,
            };
            if (!MADE.TryGetValue(type, out Cursor? cursor))
            {
                MADE[type] = cursor = new Cursor(type);
            }
            return cursor;
        }
    }

    /// <summary>What an input method sees of the page: the caret of the field that is typed in, and what it composes
    /// there. It is offered only while there is such a field, so that a page without one gets its keys as they are.
    /// </summary>
    private sealed class InputMethodClient(LilyFrameView view) : TextInputMethodClient
    {
        private Rect? _caret;
        private bool _composing;

        public bool IsTyping => _caret != null;

        public override Visual TextViewVisual => view;
        public override Rect CursorRectangle => _caret ?? default;
        public override bool SupportsPreedit => true;
        public override bool SupportsSurroundingText => false;
        public override string SurroundingText => "";
        public override TextSelection Selection { get; set; }

        public void Show(Rect? caret)
        {
            bool asked = _caret != null != (caret != null);
            _caret = caret;
            if (asked)
            {
                view.RaiseEvent(new TextInputMethodClientRequeryRequestedEventArgs
                {
                    RoutedEvent = InputMethod.TextInputMethodClientRequeryRequestedEvent,
                });
            }
            else
            {
                RaiseCursorRectangleChanged();
            }
        }

        public override void SetPreeditText(string? text) => SetPreeditText(text, null);

        public override void SetPreeditText(string? text, int? caret)
        {
            text ??= "";
            if (text.Length > 0 || _composing)
            {
                _composing = text.Length > 0;
                int at = Math.Clamp(caret ?? text.Length, 0, text.Length);
                view.Give(page => page.Compose(text, at, at));
            }
        }
    }
}
