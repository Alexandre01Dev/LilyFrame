// The binding used without a person or a window: Check <bindings/page> <a copy of bindings/examples>. Its exit code is
// 0 or 1. A page and a script bound to the application are in Bound.cs, a page of the web in Web.cs, a site bound to the
// application in BoundSite.cs.
using System.Diagnostics;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text.Json;
using LilyFrame.Embed;
using static Checks;

if (args[0] == "--without-library")
{
    // Run by check.sh from a folder where there is none.
    string text = Throws<DllNotFoundException>(() => Library.Open("/given/lilyframe_embed"))?.Message ?? "";
    Console.WriteLine(text);
    Is(text.Contains("given") && text.Contains(AppContext.BaseDirectory), "the places are named");
    return Result();
}
if (args[0] == "--example")
{
    Web.Example(args[1], args[2], args[3..]);
    return Result();
}

string page = Path.GetFullPath(args[0]);
Fails(Status.InvalidArgument, () => Library.Open(dataFolder: "relative"));
Fails(Status.InvalidArgument, () => Library.Open(pageHost: "relative"));
Library.Open(scriptsLibrary: Raw.FileOf("jsbridge", page), dataFolder: Path.GetTempPath());
Console.WriteLine($"lilyframe_embed {Library.Version}, binding for {Target()}");
Is(Library.Machine is { Scripts: true, MaxSide: > 0, MaxPixels: > 0, MaxViews: > 0 }, "the machine, with scripts");
Fails(Status.AlreadySet, () => Library.Open("/another"));
Is(Keys.FromName("KeyA") == 65 && Keys.FromName("Enter") == 257 && Keys.FromName("No") == 0, "keys by their names");

Bound.Layout();
Used(threaded: false);
Used(threaded: true);
Pictures();
Garbage();
Refused();
Ends();
if (OperatingSystem.IsMacOS())
{
    Surfaces();
}
Bound.Run(Path.GetFullPath(args[1]));
Web.Run(page);
BoundSite.Run();
return Result();

// ---- The page, used. ----

void Used(bool threaded)
{
    Console.WriteLine($"the page used, run by {(threaded ? "the library" : "the application")}");
    using var session = new Session(new ViewOptions { Width = 480, Height = 400, Threaded = threaded });
    View view = session.View;
    view.LoadFolder(page);
    view.Post("""{"host": "the C# check"}""");
    Is(session.Hear(EventKind.Loaded)?.Text == "LilyFrame anywhere", "loaded, with its title");
    Is(session.Message("ready") != null, "the page says that it is ready");
    Is(view.WaitIdle(60_000), "idle");

    byte[] pixels = [];
    Frame picture = default;
    Is(view.CopyPixels(ref pixels, ref picture), "a first picture");
    Is(picture is { Width: 480, Height: 400, Stride: 1920, Scale: 1, DirtyCount: 1 }, "of the view's size");
    Is(Colour(pixels, picture, 57, 130) == 0x2f6fde, "the button is blue");
    ulong first = picture.Number;

    session.Click(100, 130);
    Is(session.Message("count")?.GetProperty("count").GetInt32() == 1, "a click counts");
    view.WaitIdle(60_000);
    Is(view.CopyPixels(ref pixels, ref picture) && picture.Number > first, "the click changed the picture");
    Is(picture.DirtyCount > 0, "and it says where");
    for (int i = 0; i < picture.DirtyCount; i++)
    {
        PixelRect r = picture.Dirty(i);
        Is(r is { X: >= 0, Y: >= 0, Width: > 0, Height: > 0 } && r.X + r.Width <= 480 && r.Y + r.Height <= 400,
            $"{r} is within the picture");
    }
    Console.WriteLine($"  a click changed {picture.DirtyCount} rectangles, the first {picture.Dirty(0)}");
    byte[] whole = [];
    Frame fresh = default;
    Is(view.CopyPixels(ref whole, ref fresh) && fresh.Number == picture.Number && pixels.AsSpan().SequenceEqual(whole),
        "only what changed was copied, and nothing is missing");

    session.Click(200, 180);
    Is(session.Hear(EventKind.Caret, e => e.Value == 1) is { Height: > 0 }, "the field's caret is told");
    view.KeyDown(Keys.FromName("KeyZ"), Modifiers.Shift, "Z");
    view.KeyUp(Keys.FromName("KeyZ"), Modifiers.Shift);
    view.Text("oë ✨");
    Is(session.Name("Zoë ✨"), "a key and a text are typed");
    view.Compose("𠮷あ", 2, 3);
    view.Text("亜");
    Is(session.Name("Zoë ✨亜"), "a composition gives way to its text");
    Modifiers command = OperatingSystem.IsMacOS() ? Modifiers.Super : Modifiers.Control;
    view.KeyDown(Keys.FromName("KeyA"), command, "a");
    view.KeyDown(Keys.FromName("KeyC"), command, "c");
    Is(session.Hear(EventKind.Clipboard)?.Text == "Zoë ✨亜", "a copy is told");
    view.SetClipboard(new string('é', 40_000));
    view.KeyDown(Keys.FromName("KeyV"), command, "v");
    Is(session.Name(new string('é', 40_000)), "a paste, and a message longer than the buffer kept for them");
    view.KeyDown(Keys.FromName("KeyA"), command, "a");
    view.Text("Zoë");
    Is(session.Name("Zoë"), "a short name in its place");

    view.WaitIdle(60_000);
    view.CopyPixels(ref pixels, ref picture);
    ulong before = picture.Number;
    view.Wheel(200, 300, 0, 2);
    view.WaitIdle(60_000);
    Is(view.CopyPixels(ref pixels, ref picture) && picture.Number > before, "the wheel turns the list");

    view.PointerLeave();
    view.Resize(500, 420, 2);
    view.WaitIdle(60_000);
    Is(view.CopyPixels(ref pixels, ref picture) && picture is { Width: 1000, Height: 840, Scale: 2 }, "another size");
    Is(pixels.Length == 1000 * 840 * 4 && Colour(pixels, picture, 57, 130) == 0x2f6fde, "the button at scale 2");

    view.SetColorScheme(ColorScheme.Dark);
    view.SetVisible(false);
    view.SetVisible(true);
    view.SetFocused(false);
    Is(view.WaitIdle(60_000) && view.AlphaAt(100, 130) == 255, "still there");
    if (threaded)
    {
        Fails(Status.Unsupported, () => view.Update(out _));
    }
}

