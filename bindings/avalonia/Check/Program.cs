// The control used without a person or a screen: Check <bindings/page> <a copy of bindings/examples> <folder for its
// pictures>. Its exit code is 0 or 1.
using System.Runtime.InteropServices;
using System.Text.Json;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using Avalonia.Platform;
using Avalonia.Styling;
using LilyFrame.Embed;
using static Checks;
using PixelRect = Avalonia.PixelRect;

const int BLUE = 0x2f6fde;

string page = Path.GetFullPath(args[0]);
string examples = Path.GetFullPath(args[1]);
string pictures = Directory.CreateDirectory(Path.GetFullPath(args[2])).FullName;

OffScreen.Start<Example.App>();
int atRest = SignalsInASecond();
foreach (bool threaded in new[] { true, false })
{
    Console.WriteLine($"-- the page run by {(threaded ? "the library" : "Avalonia's thread")}");
    Used(threaded);
    Input(threaded);
    Sharp(threaded);
    Life(threaded);
}
Transparent();
Neighbours();
Errors();
Bound.Run(examples, pictures);
Web.Run(page, pictures);
BoundSite.Run(Path.Combine(page, "../site/shop.html"), pictures);
return Result();

// ---- The page of the bindings, as its reader uses it. ----

void Used(bool threaded)
{
    Console.WriteLine("the page used");
    var shown = new Shown(new LilyFrameView { Source = page, IsThreaded = threaded });
    LilyFrameView view = shown.View;
    OffScreenWindow screen = shown.Screen;
    view.Ready += (_, page) => page.Post("""{"host": "the Avalonia check"}""");
    shown.Open();
    Is(shown.Hears("ready"), "the page says that it is ready");
    Is(shown.Until(() => view.Title == "LilyFrame anywhere"), "its title");
    Is(shown.Shows(57, 130, BLUE), "the window shows the button, blue");
    Is(!view.IsFocused && screen.InputMethodClient == null, "the keyboard is not the page's yet");

    screen.Move(57, 130);
    Is(shown.Until(() => screen.Cursor == StandardCursorType.Hand), "the hand is over the button");
    screen.Move(300, 300);
    shown.Until(() => screen.Cursor != StandardCursorType.Hand);
    screen.Move(100, 140);
    Is(shown.Until(() => screen.Cursor == StandardCursorType.Hand), "and over its text");
    screen.Click(100, 130);
    Is(shown.Hears("count", m => m.GetProperty("count").GetInt32() == 1), "a click counts");
    Is(shown.Until(() => screen.Colour(57, 130) is not BLUE and not -1), "and the button is told that it is");
    Is(view.IsFocused && screen.InputMethodClient == null, "a click gives the keyboard, but no field is typed in");
    screen.Move(470, 390);
    Is(shown.Shows(57, 130, BLUE), "the pointer gone from the button, it is blue again");
    screen.Move(100, 130);
    shown.Until(() => screen.Colour(57, 130) != BLUE);
    screen.Move(-5, 130);
    Is(shown.Shows(57, 130, BLUE), "as when it leaves the window");

    // Held, the pointer is the page's wherever it goes; let go elsewhere, it clicks nothing.
    screen.Move(100, 130);
    screen.Press(100, 130);
    screen.Move(700, 500);
    screen.Release(700, 500);
    screen.Move(100, 130);
    screen.Press(100, 130);
    screen.LoseCapture();
    screen.Click(100, 130);
    Is(shown.Hears("count", m => m.GetProperty("count").GetInt32() == 2), "neither a drag nor a pointer lost clicks");

    screen.Click(200, 180);
    Is(shown.Until(() => screen.InputMethodClient != null), "a field is typed in: the input method is offered it");
    Is(shown.Until(() => screen.InputMethodPlace is { X: > 100, Y: > 150 and < 200, Height: > 5 }), "at its caret");
    Is(shown.Until(() => screen.Cursor == StandardCursorType.Ibeam), "under a text's pointer");
    Rect before = screen.InputMethodPlace;
    screen.Key(Key.Z, PhysicalKey.Z, "Z", RawInputModifiers.Shift);
    screen.Text("oë");
    Is(shown.Hears("name", m => m.GetProperty("name").GetString() == "Zoë"), "a name is typed");
    Is(shown.Until(() => screen.InputMethodPlace.X > before.X), "the caret moved");
    screen.InputMethodClient!.SetPreeditText("か", 1);
    screen.Text("家");
    Is(shown.Hears("name", m => m.GetProperty("name").GetString() == "Zoë家"), "a composition gives way to its text");

    RawInputModifiers command = OperatingSystem.IsMacOS() ? RawInputModifiers.Meta : RawInputModifiers.Control;
    screen.Key(Key.A, PhysicalKey.A, "a", command);
    screen.Key(Key.C, PhysicalKey.C, "c", command);
    Is(shown.Until(() => screen.Clipboard == "Zoë家"), "a copy is in the clipboard");
    screen.Clipboard = "Grâce";
    screen.Key(Key.V, PhysicalKey.V, "v", command);
    Is(shown.Hears("name", m => m.GetProperty("name").GetString() == "Grâce"), "a paste comes from it");

    screen.Scale(2);
    screen.Resize(520, 420);
    screen.Move(470, 390);
    Is(shown.Shows(1039, 839, 0xffffff), "another size, at scale 2, is the page's to its last pixel");
    Is(shown.Shows(114, 260, BLUE), "with the button at twice its place");
    screen.Save(Path.Combine(pictures, $"page-{(threaded ? "library" : "avalonia")}.png"));

    // The control alone, drawn by Avalonia into a picture of its own.
    using var own = new RenderTargetBitmap(new PixelSize(1040, 840), new Vector(192, 192));
    own.Render(view);
    string file = Path.Combine(pictures, "control.png");
    own.Save(file);
    using WriteableBitmap read = WriteableBitmap.Decode(File.OpenRead(file));
    Is(ColourOf(read, 114, 260) == BLUE, "and the control draws itself in a picture");

    // Nothing moves: nothing is drawn, and Avalonia's thread sleeps.
    screen.Activate(false);
    OffScreen.Rest(0.7);
    int frames = screen.Frames;
    int signals = SignalsInASecond() - atRest;
    Is(screen.Frames == frames && signals <= 0,
        $"nothing at rest, not {screen.Frames - frames} frames and {signals} calls of the dispatcher in a second");
    shown.Close();
}

// ---- What each input is to a page. ----

void Input(bool threaded)
{
    Console.WriteLine("input");
    var shown = new Shown(new LilyFrameView { Html = Pages.PROBE, IsThreaded = threaded });
    OffScreenWindow screen = shown.Screen;
    shown.Open();
    Is(shown.Hears("ready"), "ready");
    // (Avalonia finds a control under the pointer a frame after it drew it.)
    Is(shown.Shows(200, 125, 0x00aa00), "shown");
    OffScreen.Rest(0.1);

    screen.Move(300, 300);
    screen.Wheel(300, 300, new Vector(0, -1));
    Is(shown.Hears("scroll", m => m.GetProperty("y").GetDouble() > 0), "a wheel turned down goes to the page's end");
    screen.Wheel(300, 300, new Vector(0, 40));
    Is(shown.Hears("scroll", m => m.GetProperty("y").GetDouble() == 0), "turned up, to its start");
    screen.Wheel(300, 300, new Vector(-1, 0));
    Is(shown.Hears("scroll", m => m.GetProperty("x").GetDouble() > 0), "and to its right");
    screen.Wheel(300, 300, new Vector(40, 0));
    Is(shown.Hears("scroll", m => m.GetProperty("x").GetDouble() == 0), "and left");

    // Two buttons at once: the second comes from Avalonia as a move.
    screen.Move(300, 300);
    screen.Press(300, 300);
    screen.Press(300, 300, right: true);
    screen.Release(300, 300, right: true);
    screen.Release(300, 300);
    foreach (string said in new[] { "mousedown 0", "mousedown 2", "mouseup 2", "mouseup 0" })
    {
        Is(shown.Hears("mouse", m => m.GetProperty("what").GetString() == said), said);
    }

    Is(!screen.Key(Key.W, PhysicalKey.W, "w"), "a key that types is left to give its text");
    Is(shown.HearsKey("KeyW"), "and the page has it, by its place");
    Is(screen.Key(Key.Left, PhysicalKey.ArrowLeft, null, times: 2), "a key that does not is the page's alone");
    Is(shown.HearsKey("ArrowLeft"), "the arrow");
    Is(shown.HearsKey("ArrowLeft", repeat: true), "held down");
    screen.Key(Key.Enter, PhysicalKey.NumPadEnter, "\r");
    Is(shown.HearsKey("NumpadEnter"), "a key of the keypad");
    screen.Key(Key.S, PhysicalKey.S, "\u0013", RawInputModifiers.Control);
    Is(shown.Hears("key", m => m.GetProperty("code").GetString() == "KeyS" && m.GetProperty("control").GetBoolean()),
        "a shortcut");

    screen.Click(60, 30);
    shown.Until(() => screen.InputMethodClient != null);
    screen.Key(Key.A, PhysicalKey.A, "a");
    screen.Key(Key.Enter, PhysicalKey.Enter, "\r");
    screen.Key(Key.B, PhysicalKey.B, "b");
    screen.Key(Key.Space, PhysicalKey.Space, " ");
    screen.Key(Key.C, PhysicalKey.C, "c");
    screen.Key(Key.Back, PhysicalKey.Backspace, "\b");
    Is(shown.Hears("text", m => m.GetProperty("text").GetString() == "a\nb "), "lines typed key by key");

    // A key that the page refuses types nothing, though Avalonia gives its text apart.
    screen.Key(Key.X, PhysicalKey.X, "x");
    screen.Key(Key.D, PhysicalKey.D, "d");
    Is(shown.Hears("text", m => m.GetProperty("text").GetString() == "a\nb d"), "but the one the page refused");

    screen.Click(60, 115);
    Is(shown.Until(() => shown.Said.Any(e => e is { Kind: EventKind.Open, Text: "https://example.com/there" })),
        "a link out of the site is the application's to open");

    shown.Window.RequestedThemeVariant = ThemeVariant.Dark;
    Is(shown.Hears("scheme", m => m.GetProperty("dark").GetBoolean()), "the dark theme");
    shown.View.IsVisible = false;
    Is(shown.Hears("visibility", m => m.GetProperty("state").GetString() == "hidden"), "hidden");
    shown.View.IsVisible = true;
    Is(shown.Hears("visibility", m => m.GetProperty("state").GetString() == "visible"), "seen again");
    shown.Window.WindowState = WindowState.Minimized;
    Is(shown.Hears("visibility", m => m.GetProperty("state").GetString() == "hidden"), "the window made small");
    shown.Window.WindowState = WindowState.Normal;
    Is(shown.Hears("visibility", m => m.GetProperty("state").GetString() == "visible"), "and back");

    // Control and Tab go on to the next control; Tab alone is the page's.
    shown.View.Focus();
    Is(screen.Key(Key.Tab, PhysicalKey.Tab, "\t") && shown.View.IsFocused, "Tab stays in the page");
    screen.Key(Key.Tab, PhysicalKey.Tab, null, RawInputModifiers.Control);
    Is(shown.Next.IsFocused, "Control and Tab leave it");
    shown.Close();
}

// ---- Each pixel of the page is one of the screen's. ----

void Sharp(bool threaded)
{
    Console.WriteLine("sharpness");
    foreach (double scale in new[] { 1, 1.25, 1.5, 2 })
    {
        // Bars of 4 CSS pixels: 5 of the screen's at 1.25. The control is where its layout alone would not put it.
        var view = new LilyFrameView
        {
            Html = Pages.BARS,
            IsThreaded = threaded,
            Margin = new Thickness(3, 5, 0, 0),
            Width = 100.8,
            Height = 60.4,
            HorizontalAlignment = Avalonia.Layout.HorizontalAlignment.Left,
            VerticalAlignment = Avalonia.Layout.VerticalAlignment.Top,
        };
        var shown = new Shown(view);
        shown.Screen.Scale(scale);
        shown.Open();
        PixelRect at = PixelRect.FromRect(new Avalonia.Rect(view.Bounds.Position, view.Bounds.Size), scale);
        shown.Shows(at.X + 1, at.Y + 1, 0x102030);
        int bar = (int)(4 * scale);
        int wrong = 0;
        for (int x = 0; x < at.Width; x++)
        {
            int wanted = x / bar % 2 == 0 ? 0x102030 : 0xffcc00;
            wrong += shown.Screen.Colour(at.X + x, at.Y) == wanted ? 0 : 1;
            wrong += shown.Screen.Colour(at.X + x, at.Bottom - 1) == wanted ? 0 : 1;
        }
        Is(at.Width > 0 && wrong == 0, $"at {scale}, {wrong} of {at.Width * 2} pixels at {at} are not the page's");
        Is(shown.Screen.Colour(at.Right, at.Y) is not 0x102030 and not 0xffcc00
            && shown.Screen.Colour(at.X, at.Bottom) != 0x102030, "and none is outside of the control");
        shown.Close();
    }
}

// ---- The control moved, hidden, taken away. ----

void Life(bool threaded)
{
    Console.WriteLine("life");
    var shown = new Shown(new LilyFrameView { Source = page, IsThreaded = threaded, IsVisible = false });
    LilyFrameView view = shown.View;
    shown.Open();
    OffScreen.Rest(0.2);
    Is(shown.Said.Count == 0, "a control never seen starts no page");
    view.IsVisible = true;
    Is(shown.Hears("ready"), "seen, it does");

    view.Ready += GiveCount;
    var panel = (Panel)view.Parent!;
    panel.Children.Remove(view);
    Is(shown.Until(() => shown.Screen.Colour(57, 130) != BLUE), "taken away, it shows nothing");
    Is(view.Page == null, "and has no page");
    panel.Children.Add(view);
    Is(shown.Hears("ready") && shown.Shows(57, 130, BLUE), "back, it starts anew");
    // (Avalonia finds a control under the pointer a frame after it drew it.)
    OffScreen.Rest(0.1);
    shown.Screen.Click(100, 130);
    Is(shown.Hears("count", m => m.GetProperty("count").GetInt32() == 6), "with the message given as it started");
    view.Ready -= GiveCount;

    view.HasScripts = false;
    Is(shown.Until(() => shown.Said[^1].Kind == EventKind.Loaded) && !shown.Hears("ready", seconds: 0.3), "no scripts");
    view.HasScripts = true;
    Is(shown.Hears("ready"), "scripts again");
    view.Html = "<title>A text</title><p>given";
    Is(shown.Until(() => view.Title == "A text"), "a page given as text goes before");
    view.Html = null;
    Is(shown.Hears("ready"), "and leaves its place");
    view.Source = null;
    Is(shown.Until(() => shown.Screen.Colour(57, 130) != BLUE), "no page, nothing shown");

    // The window closed by the page's own message, in the middle of what it says.
    view.MessageReceived += CloseWindow;
    view.Source = page;
    Is(shown.Hears("ready") && !shown.Window.IsVisible, "closed by a message");
    view.MessageReceived -= CloseWindow;
    panel.Children.Remove(view);
    var other = new Window { Content = view };
    other.Show();
    Is(shown.Hears("ready"), "in another window");
    other.Close();

    void GiveCount(object? sender, Page page) => page.Post("""{"count": 5}""");
    void CloseWindow(object? sender, PageEvent said) => shown.Window.Close();
}

// ---- A page over other controls. ----

void Transparent()
{
    Console.WriteLine("a transparent page");
    int clicks = 0;
    var under = new Border { Background = Brushes.Lime };
    under.PointerPressed += (_, _) => clicks++;
    var shown = new Shown(new LilyFrameView { Html = Pages.HALF, Transparent = true, Margin = new Thickness(10) }, under);
    shown.Open();
    Is(shown.Shows(20, 20, 0x3060c0), "what it paints");
    Is(shown.Shows(300, 300, 0x00ff00), "what is under it");
    int half = shown.Screen.Colour(20, 90);
    Is((half >> 16, half >> 8 & 0xFF) is (127 or 128, 127 or 128), $"a half of each, not {half:x6}");
    shown.Screen.Click(300, 300);
    Is(clicks == 1, "a click where the page is empty goes under it");
    shown.Screen.Click(20, 20);
    Is(shown.Hears("click") && clicks == 1, "and where it is not, to the page");
    shown.Close();
}

// ---- The example that shows a page without bindings. ----

void Neighbours()
{
    Console.WriteLine("the example of a page only shown");
    var window = new Example.PageWindow();
    window.FindControl<LilyFrameView>("Site")!.Source = page;
    window.Show();
    OffScreenWindow screen = OffScreenWindow.Of(window);
    var said = window.FindControl<TextBlock>("Said")!;
    const int LEFT = 240;
    Is(OffScreen.Until(() => said.Text!.Contains("ready") && screen.Colour(LEFT + 57, 130) == BLUE), "it is shown");
    window.FindControl<Button>("Ten")!.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
    screen.Click(LEFT + 100, 130);
    Is(OffScreen.Until(() => said.Text!.Contains("11")), "each hears the other");
    OffScreen.Rest(0.3);
    Is(window.Title == "LilyFrame anywhere", "the window has the page's title");
    screen.Save(Path.Combine(pictures, "page.png"));
    window.Close();
}

// ---- What cannot be done. ----

void Errors()
{
    Console.WriteLine("errors");
    var shown = new Shown(new LilyFrameView { Source = "/no/such/hud.fletx" });
    shown.Open();
    Is(shown.Until(() => shown.Failures is [var why] && why.Contains("/no/such/hud.fletx")), "no such page");
    Is(Reported().Contains("/no/such/hud.fletx"), "and the developer is told");
    OffScreen.Rest(0.1);
    Is(shown.Failures.Count == 1 && shown.View.Page == null, "once");
    shown.View.Source = "/no/such/page.txt";
    Is(shown.Failures.Count == 2 && shown.Failures[1].Contains(".txt"), "nor is any other kind of file");
    shown.View.Source = page;
    Is(shown.Hears("ready"), "another page can follow");
    Is(Refused(() => shown.View.Page!.Post("{")) == Status.InvalidArgument, "what is not JSON is refused");
    shown.Close();
    Reported();
    // Out of a window, a control only waits: none of these may throw.
    shown.View.Reload();
    shown.View.IsVisible = false;

    var ended = new LilyFrame.Embed.View(new ViewOptions());
    ended.Dispose();
    ended.Dispose();
    Is(Refused(() => ended.Post("1")) == Status.InvalidView, "a view that is no more says so");
}

// ---- Around. ----

static int SignalsInASecond()
{
    int before = OffScreen.Signals;
    OffScreen.Rest(1);
    return OffScreen.Signals - before;
}

static int ColourOf(WriteableBitmap bitmap, int x, int y)
{
    using ILockedFramebuffer pixels = bitmap.Lock();
    int pixel = Marshal.ReadInt32(pixels.Address + y * pixels.RowBytes + x * 4);
    return pixels.Format == PixelFormats.Bgra8888
        ? pixel & 0xFFFFFF
        : (pixel & 0xFF) << 16 | pixel & 0xFF00 | pixel >> 16 & 0xFF;
}

static class Pages
{
    /// <summary>Tells what happens to it.</summary>
    public const string PROBE = """
        <!doctype html><title>Probe</title>
        <style>
          body { margin: 0; }
          #wide { width: 2000px; height: 3000px; }
          #field, #link { position: absolute; left: 10px; width: 200px; }
          #field { top: 10px; height: 60px; }
          #link { top: 100px; height: 30px; display: block; background: #00aa00; }
        </style>
        <div id="wide"></div><textarea id="field"></textarea><a id="link" href="https://example.com/there">A link</a>
        <script>
          const tell = (message) => lilyframe.postMessage(message);
          const field = document.getElementById('field');
          addEventListener('scroll', () => tell({ kind: 'scroll', x: scrollX, y: scrollY }));
          for (const what of ['mousedown', 'mouseup']) {
            addEventListener(what, (e) => tell({ kind: 'mouse', what: `${what} ${e.button}` }));
          }
          addEventListener('keydown', (e) =>
            tell({ kind: 'key', code: e.code, key: e.key, control: e.ctrlKey, repeat: e.repeat }));
          field.addEventListener('keydown', (e) => { if (e.code === 'KeyX') e.preventDefault(); });
          field.addEventListener('input', () => tell({ kind: 'text', text: field.value }));
          matchMedia('(prefers-color-scheme: dark)').addEventListener('change', (e) =>
            tell({ kind: 'scheme', dark: e.matches }));
          document.addEventListener('visibilitychange', () =>
            tell({ kind: 'visibility', state: document.visibilityState }));
          tell({ kind: 'ready' });
        </script>
        """;

    /// <summary>Bars, a dark and a yellow one in turn, each 4 CSS pixels wide.</summary>
    public static readonly string BARS = "<!doctype html><style>body{margin:0;overflow:hidden;background:#ffcc00}"
        + "div{position:absolute;top:0;width:4px;height:400px;background:#102030}</style>"
        + string.Concat(Enumerable.Range(0, 40).Select(i => $"<div style='left:{i * 8}px'></div>"));

    /// <summary>A blue box, a half-seen red one, and nothing else.</summary>
    public const string HALF = """
        <!doctype html>
        <style>
          body { margin: 0; }
          div { width: 100px; height: 60px; }
          #whole { background: #3060c0; }
          #half { background: rgba(255, 0, 0, 0.5); }
        </style>
        <div id="whole"></div><div id="half"></div>
        <script>
          document.getElementById('whole').addEventListener('click', () => lilyframe.postMessage({ kind: 'click' }));
        </script>
        """;
}