// ---- The picture in memory of the application's. ----

unsafe void Pictures()
{
    Console.WriteLine("pictures");
    using var view = new View(new ViewOptions
    {
        Width = 60,
        Height = 40,
        Transparent = true,
        Format = PictureFormat.Rgba,
    });
    view.LoadHtml("<style>body{margin:0}div{width:30px;height:20px;background:#ff8000}</style><div></div>");
    view.WaitIdle(60_000);

    // An image with a gap after each row, which stays as it is.
    var image = new byte[300 * 40];
    Array.Fill(image, (byte)0xEE);
    Frame frame = default;
    fixed (byte* at = image)
    {
        var pixels = (IntPtr)at;
        Is(view.CopyPixels(IntPtr.Zero, 0, 0, 0, ref frame) == Status.BufferTooSmall, "no image yet");
        Is(frame is { Width: 60, Height: 40, Number: 0 }, "the size it needs");
        Is(view.CopyPixels(pixels, 60, 40, 300, ref frame) == Status.Ok, "copied with a stride");
        Is(image[0] == 0xff && image[1] == 0x80 && image[2] == 0 && image[3] == 0xff, "red first");
        Is(image[300 * 30 + 3] == 0 && image[240] == 0xEE, "clear where nothing is drawn, the gap left alone");
        Is(view.CopyPixels(pixels, 60, 40, 300, ref frame) == Status.Nothing && frame.Stride == 300, "nothing newer");
        Is(view.AlphaAt(10, 10) == 255 && view.AlphaAt(50, 30) == 0, "the opacity at a point");

        view.Resize(50, 30, 1);
        view.WaitIdle(60_000);
        Is(view.CopyPixels(pixels, 60, 40, 300, ref frame) == Status.BufferTooSmall, "the picture is smaller");
        Is(frame is { Width: 50, Height: 30, Number: 0 }, "its new size is told");
        Is(view.CopyPixels(pixels, 50, 30, 300, ref frame) == Status.Ok && frame.DirtyCount == 1, "copied whole");
        Throws<ArgumentOutOfRangeException>(() => { Frame none = default; view.CopyPixels(0, -1, 4, 4, ref none); });
    }

    Frame held = default;
    Is(view.Acquire(SurfaceKind.Pixels, ref held) && Marshal.ReadByte(held.Pixels) == 0xff, "a picture without a copy");
    Throws<InvalidOperationException>(() => view.Acquire(SurfaceKind.Pixels, ref held));
    var newer = new Frame(held.Number);
    Is(!view.Acquire(SurfaceKind.Pixels, ref newer), "none newer than the one held");
    held.Release();
    held.Release();
    Is(held.Pixels == 0, "given back once");
}

// ---- What a frame of the application's costs its garbage collector. ----

void Garbage()
{
    Console.WriteLine("garbage");
    using var view = new View(new ViewOptions { Width = 480, Height = 400 });
    view.LoadFolder(page);
    view.WaitIdle(60_000);
    byte[] pixels = [];
    Frame picture = default;
    uint key = Keys.FromName("KeyA");
    int pictures = 0;
    int said = 0;
    void Turn()
    {
        view.Update(out _);
        while (view.Poll(out PageEvent e))
        {
            said += e.Kind == EventKind.Message ? 1 : 0;
        }
        pictures += view.CopyPixels(ref pixels, ref picture) ? 1 : 0;
    }
    long Cost(int turns, Action? before)
    {
        long start = GC.GetAllocatedBytesForCurrentThread();
        for (int i = 0; i < turns; i++)
        {
            before?.Invoke();
            Turn();
        }
        return GC.GetAllocatedBytesForCurrentThread() - start;
    }
    // (The first turns load code and size the array.)
    void Type() => view.KeyDown(key, Modifiers.None, "a");
    string[] counts = [.. Enumerable.Range(1, 120).Select(n => $$"""{"count": {{n}}}""")];
    int count = 0;
    void Count() => view.Post(counts[count++]);
    float x = 0;
    void Move() => view.PointerMove(x++ % 400, 130);
    Move();
    view.PointerDown(200, 180);
    view.PointerUp(200, 180);
    Cost(20, Type);
    Cost(20, Count);
    Cost(20, Move);

    long idle = Cost(1000, null);
    Is(idle == 0, $"{idle} bytes for 1000 frames where nothing changes");
    pictures = 0;
    long changed = Cost(100, Count);
    Is(changed == 0 && pictures > 50, $"{changed} bytes for 100 messages to the page and their {pictures} pictures");
    said = 0;
    long typed = Cost(100, Type);
    Console.WriteLine($"  0 bytes a frame, but the page's texts: {typed} for the {said} messages of 100 keys typed");
}

// ---- Errors, all of them the language's own. ----

void Refused()
{
    Console.WriteLine("errors");
    using var session = new Session(new ViewOptions());
    session.View.LoadFolder(Path.Combine(Path.GetTempPath(), "no such folder of LilyFrame's"));
    Is(session.Hear(EventKind.LoadFailed)?.Text.Length > 0, "a folder that does not exist is told");
    Fails(Status.LoadFailed, () => session.View.WaitLoaded(1000));
    string? why = Fails(Status.InvalidArgument, () => session.View.LoadFolder("relative"));
    Is(why?.Contains("relative") == true, "with the library's sentence");
    Fails(Status.InvalidArgument, () => session.View.Post("{"));
    Throws<ArgumentException>(() => session.View.LoadFolder(page + "\0/elsewhere"));
    Fails(Status.InvalidArgument, () => new View(new ViewOptions { Width = 0 }));
}

// ---- Ends, threads and wakes. ----

void Ends()
{
    Console.WriteLine("ends");
    var view = new View(new ViewOptions());
    view.LoadHtml("<p>mine");
    view.WaitLoaded(60_000);
    var other = new Thread(() => Fails(Status.WrongThread, view.Dispose));
    other.Start();
    other.Join();
    Is(view.WaitIdle(60_000), "refused to another thread, the page goes on");
    view.Dispose();
    view.Dispose();
    Fails(Status.InvalidView, () => view.PointerMove(1, 1));
    Fails(Status.InvalidView, () => view.Poll(out _));

    // Disposed by the one it speaks to, in the middle of what it says.
    var ended = new View(new ViewOptions());
    ended.LoadHtml("<title>a</title>");
    ended.WaitLoaded(60_000);
    ended.Poll(_ => ended.Dispose());

    // What the application's Wake throws does not cross the library, and is not lost.
    var thrown = new View(new ViewOptions { Wake = () => throw new InvalidDataException("from Wake") });
    thrown.LoadHtml("<p>wake");
    Throws<InvalidDataException>(() => thrown.Update(out _));
    thrown.Update(out _);
    thrown.Dispose();

    string library = Raw.FileOf("embed", page);
    NativeLibrary.SetDllImportResolver(typeof(Raw).Assembly, (_, _, _) => NativeLibrary.Load(library));
    ulong forgotten = Forget();
    for (int i = 0; i < 50 && Raw.lfe_view_visible(forgotten, 1) == 0; i++)
    {
        GC.Collect();
        GC.WaitForPendingFinalizers();
        Thread.Sleep(20);
    }
    Is(Raw.lfe_view_visible(forgotten, 1) == (uint)Status.InvalidView, "a threaded view forgotten ends by itself");
}

[MethodImpl(MethodImplOptions.NoInlining)]
static ulong Forget()
{
    var view = new View(new ViewOptions { Threaded = true, Wake = () => { } });
    view.LoadHtml("<p>forgotten");
    return view.Handle;
}

// ---- Pictures on the graphics card. ----

void Surfaces()
{
    Console.WriteLine("surfaces");
    using var view = new View(new ViewOptions { Width = 64, Height = 32 });
    view.LoadHtml("<style>html{background:#336699}</style>");
    view.WaitIdle(60_000);

    Frame shared = default;
    Is(Library.Machine.Has(SurfaceKind.IOSurface) && view.Acquire(SurfaceKind.IOSurface, ref shared), "an IOSurface");
    Is(Raw.IOSurfaceGetWidth(shared.Surface) == 64 && shared.Width == 64, "of the picture's size");
    shared.Release();

    IntPtr device = Raw.MTLCreateSystemDefaultDevice();
    Frame metal = default;
    Is(view.Acquire(SurfaceKind.MetalTexture, ref metal, device), "a Metal texture");
    Is(Raw.objc_msgSend(metal.Surface, Raw.sel_registerName("width")) == 64, "of the engine's own device");
    metal.Release();

    const int BGRA8 = 80;
    IntPtr wanted = Raw.objc_msgSend(Raw.objc_getClass("MTLTextureDescriptor"),
        Raw.sel_registerName("texture2DDescriptorWithPixelFormat:width:height:mipmapped:"), BGRA8, 64, 32, 0);
    IntPtr own = Raw.objc_msgSend(device, Raw.sel_registerName("newTextureWithDescriptor:"), wanted);
    var pixels = new byte[64 * 32 * 4];
    Frame written = default;
    Is(view.Fill(TargetKind.Metal, own, 64, 32, ref written) == Status.Ok, "a Metal texture filled");
    Raw.objc_msgSend(own, Raw.sel_registerName("getBytes:bytesPerRow:fromRegion:mipmapLevel:"), pixels, 64 * 4,
        new Raw.Region(0, 0, 0, 64, 32, 1), 0);
    Is(pixels[0] == 0x99 && pixels[1] == 0x66 && pixels[2] == 0x33, "with the page's colour");

    // OpenGL without a window: a context, and a texture read back.
    Raw.CGLChoosePixelFormat([0], out IntPtr format, out _);
    Raw.CGLCreateContext(format, 0, out IntPtr gl);
    Is(gl != 0 && Raw.CGLSetCurrentContext(gl) == 0, "an OpenGL context");
    const uint TEXTURE_2D = 0x0DE1, RGBA8 = 0x8058, BGRA = 0x80E1, BYTES = 0x1401;
    Raw.glGenTextures(1, out uint texture);
    Raw.glBindTexture(TEXTURE_2D, texture);
    Raw.glTexImage2D(TEXTURE_2D, 0, (int)RGBA8, 64, 32, 0, BGRA, BYTES, 0);
    Frame filled = default;
    Is(view.Fill(TargetKind.OpenGL, (IntPtr)texture, 10, 10, ref filled) == Status.BufferTooSmall
        && filled is { Width: 64, Height: 32 }, "a texture of another size");
    Is(view.Fill(TargetKind.OpenGL, (IntPtr)texture, 64, 32, ref filled) == Status.Ok, "a texture filled");
    Is(view.Fill(TargetKind.OpenGL, (IntPtr)texture, 64, 32, ref filled) == Status.Nothing, "once");
    Array.Clear(pixels);
    Raw.glGetTexImage(TEXTURE_2D, 0, BGRA, BYTES, pixels);
    Is(pixels[0] == 0x99 && pixels[1] == 0x66 && pixels[2] == 0x33, "with the page's colour");
    Raw.CGLSetCurrentContext(0);
}

// ---- Around. ----

static string Target() => typeof(View).Assembly
    .GetCustomAttributes(typeof(System.Runtime.Versioning.TargetFrameworkAttribute), false)
    .Cast<System.Runtime.Versioning.TargetFrameworkAttribute>().Single().FrameworkName;

/// <summary>A view and the loop an application has around it: it sleeps until Wake, or the page's next turn.</summary>
sealed class Session : IDisposable
{
    private readonly AutoResetEvent _news = new(false);

    public Session(ViewOptions options)
    {
        options.Wake = () => _news.Set();
        View = new View(options);
    }

    public View View { get; }

    public PageEvent? Hear(EventKind kind, Func<PageEvent, bool>? wanted = null)
    {
        for (var time = Stopwatch.StartNew(); time.Elapsed.TotalSeconds < 60;)
        {
            double next = -1;
            if (!View.Threaded)
            {
                View.Update(out next);
            }
            while (View.Poll(out PageEvent said))
            {
                if (said.Kind == kind && (wanted == null || wanted(said)))
                {
                    return said;
                }
            }
            _news.WaitOne(next < 0 ? 5000 : (int)Math.Min(next * 1000, 5000));
        }
        return null;
    }

    public JsonElement? Message(string kind)
    {
        JsonElement found = default;
        return Hear(EventKind.Message, said =>
        {
            found = JsonDocument.Parse(said.Text).RootElement;
            return found.GetProperty("kind").GetString() == kind;
        }) == null ? null : found;
    }

    public bool Name(string wanted) => Hear(EventKind.Message, said =>
        JsonDocument.Parse(said.Text).RootElement.TryGetProperty("name", out JsonElement name)
            && name.GetString() == wanted) != null;

    public void Click(float x, float y)
    {
        View.PointerMove(x, y);
        View.PointerDown(x, y);
        View.PointerUp(x, y);
    }

    public void Dispose()
    {
        View.Dispose();
        _news.Dispose();
    }
}

/// <summary>What the check calls beside the binding.</summary>
static class Raw
{
    private const string GL = "/System/Library/Frameworks/OpenGL.framework/OpenGL";

    /// <summary>The libraries checked: where $LILYFRAME_EMBED is, else in bindings/lib.</summary>
    public static string FileOf(string library, string page)
    {
        string? told = Environment.GetEnvironmentVariable("LILYFRAME_EMBED");
        string folder = string.IsNullOrEmpty(told) ? Path.Combine(page, "../lib") : Path.Combine(told, "..");
        return Directory.GetFiles(Path.GetFullPath(folder), $"*lilyframe_{library}.*")
            .Single(file => !file.EndsWith(".lib"));
    }

    [DllImport("lilyframe_embed")]
    public static extern uint lfe_view_visible(ulong view, uint visible);

    [DllImport("/System/Library/Frameworks/IOSurface.framework/IOSurface")]
    public static extern nint IOSurfaceGetWidth(IntPtr surface);

    [DllImport("/System/Library/Frameworks/Metal.framework/Metal")]
    public static extern IntPtr MTLCreateSystemDefaultDevice();

    [DllImport("/usr/lib/libobjc.dylib")]
    public static extern IntPtr sel_registerName(string name);

    [DllImport("/usr/lib/libobjc.dylib")]
    public static extern IntPtr objc_getClass(string name);

    [DllImport("/usr/lib/libobjc.dylib")]
    public static extern nint objc_msgSend(IntPtr target, IntPtr selector);

    [DllImport("/usr/lib/libobjc.dylib")]
    public static extern IntPtr objc_msgSend(IntPtr target, IntPtr selector, IntPtr argument);

    [DllImport("/usr/lib/libobjc.dylib")]
    public static extern IntPtr objc_msgSend(IntPtr target, IntPtr selector, nint format, nint width, nint height,
        byte mipmapped);

    [DllImport("/usr/lib/libobjc.dylib")]
    public static extern void objc_msgSend(IntPtr target, IntPtr selector, byte[] bytes, nint stride, Region from,
        nint level);

    public record struct Region(nint X, nint Y, nint Z, nint Width, nint Height, nint Depth);

    [DllImport(GL)]
    public static extern int CGLChoosePixelFormat(int[] attributes, out IntPtr format, out int count);

    [DllImport(GL)]
    public static extern int CGLCreateContext(IntPtr format, IntPtr share, out IntPtr context);

    [DllImport(GL)]
    public static extern int CGLSetCurrentContext(IntPtr context);

    [DllImport(GL)]
    public static extern void glGenTextures(int count, out uint texture);

    [DllImport(GL)]
    public static extern void glBindTexture(uint target, uint texture);

    [DllImport(GL)]
    public static extern void glTexImage2D(uint target, int level, int kept, int width, int height, int border,
        uint format, uint type, IntPtr pixels);

    [DllImport(GL)]
    public static extern void glGetTexImage(uint target, int level, uint format, uint type, byte[] pixels);
}
